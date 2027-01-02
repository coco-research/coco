//! End-to-end CLI tests for the `coco-skill-tools run-budget` PreToolUse hook guard.
#![forbid(unsafe_code)]

use std::fs;
use std::io::Write;
use std::path::{Path, PathBuf};
use std::process::{Command, Output, Stdio};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Barrier};
use std::thread;

use coco_core::json::{parse_json, MAX_CLI_JSON_BYTES, MAX_HOOK_JSON_BYTES};

const BIN_PATH: &str = env!("CARGO_BIN_EXE_coco-skill-tools");

static TEMP_DIR_COUNTER: AtomicU64 = AtomicU64::new(0);

struct TempDirGuard {
    path: PathBuf,
}

impl TempDirGuard {
    fn new(label: &str) -> Self {
        let sequence = TEMP_DIR_COUNTER.fetch_add(1, Ordering::Relaxed);
        let path = std::env::temp_dir().join(format!(
            "coco-run-budget-test-{label}-{}-{sequence}",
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
        fs::write(coco_dir.join("run-budget.json"), contents)
            .expect("failed to write run-budget.json");
    }

    fn counter_path(&self) -> PathBuf {
        self.path.join(".coco").join("run-budget.counter")
    }
}

impl Drop for TempDirGuard {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.path);
    }
}

