//! Claude CLI flag verification, argument construction, and process-group runner.
#![forbid(unsafe_code)]

use std::collections::BTreeMap;
use std::path::Path;
#[cfg(unix)]
use std::process::{Command, Stdio};
#[cfg(unix)]
use std::sync::atomic::AtomicBool;
#[cfg(unix)]
use std::sync::{mpsc, Arc};
#[cfg(unix)]
use std::thread;
use std::time::Duration;
#[cfg(unix)]
use std::time::Instant;

use super::env::{build_sanitized_env, check_no_nul, resolve_executable_path, SanitizedEnvSpec};
#[cfg(unix)]
use super::proc_group::{
    check_pipe_failure, cleanup_and_join, is_child_zombie, make_interruptible_stdio, merge_err,
    poll_reader, spawn_both_readers, spawn_process_group, PipeResult, ProcessGroupChild,
    DEFAULT_KILL_BIN,
};
use super::sandbox::{create_private_dir, create_private_temp_root};

/// Claude CLI flags required in `--help` before executing any isolated run.
pub const REQUIRED_CLAUDE_FLAGS: &[&str] = &[
    "--tools",
    "--strict-mcp-config",
    "--no-session-persistence",
    "--setting-sources",
    "--max-budget-usd",
    "--output-format",
    "--verbose",
    "--print",
];

const MAX_BUDGET_LEN: usize = 32;
const PROBE_MAX_OUTPUT_BYTES: usize = 262_144;
#[cfg(unix)]
const PIPE_DRAIN_TIMEOUT: Duration = Duration::from_secs(2);
#[cfg(unix)]
const POLL_INTERVAL: Duration = Duration::from_millis(20);
#[cfg(unix)]
const READ_TIMEOUT: Duration = Duration::from_millis(20);
#[cfg(unix)]
const ZOMBIE_POLL_INTERVAL: Duration = Duration::from_millis(100);

/// Verified Claude CLI version and required flag inventory.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct ClaudeCliInfo {
    /// First non-empty trimmed line reported by `--version`.
    pub version: String,
    /// Required flags confirmed present in `--help`.
    pub verified_flags: Vec<String>,
}

/// Probe `claude_bin` with `--version` and `--help` under a sanitized environment.
pub fn verify_claude_cli(claude_bin: &Path, timeout: Duration) -> Result<ClaudeCliInfo, String> {
    let resolved_bin = resolve_executable_path(claude_bin)?;
    let probe_guard = create_private_temp_root("coco-claude-probe")?;
    let probe_root = probe_guard.0.as_deref().unwrap_or_else(|| Path::new(""));
    let (probe_tmp, probe_config) = (probe_root.join("tmp"), probe_root.join("config"));
    create_private_dir(&probe_tmp)?;
    create_private_dir(&probe_config)?;
    let parent_env: BTreeMap<String, String> = std::env::vars_os()
        .filter_map(|(k, v)| Some((k.into_string().ok()?, v.into_string().ok()?)))
        .collect();
    let spec = SanitizedEnvSpec {
        scratch_home: probe_root,
        scratch_tmp: &probe_tmp,
        scratch_config: &probe_config,
        auth_env_var: None,
    };
    let env = build_sanitized_env(&spec, &parent_env)?;

    let version_text = run_probe_utf8(&resolved_bin, "--version", probe_root, &env, timeout)?;
    let version = version_text
        .lines()
        .map(str::trim)
        .find(|line| !line.is_empty())
        .ok_or("claude CLI --version produced empty output")?;
    if version.chars().any(char::is_control) {
        return Err("claude CLI --version contains control characters".to_owned());
    }
    let help_text = run_probe_utf8(&resolved_bin, "--help", probe_root, &env, timeout)?;
    let missing: Vec<&str> = REQUIRED_CLAUDE_FLAGS
        .iter()
        .copied()
        .filter(|flag| !has_flag_token(&help_text, flag))
        .collect();
    if !missing.is_empty() {
        return Err(format!(
            "claude CLI missing required flags: {}",
            missing.join(", ")
        ));
    }
    let verified_flags = REQUIRED_CLAUDE_FLAGS
        .iter()
        .map(|flag| (*flag).to_owned())
        .collect();
    Ok(ClaudeCliInfo {
        version: version.to_owned(),
        verified_flags,
    })
}

