//! End-to-end CLI tests for `coco-skill-tools check-social-plan`.
#![forbid(unsafe_code)]

use std::fs;
use std::path::{Path, PathBuf};
use std::process::{Command, Output};
use std::sync::atomic::{AtomicU64, Ordering};

use coco_core::json::{parse_json, JsonValue, MAX_CLI_JSON_BYTES};
use coco_skill_tools::social_plan::MAX_INPUT_FILE_BYTES;

const BIN_PATH: &str = env!("CARGO_BIN_EXE_coco-skill-tools");

static TEMP_DIR_COUNTER: AtomicU64 = AtomicU64::new(0);

const BASE_FACTS: &str = "\
# Verified Product Facts

- [F1] Cold builds finish in 14 seconds with 0 external crates.
- [F2] Automated checks verify 100% of links and cut manual review time by 30%.
- [F3] Release 2.5 supports 1,000 rules inside a single 42 KB binary.
- [F4] Offline audits cover 3 platforms and report exit codes 0, 1, and 2.
- [F5] Documentation includes 5 quickstart recipes in plain Markdown.
";

const BASE_LIMITS: &str = "\
# Verified Platform Limits

Unverified instances such as Mastodon are intentionally omitted.

| platform | max_chars | verified_date | source_url |
| --- | ---: | --- | --- |
| x | 280 | 2026-01-15 | https://developer.x.com/en/docs/counting-characters |
| bluesky | 300 | 2026-01-15 | https://docs.bsky.app/docs/advanced-guides/posts |
| linkedin | 3000 | 2026-01-15 | https://learn.microsoft.com/en-us/linkedin/marketing/community-management/shares/posts-api |
";

const PASSING_PLAN: &str = "\
# Launch Social Content Plan

## Post 1: Cold Build Speed
Platform: x
Sources: F1

Our local tool finishes cold builds in 14 seconds with 0 external crates. [F1]

## Post 2: Review Checks
Platform: bluesky
Sources: F2

Automated checks verify 100% of links and cut manual review time by 30%. [F2]

## Post 3: Compact Binary
Platform: linkedin
Sources: F3

Release 2.5 ships 1000 rules in a single 42 KB binary, so teams can enforce 1,000 policies locally without extra runtime services. [F3]

## Post 4: Audit Exit Codes
Platform: x
Sources: F4

Run offline audits across 3 platforms with clear exit codes: 0, 1, and 2. [F4]

## Post 5: Quickstart Recipes
Platform: bluesky
Sources: F5

Start with 5 quickstart recipes written in plain Markdown. [F5]

## Thread: Launch Walkthrough
Platform: x

### Thread Part 1/3
Sources: F1

1/3 We kept dependencies minimal: 0 external crates and 14 seconds for a cold build. [F1]

### Thread Part 2/3
Sources: F2, F3

2/3 Release 2.5 covers 1,000 rules in 42 KB while checking 100% of links. [F2, F3]

### Thread Part 3/3
Sources: F4, F5

(3/3) Audit 3 platforms offline using 5 plain Markdown recipes. [F4, F5]

## Post 6: Pricing And Adoption Gap
Platform: linkedin

[NEEDS SOURCE: pricing and customer count] We will publish commercial terms and adoption figures once verified by the team.
";

struct TempDirGuard {
    path: PathBuf,
}

impl TempDirGuard {
    fn new(label: &str) -> Self {
        let sequence = TEMP_DIR_COUNTER.fetch_add(1, Ordering::Relaxed);
        let path = std::env::temp_dir().join(format!(
            "coco-social-plan-test-{label}-{}-{sequence}",
            std::process::id()
        ));
        let _ = fs::remove_dir_all(&path);
        fs::create_dir_all(&path).expect("failed to create temporary test directory");
        Self { path }
    }

    fn write_file(&self, name: &str, contents: &str) -> PathBuf {
        let file_path = self.path.join(name);
        fs::write(&file_path, contents).expect("failed to write fixture file");
        file_path
    }

    fn path(&self) -> &Path {
        &self.path
    }
}

impl Drop for TempDirGuard {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.path);
    }
}

