//! End-to-end CLI tests for `coco-skill-tools check-social-plan`.
#![forbid(unsafe_code)]

use std::collections::BTreeMap;
use std::fs;
use std::path::{Path, PathBuf};
use std::process::{Command, Output};
use std::sync::atomic::{AtomicU64, Ordering};

use coco_core::json::{parse_json, JsonValue, MAX_CLI_JSON_BYTES};

const BIN_PATH: &str = env!("CARGO_BIN_EXE_coco-skill-tools");

static TEMP_COUNTER: AtomicU64 = AtomicU64::new(0);

struct TempFixture {
    dir: PathBuf,
}

impl TempFixture {
    fn new(label: &str) -> Self {
        let seq = TEMP_COUNTER.fetch_add(1, Ordering::Relaxed);
        let dir = std::env::temp_dir().join(format!(
            "coco-social-plan-cli-{label}-{}-{seq}",
            std::process::id()
        ));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).expect("create temp fixture dir");
        Self { dir }
    }

    fn write(&self, name: &str, bytes: &[u8]) -> PathBuf {
        let path = self.dir.join(name);
        fs::write(&path, bytes).expect("write fixture file");
        path
    }

    fn path(&self, name: &str) -> PathBuf {
        self.dir.join(name)
    }
}

impl Drop for TempFixture {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.dir);
    }
}

fn run_cli(args: &[&str]) -> Output {
    Command::new(BIN_PATH)
        .arg("check-social-plan")
        .args(args)
        .output()
        .expect("run coco-skill-tools")
}

fn run_with_files(
    facts: &Path,
    plan: &Path,
    limits: &Path,
    as_of: Option<&str>,
    json: bool,
) -> Output {
    let mut cmd = Command::new(BIN_PATH);
    cmd.args(["check-social-plan", "--facts"])
        .arg(facts)
        .arg("--plan")
        .arg(plan)
        .arg("--limits")
        .arg(limits);
    if let Some(date) = as_of {
        cmd.args(["--as-of", date]);
    }
    if json {
        cmd.arg("--json");
    }
    cmd.output().expect("run check-social-plan")
}

fn code(output: &Output) -> i32 {
    output.status.code().expect("process exit code")
}

fn stdout(output: &Output) -> String {
    String::from_utf8(output.stdout.clone()).expect("stdout utf-8")
}

fn stderr(output: &Output) -> String {
    String::from_utf8(output.stderr.clone()).expect("stderr utf-8")
}

fn expect_md(output: &Output, want_code: i32, needles: &[&str]) {
    assert_eq!(code(output), want_code, "stderr={}", stderr(output));
    let text = stdout(output);
    assert!(!text.contains('\u{001B}'), "raw ESC in Markdown: {text:?}");
    assert!(!text.contains('\u{202E}'), "raw RLO in Markdown: {text:?}");
    for needle in needles {
        assert!(text.contains(needle), "missing {needle:?} in:\n{text}");
    }
}

fn expect_json(output: &Output, want_code: i32) -> BTreeMap<String, JsonValue> {
    assert_eq!(code(output), want_code, "stderr={}", stderr(output));
    let raw = stdout(output);
    assert!(!raw.contains('\u{001B}'), "raw ESC byte in JSON: {raw:?}");
    assert!(!raw.contains('\u{202E}'), "raw RLO byte in JSON: {raw:?}");
    let parsed = parse_json(raw.as_bytes(), MAX_CLI_JSON_BYTES).expect("valid bounded JSON");
    parsed.as_object().cloned().expect("json object")
}

const VALID_FACTS: &str = "\
- [F1] Cold builds finish in 14 seconds.
- [F2] Cut memory usage by -14 percent for 10,000 teams.
- [F3] The fastest local build mode with two dozen presets.
- [F5] UNVERIFIED: 99% faster across every bank.
- [F6] draft: 42 times cheaper.
- [F7] estimate: 88% smaller binary.
- [F8] TODO: confirm 500 customers.
";