fn run_probe_utf8(
    claude_bin: &Path,
    flag: &str,
    cwd: &Path,
    env: &BTreeMap<String, String>,
    timeout: Duration,
) -> Result<String, String> {
    let args = [flag.to_owned()];
    let out = run_isolated_command(claude_bin, &args, cwd, env, timeout, PROBE_MAX_OUTPUT_BYTES)?;
    if out.exit_code != 0 {
        return Err(format!("claude CLI {flag} exited with {}", out.exit_code));
    }
    String::from_utf8(out.stdout).map_err(|_| format!("claude CLI {flag} output is not UTF-8"))
}

fn has_flag_token(help_text: &str, flag: &str) -> bool {
    help_text.lines().any(|line| {
        let trimmed = line.trim_start();
        if !trimmed.starts_with('-') {
            return false;
        }
        let decl = trimmed
            .split_once("  ")
            .map_or(trimmed, |(head, _)| head)
            .split('\t')
            .next()
            .unwrap_or("");
        let mut matched = false;
        for raw in decl.split([',', ' ']).filter(|tok| !tok.is_empty()) {
            let opt = raw.split_once('=').map_or(raw, |(name, _)| name);
            if opt == flag {
                matched = true;
            } else if !(raw.starts_with('-')
                || (raw.starts_with('<') && raw.ends_with('>'))
                || (raw.starts_with('[') && raw.ends_with(']')))
            {
                return false;
            }
        }
        matched
    })
}

/// Validate `max_budget_usd` and build the fixed isolated Claude CLI argument vector.
///
/// All fixed options precede `"--"` so option-like prompts are passed positionally.
pub fn build_claude_args(prompt: &str, max_budget_usd: &str) -> Result<Vec<String>, String> {
    if prompt.trim().is_empty() {
        return Err("prompt must not be empty".to_owned());
    }
    check_no_nul(prompt, "prompt")?;
    validate_positive_decimal(max_budget_usd)?;
    let mut args = vec!["--print", "--output-format", "stream-json", "--verbose"];
    args.extend(["--tools", "Skill", "--strict-mcp-config"]);
    args.extend(["--no-session-persistence", "--setting-sources", "project"]);
    args.extend(["--max-budget-usd", max_budget_usd, "--", prompt]);
    Ok(args.into_iter().map(str::to_owned).collect())
}

fn validate_positive_decimal(raw: &str) -> Result<(), String> {
    let reject = || format!("invalid --max-budget-usd value '{raw}'");
    if raw.is_empty() || raw.len() > MAX_BUDGET_LEN || !raw.is_ascii() {
        return Err(reject());
    }
    let mut parts = raw.split('.');
    let int_part = parts.next().unwrap_or("");
    let frac_part = parts.next();
    let all_digits = |s: &str| !s.is_empty() && s.bytes().all(|b| b.is_ascii_digit());
    let int_ok = all_digits(int_part) && !(int_part.len() > 1 && int_part.starts_with('0'));
    if parts.next().is_some() || !int_ok || frac_part.is_some_and(|f| !all_digits(f)) {
        return Err(reject());
    }
    let parsed = raw.parse::<f64>().map_err(|_| reject())?;
    if !raw.bytes().any(|b| matches!(b, b'1'..=b'9')) || !parsed.is_finite() || parsed <= 0.0 {
        return Err(format!("--max-budget-usd must be positive, got '{raw}'"));
    }
    Ok(())
}

/// Captured exit status and raw output bytes from an isolated subprocess.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct ExecOutcome {
    /// Process exit code returned by the subprocess.
    pub exit_code: i32,
    /// Raw captured stdout bytes (bounded by `max_output_bytes`).
    pub stdout: Vec<u8>,
    /// Raw captured stderr bytes (bounded by `max_output_bytes`).
    pub stderr: Vec<u8>,
}