fn run_check(facts: &Path, plan: &Path, limits: &Path, json: bool) -> Output {
    let mut command = Command::new(BIN_PATH);
    command
        .arg("check-social-plan")
        .arg("--facts")
        .arg(facts)
        .arg("--plan")
        .arg(plan)
        .arg("--limits")
        .arg(limits);
    if json {
        command.arg("--json");
    }
    command.output().expect("failed to run coco-skill-tools")
}

fn exit_code(output: &Output) -> i32 {
    output.status.code().expect("process exited via signal")
}

fn stdout_text(output: &Output) -> String {
    String::from_utf8_lossy(&output.stdout).into_owned()
}

fn stderr_text(output: &Output) -> String {
    String::from_utf8_lossy(&output.stderr).into_owned()
}

fn parse_json_output(output: &Output) -> JsonValue {
    assert!(
        output.stdout.len() <= MAX_CLI_JSON_BYTES,
        "JSON stdout exceeded MAX_CLI_JSON_BYTES: {} bytes",
        output.stdout.len()
    );
    let trimmed = output.stdout.strip_suffix(b"\n").unwrap_or(&output.stdout);
    parse_json(trimmed, MAX_CLI_JSON_BYTES).unwrap_or_else(|error| {
        panic!(
            "stdout must be valid compact JSON ({error}): {}",
            stdout_text(output)
        )
    })
}

fn has_violation(root: &JsonValue, post_substr: &str, rule: &str, msg_substr: &str) -> bool {
    let Some(violations) = root.as_object().and_then(|obj| obj.get("violations")) else {
        return false;
    };
    let Some(items) = violations.as_array() else {
        return false;
    };
    items.iter().any(|item| {
        let Some(entry) = item.as_object() else {
            return false;
        };
        let post_id = entry
            .get("post_id")
            .and_then(JsonValue::as_str)
            .unwrap_or("");
        let item_rule = entry.get("rule").and_then(JsonValue::as_str).unwrap_or("");
        let message = entry
            .get("message")
            .and_then(JsonValue::as_str)
            .unwrap_or("");
        post_id.contains(post_substr) && item_rule == rule && message.contains(msg_substr)
    })
}

#[test]
fn passing_five_fact_plan_with_thread_and_gap_marker_succeeds() {
    let temp = TempDirGuard::new("passing-plan");
    let facts = temp.write_file("facts.md", BASE_FACTS);
    let limits = temp.write_file("platform-limits.md", BASE_LIMITS);
    let plan = temp.write_file("plan.md", PASSING_PLAN);

    let json_output = run_check(&facts, &plan, &limits, true);
    assert_eq!(
        exit_code(&json_output),
        0,
        "stdout: {}\nstderr: {}",
        stdout_text(&json_output),
        stderr_text(&json_output)
    );
    assert!(stderr_text(&json_output).is_empty());

    let parsed = parse_json_output(&json_output);
    let object = parsed.as_object().expect("JSON root must be object");
    assert_eq!(object["ok"].as_bool(), Some(true));
    assert_eq!(object["facts_count"].as_u64(), Some(5));
    assert_eq!(object["verified_platforms_count"].as_u64(), Some(3));
    assert_eq!(object["posts_count"].as_u64(), Some(9));
    assert_eq!(object["needs_source_count"].as_u64(), Some(1));
    assert_eq!(object["violation_count"].as_u64(), Some(0));
    assert_eq!(
        object["violations"].as_array().map(<[JsonValue]>::len),
        Some(0)
    );

    let text_output = run_check(&facts, &plan, &limits, false);
    assert_eq!(
        exit_code(&text_output),
        0,
        "stderr: {}",
        stderr_text(&text_output)
    );
    assert!(stdout_text(&text_output).contains("PASS"));

    assert_eq!(fs::read_to_string(&facts).unwrap(), BASE_FACTS);
    assert_eq!(fs::read_to_string(&limits).unwrap(), BASE_LIMITS);
    assert_eq!(fs::read_to_string(&plan).unwrap(), PASSING_PLAN);
}

