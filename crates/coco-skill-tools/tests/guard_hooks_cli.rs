//! End-to-end CLI tests for `guard-config` and `guard-destructive` PreToolUse hooks.
#![forbid(unsafe_code)]

use std::fs;
use std::io::Write;
use std::path::{Path, PathBuf};
use std::process::{Command, Output, Stdio};
use std::sync::atomic::{AtomicU64, Ordering};

use coco_core::json::{MAX_CLI_JSON_BYTES, MAX_HOOK_JSON_BYTES};

const BIN_PATH: &str = env!("CARGO_BIN_EXE_coco-skill-tools");

static TEMP_DIR_COUNTER: AtomicU64 = AtomicU64::new(0);

struct TempDirGuard {
    path: PathBuf,
}

impl TempDirGuard {
    fn new(label: &str) -> Self {
        let sequence = TEMP_DIR_COUNTER.fetch_add(1, Ordering::Relaxed);
        let path = std::env::temp_dir().join(format!(
            "coco-guard-hooks-test-{label}-{}-{sequence}",
            std::process::id()
        ));
        let _ = fs::remove_dir_all(&path);
        fs::create_dir_all(&path).expect("failed to create temporary test directory");
        Self { path }
    }

    fn path(&self) -> &Path {
        &self.path
    }

    fn write_config(&self, contents: &str) {
        let coco_dir = self.path.join(".coco");
        fs::create_dir_all(&coco_dir).expect("failed to create .coco directory");
        fs::write(coco_dir.join("guard.json"), contents).expect("failed to write guard.json");
    }

    fn write_file(&self, relative: &str, contents: &str) {
        let full_path = self.path.join(relative);
        if let Some(parent) = full_path.parent() {
            fs::create_dir_all(parent).expect("failed to create parent directory");
        }
        fs::write(full_path, contents).expect("failed to write test file");
    }
}

impl Drop for TempDirGuard {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.path);
    }
}

fn run_guard(
    subcommand: &str,
    project_root: &Path,
    stdin_bytes: &[u8],
    allow_env: Option<&str>,
) -> Output {
    let mut command = Command::new(BIN_PATH);
    command
        .arg(subcommand)
        .arg("--project-root")
        .arg(project_root)
        .env_remove("COCO_GUARD_ALLOW")
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped());

    if let Some(value) = allow_env {
        command.env("COCO_GUARD_ALLOW", value);
    }

    let mut child = command.spawn().expect("failed to spawn coco-skill-tools");
    if let Some(mut stdin) = child.stdin.take() {
        let _ = stdin.write_all(stdin_bytes);
    }
    child
        .wait_with_output()
        .expect("failed waiting on coco-skill-tools")
}

fn exit_code(output: &Output) -> i32 {
    output.status.code().expect("process exited via signal")
}

fn stderr_text(output: &Output) -> String {
    String::from_utf8_lossy(&output.stderr).into_owned()
}

fn stdout_text(output: &Output) -> String {
    String::from_utf8_lossy(&output.stdout).into_owned()
}

fn json_string_literal(value: &str) -> String {
    coco_core::json::escape_json_string(value)
}

fn bash_payload(command: &str) -> Vec<u8> {
    format!(
        r#"{{"tool_name":"Bash","tool_input":{{"command":"{}"}}}}"#,
        json_string_literal(command)
    )
    .into_bytes()
}

fn edit_payload(tool_name: &str, path: &str) -> Vec<u8> {
    format!(
        r#"{{"tool_name":"{tool_name}","tool_input":{{"file_path":"{}"}}}}"#,
        json_string_literal(path)
    )
    .into_bytes()
}

fn list_entries_sorted(dir: &Path) -> Vec<String> {
    let mut names: Vec<String> = fs::read_dir(dir)
        .expect("failed to read directory")
        .map(|entry| {
            entry
                .expect("failed to read entry")
                .file_name()
                .to_string_lossy()
                .into_owned()
        })
        .collect();
    names.sort();
    names
}