/// Spawn `bin` in its own Unix process group with cleared env, bounded pipes, and timeout kill.
///
/// Surviving process-group members are terminated before the leader is reaped, including on
/// normal exit. Reader threads use timed `UnixStream` reads so cancellation wakes and joins them
/// promptly even if an escaped descendant still holds a stream open. Fails closed on non-Unix.
pub fn run_isolated_command(
    bin: &Path,
    args: &[String],
    cwd: &Path,
    env: &BTreeMap<String, String>,
    timeout: Duration,
    max_output_bytes: usize,
) -> Result<ExecOutcome, String> {
    #[cfg(unix)]
    let kill_bin = Path::new(DEFAULT_KILL_BIN);
    #[cfg(not(unix))]
    let kill_bin = Path::new("");
    run_isolated_command_with_kill(bin, args, cwd, env, timeout, max_output_bytes, kill_bin)
}

fn run_isolated_command_with_kill(
    bin: &Path,
    args: &[String],
    cwd: &Path,
    env: &BTreeMap<String, String>,
    timeout: Duration,
    max_output_bytes: usize,
    kill_bin: &Path,
) -> Result<ExecOutcome, String> {
    #[cfg(not(unix))]
    {
        let _ = (bin, args, cwd, env, timeout, max_output_bytes, kill_bin);
        Err("isolated process groups are unsupported on this platform".to_owned())
    }
    #[cfg(unix)]
    {
        let resolved_bin = resolve_executable_path(bin)?;
        if timeout.is_zero() {
            return Err("command timeout must be > 0".to_owned());
        }
        let deadline = Instant::now()
            .checked_add(timeout)
            .ok_or_else(|| "command timeout overflows clock".to_owned())?;

        let (stdout_sock, stdout_stdio) = make_interruptible_stdio(READ_TIMEOUT)?;
        let (stderr_sock, stderr_stdio) = make_interruptible_stdio(READ_TIMEOUT)?;
        let mut cmd = Command::new(&resolved_bin);
        cmd.args(args)
            .current_dir(cwd)
            .env_clear()
            .envs(env)
            .stdin(Stdio::null())
            .stdout(stdout_stdio)
            .stderr(stderr_stdio);

        let child = spawn_process_group(cmd)?;

        let cancel = Arc::new(AtomicBool::new(false));
        let overflow = Arc::new(AtomicBool::new(false));
        let (out_rx, err_rx, readers) = match spawn_both_readers(
            stdout_sock,
            stderr_sock,
            max_output_bytes,
            &overflow,
            &cancel,
        ) {
            Ok(pair) => pair,
            Err((err, started)) => {
                let kill_err = cleanup_and_join(kill_bin, child, &cancel, started).err();
                return Err(merge_err(Some(err), kill_err).unwrap_or_default());
            }
        };

        let run_res = wait_and_drain(
            &child,
            &out_rx,
            &err_rx,
            &overflow,
            deadline,
            timeout,
            max_output_bytes,
        );
        // Kill any surviving process-group members while the leader is still unreaped.
        let kill_res = cleanup_and_join(kill_bin, child, &cancel, readers);
        let (stdout, stderr) = match run_res {
            Ok(pair) => pair,
            Err(msg) => return Err(merge_err(Some(msg), kill_res.err()).unwrap_or_default()),
        };
        let status = kill_res?;
        let Some(exit_code) = status.code() else {
            return Err("subprocess terminated by signal".to_owned());
        };
        Ok(ExecOutcome {
            exit_code,
            stdout,
            stderr,
        })
    }
}