#[test]
fn ungrounded_numbers_and_missing_citations_fail_with_exit_one() {
    let temp = TempDirGuard::new("ungrounded-numbers");
    let facts = temp.write_file("facts.md", BASE_FACTS);
    let limits = temp.write_file("platform-limits.md", BASE_LIMITS);
    let plan_text = "\
## Post 1: Invented Pricing
Platform: x
Sources: F1

Plans start at $49/month for teams with 10,000 customers. [F1]

## Post 2: Uncited Fact Number
Platform: x

Cold builds finish in 14 seconds.

## Post 3: Wrong Cited Fact
Platform: x
Sources: F1

Automated checks cut review time by 30%. [F1]

## Post 4: Gap Marker With Invented Price
Platform: linkedin

[NEEDS SOURCE: confirm pricing tier around $49/month]
";
    let plan = temp.write_file("plan.md", plan_text);

    let output = run_check(&facts, &plan, &limits, true);
    assert_eq!(
        exit_code(&output),
        1,
        "stdout: {}\nstderr: {}",
        stdout_text(&output),
        stderr_text(&output)
    );
    let parsed = parse_json_output(&output);
    assert_eq!(parsed.as_object().unwrap()["ok"].as_bool(), Some(false));
    assert!(has_violation(&parsed, "Post 1", "ungrounded_number", "49"));
    assert!(has_violation(
        &parsed,
        "Post 1",
        "ungrounded_number",
        "10,000"
    ));
    assert!(has_violation(&parsed, "Post 2", "ungrounded_number", "14"));
    assert!(has_violation(&parsed, "Post 3", "ungrounded_number", "30%"));
    assert!(has_violation(&parsed, "Post 4", "ungrounded_number", "49"));

    assert_eq!(fs::read_to_string(&plan).unwrap(), plan_text);
}

#[test]
fn unverified_platform_and_unverified_limit_entries_are_rejected() {
    let temp = TempDirGuard::new("unverified-platform");
    let facts = temp.write_file("facts.md", BASE_FACTS);
    let limits = temp.write_file("platform-limits.md", BASE_LIMITS);
    let plan = temp.write_file(
        "plan.md",
        "\
## Post 1: Mastodon Draft
Platform: mastodon
Sources: F1

Runs with 0 external crates. [F1]
",
    );

    let output = run_check(&facts, &plan, &limits, true);
    assert_eq!(
        exit_code(&output),
        1,
        "stdout: {}\nstderr: {}",
        stdout_text(&output),
        stderr_text(&output)
    );
    let parsed = parse_json_output(&output);
    assert!(has_violation(
        &parsed,
        "Post 1",
        "unverified_platform",
        "mastodon"
    ));

    let missing_date_limits = temp.write_file(
        "limits-missing-date.md",
        "\
| platform | max_chars | verified_date | source_url |
| --- | ---: | --- | --- |
| threads | 500 |  | https://help.instagram.com/threads |
",
    );
    let missing_date_out = run_check(&facts, &plan, &missing_date_limits, true);
    assert_eq!(
        exit_code(&missing_date_out),
        2,
        "stderr: {}",
        stderr_text(&missing_date_out)
    );
    assert!(stderr_text(&missing_date_out)
        .to_lowercase()
        .contains("unverified"));

    let insecure_url_limits = temp.write_file(
        "limits-http.md",
        "\
| platform | max_chars | verified_date | source_url |
| --- | ---: | --- | --- |
| threads | 500 | 2026-01-15 | http://example.com/threads |
",
    );
    let insecure_url_out = run_check(&facts, &plan, &insecure_url_limits, true);
    assert_eq!(
        exit_code(&insecure_url_out),
        2,
        "stderr: {}",
        stderr_text(&insecure_url_out)
    );
    assert!(stderr_text(&insecure_url_out).contains("https://"));
}

