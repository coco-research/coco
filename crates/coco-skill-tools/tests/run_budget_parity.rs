//! Parity and fail-closed tests for `coco-skill-tools run-budget` (`AC-19`).
#![forbid(unsafe_code)]

use std::fs::{self, read_dir, read_to_string, write};
use std::io::Write;
use std::path::PathBuf;
use std::process::{Command, Stdio};
use std::sync::atomic::{AtomicU64, Ordering};

use coco_core::json::{parse_json_str, MAX_HOOK_JSON_BYTES};
use coco_skill_tools::dispatch;
use coco_skill_tools::run_budget::evaluate_with_now as ev;

static SEQ: AtomicU64 = AtomicU64::new(0);
struct D(PathBuf);

impl D {
    fn new() -> Self {
        let id = SEQ.fetch_add(1, Ordering::Relaxed);
        let d = std::env::temp_dir().join(format!("coco-r0b-{}-{id}", std::process::id()));
        let _ = fs::remove_dir_all(&d);
        fs::create_dir_all(d.join(".coco")).unwrap();
        Self(d)
    }
    fn put(&self, n: &str, b: &str) {
        write(self.0.join(".coco").join(n), b).unwrap();
    }
    fn calls(&self) -> Option<u64> {
        let s = read_to_string(self.0.join(".coco/run-budget.counter")).unwrap();
        let v = parse_json_str(&s, MAX_HOOK_JSON_BYTES).unwrap();
        v.as_object().unwrap()["tool_calls"].as_u64()
    }
}
impl Drop for D {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

fn c(t: &str, k: &str) -> Vec<u8> {
    format!("{{\"tool_name\":\"{t}\",\"tool_input\":{{\"command\":\"{k}\"}}}}").into_bytes()
}

#[test]
fn absent_invalid_and_counter_reset() {
    let (bj, ctr) = ("run-budget.json", "run-budget.counter");
    let d0 = D::new();
    for i in 0..12 {
        assert_eq!(ev(&d0.0, &c("Bash", &i.to_string()), 1_000).exit_code, 0);
    }
    assert!(!d0.0.join(".coco/run-budget.counter").exists());
    let big = format!("{{\"n\":\"{}\"}}", "x".repeat(MAX_HOOK_JSON_BYTES));
    let dp = format!("{}{}{}", "{\"a\":".repeat(65), "1", "}".repeat(65));
    let bad = r#"{bad|{"max_tool_calls":-1}|{"max_tool_calls":8.0}|{"max_tool_calls":"8"}|{"max_minutes":1441}|{"max_minutes":1.5}|{"repeat_limit":0}|{"max_tool_calls":5,"max_tool_calls":9}|[1]"#;
    for b in bad.split('|').chain([big.as_str(), dp.as_str()]) {
        let d = D::new();
        d.put(bj, b);
        let o = ev(&d.0, &c("Read", "a"), 1_000);
        assert!(o.exit_code == 2 && o.stderr.contains(bj));
        assert!(!d.0.join(".coco/run-budget.counter").exists());
    }
    let dd = D::new();
    fs::create_dir_all(dd.0.join(".coco/run-budget.json")).unwrap();
    assert!(ev(&dd.0, &c("Read", "a"), 1_000).stderr.contains(bj));
    let s = D::new();
    s.put(bj, r#"{"max_tool_calls":5}"#);
    let sd = format!(
        "{{\"tool_name\":\"B\",\"tool_input\":{}1{}}}",
        "[".repeat(64),
        "]".repeat(64)
    );
    for b in ["", "{", &big, &sd, r#"{"tool_input":{}}"#] {
        assert_eq!(ev(&s.0, b.as_bytes(), 1_000).exit_code, 2);
    }
    let cb = r#"{bad|{"tool_calls":-1,"subagents":0,"repeat_count":0,"started_at_unix_secs":1}|{"tool_calls":1.0,"subagents":0,"repeat_count":0,"started_at_unix_secs":1}"#;
    for b in cb.split('|').chain([big.as_str()]) {
        let d = D::new();
        d.put(bj, r#"{"max_tool_calls":5}"#);
        d.put(ctr, b);
        let o = ev(&d.0, &c("Bash", "ls"), 1_000);
        assert!(o.exit_code == 0 && o.stderr.lines().count() == 1);
        assert!(o.stderr.contains(ctr) && d.calls() == Some(1));
    }
}

#[test]
fn caps_repeat_time_overflow_and_binary() {
    let (bj, ctr) = ("run-budget.json", "run-budget.counter");
    let code = |d: &D, b: &[u8], t| ev(&d.0, b, t).exit_code;
    let d8 = D::new();
    d8.put(bj, r#"{"max_tool_calls":8}"#);
    (1..=8).for_each(|i| assert_eq!(code(&d8, &c("Bash", &i.to_string()), 1_000), 0));
    let b9 = ev(&d8.0, &c("Bash", "9"), 1_001);
    assert!(b9.exit_code == 2 && b9.stderr.contains("8/8") && d8.calls() == Some(8));
    let low = b9.stderr.to_ascii_lowercase();
    assert!(!low.contains("tokens saved") && !low.contains("money"));

    let dr = D::new();
    dr.put(bj, r#"{"max_tool_calls":20}"#);
    let a = br#"{"tool_name":"Bash","tool_input":{"command":"cat missing.txt","cwd":"."}}"#;
    let b = br#"{"tool_name":"Bash","tool_input":{"cwd":".","command":"cat missing.txt"}}"#;
    assert_eq!(
        (code(&dr, a, 1), code(&dr, b, 2), code(&dr, a, 3)),
        (0, 0, 2)
    );
    assert_eq!(code(&dr, &c("Bash", "ok"), 4), 0);

    let ds = D::new();
    ds.put(
        bj,
        r#"{"max_subagents":1,"max_minutes":2,"max_tool_calls":10}"#,
    );
    assert_eq!(code(&ds, &c("Task", "1"), 1_000), 0);
    assert_eq!(code(&ds, &c("Read", "f"), 1_119), 0);
    assert_eq!(code(&ds, &c("Agent", "2"), 1_119), 2);
    assert!(ev(&ds.0, &c("Read", "t"), 1_120)
        .stderr
        .contains("max_minutes"));
    assert_eq!(code(&ds, &c("Read", "k"), 999), 2);

    let (ov, m) = (D::new(), u64::MAX);
    let cj = format!(
        "{{\"tool_calls\":{m},\"subagents\":0,\"repeat_count\":0,\"started_at_unix_secs\":1}}"
    );
    ov.put(bj, &format!("{{\"max_tool_calls\":{m}}}"));
    ov.put(ctr, &cj);
    assert_eq!(code(&ov, &c("Read", "x"), 2), 2);

    let h = dispatch(&["--help".to_owned()], &[]);
    assert!(h.stdout.contains("run-budget") && h.stdout.contains("-h, --help"));
    assert!(h.stdout.contains("-V, --version"));
    let db = D::new();
    db.put(bj, r#"{"max_tool_calls":1}"#);
    let run = |buf: &[u8]| {
        let mut cmd = Command::new(env!("CARGO_BIN_EXE_coco-skill-tools"));
        cmd.args(["run-budget", "--project-root"]).arg(&db.0);
        let mut p = cmd.stdin(Stdio::piped()).spawn().unwrap();
        p.stdin.take().unwrap().write_all(buf).unwrap();
        p.wait().unwrap().code()
    };
    assert_eq!(
        (run(&c("Read", "1")), run(&c("Read", "2"))),
        (Some(0), Some(2))
    );
    let ds = read_dir(db.0.join(".coco")).unwrap();
    assert!(!ds
        .into_iter()
        .any(|e| e.unwrap().file_name().to_string_lossy().contains(".tmp.")));
}