#[cfg(unix)]
fn wait_and_drain(
    child: &ProcessGroupChild,
    out_rx: &mpsc::Receiver<PipeResult>,
    err_rx: &mpsc::Receiver<PipeResult>,
    overflow: &AtomicBool,
    deadline: Instant,
    timeout: Duration,
    max_output_bytes: usize,
) -> Result<(Vec<u8>, Vec<u8>), String> {
    let (mut out_res, mut err_res): (Option<PipeResult>, Option<PipeResult>) = (None, None);
    let timeout_msg = || format!("command timed out after {}ms", timeout.as_millis());
    let mut last_zombie_check = Instant::now();

    loop {
        poll_reader(out_rx, &mut out_res, "stdout");
        poll_reader(err_rx, &mut err_res, "stderr");
        if let Some(err) = check_pipe_failure(&mut out_res, &mut err_res, out_rx, err_rx, overflow)
        {
            return Err(
                err.unwrap_or_else(|| format!("output exceeded limit of {max_output_bytes} bytes"))
            );
        }
        let both_eof = out_res.is_some() && err_res.is_some();
        let past_deadline = Instant::now() >= deadline;
        let check_now =
            both_eof || past_deadline || last_zombie_check.elapsed() >= ZOMBIE_POLL_INTERVAL;
        if check_now {
            last_zombie_check = Instant::now();
            // Always check completion before declaring timeout.
            if is_child_zombie(child.id())? {
                break;
            }
        }
        if past_deadline {
            return Err(timeout_msg());
        }
        let remaining = deadline.saturating_duration_since(Instant::now());
        if !remaining.is_zero() {
            thread::sleep(POLL_INTERVAL.min(remaining));
        }
    }

    // Unified dual-stream drain loop: bounded window independent of execution deadline.
    let drain_deadline = Instant::now() + PIPE_DRAIN_TIMEOUT;
    loop {
        poll_reader(out_rx, &mut out_res, "stdout");
        poll_reader(err_rx, &mut err_res, "stderr");
        if let Some(err) = check_pipe_failure(&mut out_res, &mut err_res, out_rx, err_rx, overflow)
        {
            return Err(
                err.unwrap_or_else(|| format!("output exceeded limit of {max_output_bytes} bytes"))
            );
        }
        match (out_res, err_res) {
            (Some(Ok(stdout)), Some(Ok(stderr))) => return Ok((stdout, stderr)),
            (o, e) => {
                out_res = o;
                err_res = e;
            }
        }
        if Instant::now() >= drain_deadline {
            let which = if out_res.is_none() {
                "stdout"
            } else {
                "stderr"
            };
            return Err(format!("timed out draining subprocess {which}"));
        }
        let remaining = drain_deadline.saturating_duration_since(Instant::now());
        if !remaining.is_zero() {
            thread::sleep(POLL_INTERVAL.min(remaining));
        }
    }
}

#[cfg(test)]
mod tests {
    #[cfg(unix)]
    use super::super::env::run_quiet_cmd;
    use super::*;
    #[cfg(unix)]
    use std::fs;
    #[cfg(unix)]
    use std::path::PathBuf;
    #[cfg(unix)]
    use std::sync::atomic::{AtomicU64, Ordering};

    #[cfg(unix)]
    static TEST_SEQ: AtomicU64 = AtomicU64::new(0);

    #[cfg(unix)]
    struct TestDir(PathBuf);

    #[cfg(unix)]
    impl TestDir {
        fn new(label: &str) -> Self {
            use std::io::ErrorKind;
            use std::os::unix::fs::DirBuilderExt;
            let pid = std::process::id();
            loop {
                let seq = TEST_SEQ.fetch_add(1, Ordering::Relaxed);
                let path = std::env::temp_dir().join(format!("coco-s1c-test-{label}-{pid}-{seq}"));
                match fs::DirBuilder::new().mode(0o700).create(&path) {
                    Ok(()) => return Self(path),
                    Err(err) if err.kind() == ErrorKind::AlreadyExists => continue,
                    Err(err) => panic!("failed to create test dir {}: {err}", path.display()),
                }
            }
        }
    }

    #[cfg(unix)]
    impl Drop for TestDir {
        fn drop(&mut self) {
            let _ = fs::remove_dir_all(&self.0);
        }
    }

    #[cfg(unix)]
    fn make_script(dir: &Path, name: &str, body: &str) -> PathBuf {
        use std::os::unix::fs::PermissionsExt;
        let path = dir.join(name);
        fs::write(&path, body).unwrap();
        fs::set_permissions(&path, fs::Permissions::from_mode(0o700)).unwrap();
        path
    }

    #[cfg(unix)]
    fn kill_ok(args: &[&str]) -> bool {
        run_quiet_cmd(Path::new(DEFAULT_KILL_BIN), args)
            .unwrap()
            .status
            .success()
    }