#[test]
fn char_limit_overflow_growth_claims_and_unknown_fact_ids_fail() {
    let temp = TempDirGuard::new("policy-violations");
    let facts = temp.write_file("facts.md", BASE_FACTS);
    let limits = temp.write_file("platform-limits.md", BASE_LIMITS);
    let long_body = "x".repeat(281);
    let plan = temp.write_file(
        "plan.md",
        &format!(
            "\
## Post 1: Too Long
Platform: x
Sources: F1

{long_body} [F1]

## Post 2: Viral Claim
Platform: bluesky
Sources: F1

This launch post will go viral and deliver guaranteed reach. [F1]

## Post 3: Growth Claim
Platform: linkedin
Sources: F1

Ready to 10x your output and skyrocket engagement today. [F1]

## Post 4: Unknown Fact
Platform: x
Sources: F98

Local builds stay simple and fast. [F99]
"
        ),
    );

    let output = run_check(&facts, &plan, &limits, true);
    assert_eq!(
        exit_code(&output),
        1,
        "stdout: {}\nstderr: {}",
        stdout_text(&output),
        stderr_text(&output)
    );
    let parsed = parse_json_output(&output);
    assert!(has_violation(
        &parsed,
        "Post 1",
        "exceeds_char_limit",
        "281"
    ));
    assert!(has_violation(
        &parsed,
        "Post 1",
        "exceeds_char_limit",
        "280"
    ));
    assert!(has_violation(
        &parsed,
        "Post 2",
        "unbacked_growth_claim",
        "go viral"
    ));
    assert!(has_violation(
        &parsed,
        "Post 2",
        "unbacked_growth_claim",
        "guaranteed reach"
    ));
    assert!(has_violation(
        &parsed,
        "Post 3",
        "unbacked_growth_claim",
        "10x your"
    ));
    assert!(has_violation(
        &parsed,
        "Post 3",
        "unbacked_growth_claim",
        "skyrocket"
    ));
    assert!(has_violation(&parsed, "Post 4", "unknown_fact_id", "F98"));
    assert!(has_violation(&parsed, "Post 4", "unknown_fact_id", "F99"));
}

#[test]
fn cli_usage_errors_zero_facts_and_oversized_inputs_exit_two() {
    let help = Command::new(BIN_PATH)
        .args(["check-social-plan", "--help"])
        .output()
        .expect("failed to run --help");
    assert_eq!(exit_code(&help), 0);
    assert!(stdout_text(&help).contains("check-social-plan"));

    let temp = TempDirGuard::new("usage-errors");
    let facts = temp.write_file("facts.md", BASE_FACTS);
    let limits = temp.write_file("platform-limits.md", BASE_LIMITS);
    let plan = temp.write_file("plan.md", PASSING_PLAN);
    let empty_facts = temp.write_file("empty-facts.md", "# No Facts Here\n\nJust prose.\n");
    let oversized_plan = temp.path().join("oversized-plan.md");
    fs::write(&oversized_plan, vec![b'a'; MAX_INPUT_FILE_BYTES + 1])
        .expect("failed to write oversized file");

    let bad_arg_sets: Vec<Vec<String>> = vec![
        vec!["check-social-plan".to_owned()],
        vec![
            "check-social-plan".to_owned(),
            "--facts".to_owned(),
            facts.display().to_string(),
        ],
        vec![
            "check-social-plan".to_owned(),
            "--facts".to_owned(),
            facts.display().to_string(),
            "--facts".to_owned(),
            facts.display().to_string(),
            "--plan".to_owned(),
            plan.display().to_string(),
            "--limits".to_owned(),
            limits.display().to_string(),
        ],
        vec![
            "check-social-plan".to_owned(),
            "--facts".to_owned(),
            facts.display().to_string(),
            "--plan".to_owned(),
            plan.display().to_string(),
            "--limits".to_owned(),
            limits.display().to_string(),
            "--bogus".to_owned(),
        ],
    ];
    for bad_args in bad_arg_sets {
        let output = Command::new(BIN_PATH)
            .args(&bad_args)
            .output()
            .expect("failed to run bad args");
        assert_eq!(
            exit_code(&output),
            2,
            "expected exit 2 for {bad_args:?}, stderr: {}",
            stderr_text(&output)
        );
    }

    assert_eq!(
        exit_code(&run_check(&empty_facts, &plan, &limits, false)),
        2
    );
    assert_eq!(
        exit_code(&run_check(&facts, &oversized_plan, &limits, false)),
        2
    );
    assert_eq!(
        exit_code(&run_check(&facts, temp.path(), &limits, false)),
        2
    );
}

