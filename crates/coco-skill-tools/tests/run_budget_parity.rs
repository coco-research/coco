//! Parity and fail-closed tests for `coco-skill-tools run-budget` (`AC-19`).
#![forbid(unsafe_code)]

use std::fs;
use std::io::Write;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::sync::atomic::{AtomicU64, Ordering};

use coco_core::json::{parse_json_str, MAX_HOOK_JSON_BYTES, MAX_JSON_DEPTH};
use coco_skill_tools::dispatch;
use coco_skill_tools::run_budget::evaluate_with_now;

static SEQ: AtomicU64 = AtomicU64::new(0);

struct ScratchDir(PathBuf);

impl ScratchDir {
    fn new(tag: &str) -> Self {
        let id = SEQ.fetch_add(1, Ordering::Relaxed);
        let dir = std::env::temp_dir().join(format!("coco-r0b-{tag}-{}-{id}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).unwrap();
        Self(dir)
    }

    fn path(&self) -> &Path {
        &self.0
    }

    fn write_coco(&self, name: &str, body: &[u8]) {
        let coco = self.0.join(".coco");
        fs::create_dir_all(&coco).unwrap();
        fs::write(coco.join(name), body).unwrap();
    }

    fn read_counter(&self) -> coco_core::json::JsonValue {
        let text = fs::read_to_string(self.0.join(".coco/run-budget.counter")).unwrap();
        parse_json_str(&text, MAX_HOOK_JSON_BYTES).unwrap()
    }
}

impl Drop for ScratchDir {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

fn call_json(tool: &str, cmd: &str) -> Vec<u8> {
    format!("{{\"tool_name\":\"{tool}\",\"tool_input\":{{\"command\":\"{cmd}\"}}}}").into_bytes()
}

#[test]
fn absent_budget_allows_12_calls_with_exit_0() {
    let dir = ScratchDir::new("absent");
    for i in 0..12 {
        let out = evaluate_with_now(dir.path(), &call_json("Bash", &format!("echo {i}")), 1_000);
        assert_eq!(out.exit_code, 0, "call {i}: {}", out.stderr);
        assert!(out.stderr.is_empty());
    }
    assert!(!dir.path().join(".coco/run-budget.counter").exists());
}

#[test]
fn invalid_budget_files_fail_closed_naming_budget_path() {
    let oversized = format!("{{\"note\":\"{}\"}}", "x".repeat(MAX_HOOK_JSON_BYTES));
    let too_deep = format!(
        "{}{}{}",
        "{\"a\":".repeat(MAX_JSON_DEPTH + 1),
        "1",
        "}".repeat(MAX_JSON_DEPTH + 1)
    );
    let cases = [
        ("malformed", b"{bad".to_vec()),
        ("oversized", oversized.into_bytes()),
        ("too-deep", too_deep.into_bytes()),
        ("neg-cap", br#"{"max_tool_calls":-1}"#.to_vec()),
        ("float-cap", br#"{"max_tool_calls":8.0}"#.to_vec()),
        ("str-cap", br#"{"max_tool_calls":"8"}"#.to_vec()),
        ("max-min-over", br#"{"max_minutes":1441}"#.to_vec()),
        ("max-min-float", br#"{"max_minutes":1.5}"#.to_vec()),
        ("repeat-zero", br#"{"repeat_limit":0}"#.to_vec()),
        (
            "dup-key",
            br#"{"max_tool_calls":5,"max_tool_calls":9}"#.to_vec(),
        ),
        ("not-object", br#"[1,2,3]"#.to_vec()),
    ];
    for (label, body) in cases {
        let dir = ScratchDir::new(label);
        dir.write_coco("run-budget.json", &body);
        let out = evaluate_with_now(dir.path(), &call_json("Read", "a"), 1_000);
        assert_eq!(out.exit_code, 2, "{label}: {:?}", out);
        assert!(
            out.stderr.contains(".coco/run-budget.json"),
            "{label}: {}",
            out.stderr
        );
        assert!(!dir.path().join(".coco/run-budget.counter").exists());
    }
    let dir_case = ScratchDir::new("budget-is-dir");
    fs::create_dir_all(dir_case.path().join(".coco/run-budget.json")).unwrap();
    let out = evaluate_with_now(dir_case.path(), &call_json("Read", "a"), 1_000);
    assert_eq!(out.exit_code, 2);
    assert!(out.stderr.contains(".coco/run-budget.json"));
}

#[test]
fn invalid_stdin_fails_closed_when_budget_active() {
    let dir = ScratchDir::new("bad-stdin");
    dir.write_coco("run-budget.json", br#"{"max_tool_calls":5}"#);
    let oversized = format!("{{\"tool_name\":\"{}\"}}", "x".repeat(MAX_HOOK_JSON_BYTES));
    let too_deep = format!(
        "{{\"tool_name\":\"Bash\",\"tool_input\":{}{}{}}}",
        "[".repeat(MAX_JSON_DEPTH),
        "1",
        "]".repeat(MAX_JSON_DEPTH)
    );
    for bad in [
        b"".as_slice(),
        b"{bad",
        oversized.as_bytes(),
        too_deep.as_bytes(),
        br#"{"tool_input":{}}"#,
    ] {
        let out = evaluate_with_now(dir.path(), bad, 1_000);
        assert_eq!(out.exit_code, 2, "{:?}", String::from_utf8_lossy(bad));
    }
}

#[test]
fn malformed_counter_logs_one_warning_and_resets_cleanly() {
    let oversized = format!("{{\"note\":\"{}\"}}", "x".repeat(MAX_HOOK_JSON_BYTES));
    for (label, body) in [
        ("bad-json", b"{corrupt".to_vec()),
        (
            "neg-counter",
            br#"{"tool_calls":-1,"subagents":0,"repeat_count":0,"started_at_unix_secs":1}"#
                .to_vec(),
        ),
        (
            "float-counter",
            br#"{"tool_calls":1.0,"subagents":0,"repeat_count":0,"started_at_unix_secs":1}"#
                .to_vec(),
        ),
        ("oversized-counter", oversized.into_bytes()),
    ] {
        let dir = ScratchDir::new(label);
        dir.write_coco("run-budget.json", br#"{"max_tool_calls":5}"#);
        dir.write_coco("run-budget.counter", &body);
        let out = evaluate_with_now(dir.path(), &call_json("Bash", "ls"), 1_000);
        assert_eq!(out.exit_code, 0, "{label}: {}", out.stderr);
        assert_eq!(out.stderr.lines().count(), 1, "{label}: {}", out.stderr);
        assert!(out.stderr.contains(".coco/run-budget.counter"));
        let c = dir.read_counter();
        assert_eq!(c.as_object().unwrap()["tool_calls"].as_u64(), Some(1));
    }
}

#[test]
fn enforces_8_call_cap_and_blocks_9th_leaving_counter_at_8() {
    let dir = ScratchDir::new("cap8");
    dir.write_coco("run-budget.json", br#"{"max_tool_calls":8}"#);
    for i in 1..=8 {
        let out = evaluate_with_now(dir.path(), &call_json("Bash", &format!("cmd-{i}")), 1_000);
        assert_eq!(out.exit_code, 0, "call {i}: {}", out.stderr);
    }
    let blocked = evaluate_with_now(dir.path(), &call_json("Bash", "cmd-9"), 1_001);
    assert_eq!(blocked.exit_code, 2);
    assert!(blocked.stderr.contains("8/8"), "{}", blocked.stderr);
    let low = blocked.stderr.to_ascii_lowercase();
    assert!(!low.contains("tokens saved") && !low.contains("money"));
    let c = dir.read_counter();
    assert_eq!(c.as_object().unwrap()["tool_calls"].as_u64(), Some(8));
}

#[test]
fn enforces_3x_repeat_limit_blocking_3rd_identical_call() {
    let dir = ScratchDir::new("repeat3");
    dir.write_coco("run-budget.json", br#"{"max_tool_calls":20}"#);
    let a = br#"{"tool_name":"Bash","tool_input":{"command":"cat missing.txt","cwd":"."}}"#;
    let b = br#"{"tool_name":"Bash","tool_input":{"cwd":".","command":"cat missing.txt"}}"#;
    assert_eq!(evaluate_with_now(dir.path(), a, 1_000).exit_code, 0);
    assert_eq!(evaluate_with_now(dir.path(), b, 1_001).exit_code, 0);
    let third = evaluate_with_now(dir.path(), a, 1_002);
    assert_eq!(third.exit_code, 2);
    assert!(third.stderr.contains("3/3"), "{}", third.stderr);
    assert_eq!(
        evaluate_with_now(dir.path(), &call_json("Bash", "other"), 1_003).exit_code,
        0
    );
}

#[test]
fn enforces_max_subagents_max_minutes_and_checked_u64_overflow() {
    let dir = ScratchDir::new("sub-min");
    dir.write_coco(
        "run-budget.json",
        br#"{"max_subagents":1,"max_minutes":2,"max_tool_calls":10}"#,
    );
    assert_eq!(
        evaluate_with_now(dir.path(), &call_json("Task", "sub-1"), 1_000).exit_code,
        0
    );
    assert_eq!(
        evaluate_with_now(dir.path(), &call_json("Read", "f"), 1_119).exit_code,
        0
    );
    assert_eq!(
        evaluate_with_now(dir.path(), &call_json("Agent", "sub-2"), 1_119).exit_code,
        2
    );
    let timed = evaluate_with_now(dir.path(), &call_json("Read", "f2"), 1_120);
    assert_eq!(timed.exit_code, 2);
    assert!(timed.stderr.contains("max_minutes"), "{}", timed.stderr);
    assert_eq!(
        evaluate_with_now(dir.path(), &call_json("Read", "skew"), 999).exit_code,
        2
    );

    let ov = ScratchDir::new("overflow");
    ov.write_coco(
        "run-budget.json",
        format!("{{\"max_tool_calls\":{}}}", u64::MAX).as_bytes(),
    );
    ov.write_coco(
        "run-budget.counter",
        format!(
            "{{\"tool_calls\":{},\"subagents\":0,\"repeat_count\":0,\"started_at_unix_secs\":1}}",
            u64::MAX
        )
        .as_bytes(),
    );
    assert_eq!(
        evaluate_with_now(ov.path(), &call_json("Read", "x"), 2).exit_code,
        2
    );
}

#[test]
fn counter_write_leaves_no_temp_files_and_cli_binary_works() {
    let dir = ScratchDir::new("cli-bin");
    dir.write_coco("run-budget.json", br#"{"max_tool_calls":1}"#);
    let help = dispatch(&["--help".to_owned()], &[]);
    assert_eq!(help.exit_code, 0);
    assert!(help.stdout.contains("run-budget"));
    assert!(help.stdout.contains("-h, --help") && help.stdout.contains("-V, --version"));

    let run = |payload: &[u8]| {
        let mut child = Command::new(env!("CARGO_BIN_EXE_coco-skill-tools"))
            .args(["run-budget", "--project-root"])
            .arg(dir.path())
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .spawn()
            .unwrap();
        child.stdin.take().unwrap().write_all(payload).unwrap();
        child.wait_with_output().unwrap()
    };
    assert_eq!(run(&call_json("Read", "one")).status.code(), Some(0));
    assert_eq!(run(&call_json("Read", "two")).status.code(), Some(2));
    let entries: Vec<String> = fs::read_dir(dir.path().join(".coco"))
        .unwrap()
        .map(|e| e.unwrap().file_name().to_string_lossy().into_owned())
        .collect();
    assert!(!entries.iter().any(|n| n.contains(".tmp.")), "{entries:?}");
}