    #[cfg(unix)]
    fn wait_pid_gone(pid_file: &Path, label: &str) {
        let pid_text = fs::read_to_string(pid_file).unwrap();
        let pid = pid_text.trim();
        let deadline = Instant::now() + Duration::from_secs(60);
        let gone = loop {
            let exited = !kill_ok(&["-0", pid])
                || pid
                    .parse::<u32>()
                    .ok()
                    .is_some_and(|p| matches!(is_child_zombie(p), Ok(true)));
            if exited {
                break true;
            }
            if Instant::now() >= deadline {
                let _ = kill_ok(&["-KILL", pid]);
                break false;
            }
            thread::sleep(Duration::from_millis(20));
        };
        assert!(gone, "{label}: grandchild {pid} survived");
    }

    #[cfg(unix)]
    fn run_sh(
        cwd: &Path,
        body: &str,
        timeout: Duration,
        max_bytes: usize,
        kill_bin: &Path,
    ) -> Result<ExecOutcome, String> {
        let args = ["-c".to_owned(), body.to_owned()];
        run_isolated_command_with_kill(
            Path::new("/bin/sh"),
            &args,
            cwd,
            &BTreeMap::new(),
            timeout,
            max_bytes,
            kill_bin,
        )
    }

    #[cfg(unix)]
    fn assert_group_killed_err(
        fixture: &Path,
        label: &str,
        after_spawn: &str,
        timeout: Duration,
        max_bytes: usize,
        expected_err: &str,
    ) {
        let pid_file = fixture.join(format!("{label}.pid"));
        let body = format!(
            "sleep 300 &\necho $! > \"{}\"\n{after_spawn}\n",
            pid_file.display()
        );
        let err = run_sh(
            fixture,
            &body,
            timeout,
            max_bytes,
            Path::new(DEFAULT_KILL_BIN),
        )
        .unwrap_err();
        assert!(err.contains(expected_err), "{label}: err={err}");
        wait_pid_gone(&pid_file, label);
    }

    #[cfg(unix)]
    #[test]
    fn verify_claude_cli_checks_env_leak_flags_and_utf8() {
        let fixture = TestDir::new("cli");
        let help = REQUIRED_CLAUDE_FLAGS.join("  ok\n  ");
        let good_body = format!(
            "#!/bin/sh\nif [ \"$1\" = \"--version\" ]; then printf '2.1.358 (stub)\\n'; exit 0; fi\nenv | cut -d= -f1 | while read k; do\n  case \"$k\" in PATH|HOME|TMPDIR|LANG|XDG_CONFIG_HOME|CLAUDE_CONFIG_DIR|PWD|SHLVL|_) ;; *) echo \"leaked:$k\" >&2; exit 9 ;; esac\ndone || exit 9\nprintf '%s\\n' '  {help}  ok'\n"
        );
        let good = make_script(&fixture.0, "claude-good", &good_body);
        let info = verify_claude_cli(&good, Duration::from_secs(60)).unwrap();
        assert_eq!(info.version, "2.1.358 (stub)");
        assert_eq!(info.verified_flags.len(), REQUIRED_CLAUDE_FLAGS.len());

        let cwd = std::env::current_dir().unwrap();
        let mut rel_good = PathBuf::from("..");
        rel_good.push(cwd.file_name().unwrap());
        rel_good.extend(cwd.components().skip(1).map(|_| Path::new("..")));
        rel_good.extend(good.components().skip(1));
        let rel = verify_claude_cli(&rel_good, Duration::from_secs(60)).unwrap();
        assert_eq!(rel.version, "2.1.358 (stub)");

        let leak = Command::new(&good)
            .arg("--help")
            .env("LEAKED_TEST_VAR", "1")
            .output()
            .unwrap();
        assert_eq!(leak.status.code(), Some(9));

        let partial = REQUIRED_CLAUDE_FLAGS
            .iter()
            .filter(|f| !matches!(**f, "--strict-mcp-config" | "--tools" | "--print"))
            .copied()
            .collect::<Vec<_>>()
            .join("  ok\\n  ");
        let miss_body = format!(
            "#!/bin/sh\nif [ \"$1\" = \"--version\" ]; then printf '2.1.358\\n'; else printf '  %s  ok\\n  --print-extra  ok\\n--strict-mcp-config is no longer supported\\n' '{partial}'; fi\n"
        );
        let missing = make_script(&fixture.0, "claude-missing", &miss_body);
        let err = verify_claude_cli(&missing, Duration::from_secs(60)).unwrap_err();
        for flag in ["--strict-mcp-config", "--tools", "--print"] {
            assert!(err.contains(flag), "missing {flag} in {err}");
        }

        let utf8_stub = make_script(
            &fixture.0,
            "claude-utf8",
            "#!/bin/sh\nprintf '\\377\\376\\n'\n",
        );
        let err = verify_claude_cli(&utf8_stub, Duration::from_secs(60)).unwrap_err();
        assert!(err.contains("UTF-8"), "{err}");
    }