#[cfg(unix)]
#[test]
fn symlinked_inputs_are_refused_with_exit_two() {
    use std::os::unix::fs::symlink;

    let temp = TempDirGuard::new("symlinks");
    let facts = temp.write_file("facts.md", BASE_FACTS);
    let limits = temp.write_file("platform-limits.md", BASE_LIMITS);
    let plan = temp.write_file("plan.md", PASSING_PLAN);

    let facts_link = temp.path().join("facts-link.md");
    let plan_link = temp.path().join("plan-link.md");
    let limits_link = temp.path().join("limits-link.md");
    symlink(&facts, &facts_link).expect("failed to create facts symlink");
    symlink(&plan, &plan_link).expect("failed to create plan symlink");
    symlink(&limits, &limits_link).expect("failed to create limits symlink");

    for (f, p, l, label) in [
        (&facts_link, &plan, &limits, "facts"),
        (&facts, &plan_link, &limits, "plan"),
        (&facts, &plan, &limits_link, "limits"),
    ] {
        let output = run_check(f, p, l, true);
        assert_eq!(
            exit_code(&output),
            2,
            "expected symlink refusal for {label}, stderr: {}",
            stderr_text(&output)
        );
        assert!(stderr_text(&output).to_lowercase().contains("symlink"));
    }

    assert_eq!(fs::read_to_string(&facts).unwrap(), BASE_FACTS);
    assert_eq!(fs::read_to_string(&limits).unwrap(), BASE_LIMITS);
    assert_eq!(fs::read_to_string(&plan).unwrap(), PASSING_PLAN);
}

fn is_disallowed_raw_output_char(ch: char) -> bool {
    matches!(
        ch as u32,
        0x00..=0x09
            | 0x0B..=0x1F
            | 0x7F..=0x9F
            | 0x00AD
            | 0x061C
            | 0x180E
            | 0x200B..=0x200F
            | 0x202A..=0x202E
            | 0x2060..=0x2069
            | 0x3164
            | 0xFEFF
            | 0xE0000..=0xE007F
            | 0xE0100..=0xE01EF
    )
}

fn assert_no_raw_control_or_invisible(bytes: &[u8], label: &str) {
    assert!(
        !bytes.contains(&0x1B),
        "{label} leaked raw ESC (0x1B): {:?}",
        String::from_utf8_lossy(bytes)
    );
    let text = std::str::from_utf8(bytes).expect("output must be valid UTF-8");
    for ch in text.chars() {
        assert!(
            !is_disallowed_raw_output_char(ch),
            "{label} leaked raw control or invisible char U+{:04X}: {text:?}",
            ch as u32
        );
    }
}