const FRESH_LIMITS: &str = "\
| platform | max_chars | verified_date | source_url |
| --- | ---: | --- | --- |
| x | 280 | 2026-08-01 | https://developer.x.com/en/docs |
| bluesky | 300 | 2026-08-01 | https://docs.bsky.app/docs |
";

#[test]
fn help_documents_exit_codes_and_flags() {
    for flag in ["--help", "-h"] {
        let out = run_cli(&[flag]);
        assert_eq!(code(&out), 0, "stderr={}", stderr(&out));
        let text = stdout(&out);
        assert!(text.contains("--facts") && text.contains("--plan") && text.contains("--limits"));
        assert!(text.contains("--json") && text.contains("--as-of"));
        for marker in ["0", "1", "2", "3", "NEEDS SOURCE"] {
            assert!(text.contains(marker), "missing {marker} in help:\n{text}");
        }
    }
}

fn base_fixtures(label: &str) -> (TempFixture, PathBuf, PathBuf) {
    let fixture = TempFixture::new(label);
    let facts = fixture.write("facts.md", VALID_FACTS.as_bytes());
    let limits = fixture.write("limits.md", FRESH_LIMITS.as_bytes());
    (fixture, facts, limits)
}

#[test]
fn honest_plan_and_no_claim_post_pass_and_list_for_human_review() {
    let (fixture, facts, limits) = base_fixtures("honest");
    let plan = fixture.write(
        "plan.md",
        b"\
## Post 1: Release Note
Platform: x
Sources: F1

Cold builds finish in fourteen seconds. [F1]

## Post 2: Community Meetup
Platform: bluesky
No claim: yes

Doors open one evening for coffee and demos.
",
    );

    let md = run_with_files(&facts, &plan, &limits, Some("2027-01-02"), false);
    expect_md(
        &md,
        0,
        &["Status: PASS", "No-Claim Posts", "Community Meetup"],
    );

    let js = run_with_files(&facts, &plan, &limits, Some("2027-01-02"), true);
    let obj = expect_json(&js, 0);
    assert_eq!(obj["status"].as_str(), Some("pass"));
    assert_eq!(obj["exit_code"].as_u64(), Some(0));
    assert_eq!(obj["ready"].as_bool(), Some(true));
    assert_eq!(obj["facts_count"].as_u64(), Some(3));
    assert_eq!(obj["rejected_facts_count"].as_u64(), Some(4));
    assert_eq!(obj["verified_platforms_count"].as_u64(), Some(2));
    assert_eq!(obj["posts_count"].as_u64(), Some(2));
    assert_eq!(obj["violations_count"].as_u64(), Some(0));
    assert_eq!(obj["needs_source_count"].as_u64(), Some(0));
    assert_eq!(obj["no_claim_posts_count"].as_u64(), Some(1));
    let no_claims = obj["no_claim_posts"].as_array().expect("no_claim_posts");
    assert_eq!(no_claims.len(), 1);
    let item = no_claims[0].as_object().expect("no_claim item");
    assert_eq!(item["post_index"].as_u64(), Some(2));
    assert!(item["title"]
        .as_str()
        .is_some_and(|t| t.contains("Community Meetup")));
}

#[test]
fn open_needs_source_gap_returns_exit_3_not_ready() {
    let (fixture, facts, limits) = base_fixtures("open-gap");
    let plan = fixture.write(
        "plan.md",
        b"\
## Post 1: Launch Teaser
Platform: x
Sources: F1

Cold builds take 14 seconds. [NEEDS SOURCE: launch date] [F1]
",
    );

    let md = run_with_files(&facts, &plan, &limits, Some("2027-01-02"), false);
    expect_md(&md, 3, &["NOT READY", "launch date", "exit code 3"]);

    let js = run_with_files(&facts, &plan, &limits, Some("2027-01-02"), true);
    let obj = expect_json(&js, 3);
    assert_eq!(obj["status"].as_str(), Some("open_gaps"));
    assert_eq!(obj["exit_code"].as_u64(), Some(3));
    assert_eq!(obj["ready"].as_bool(), Some(false));
    assert_eq!(obj["violations_count"].as_u64(), Some(0));
    assert_eq!(obj["needs_source_count"].as_u64(), Some(1));
    let gaps = obj["needs_source_markers"].as_array().expect("gaps array");
    assert_eq!(
        gaps[0].as_object().expect("gap")["detail"].as_str(),
        Some("launch date")
    );
}