fn run_hook(project_root: &Path, stdin_bytes: &[u8]) -> Output {
    let mut child = Command::new(BIN_PATH)
        .arg("run-budget")
        .arg("--project-root")
        .arg(project_root)
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .expect("failed to spawn coco-skill-tools");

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

#[test]
fn missing_config_is_noop_and_creates_nothing() {
    let temp = TempDirGuard::new("missing-config");
    let output = run_hook(temp.path(), br#"{"tool_name":"Read","tool_input":{}}"#);
    assert_eq!(exit_code(&output), 0, "stderr: {}", stderr_text(&output));
    assert!(!temp.path().join(".coco").exists());
}

#[test]
fn help_exits_zero_and_invalid_cli_args_exit_two() {
    let help = Command::new(BIN_PATH)
        .args(["run-budget", "--help"])
        .output()
        .expect("failed to run --help");
    assert_eq!(exit_code(&help), 0);
    assert!(stdout_text(&help).contains("run-budget"));

    for bad_args in [
        &["run-budget", "--project-root"][..],
        &["run-budget", "--unknown"][..],
        &["run-budget", "extra"][..],
    ] {
        let output = Command::new(BIN_PATH)
            .args(bad_args)
            .stdin(Stdio::null())
            .output()
            .expect("failed to run bad args");
        assert_eq!(
            exit_code(&output),
            2,
            "expected exit 2 for {bad_args:?}, got stderr: {}",
            stderr_text(&output)
        );
        assert!(!stderr_text(&output).is_empty());
    }
}

#[test]
fn concurrent_processes_respect_max_subagents_cap() {
    let rounds = 10;
    let workers = 8;
    let payload = br#"{"tool_name":"Task","tool_input":{"prompt":"work"}}"#;

    for round in 0..rounds {
        let temp = TempDirGuard::new(&format!("concurrent-round-{round}"));
        temp.write_config(r#"{"max_subagents":1}"#);

        let barrier = Arc::new(Barrier::new(workers));
        let mut handles = Vec::with_capacity(workers);

        for _ in 0..workers {
            let root = temp.path().to_path_buf();
            let round_barrier = Arc::clone(&barrier);
            handles.push(thread::spawn(move || {
                round_barrier.wait();
                run_hook(&root, payload)
            }));
        }

        let mut allowed_count = 0usize;
        let mut blocked_count = 0usize;
        for handle in handles {
            let output = handle.join().expect("worker thread panicked");
            match exit_code(&output) {
                0 => allowed_count += 1,
                2 => {
                    let message = stderr_text(&output);
                    assert!(
                        message.contains("max_subagents"),
                        "round {round} unexpected stderr: {message}"
                    );
                    blocked_count += 1;
                }
                other => {
                    panic!(
                        "round {round} unexpected exit code {other}, stderr: {}",
                        stderr_text(&output)
                    );
                }
            }
        }

        assert_eq!(allowed_count, 1, "round {round} allowed {allowed_count}");
        assert_eq!(blocked_count, 7, "round {round} blocked {blocked_count}");

        let counter_bytes = fs::read(temp.counter_path()).expect("counter file should exist");
        let parsed =
            parse_json(&counter_bytes, MAX_HOOK_JSON_BYTES).expect("counter JSON must be valid");
        let object = parsed.as_object().expect("counter root must be object");
        assert_eq!(object["subagents"].as_u64(), Some(1));
        assert_eq!(object["tool_calls"].as_u64(), Some(1));
    }
}

#[test]
fn large_write_payload_hashes_signature_and_detects_repeat() {
    let temp = TempDirGuard::new("large-write");
    temp.write_config(r#"{"repeat_limit":2}"#);

    let marker = "UNIQUE_LARGE_CONTENT_MARKER_";
    let large_content = format!("{marker}{}", "x".repeat(70_000));
    let large_payload = format!(
        r#"{{"tool_name":"Write","tool_input":{{"file_path":"a.txt","content":"{large_content}"}}}}"#
    );
    assert!(large_payload.len() > MAX_HOOK_JSON_BYTES);

    let first = run_hook(temp.path(), large_payload.as_bytes());
    assert_eq!(exit_code(&first), 0, "stderr: {}", stderr_text(&first));

    let counter_bytes = fs::read(temp.counter_path()).expect("counter file should exist");
    assert!(
        counter_bytes.len() < 512,
        "counter file too large: {} bytes",
        counter_bytes.len()
    );
    let counter_text = String::from_utf8(counter_bytes).expect("counter must be UTF-8");
    assert!(
        !counter_text.contains(marker),
        "counter must store hashed signature, not raw Write content"
    );

    let second_repeat = run_hook(temp.path(), large_payload.as_bytes());
    assert_eq!(
        exit_code(&second_repeat),
        2,
        "identical large Write should trigger repeat_limit"
    );
    assert!(stderr_text(&second_repeat).contains("repeat_limit"));

    let normal_call = br#"{"tool_name":"Read","tool_input":{"file_path":"a.txt"}}"#;
    let after_large = run_hook(temp.path(), normal_call);
    assert_eq!(
        exit_code(&after_large),
        0,
        "normal call after large Write should succeed, stderr: {}",
        stderr_text(&after_large)
    );
}

#[test]
fn oversized_payload_exits_two_with_exact_size_and_limit() {
    let temp = TempDirGuard::new("oversized");
    temp.write_config(r#"{"max_tool_calls":10}"#);

    let oversized_len = MAX_CLI_JSON_BYTES + 1;
    let mut oversized_payload = Vec::with_capacity(oversized_len);
    oversized_payload.extend_from_slice(br#"{"tool_name":"Write","tool_input":{"content":""#);
    let padding_len = oversized_len - oversized_payload.len() - 3;
    oversized_payload.resize(oversized_payload.len() + padding_len, b'a');
    oversized_payload.extend_from_slice(br#""}}"#);
    assert_eq!(oversized_payload.len(), oversized_len);

    let output = run_hook(temp.path(), &oversized_payload);
    assert_eq!(exit_code(&output), 2);
    let message = stderr_text(&output);
    let lower = message.to_ascii_lowercase();
    assert!(
        lower.contains("too large") || lower.contains("exceeds limit"),
        "expected size-limit error message, got: {message}"
    );
    assert!(
        message.contains("1048577"),
        "expected exact size 1048577 in stderr, got: {message}"
    );
    assert!(
        message.contains("1048576"),
        "expected exact limit 1048576 in stderr, got: {message}"
    );
}

#[test]
fn corrupted_counter_fails_closed_with_reset_instructions() {
    let temp = TempDirGuard::new("corrupt-counter");
    temp.write_config(r#"{"max_subagents":1}"#);
    let task_payload = br#"{"tool_name":"Task","tool_input":{"prompt":"work"}}"#;

    let first = run_hook(temp.path(), task_payload);
    assert_eq!(exit_code(&first), 0, "stderr: {}", stderr_text(&first));

    let second = run_hook(temp.path(), task_payload);
    assert_eq!(exit_code(&second), 2);
    assert!(stderr_text(&second).contains("max_subagents"));

    fs::write(temp.counter_path(), b"corrupt").expect("failed to corrupt counter");

    let third = run_hook(temp.path(), task_payload);
    assert_eq!(exit_code(&third), 2);
    let message = stderr_text(&third);
    assert!(
        message.contains(".coco/run-budget.counter"),
        "stderr must name counter path: {message}"
    );
    let lower = message.to_ascii_lowercase();
    assert!(
        lower.contains("remove") && lower.contains("reset"),
        "stderr must explain how to reset counter: {message}"
    );
    let preserved = fs::read(temp.counter_path()).expect("corrupt counter must remain on disk");
    assert_eq!(preserved, b"corrupt");

    fs::remove_file(temp.counter_path()).expect("failed to remove corrupt counter");
    let fourth = run_hook(temp.path(), task_payload);
    assert_eq!(exit_code(&fourth), 0, "stderr: {}", stderr_text(&fourth));
}

#[test]
fn invalid_config_and_subagent_agent_alias_fail_closed() {
    let bad_configs = [
        r#"[]"#,
        r#"{"max_tool_calls":1.5}"#,
        r#"{"max_tool_calls":-1}"#,
        r#"{"max_minutes":1441}"#,
        r#"{"repeat_limit":0}"#,
        r#"{"repeat_limit":1}"#,
        r#"{"max_tool_call":5}"#,
        r#"{not-json"#,
    ];
    for (index, raw_config) in bad_configs.iter().enumerate() {
        let temp = TempDirGuard::new(&format!("bad-config-{index}"));
        temp.write_config(raw_config);
        let output = run_hook(temp.path(), br#"{"tool_name":"Read","tool_input":{}}"#);
        assert_eq!(
            exit_code(&output),
            2,
            "config {raw_config} should fail closed"
        );
        if raw_config.contains("max_tool_call\"") {
            assert!(
                stderr_text(&output).contains("max_tool_call"),
                "stderr should name unknown key: {}",
                stderr_text(&output)
            );
        }
        if raw_config.contains("\"repeat_limit\":1") {
            assert!(
                stderr_text(&output).contains("at least 2"),
                "stderr should state minimum 2: {}",
                stderr_text(&output)
            );
        }
    }

    let temp = TempDirGuard::new("agent-alias");
    temp.write_config(r#"{"max_subagents":1,"max_tool_calls":2}"#);
    let read_out = run_hook(temp.path(), br#"{"tool_name":"Read","tool_input":{}}"#);
    assert_eq!(
        exit_code(&read_out),
        0,
        "stderr: {}",
        stderr_text(&read_out)
    );

    let agent_out = run_hook(temp.path(), br#"{"tool_name":"Agent","tool_input":{}}"#);
    assert_eq!(
        exit_code(&agent_out),
        0,
        "stderr: {}",
        stderr_text(&agent_out)
    );

    let blocked_agent = run_hook(
        temp.path(),
        br#"{"tool_name":"Task","tool_input":{"prompt":"two"}}"#,
    );
    assert_eq!(exit_code(&blocked_agent), 2);
}

#[cfg(unix)]
#[test]
fn symlink_config_lock_counter_and_coco_dir_fail_closed() {
    use std::os::unix::fs::symlink;

    let payload = br#"{"tool_name":"Read","tool_input":{}}"#;

    let symlink_dir = TempDirGuard::new("symlink-coco-dir");
    let target_dir = TempDirGuard::new("symlink-coco-target");
    target_dir.write_config(r#"{"max_tool_calls":10}"#);
    symlink(
        target_dir.path().join(".coco"),
        symlink_dir.path().join(".coco"),
    )
    .expect("failed to symlink .coco");
    let output = run_hook(symlink_dir.path(), payload);
    assert_eq!(exit_code(&output), 2);

    let symlink_config = TempDirGuard::new("symlink-config");
    let real_config = symlink_config.path().join("real.json");
    fs::write(&real_config, r#"{"max_tool_calls":10}"#).unwrap();
    fs::create_dir_all(symlink_config.path().join(".coco")).unwrap();
    symlink(
        &real_config,
        symlink_config.path().join(".coco/run-budget.json"),
    )
    .unwrap();
    let output = run_hook(symlink_config.path(), payload);
    assert_eq!(exit_code(&output), 2);

    let symlink_lock = TempDirGuard::new("symlink-lock");
    symlink_lock.write_config(r#"{"max_tool_calls":10}"#);
    let real_lock = symlink_lock.path().join("real.lock");
    fs::write(&real_lock, b"").unwrap();
    symlink(
        &real_lock,
        symlink_lock.path().join(".coco/run-budget.lock"),
    )
    .unwrap();
    let output = run_hook(symlink_lock.path(), payload);
    assert_eq!(exit_code(&output), 2);

    let symlink_counter = TempDirGuard::new("symlink-counter");
    symlink_counter.write_config(r#"{"max_tool_calls":10}"#);
    let real_counter = symlink_counter.path().join("real.counter");
    fs::write(&real_counter, b"{}").unwrap();
    symlink(&real_counter, symlink_counter.counter_path()).unwrap();
    let output = run_hook(symlink_counter.path(), payload);
    assert_eq!(exit_code(&output), 2);
}