#[test]
fn ansi_and_control_chars_in_heading_and_filename_are_escaped() {
    let temp = TempDirGuard::new("ansi-escape");
    let facts = temp.write_file("facts.md", BASE_FACTS);
    let limits = temp.write_file("platform-limits.md", BASE_LIMITS);
    let plan = temp.write_file(
        "plan-\x1b[31mred.md",
        "\
## Post \x1b[31m1\u{009B}2\u{007F}\u{202E}
Platform: mastodon
Sources: F1

[NEEDS SOURCE: verify \x1b[31mterm\u{202E}] Cold builds take 14 seconds. [F1]
",
    );

    let json_output = run_check(&facts, &plan, &limits, true);
    assert_eq!(exit_code(&json_output), 1);
    assert_no_raw_control_or_invisible(&json_output.stdout, "json stdout");
    assert_no_raw_control_or_invisible(&json_output.stderr, "json stderr");
    let json_text = stdout_text(&json_output);
    assert!(json_text.contains("<U+001B>"), "json stdout: {json_text}");
    assert!(json_text.contains("<U+009B>"), "json stdout: {json_text}");
    assert!(json_text.contains("<U+007F>"), "json stdout: {json_text}");
    assert!(json_text.contains("<U+202E>"), "json stdout: {json_text}");
    let parsed = parse_json_output(&json_output);
    assert!(has_violation(
        &parsed,
        "<U+001B>[31m1<U+009B>2<U+007F><U+202E>",
        "unverified_platform",
        "mastodon"
    ));

    let text_output = run_check(&facts, &plan, &limits, false);
    assert_eq!(exit_code(&text_output), 1);
    assert_no_raw_control_or_invisible(&text_output.stdout, "text stdout");
    assert_no_raw_control_or_invisible(&text_output.stderr, "text stderr");
    let text = stdout_text(&text_output);
    assert!(text.contains("<U+001B>"), "text stdout: {text}");
    assert!(text.contains("<U+009B>"), "text stdout: {text}");
    assert!(text.contains("<U+007F>"), "text stdout: {text}");
    assert!(text.contains("<U+202E>"), "text stdout: {text}");

    let missing_plan = temp.path().join("missing-\x1b[31m-\u{200B}.md");
    let missing_output = run_check(&facts, &missing_plan, &limits, true);
    assert_eq!(exit_code(&missing_output), 2);
    assert_no_raw_control_or_invisible(&missing_output.stderr, "missing-file stderr");
    let missing_stderr = stderr_text(&missing_output);
    assert!(
        missing_stderr.contains("<U+001B>") && missing_stderr.contains("<U+200B>"),
        "missing-file stderr: {missing_stderr}"
    );

    let bad_limits = temp.write_file(
        "limits-ansi.md",
        "\
| platform | max_chars | verified_date | source_url |
| --- | ---: | --- | --- |
| x\x1b[31m | 0 | 2026-01-15 | https://developer.x.com/en/docs |
",
    );
    let bad_limits_output = run_check(&facts, &plan, &bad_limits, true);
    assert_eq!(exit_code(&bad_limits_output), 2);
    assert_no_raw_control_or_invisible(&bad_limits_output.stderr, "bad-limits stderr");
    assert!(stderr_text(&bad_limits_output).contains("<U+001B>"));
}

#[test]
fn hidden_unicode_cannot_bypass_growth_claims_or_split_numbers() {
    let temp = TempDirGuard::new("hidden-unicode");
    let facts = temp.write_file("facts.md", BASE_FACTS);
    let limits = temp.write_file("platform-limits.md", BASE_LIMITS);
    let plan = temp.write_file(
        "plan.md",
        "\
## Post 1: Obfuscated Viral Claim
Platform: x
Sources: F1

Watch this go v\u{200B}iral with 9\u{200B}9 users!\u{E0041} [F1]

## Post 2: More Invisible Characters
Platform: bluesky
Sources: F1

Try 1\u{00AD}0x your reach with \u{061C}\u{180E}\u{2060}\u{3164}\u{FEFF}\u{E0100}notes. [F1]

## Post 3: Non-Emoji ZWJ
Platform: x
Sources: F1

This will go v\u{200D}iral with 8\u{200D}8 readers. [F1]
",
    );

    let json_output = run_check(&facts, &plan, &limits, true);
    assert_eq!(exit_code(&json_output), 1);
    assert_no_raw_control_or_invisible(&json_output.stdout, "json stdout");
    assert_no_raw_control_or_invisible(&json_output.stderr, "json stderr");
    let parsed = parse_json_output(&json_output);
    assert!(
        has_violation(&parsed, "Post 1", "unbacked_growth_claim", "go viral"),
        "stdout: {}",
        stdout_text(&json_output)
    );
    assert!(
        has_violation(&parsed, "Post 1", "ungrounded_number", "99"),
        "stdout: {}",
        stdout_text(&json_output)
    );
    assert!(
        has_violation(&parsed, "Post 1", "hidden_unicode", "<U+200B>"),
        "stdout: {}",
        stdout_text(&json_output)
    );
    assert!(
        has_violation(&parsed, "Post 1", "hidden_unicode", "<U+E0041>"),
        "stdout: {}",
        stdout_text(&json_output)
    );
    assert!(
        has_violation(&parsed, "Post 2", "unbacked_growth_claim", "10x your"),
        "stdout: {}",
        stdout_text(&json_output)
    );
    assert!(
        has_violation(&parsed, "Post 2", "hidden_unicode", "<U+00AD>"),
        "stdout: {}",
        stdout_text(&json_output)
    );
    assert!(
        has_violation(&parsed, "Post 3", "unbacked_growth_claim", "go viral"),
        "stdout: {}",
        stdout_text(&json_output)
    );
    assert!(
        has_violation(&parsed, "Post 3", "ungrounded_number", "88"),
        "stdout: {}",
        stdout_text(&json_output)
    );
    assert!(
        has_violation(&parsed, "Post 3", "hidden_unicode", "<U+200D>"),
        "stdout: {}",
        stdout_text(&json_output)
    );

    let text_output = run_check(&facts, &plan, &limits, false);
    assert_eq!(exit_code(&text_output), 1);
    assert_no_raw_control_or_invisible(&text_output.stdout, "text stdout");
    assert_no_raw_control_or_invisible(&text_output.stderr, "text stderr");
    let text = stdout_text(&text_output);
    assert!(text.contains("hidden_unicode"), "text stdout: {text}");
    assert!(text.contains("<U+200B>"), "text stdout: {text}");
    assert!(text.contains("<U+E0041>"), "text stdout: {text}");
}

#[test]
fn emoji_zwj_sequence_is_allowed_without_false_positive() {
    let temp = TempDirGuard::new("emoji-zwj");
    let facts = temp.write_file("facts.md", BASE_FACTS);
    let limits = temp.write_file("platform-limits.md", BASE_LIMITS);
    let plan = temp.write_file(
        "plan.md",
        "\
## Post 1: Builder Launch \u{1F469}\u{200D}\u{1F4BB}
Platform: x
Sources: F1

Built for teams \u{1F469}\u{200D}\u{1F4BB} with \u{2764}\u{FE0F}\u{200D}\u{1F525} focus: 14 seconds and 0 external crates. [F1]
",
    );

    let json_output = run_check(&facts, &plan, &limits, true);
    assert_eq!(
        exit_code(&json_output),
        0,
        "stdout: {}\nstderr: {}",
        stdout_text(&json_output),
        stderr_text(&json_output)
    );
    let parsed = parse_json_output(&json_output);
    assert_eq!(parsed.as_object().unwrap()["ok"].as_bool(), Some(true));
    assert_eq!(
        parsed.as_object().unwrap()["violation_count"].as_u64(),
        Some(0)
    );

    let text_output = run_check(&facts, &plan, &limits, false);
    assert_eq!(
        exit_code(&text_output),
        0,
        "stdout: {}\nstderr: {}",
        stdout_text(&text_output),
        stderr_text(&text_output)
    );
}

#[test]
fn invalid_utf8_inputs_produce_clean_escaped_errors() {
    let temp = TempDirGuard::new("invalid-utf8");
    let facts = temp.write_file("facts.md", BASE_FACTS);
    let limits = temp.write_file("platform-limits.md", BASE_LIMITS);
    let plan = temp.write_file("plan.md", PASSING_PLAN);

    let raw_bytes: &[u8] = &[0xFF, 0x1B, 0x07, 0xFE];
    let bad_plan = temp.path().join("bad-\x1b[31m-\u{200B}-plan.md");
    let bad_facts = temp.path().join("bad-\x1b[31m-\u{200B}-facts.md");
    let bad_limits = temp.path().join("bad-\x1b[31m-\u{200B}-limits.md");
    fs::write(&bad_plan, raw_bytes).expect("failed to write bad plan");
    fs::write(&bad_facts, raw_bytes).expect("failed to write bad facts");
    fs::write(&bad_limits, raw_bytes).expect("failed to write bad limits");

    for (f, p, l, label) in [
        (&bad_facts, &plan, &limits, "--facts"),
        (&facts, &bad_plan, &limits, "--plan"),
        (&facts, &plan, &bad_limits, "--limits"),
    ] {
        let output = run_check(f, p, l, true);
        assert_eq!(exit_code(&output), 2, "expected exit 2 for {label}");
        assert_no_raw_control_or_invisible(&output.stderr, label);
        let stderr = stderr_text(&output);
        assert!(stderr.contains("valid UTF-8"), "{label} stderr: {stderr}");
        assert!(stderr.contains("<U+001B>"), "{label} stderr: {stderr}");
        assert!(stderr.contains("<U+200B>"), "{label} stderr: {stderr}");
    }
}