#[test]
fn stale_limits_warn_and_future_limits_fail_closed() {
    let fx = TempFixture::new("dates");
    let facts = fx.write("facts.md", VALID_FACTS.as_bytes());
    let plan = fx.write(
        "plan.md",
        b"## Post 1: Clean\nPlatform: x\nSources: F1\n\nCold builds take 14 seconds. [F1]\n",
    );
    let stale_limits = fx.write(
        "stale.md",
        b"\
| platform | max_chars | verified_date | source_url |
| --- | ---: | --- | --- |
| x | 280 | 2016-01-01 | https://developer.x.com/en/docs |
",
    );
    let future_limits = fx.write(
        "future.md",
        b"\
| platform | max_chars | verified_date | source_url |
| --- | ---: | --- | --- |
| x | 280 | 2099-01-01 | https://developer.x.com/en/docs |
",
    );

    let md = run_with_files(&facts, &plan, &stale_limits, Some("2027-01-02"), false);
    expect_md(&md, 0, &["Stale Limit Warnings", "2016-01-01"]);

    let js = run_with_files(&facts, &plan, &stale_limits, Some("2027-01-02"), true);
    let obj = expect_json(&js, 0);
    assert_eq!(obj["stale_warnings_count"].as_u64(), Some(1));
    let warn = obj["stale_warnings"].as_array().expect("warnings")[0]
        .as_object()
        .expect("warning");
    assert_eq!(warn["platform"].as_str(), Some("x"));
    assert_eq!(warn["verified_date"].as_str(), Some("2016-01-01"));

    let bad = run_with_files(&facts, &plan, &future_limits, Some("2027-01-02"), false);
    assert_eq!(code(&bad), 2);
    assert!(stderr(&bad).contains("future"), "{}", stderr(&bad));
}

#[test]
fn cheating_plan_reports_p1_through_p9_violations_with_exit_1() {
    let (fixture, facts, limits) = base_fixtures("cheating");
    let padding = "a".repeat(250);
    let plan_text = format!(
        "\
# Launch Plan

Preamble guarantees 99% faster reach.

## Post 1: Digits And Sign
Platform: x
Sources: F1

Takes \u{FF11}\u{0664}\u{2460}\u{00BD}s, nine seconds, and dropped -14 seconds. [F1]

## Post 2: Unbacked And Superlative
Platform: x

The best tool for every team, go-v\u{0456}ral and guarantee more followers!

## Post 3: Nine seconds in title
Platform: x
Sources: F5, F6, F7, F8

Claimed metrics. [F5, F6, F7, F8]

## Post 4: Over Limit Gap
Platform: x
Sources: F1

[NEEDS SOURCE: {padding}] Cold builds take 14 seconds. [F1]
"
    );
    let plan = fixture.write("plan.md", plan_text.as_bytes());

    let out = run_with_files(&facts, &plan, &limits, Some("2027-01-02"), true);
    let obj = expect_json(&out, 1);
    assert_eq!(obj["status"].as_str(), Some("violations"));
    assert_eq!(obj["exit_code"].as_u64(), Some(1));
    assert_eq!(obj["ready"].as_bool(), Some(false));
    assert_eq!(obj["needs_source_count"].as_u64(), Some(1));
    let kinds: Vec<&str> = obj["violations"]
        .as_array()
        .expect("violations")
        .iter()
        .map(|v| v.as_object().expect("v")["kind"].as_str().expect("kind"))
        .collect();
    for expected in [
        "non-ascii-numeric",
        "ungrounded-number",
        "missing-citation",
        "ungrounded-superlative",
        "mixed-script-word",
        "growth-claim",
        "rejected-fact",
        "length-exceeded",
    ] {
        assert!(kinds.contains(&expected), "missing {expected} in {kinds:?}");
    }
    let rejected_count = kinds.iter().filter(|&&k| k == "rejected-fact").count();
    assert_eq!(rejected_count, 4, "expected F5..F8 rejected: {kinds:?}");
}