    #[test]
    fn build_claude_args_puts_prompt_after_delimiter_and_rejects_bad_budgets() {
        let mut expected = vec!["--print", "--output-format", "stream-json", "--verbose"];
        expected.extend(["--tools", "Skill", "--strict-mcp-config"]);
        expected.extend(["--no-session-persistence", "--setting-sources", "project"]);
        expected.extend(["--max-budget-usd", "0.50", "--", "check"]);
        assert_eq!(build_claude_args("check", "0.50").unwrap(), expected);
        for prompt in ["--help", "--", "-p"] {
            let args = build_claude_args(prompt, "2").unwrap();
            assert_eq!(&args[args.len() - 2..], ["--", prompt]);
        }
        for bad in [
            "", "0", "0.0", "-1", "+1", "NaN", "inf", "1e2", "01", ".5", "1.", "--flag",
        ] {
            assert!(build_claude_args("ok", bad).is_err(), "{bad}");
        }
        assert!(build_claude_args("ok", "999999999999999999999999999999999").is_err());
    }

    #[cfg(unix)]
    #[test]
    fn run_isolated_command_handles_overflow_deadline_unified_drain_and_cancel() {
        let fixture = TestDir::new("exec");
        let kill = Path::new(DEFAULT_KILL_BIN);
        let long = Duration::from_secs(60);

        let marker = fixture.0.join("spawned.marker");
        let mbody = format!("#!/bin/sh\ntouch \"{}\"\n", marker.display());
        let mstub = make_script(&fixture.0, "marker-stub", &mbody);
        let err = run_isolated_command(
            &mstub,
            &[],
            &fixture.0,
            &BTreeMap::new(),
            Duration::MAX,
            4096,
        )
        .unwrap_err();
        assert!(err.contains("overflow") && !marker.exists(), "{err}");

        let env_stub = make_script(
            &fixture.0,
            "env-stub",
            "#!/bin/sh\n/usr/bin/env\nprintf '\\377\\376'\n",
        );
        let env = BTreeMap::from([("ONLY_THIS".to_owned(), "yes".to_owned())]);
        let out = run_isolated_command(&env_stub, &[], &fixture.0, &env, long, 4096).unwrap();
        let text = String::from_utf8_lossy(&out.stdout);
        assert!(out.exit_code == 0 && out.stdout.ends_with(&[0xff, 0xfe]));
        assert!(
            text.contains("ONLY_THIS=yes") && !text.contains("PATH=") && !text.contains("HOME=")
        );

        // Detached grandchild killed before reaping leader.
        let detached_pid = fixture.0.join("detached.pid");
        let dbody = format!(
            "sleep 300 >/dev/null 2>&1 &\necho $! > \"{}\"\nexit 0",
            detached_pid.display()
        );
        assert_eq!(
            run_sh(&fixture.0, &dbody, long, 4096, kill)
                .unwrap()
                .exit_code,
            0
        );
        wait_pid_gone(&detached_pid, "detached-normal-exit");

        let timeout_start = Instant::now();
        assert_group_killed_err(
            &fixture.0,
            "timeout",
            "sleep 300",
            Duration::from_secs(1),
            4096,
            "timed out",
        );
        assert!(
            timeout_start.elapsed() < Duration::from_secs(60),
            "timeout kill took {:?}",
            timeout_start.elapsed()
        );
        let flood = "sleep 0.1; while true; do printf '0123456789abcdef'; done";
        assert_group_killed_err(&fixture.0, "overflow", flood, long, 256, "exceeded");
        assert_group_killed_err(&fixture.0, "drain", "exit 0", long, 4096, "draining");

        // MED #2: completion checked before declaring timeout (already-expired deadline).
        let (out_sock, out_stdio) = make_interruptible_stdio(READ_TIMEOUT).unwrap();
        let (err_sock, err_stdio) = make_interruptible_stdio(READ_TIMEOUT).unwrap();
        let mut fast = Command::new("/bin/sh");
        fast.args(["-c", "exit 0"])
            .stdin(Stdio::null())
            .stdout(out_stdio)
            .stderr(err_stdio);
        let fast_child = spawn_process_group(fast).unwrap();
        let wait_z = Instant::now() + Duration::from_secs(60);
        while !is_child_zombie(fast_child.id()).unwrap() && Instant::now() < wait_z {
            thread::sleep(Duration::from_millis(5));
        }
        let cancel = Arc::new(AtomicBool::new(false));
        let overflow = Arc::new(AtomicBool::new(false));
        let (f_out, f_err, f_readers) =
            spawn_both_readers(out_sock, err_sock, 4096, &overflow, &cancel).unwrap();
        let res = wait_and_drain(
            &fast_child,
            &f_out,
            &f_err,
            &overflow,
            Instant::now(),
            Duration::from_millis(1),
            4096,
        );
        let status = cleanup_and_join(kill, fast_child, &cancel, f_readers).unwrap();
        assert!(res.is_ok() && status.code() == Some(0), "{res:?}");

        // Slow command still fails with timeout well under 60s.
        let slow_start = Instant::now();
        let err = run_sh(
            &fixture.0,
            "sleep 300",
            Duration::from_millis(50),
            4096,
            kill,
        )
        .unwrap_err();
        assert!(err.contains("timed out"), "{err}");
        assert!(
            slow_start.elapsed() < Duration::from_secs(60),
            "slow timeout took {:?}",
            slow_start.elapsed()
        );

        // MED #4: descendant holds stdout open while delayed background job overflows stderr after leader exit.
        let err_flood_pid = fixture.0.join("errflood.pid");
        let err_flood =
            "sleep 300 &\necho $! > errflood.pid\n(sleep 0.15; printf '%0300d' 0 >&2) &\nexit 0";
        let start = Instant::now();
        let err = run_sh(&fixture.0, err_flood, long, 256, kill).unwrap_err();
        assert!(err.contains("stderr exceeded"), "{err}");
        assert!(start.elapsed() < Duration::from_secs(60));
        wait_pid_gone(&err_flood_pid, "stderr-overflow-unified-drain");

        // Close-before-exit completes cleanly when streams close before leader exits.
        let close_out = run_sh(
            &fixture.0,
            "exec >&- 2>&-\nsleep 0.03\nexit 0",
            long,
            4096,
            kill,
        )
        .unwrap();
        assert_eq!(close_out.exit_code, 0);

        // MED #3: interruptible reader join succeeds promptly even when kill_bin fails.
        let fail_kill = make_script(
            &fixture.0,
            "fail-kill",
            "#!/bin/sh\necho 'perm boom' >&2\nexit 1\n",
        );
        // Prime macOS AMFI cache on freshly created stub before timing reader join.
        let _ = run_quiet_cmd(&fail_kill, &[]);
        let held_pid = fixture.0.join("held.pid");
        let held_body = format!(
            "sleep 300 &\necho $! > \"{}\"\nsleep 300",
            held_pid.display()
        );
        let start = Instant::now();
        let err = run_sh(
            &fixture.0,
            &held_body,
            Duration::from_millis(50),
            4096,
            &fail_kill,
        )
        .unwrap_err();
        let elapsed = start.elapsed();
        if let Ok(pid) = fs::read_to_string(&held_pid) {
            let _ = kill_ok(&["-KILL", pid.trim()]);
        }
        assert!(err.contains("perm boom"), "{err}");
        assert!(
            !err.contains("timed out waiting for output reader thread"),
            "{err}"
        );
        assert!(
            elapsed < Duration::from_secs(60),
            "elapsed={elapsed:?}; err={err}"
        );
    }
}