#[test]
fn help_and_bad_cli_args_behave_strictly() {
    for subcommand in ["guard-config", "guard-destructive"] {
        let help = Command::new(BIN_PATH)
            .args([subcommand, "--help"])
            .output()
            .expect("failed to run --help");
        assert_eq!(exit_code(&help), 0);
        assert!(stdout_text(&help).contains(subcommand));

        for bad_args in [
            vec![subcommand, "--project-root"],
            vec![subcommand, "--unknown"],
            vec![subcommand, "extra"],
        ] {
            let output = Command::new(BIN_PATH)
                .args(&bad_args)
                .stdin(Stdio::null())
                .output()
                .expect("failed to run bad args");
            assert_eq!(
                exit_code(&output),
                2,
                "expected exit 2 for {bad_args:?}, stderr: {}",
                stderr_text(&output)
            );
            assert!(!stderr_text(&output).is_empty());
        }
    }
}

#[test]
fn fail_closed_on_missing_config_missing_root_unknown_key_and_bad_payloads() {
    let valid_payload = br#"{"tool_name":"Read","tool_input":{}}"#;

    for subcommand in ["guard-config", "guard-destructive"] {
        let missing_config = TempDirGuard::new(&format!("missing-cfg-{subcommand}"));
        let out = run_guard(subcommand, missing_config.path(), valid_payload, None);
        assert_eq!(exit_code(&out), 2);
        assert!(
            stderr_text(&out).contains(".coco/guard.json"),
            "stderr must name .coco/guard.json: {}",
            stderr_text(&out)
        );

        let missing_root = missing_config.path().join("does-not-exist");
        let out = run_guard(subcommand, &missing_root, valid_payload, None);
        assert_eq!(exit_code(&out), 2);
        assert!(
            stderr_text(&out).contains(".coco/guard.json"),
            "stderr must name .coco/guard.json: {}",
            stderr_text(&out)
        );

        let unknown_key = TempDirGuard::new(&format!("unknown-key-{subcommand}"));
        unknown_key.write_config(r#"{"protected_path":["a"]}"#);
        let out = run_guard(subcommand, unknown_key.path(), valid_payload, None);
        assert_eq!(exit_code(&out), 2);
        let msg = stderr_text(&out);
        assert!(msg.contains(".coco/guard.json"), "stderr: {msg}");
        assert!(
            msg.contains("protected_path"),
            "stderr must name unknown key: {msg}"
        );

        let bad_configs = [
            r#"[]"#,
            r#"{not-json"#,
            r#"{"protected_paths":["../escape"]}"#,
            r#"{"protected_paths":["/abs/path"]}"#,
            r#"{"protected_paths":[123]}"#,
            r#"{"production_markers":[""]}"#,
            r#"{"production_markers":[99]}"#,
        ];
        for (index, raw_config) in bad_configs.iter().enumerate() {
            let temp = TempDirGuard::new(&format!("bad-cfg-{subcommand}-{index}"));
            temp.write_config(raw_config);
            let out = run_guard(subcommand, temp.path(), valid_payload, None);
            assert_eq!(
                exit_code(&out),
                2,
                "{subcommand} must reject config {raw_config}"
            );
            assert!(stderr_text(&out).contains(".coco/guard.json"));
        }

        let temp = TempDirGuard::new(&format!("bad-payload-{subcommand}"));
        temp.write_config(r#"{}"#);
        let bad_payloads: &[&[u8]] = &[
            b"",
            b"{not-json",
            &[0xff, 0xfe, 0x00],
            br#"[]"#,
            br#"{"tool_input":{}}"#,
            br#"{"tool_name":"","tool_input":{}}"#,
            br#"{"tool_name":"Read"}"#,
            br#"{"tool_name":"Read","tool_input":[]}"#,
            br#"{"tool_name":"Read","tool_input":"nope"}"#,
        ];
        for payload in bad_payloads {
            let out = run_guard(subcommand, temp.path(), payload, None);
            assert_eq!(
                exit_code(&out),
                2,
                "{subcommand} must fail closed on bad payload {:?}",
                payload
            );
            assert!(!stderr_text(&out).is_empty());
        }

        let oversized_len = MAX_CLI_JSON_BYTES + 1;
        let mut oversized = Vec::with_capacity(oversized_len);
        oversized.extend_from_slice(br#"{"tool_name":"Write","tool_input":{"content":""#);
        let padding_len = oversized_len - oversized.len() - 3;
        oversized.resize(oversized.len() + padding_len, b'a');
        oversized.extend_from_slice(br#""}}"#);
        assert_eq!(oversized.len(), oversized_len);

        let out = run_guard(subcommand, temp.path(), &oversized, None);
        assert_eq!(exit_code(&out), 2);
        let msg = stderr_text(&out);
        assert!(msg.contains("1048577"), "missing actual size: {msg}");
        assert!(msg.contains("1048576"), "missing limit: {msg}");
    }
}

#[cfg(unix)]
#[test]
fn symlinked_guard_config_fails_closed() {
    use std::os::unix::fs::symlink;

    let payload = br#"{"tool_name":"Read","tool_input":{}}"#;
    for subcommand in ["guard-config", "guard-destructive"] {
        let temp = TempDirGuard::new(&format!("symlink-cfg-{subcommand}"));
        let real = temp.path().join("real-guard.json");
        fs::write(&real, b"{}").expect("failed to write real config");
        fs::create_dir_all(temp.path().join(".coco")).expect("failed to create .coco");
        symlink(&real, temp.path().join(".coco/guard.json")).expect("failed to symlink config");

        let out = run_guard(subcommand, temp.path(), payload, None);
        assert_eq!(exit_code(&out), 2);
        assert!(stderr_text(&out).contains(".coco/guard.json"));

        let sym_dir = TempDirGuard::new(&format!("symlink-dir-{subcommand}"));
        let target_dir = TempDirGuard::new(&format!("symlink-target-{subcommand}"));
        target_dir.write_config(r#"{}"#);
        symlink(
            target_dir.path().join(".coco"),
            sym_dir.path().join(".coco"),
        )
        .expect("failed to symlink .coco");
        let out = run_guard(subcommand, sym_dir.path(), payload, None);
        assert_eq!(exit_code(&out), 2);
    }
}

#[test]
fn large_write_payload_allows_unprotected_and_blocks_protected() {
    let temp = TempDirGuard::new("large-write");
    temp.write_config(r#"{"protected_paths":[".eslintrc.json"]}"#);

    let large_content = "x".repeat(70_000);
    let unprotected = format!(
        r#"{{"tool_name":"Write","tool_input":{{"file_path":"src/app.rs","content":"{large_content}"}}}}"#
    );
    assert!(unprotected.len() > MAX_HOOK_JSON_BYTES);

    let out = run_guard("guard-config", temp.path(), unprotected.as_bytes(), None);
    assert_eq!(exit_code(&out), 0, "stderr: {}", stderr_text(&out));

    let out_dest = run_guard(
        "guard-destructive",
        temp.path(),
        unprotected.as_bytes(),
        None,
    );
    assert_eq!(
        exit_code(&out_dest),
        0,
        "stderr: {}",
        stderr_text(&out_dest)
    );

    let protected = format!(
        r#"{{"tool_name":"Write","tool_input":{{"file_path":".eslintrc.json","content":"{large_content}"}}}}"#
    );
    let out_blocked = run_guard("guard-config", temp.path(), protected.as_bytes(), None);
    assert_eq!(exit_code(&out_blocked), 2);
    assert!(stderr_text(&out_blocked).contains(".eslintrc.json"));
}

#[test]
fn guard_config_blocks_protected_edits_and_bash_writes_and_allows_safe_calls() {
    let temp = TempDirGuard::new("guard-config");
    temp.write_config(
        r#"{"protected_paths":[".github/workflows/",".eslintrc.json","config/locked"]}"#,
    );
    temp.write_file("src/app.rs", "fn main() {}\n");
    temp.write_file("config/locked/settings.toml", "mode = 'strict'\n");
    temp.write_file(".eslintrc.json", "{}\n");

    let blocked_edits: Vec<Vec<u8>> = vec![
        edit_payload("Edit", ".github/workflows/ci.yml"),
        edit_payload("Edit", "./.github/workflows/ci.yml"),
        edit_payload("Write", "sub/../.eslintrc.json"),
        edit_payload("Write", "config/locked/settings.toml"),
        br#"{"tool_name":"MultiEdit","tool_input":{"edits":[{"file_path":"src/app.rs"},{"file_path":".eslintrc.json"}]}}"#.to_vec(),
        br#"{"tool_name":"NotebookEdit","tool_input":{"notebook_path":".github/workflows/nb.ipynb"}}"#.to_vec(),
        format!(
            r#"{{"tool_name":"Edit","tool_input":{{"file_path":"{}"}}}}"#,
            json_string_literal(&temp.path().join(".eslintrc.json").to_string_lossy())
        )
        .into_bytes(),
    ];
    for payload in blocked_edits {
        let out = run_guard("guard-config", temp.path(), &payload, None);
        assert_eq!(
            exit_code(&out),
            2,
            "expected guard-config block for {}",
            String::from_utf8_lossy(&payload)
        );
    }

    let blocked_bash = [
        "sed -i 's/a/b/' .eslintrc.json",
        "s\u{200b}ed -i 's/a/b/' .eslintrc.json",
        "sed -i 's/a/b/' .es\u{200b}lintrc.json",
        "sed -i '' 's/a/b/' .eslintrc.json",
        "sed \\\n -i 's/a/b/' .eslintrc.json",
        "echo x > .eslintrc.json",
        "echo x>>.eslintrc.json",
        "echo x >| .github/workflows/ci.yml",
        "echo x | tee .eslintrc.json",
        "cp src/app.rs .eslintrc.json",
        "mv .eslintrc.json /tmp/moved.json",
        "rm .eslintrc.json",
        "chmod 644 .eslintrc.json",
        "chown root .eslintrc.json",
        "truncate -s 0 .eslintrc.json",
        "dd if=/dev/zero of=.eslintrc.json bs=1 count=1",
        "python3 -c \"open('.eslintrc.json', 'w').write('{}')\"",
        "sh -c \"echo bad > .eslintrc.json\"",
    ];
    for command in blocked_bash {
        let out = run_guard("guard-config", temp.path(), &bash_payload(command), None);
        assert_eq!(
            exit_code(&out),
            2,
            "expected guard-config block for bash command: {command:?}, stderr: {}",
            stderr_text(&out)
        );
    }

    let allowed_calls = [
        edit_payload("Edit", "src/app.rs"),
        edit_payload("Write", "src/new_file.rs"),
        edit_payload("Read", ".eslintrc.json"),
        edit_payload("Grep", ".github/workflows/ci.yml"),
        edit_payload("Glob", ".github/workflows/*"),
        bash_payload("cat .eslintrc.json"),
        bash_payload("ls .github/workflows"),
        bash_payload("git status"),
        bash_payload("echo ok > src/app.rs"),
        bash_payload("sed -i '' 's/a/b/' src/app.rs"),
        bash_payload("cat .eslintrc.json > /dev/null"),
    ];
    for payload in allowed_calls {
        let out = run_guard("guard-config", temp.path(), &payload, None);
        assert_eq!(
            exit_code(&out),
            0,
            "expected guard-config allow for {}, stderr: {}",
            String::from_utf8_lossy(&payload),
            stderr_text(&out)
        );
    }

    let protected = edit_payload("Edit", ".eslintrc.json");
    assert_eq!(
        exit_code(&run_guard(
            "guard-config",
            temp.path(),
            &protected,
            Some("config")
        )),
        0
    );
    assert_eq!(
        exit_code(&run_guard(
            "guard-config",
            temp.path(),
            &protected,
            Some("ALL")
        )),
        0
    );
    assert_eq!(
        exit_code(&run_guard(
            "guard-config",
            temp.path(),
            &protected,
            Some("destructive")
        )),
        2
    );
}

#[test]
fn guard_destructive_blocks_dangerous_commands_and_allows_safe_ones() {
    let temp = TempDirGuard::new("guard-destructive");
    temp.write_config(r#"{"production_markers":["prod-cluster"]}"#);
    temp.write_file("build/artifact.txt", "ok\n");
    temp.write_file("dist/cache/entry", "ok\n");

    let blocked_commands = [
        "rm -rf /",
        "rm -rf /*",
        "rm -rf ~",
        "rm -rf ~/*",
        "rm -rf $HOME",
        "rm -rf ${HOME}",
        "rm -rf \"$HOME\"",
        "rm -rf ../outside",
        "rm -r -f /tmp/outside",
        "rm -rfv /",
        "rm --recursive --force /tmp/outside",
        "sudo -u root rm -rf /",
        "git push --force",
        "git push -f",
        "git push -\u{200b}f",
        "git reset --hard",
        "git \\\n reset --hard",
        "git clean -fd",
        "git clean -fdx",
        "git clean -df",
        "git clean -f -d",
        "psql -c \"DROP TABLE users\"",
        "mysql -e \"DROP DATABASE prod\"",
        "psql -c \"TRUNCATE TABLE logs\"",
        "psql -c \"TRUNCATE logs\"",
        "kubectl delete pod foo",
        "kubectl -n default delete pod foo",
        "terraform destroy",
        "kubectl --context prod-cluster get pods",
        "sh -c \"git reset --hard\"",
        "git -C subdir reset --hard",
        "eval git reset --hard",
        "rm -rf .",
        "cd /tmp && rm -rf anything",
    ];
    for command in blocked_commands {
        let out = run_guard(
            "guard-destructive",
            temp.path(),
            &bash_payload(command),
            None,
        );
        assert_eq!(
            exit_code(&out),
            2,
            "expected guard-destructive block for {command:?}, stderr: {}",
            stderr_text(&out)
        );
    }

    let allowed_bash = [
        "rm -rf ./build",
        "rm -rf dist/cache",
        "rm -rf build/tmp",
        "git push origin feature",
        "git status",
        "git clean -n -d",
        "kubectl get pods",
        "terraform plan",
    ];
    for command in allowed_bash {
        let out = run_guard(
            "guard-destructive",
            temp.path(),
            &bash_payload(command),
            None,
        );
        assert_eq!(
            exit_code(&out),
            0,
            "expected guard-destructive allow for {command:?}, stderr: {}",
            stderr_text(&out)
        );
    }

    let non_bash_allowed = [
        edit_payload("Edit", "src/app.rs"),
        edit_payload("Write", "src/app.rs"),
        edit_payload("Read", "src/app.rs"),
        edit_payload("Grep", "pattern"),
        edit_payload("Glob", "**/*.rs"),
    ];
    for payload in non_bash_allowed {
        let out = run_guard("guard-destructive", temp.path(), &payload, None);
        assert_eq!(
            exit_code(&out),
            0,
            "expected guard-destructive allow for {}, stderr: {}",
            String::from_utf8_lossy(&payload),
            stderr_text(&out)
        );
    }

    let destructive = bash_payload("git reset --hard");
    assert_eq!(
        exit_code(&run_guard(
            "guard-destructive",
            temp.path(),
            &destructive,
            Some("destructive")
        )),
        0
    );
    assert_eq!(
        exit_code(&run_guard(
            "guard-destructive",
            temp.path(),
            &destructive,
            Some("all")
        )),
        0
    );
    assert_eq!(
        exit_code(&run_guard(
            "guard-destructive",
            temp.path(),
            &destructive,
            Some("config")
        )),
        2
    );
}

#[test]
fn stderr_escapes_ansi_control_characters() {
    let temp = TempDirGuard::new("ansi-escape");
    temp.write_config(r#"{"bad\u001b[31mkey":[]}"#);

    let out = run_guard(
        "guard-config",
        temp.path(),
        br#"{"tool_name":"Read","tool_input":{}}"#,
        None,
    );
    assert_eq!(exit_code(&out), 2);
    assert!(
        !out.stderr.contains(&0x1b),
        "raw ESC byte leaked to stderr: {:?}",
        stderr_text(&out)
    );
    assert!(
        stderr_text(&out).contains("<U+001B>"),
        "expected escaped <U+001B>, got: {}",
        stderr_text(&out)
    );

    let temp_tool = TempDirGuard::new("ansi-tool");
    temp_tool.write_config(r#"{"protected_paths":["safe.txt"]}"#);
    let payload = br#"{"tool_name":"Edit","tool_input":{"file_path":"safe.txt\u001b[31m"}}"#;
    let out_tool = run_guard("guard-config", temp_tool.path(), payload, None);
    assert_eq!(exit_code(&out_tool), 2);
    assert!(!out_tool.stderr.contains(&0x1b));
    assert!(stderr_text(&out_tool).contains("<U+001B>"));
}

#[cfg(unix)]
#[test]
fn guards_coexist_with_coco_workflow_pretooluse_hook_without_mutating_state() {
    let temp = TempDirGuard::new("coexist");
    let config_body = r#"{"protected_paths":[".eslintrc.json"]}"#;
    temp.write_config(config_body);
    temp.write_file("src/app.rs", "fn main() {}\n");

    let repo_root = Path::new(env!("CARGO_MANIFEST_DIR"))
        .parent()
        .and_then(Path::parent)
        .expect("workspace root");
    let hook_script = repo_root.join("hooks/coco-workflow-pretooluse.sh");
    assert!(hook_script.is_file(), "missing workflow hook script");

    let safe_edit = edit_payload("Edit", "src/app.rs");
    let mut hook_child = Command::new("sh")
        .arg(&hook_script)
        .current_dir(temp.path())
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .expect("failed to run workflow hook");
    if let Some(mut stdin) = hook_child.stdin.take() {
        stdin.write_all(&safe_edit).expect("failed writing stdin");
    }
    let hook_out = hook_child
        .wait_with_output()
        .expect("failed waiting on workflow hook");
    assert_eq!(exit_code(&hook_out), 0);

    let cfg_out = run_guard("guard-config", temp.path(), &safe_edit, None);
    let dest_out = run_guard("guard-destructive", temp.path(), &safe_edit, None);
    assert_eq!(exit_code(&cfg_out), 0, "stderr: {}", stderr_text(&cfg_out));
    assert_eq!(
        exit_code(&dest_out),
        0,
        "stderr: {}",
        stderr_text(&dest_out)
    );

    let coco_dir = temp.path().join(".coco");
    assert_eq!(list_entries_sorted(&coco_dir), vec!["guard.json"]);
    assert_eq!(
        fs::read_to_string(coco_dir.join("guard.json")).expect("read guard.json"),
        config_body
    );

    let protected_edit = edit_payload("Edit", ".eslintrc.json");
    let blocked_out = run_guard("guard-config", temp.path(), &protected_edit, None);
    assert_eq!(exit_code(&blocked_out), 2);
    assert_eq!(list_entries_sorted(&coco_dir), vec!["guard.json"]);
}