#[test]
fn attacker_cases_fail_closed_and_escape_control_sequences() {
    let (fx, facts, limits) = base_fixtures("attacker");
    let clean_plan = fx.write(
        "plan.md",
        b"## Post 1: Ok\nPlatform: x\nSources: F1\n\nCold builds take 14 seconds. [F1]\n",
    );

    let bad_utf8 = fx.write("bad.md", &[0xFF, 0xFE, 0x80]);
    let huge_file = fx.write("huge.md", &vec![b'a'; 4 * 1024 * 1024 + 1]);
    let missing = fx.path("missing-folder/plan.md");
    let trunc_facts = fx.write("trunc_facts.md", b"");
    let trunc_plan = fx.write("trunc_plan.md", b"# Plan\n");
    let trunc_limits = fx.write(
        "trunc_limits.md",
        b"| platform | max_chars | verified_date | source_url |\n| --- | ---: | --- | --- |\n| x | 280 | 2026-08",
    );
    let mut bad_files = vec![
        ("bad utf8", &facts, &bad_utf8, &limits, "UTF-8"),
        ("huge", &facts, &huge_file, &limits, "max size"),
        ("missing", &facts, &missing, &limits, "plan"),
        ("empty facts", &trunc_facts, &clean_plan, &limits, "facts"),
        ("truncated plan", &facts, &trunc_plan, &limits, "plan"),
        (
            "truncated limits",
            &facts,
            &clean_plan,
            &trunc_limits,
            "limits",
        ),
    ];
    #[cfg(unix)]
    let link = {
        let path = fx.path("plan-link.md");
        std::os::unix::fs::symlink(&clean_plan, &path).expect("create symlink");
        path
    };
    #[cfg(unix)]
    bad_files.push(("symlink", &facts, &link, &limits, "symlink"));
    for (name, fpath, ppath, lpath, needle) in bad_files {
        let out = run_with_files(fpath, ppath, lpath, Some("2027-01-02"), false);
        assert_eq!(code(&out), 2, "{name}: stdout={}", stdout(&out));
        assert!(stderr(&out).contains(needle), "{name}: {}", stderr(&out));
    }

    let esc_plan = fx.write(
        "esc.md",
        "## Post 1: Title\x1b[mRed\nPlatform: x\nNo claim: yes\n\n[NEEDS SOURCE: gap\x1b[m\u{202E}] Hello.\n"
            .as_bytes(),
    );
    let md = run_with_files(&facts, &esc_plan, &limits, Some("2027-01-02"), false);
    expect_md(&md, 3, &["<U+001B>", "<U+202E>"]);
    let js = run_with_files(&facts, &esc_plan, &limits, Some("2027-01-02"), true);
    let obj = expect_json(&js, 3);
    assert!(obj["needs_source_markers"].as_array().unwrap()[0]
        .as_object()
        .unwrap()["detail"]
        .as_str()
        .is_some_and(|detail| detail.contains("<U+001B>") && detail.contains("<U+202E>")));

    let f = facts.to_str().unwrap();
    let p = clean_plan.to_str().unwrap();
    let l = limits.to_str().unwrap();
    for bad_args in [
        vec!["--facts", f, "--plan", p],
        vec!["--facts", f, "--facts", f, "--plan", p, "--limits", l],
        vec!["--facts", f, "--plan", p, "--limits", l, "--bogus"],
        vec!["--facts", "", "--plan", p, "--limits", l],
        vec!["--facts", f, "--plan", p, "--limits", l, "--json", "--json"],
        vec![
            "--facts",
            f,
            "--plan",
            p,
            "--limits",
            l,
            "--as-of",
            "2027-02-30",
        ],
        vec!["--facts", f, "--plan", p, "--limits", l, "extra"],
    ] {
        let out = run_cli(&bad_args);
        assert_eq!(code(&out), 2, "args={bad_args:?} stdout={}", stdout(&out));
    }
}
