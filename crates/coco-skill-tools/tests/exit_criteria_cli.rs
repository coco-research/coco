//! End-to-end CLI tests for `coco-skill-tools lint-exit-criteria`.
#![forbid(unsafe_code)]

use std::collections::BTreeMap;
use std::fs;
use std::path::{Path, PathBuf};
use std::process::{Command, Output};
use std::sync::atomic::{AtomicU64, Ordering};

use coco_core::json::{parse_json, JsonValue, MAX_CLI_JSON_BYTES};
use coco_skill_tools::run_budget::sha256_hex;

const BIN_PATH: &str = env!("CARGO_BIN_EXE_coco-skill-tools");
const NEEDS_INPUT_PROMPT: &str = "[NEEDS INPUT: what is this agent's task?]";

static TEMP_DIR_COUNTER: AtomicU64 = AtomicU64::new(0);

struct TempDirGuard {
    path: PathBuf,
}

impl TempDirGuard {
    fn new(label: &str) -> Self {
        let sequence = TEMP_DIR_COUNTER.fetch_add(1, Ordering::Relaxed);
        let path = std::env::temp_dir().join(format!(
            "coco-exit-criteria-test-{label}-{}-{sequence}",
            std::process::id()
        ));
        let _ = fs::remove_dir_all(&path);
        fs::create_dir_all(&path).expect("failed to create temporary test directory");
        Self { path }
    }

    fn path(&self) -> &Path {
        &self.path
    }

    fn write_file(&self, relative_path: &str, contents: &str) -> PathBuf {
        self.write_bytes(relative_path, contents.as_bytes())
    }

    fn write_bytes(&self, relative_path: &str, contents: &[u8]) -> PathBuf {
        let full_path = self.path.join(relative_path);
        if let Some(parent) = full_path.parent() {
            fs::create_dir_all(parent).expect("failed to create parent directory");
        }
        fs::write(&full_path, contents).expect("failed to write fixture file");
        full_path
    }
}

impl Drop for TempDirGuard {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.path);
    }
}

fn run_cli(args: &[&str]) -> Output {
    Command::new(BIN_PATH)
        .args(args)
        .output()
        .expect("failed to run coco-skill-tools")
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

fn file_digest(path: &Path) -> String {
    let bytes = fs::read(path).expect("failed to read file for digest");
    sha256_hex(&bytes)
}

fn index_files_by_path(
    root: &BTreeMap<String, JsonValue>,
) -> BTreeMap<String, &BTreeMap<String, JsonValue>> {
    let items = root["files"].as_array().expect("files must be an array");
    let mut map = BTreeMap::new();
    for item in items {
        let obj = item.as_object().expect("file entry must be an object");
        let path = obj["path"].as_str().expect("path must be a string");
        map.insert(path.to_owned(), obj);
    }
    map
}

fn write_four_agent_fixtures(temp: &TempDirGuard) -> Vec<(String, PathBuf)> {
    let fixtures = [
        (
            "agent-a.md",
            "\
# Reviewer agent
Review pull request diffs in src/.

## Done when
- Output is good and thorough
- Code is clean
",
        ),
        (
            "agent-b.md",
            "\
# Verification agent
Verify workspace test outputs.

## Done when
- `cargo test` exits 0 with 0 failures
- writes summary to docs/report.md
- all 5 fixture cases match expected JSON
- 0 compiler warnings on stderr
",
        ),
        ("agent-c.md", "Audit SQL migrations in db/migrations/.\n"),
        ("agent-d.md", "You are a helpful assistant.\n"),
    ];

    fixtures
        .into_iter()
        .map(|(name, body)| (name.to_owned(), temp.write_file(name, body)))
        .collect()
}

#[test]
fn four_agent_directory_run_is_read_only_and_reports_expected_outcomes() {
    let temp = TempDirGuard::new("four-agents");
    let fixtures = write_four_agent_fixtures(&temp);

    let before_digests: Vec<(String, String)> = fixtures
        .iter()
        .map(|(name, path)| (name.clone(), file_digest(path)))
        .collect();

    let target = temp.path().to_str().expect("temp path must be UTF-8");
    let text_output = run_cli(&["lint-exit-criteria", target]);
    assert_eq!(
        exit_code(&text_output),
        1,
        "stderr: {}",
        stderr_text(&text_output)
    );
    let text_stdout = stdout_text(&text_output);
    assert!(
        text_stdout.contains("agent-a.md: FAIL"),
        "stdout: {text_stdout}"
    );
    assert!(
        text_stdout.contains("checkable: 0"),
        "stdout: {text_stdout}"
    );
    assert!(text_stdout.contains("vague: 2"), "stdout: {text_stdout}");
    assert!(text_stdout.contains("good"), "stdout: {text_stdout}");
    assert!(text_stdout.contains("thorough"), "stdout: {text_stdout}");
    assert!(
        text_stdout.contains("agent-b.md: PASS"),
        "stdout: {text_stdout}"
    );
    assert!(
        text_stdout.contains("checkable: 4"),
        "stdout: {text_stdout}"
    );
    assert!(
        text_stdout.contains("agent-c.md: FAIL"),
        "stdout: {text_stdout}"
    );
    assert!(text_stdout.contains("Done when"), "stdout: {text_stdout}");
    assert!(
        text_stdout.contains("agent-d.md: FAIL"),
        "stdout: {text_stdout}"
    );
    assert!(
        text_stdout.contains(NEEDS_INPUT_PROMPT),
        "stdout: {text_stdout}"
    );

    let json_output = run_cli(&["lint-exit-criteria", target, "--json"]);
    assert_eq!(
        exit_code(&json_output),
        1,
        "stderr: {}",
        stderr_text(&json_output)
    );
    let json_bytes = json_output.stdout.as_slice();
    assert!(
        json_bytes.len() <= MAX_CLI_JSON_BYTES,
        "JSON stdout exceeded MAX_CLI_JSON_BYTES: {}",
        json_bytes.len()
    );
    let parsed = parse_json(json_bytes, MAX_CLI_JSON_BYTES).expect("JSON output must parse");
    let root = parsed.as_object().expect("JSON root must be an object");
    assert_eq!(root["passed"].as_bool(), Some(false));
    assert_eq!(root["total_files"].as_u64(), Some(4));
    assert_eq!(root["passed_files"].as_u64(), Some(1));
    assert_eq!(root["failed_files"].as_u64(), Some(3));
    assert_eq!(root["truncated"].as_bool(), Some(false));

    let by_path = index_files_by_path(root);
    assert_eq!(by_path.len(), 4);

    let agent_a = by_path["agent-a.md"];
    assert_eq!(agent_a["status"].as_str(), Some("FAIL"));
    assert_eq!(agent_a["has_done_when"].as_bool(), Some(true));
    assert_eq!(agent_a["needs_input"].as_bool(), Some(false));
    assert_eq!(agent_a["criteria_count"].as_u64(), Some(2));
    assert_eq!(agent_a["checkable_count"].as_u64(), Some(0));
    assert_eq!(agent_a["vague_count"].as_u64(), Some(2));
    let a_terms: Vec<&str> = agent_a["vague_terms"]
        .as_array()
        .expect("vague_terms must be an array")
        .iter()
        .map(|item| item.as_str().expect("term must be a string"))
        .collect();
    assert_eq!(a_terms, vec!["good", "thorough"]);

    let agent_b = by_path["agent-b.md"];
    assert_eq!(agent_b["status"].as_str(), Some("PASS"));
    assert_eq!(agent_b["has_done_when"].as_bool(), Some(true));
    assert_eq!(agent_b["needs_input"].as_bool(), Some(false));
    assert_eq!(agent_b["criteria_count"].as_u64(), Some(4));
    assert_eq!(agent_b["checkable_count"].as_u64(), Some(4));
    assert_eq!(agent_b["vague_count"].as_u64(), Some(0));

    let agent_c = by_path["agent-c.md"];
    assert_eq!(agent_c["status"].as_str(), Some("FAIL"));
    assert_eq!(agent_c["has_done_when"].as_bool(), Some(false));
    assert_eq!(agent_c["needs_input"].as_bool(), Some(false));
    let c_reasons = agent_c["reasons"]
        .as_array()
        .expect("reasons must be an array");
    assert!(
        c_reasons
            .iter()
            .filter_map(JsonValue::as_str)
            .any(|reason| reason.contains("Done when")),
        "expected missing Done when reason, got: {c_reasons:?}"
    );

    let agent_d = by_path["agent-d.md"];
    assert_eq!(agent_d["status"].as_str(), Some("FAIL"));
    assert_eq!(agent_d["needs_input"].as_bool(), Some(true));
    assert_eq!(agent_d["message"].as_str(), Some(NEEDS_INPUT_PROMPT));
    assert_eq!(agent_d["criteria_count"].as_u64(), Some(0));
    assert_eq!(agent_d["checkable_count"].as_u64(), Some(0));
    assert_eq!(agent_d["vague_count"].as_u64(), Some(0));

    let after_digests: Vec<(String, String)> = fixtures
        .iter()
        .map(|(name, path)| (name.clone(), file_digest(path)))
        .collect();
    assert_eq!(
        before_digests, after_digests,
        "linter must be strictly read-only"
    );

    let fixed_copy = temp.write_file(
        "agent-a-fixed.md",
        "\
# Reviewer agent
Review pull request diffs in src/.

## Done when
- `cargo clippy --all-targets` exits 0
- findings written to docs/review.md
- 0 compiler warnings on stderr
",
    );
    let fixed_target = fixed_copy.to_str().expect("fixed path must be UTF-8");
    let fixed_output = run_cli(&["lint-exit-criteria", fixed_target]);
    assert_eq!(
        exit_code(&fixed_output),
        0,
        "stdout: {}\nstderr: {}",
        stdout_text(&fixed_output),
        stderr_text(&fixed_output)
    );
    assert!(stdout_text(&fixed_output).contains("PASS"));
}

#[test]
fn help_exits_zero_and_invalid_inputs_exit_two() {
    let help = run_cli(&["lint-exit-criteria", "--help"]);
    assert_eq!(exit_code(&help), 0);
    assert!(stdout_text(&help).contains("lint-exit-criteria"));

    let empty_dir = TempDirGuard::new("empty-dir");
    let empty_target = empty_dir
        .path()
        .to_str()
        .expect("empty dir path must be UTF-8");
    let missing_path = empty_dir.path().join("does-not-exist.md");
    let missing_target = missing_path.to_str().expect("missing path must be UTF-8");
    let non_md_file = empty_dir.write_file("notes.txt", "plain text");
    let non_md_target = non_md_file.to_str().expect("non-md path must be UTF-8");

    for bad_args in [
        &["lint-exit-criteria"][..],
        &["lint-exit-criteria", "--unknown"][..],
        &["lint-exit-criteria", "a.md", "b.md"][..],
        &["lint-exit-criteria", missing_target][..],
        &["lint-exit-criteria", empty_target][..],
        &["lint-exit-criteria", non_md_target][..],
    ] {
        let output = run_cli(bad_args);
        assert_eq!(
            exit_code(&output),
            2,
            "expected exit 2 for {bad_args:?}, got stdout: {}, stderr: {}",
            stdout_text(&output),
            stderr_text(&output)
        );
        assert!(!stderr_text(&output).is_empty());
    }
}

#[test]
fn frontmatter_and_word_boundary_cases_work_via_cli() {
    let temp = TempDirGuard::new("frontmatter-boundary");
    let valid_path = temp.write_file(
        "reviewer.md",
        "\
---
name: reviewer
---
Check changes in src/lib.rs.

## Done when
- goodbye banner prints from src/banner.rs
- `cargo test` exits 0 with 0 failures
- appropriateness note saved to docs/notes.md
",
    );
    let generic_path = temp.write_file(
        "generic.md",
        "\
---
name: assistant
---
You are a helpful assistant.
",
    );
    let hyphen_path = temp.write_file(
        "hyphen.md",
        "\
# Writer
Draft documentation.

## Done when
- produces high-quality output in docs/guide.md
- `cargo test` exits 0
- 0 warnings reported
",
    );

    let valid_out = run_cli(&["lint-exit-criteria", valid_path.to_str().unwrap(), "--json"]);
    assert_eq!(
        exit_code(&valid_out),
        0,
        "stdout: {}\nstderr: {}",
        stdout_text(&valid_out),
        stderr_text(&valid_out)
    );

    let generic_out = run_cli(&[
        "lint-exit-criteria",
        generic_path.to_str().unwrap(),
        "--json",
    ]);
    assert_eq!(exit_code(&generic_out), 1);
    let generic_json = parse_json(&generic_out.stdout, MAX_CLI_JSON_BYTES).unwrap();
    let generic_root = generic_json.as_object().unwrap();
    let generic_file = generic_root["files"].as_array().unwrap()[0]
        .as_object()
        .unwrap();
    assert_eq!(generic_file["needs_input"].as_bool(), Some(true));
    assert_eq!(generic_file["message"].as_str(), Some(NEEDS_INPUT_PROMPT));

    let hyphen_out = run_cli(&[
        "lint-exit-criteria",
        hyphen_path.to_str().unwrap(),
        "--json",
    ]);
    assert_eq!(exit_code(&hyphen_out), 1);
    let hyphen_json = parse_json(&hyphen_out.stdout, MAX_CLI_JSON_BYTES).unwrap();
    let hyphen_root = hyphen_json.as_object().unwrap();
    let hyphen_file = hyphen_root["files"].as_array().unwrap()[0]
        .as_object()
        .unwrap();
    assert_eq!(hyphen_file["vague_count"].as_u64(), Some(1));
    assert_eq!(
        hyphen_file["vague_terms"].as_array().unwrap()[0].as_str(),
        Some("high-quality")
    );
}

#[cfg(unix)]
#[test]
fn symlink_file_and_symlink_inside_directory_exit_two() {
    use std::os::unix::fs::symlink;

    let temp = TempDirGuard::new("symlinks");
    let real_file = temp.write_file(
        "real.md",
        "\
# Agent
Run checks.

## Done when
- `cargo test` exits 0
- writes report.md
- 0 warnings
",
    );
    let symlink_file = temp.path().join("linked.md");
    symlink(&real_file, &symlink_file).expect("failed to create symlink file");

    let file_output = run_cli(&["lint-exit-criteria", symlink_file.to_str().unwrap()]);
    assert_eq!(exit_code(&file_output), 2);
    assert!(stderr_text(&file_output)
        .to_ascii_lowercase()
        .contains("symlink"));

    let dir_with_symlink = TempDirGuard::new("dir-with-symlink");
    dir_with_symlink.write_file("valid.md", "Audit SQL migrations in db/migrations/.\n");
    symlink(&real_file, dir_with_symlink.path().join("escape.md"))
        .expect("failed to create symlink inside directory");

    let dir_output = run_cli(&[
        "lint-exit-criteria",
        dir_with_symlink.path().to_str().unwrap(),
    ]);
    assert_eq!(exit_code(&dir_output), 2);
    assert!(stderr_text(&dir_output)
        .to_ascii_lowercase()
        .contains("symlink"));

    let dir_with_symlink_dir = TempDirGuard::new("dir-with-symlink-dir");
    let outside_dir = TempDirGuard::new("outside-dir");
    outside_dir.write_file("hidden.md", "Audit SQL migrations in db/migrations/.\n");
    symlink(
        outside_dir.path(),
        dir_with_symlink_dir.path().join("linked-sub"),
    )
    .expect("failed to create symlink subdirectory");

    let sub_dir_output = run_cli(&[
        "lint-exit-criteria",
        dir_with_symlink_dir.path().to_str().unwrap(),
    ]);
    assert_eq!(exit_code(&sub_dir_output), 2);
    assert!(stderr_text(&sub_dir_output)
        .to_ascii_lowercase()
        .contains("symlink"));
}

#[cfg(unix)]
#[test]
fn control_characters_and_invisible_unicode_in_filename_are_escaped() {
    let temp = TempDirGuard::new("escaped-filenames");
    let control_name = "a\x1b[31m\nb.md";
    let invisible_name = "c\u{200B}\u{202E}d.md";
    temp.write_file(control_name, "Audit SQL migrations in db/migrations/.\n");
    temp.write_file(invisible_name, "You are a helpful assistant.\n");

    let target = temp.path().to_str().expect("temp path must be UTF-8");
    let expected_control = "a<U+001B>[31m<U+000A>b.md";
    let expected_invisible = "c<U+200B><U+202E>d.md";

    let text_output = run_cli(&["lint-exit-criteria", target]);
    assert_eq!(
        exit_code(&text_output),
        1,
        "stderr: {}",
        stderr_text(&text_output)
    );
    assert!(
        !text_output.stdout.contains(&0x1Bu8),
        "raw ESC byte leaked in text stdout: {:?}",
        text_output.stdout
    );
    let text_stdout = stdout_text(&text_output);
    assert!(
        !text_stdout.contains('\u{200B}') && !text_stdout.contains('\u{202E}'),
        "raw invisible Unicode leaked in text stdout: {text_stdout:?}"
    );
    assert_eq!(
        text_stdout.lines().count(),
        3,
        "unexpected extra lines in text stdout: {text_stdout:?}"
    );
    assert!(
        text_stdout.contains(&format!("{expected_control}: FAIL")),
        "stdout: {text_stdout}"
    );
    assert!(
        text_stdout.contains(&format!("{expected_invisible}: FAIL")),
        "stdout: {text_stdout}"
    );

    let json_output = run_cli(&["lint-exit-criteria", target, "--json"]);
    assert_eq!(
        exit_code(&json_output),
        1,
        "stderr: {}",
        stderr_text(&json_output)
    );
    assert!(
        !json_output.stdout.contains(&0x1Bu8),
        "raw ESC byte leaked in JSON stdout: {:?}",
        json_output.stdout
    );
    let json_stdout = stdout_text(&json_output);
    assert!(
        !json_stdout.contains('\u{200B}') && !json_stdout.contains('\u{202E}'),
        "raw invisible Unicode leaked in JSON stdout: {json_stdout:?}"
    );
    assert!(
        json_stdout.contains(expected_control),
        "expected escaped control filename in JSON stdout: {json_stdout}"
    );
    assert!(
        json_stdout.contains(expected_invisible),
        "expected escaped invisible filename in JSON stdout: {json_stdout}"
    );

    let parsed = parse_json(&json_output.stdout, MAX_CLI_JSON_BYTES)
        .expect("JSON output with escaped filenames must parse");
    let root = parsed.as_object().expect("JSON root must be an object");
    let by_path = index_files_by_path(root);
    assert!(
        by_path.contains_key(expected_control),
        "missing {expected_control} in {by_path:?}"
    );
    assert!(
        by_path.contains_key(expected_invisible),
        "missing {expected_invisible} in {by_path:?}"
    );
}

#[test]
fn invisible_and_tag_unicode_cannot_bypass_vague_word_detection() {
    let temp = TempDirGuard::new("invisible-vague-bypass");
    let file_path = temp.write_file(
        "bypass.md",
        "\
# Release agent
Check release readiness.

## Done when
- `cargo test` exits 0 and looks g\u{200B}ood
- `cargo clippy` exits 0 after tho\u{E0041}rough review
- writes report to docs/release.md
- 0 compiler warnings on stderr
",
    );

    let target = file_path.to_str().expect("fixture path must be UTF-8");
    let text_output = run_cli(&["lint-exit-criteria", target]);
    assert_eq!(
        exit_code(&text_output),
        1,
        "stdout: {}\nstderr: {}",
        stdout_text(&text_output),
        stderr_text(&text_output)
    );
    let text_stdout = stdout_text(&text_output);
    let text_stderr = stderr_text(&text_output);
    assert!(
        !text_stdout.contains('\u{200B}') && !text_stdout.contains('\u{E0041}'),
        "raw invisible Unicode leaked in text stdout: {text_stdout:?}"
    );
    assert!(
        !text_stderr.contains('\u{200B}') && !text_stderr.contains('\u{E0041}'),
        "raw invisible Unicode leaked in text stderr: {text_stderr:?}"
    );
    assert!(text_stdout.contains("FAIL"), "stdout: {text_stdout}");
    assert!(text_stdout.contains("good"), "stdout: {text_stdout}");
    assert!(text_stdout.contains("thorough"), "stdout: {text_stdout}");
    assert!(
        text_stdout.contains("hidden invisible or bidi Unicode"),
        "stdout: {text_stdout}"
    );

    let json_output = run_cli(&["lint-exit-criteria", target, "--json"]);
    assert_eq!(
        exit_code(&json_output),
        1,
        "stdout: {}\nstderr: {}",
        stdout_text(&json_output),
        stderr_text(&json_output)
    );
    let json_stdout = stdout_text(&json_output);
    assert!(
        !json_stdout.contains('\u{200B}') && !json_stdout.contains('\u{E0041}'),
        "raw invisible Unicode leaked in JSON stdout: {json_stdout:?}"
    );
    let parsed =
        parse_json(&json_output.stdout, MAX_CLI_JSON_BYTES).expect("JSON output must parse");
    let root = parsed.as_object().expect("JSON root must be an object");
    let file = root["files"].as_array().expect("files must be an array")[0]
        .as_object()
        .expect("file entry must be an object");
    assert_eq!(file["status"].as_str(), Some("FAIL"));
    assert_eq!(file["vague_count"].as_u64(), Some(2));
    assert_eq!(file["checkable_count"].as_u64(), Some(2));
    let terms: Vec<&str> = file["vague_terms"]
        .as_array()
        .expect("vague_terms must be an array")
        .iter()
        .map(|item| item.as_str().expect("term must be a string"))
        .collect();
    assert_eq!(terms, vec!["good", "thorough"]);
    let reasons: Vec<&str> = file["reasons"]
        .as_array()
        .expect("reasons must be an array")
        .iter()
        .map(|item| item.as_str().expect("reason must be a string"))
        .collect();
    assert!(
        reasons
            .iter()
            .any(|reason| reason.contains("hidden invisible or bidi Unicode")),
        "expected hidden invisible Unicode reason, got: {reasons:?}"
    );
}

#[test]
fn invalid_utf8_file_fails_individually_without_aborting_directory() {
    let temp = TempDirGuard::new("bad-utf8-dir");
    temp.write_file(
        "good_agent.md",
        "\
# Good agent
Verify workspace checks.

## Done when
- `cargo test` exits 0
- writes summary to docs/report.md
- 0 compiler warnings on stderr
",
    );
    temp.write_bytes(
        "bad_utf8.md",
        b"# Bad agent\nCheck output.\n\n## Done when\n- \xFF output is good\n- `cargo test` exits 0\n- writes docs/out.md\n- 0 warnings\n",
    );

    let target = temp.path().to_str().expect("temp path must be UTF-8");
    let text_output = run_cli(&["lint-exit-criteria", target]);
    assert_eq!(
        exit_code(&text_output),
        1,
        "stdout: {}\nstderr: {}",
        stdout_text(&text_output),
        stderr_text(&text_output)
    );
    assert!(
        stderr_text(&text_output).is_empty(),
        "stderr must be empty: {}",
        stderr_text(&text_output)
    );
    let text_stdout = stdout_text(&text_output);
    assert!(
        text_stdout.contains("good_agent.md: PASS"),
        "stdout: {text_stdout}"
    );
    assert!(
        text_stdout.contains("bad_utf8.md: FAIL"),
        "stdout: {text_stdout}"
    );
    assert!(
        text_stdout.contains("not valid UTF-8"),
        "stdout: {text_stdout}"
    );
    assert!(text_stdout.contains("good"), "stdout: {text_stdout}");

    let json_output = run_cli(&["lint-exit-criteria", target, "--json"]);
    assert_eq!(
        exit_code(&json_output),
        1,
        "stdout: {}\nstderr: {}",
        stdout_text(&json_output),
        stderr_text(&json_output)
    );
    assert!(
        stderr_text(&json_output).is_empty(),
        "stderr must be empty: {}",
        stderr_text(&json_output)
    );
    let parsed =
        parse_json(&json_output.stdout, MAX_CLI_JSON_BYTES).expect("JSON output must parse");
    let root = parsed.as_object().expect("JSON root must be an object");
    assert_eq!(root["passed"].as_bool(), Some(false));
    assert_eq!(root["total_files"].as_u64(), Some(2));
    assert_eq!(root["passed_files"].as_u64(), Some(1));
    assert_eq!(root["failed_files"].as_u64(), Some(1));

    let by_path = index_files_by_path(root);
    assert_eq!(by_path["good_agent.md"]["status"].as_str(), Some("PASS"));

    let bad = by_path["bad_utf8.md"];
    assert_eq!(bad["status"].as_str(), Some("FAIL"));
    assert_eq!(bad["vague_count"].as_u64(), Some(1));
    let bad_terms: Vec<&str> = bad["vague_terms"]
        .as_array()
        .expect("vague_terms must be an array")
        .iter()
        .map(|item| item.as_str().expect("term must be a string"))
        .collect();
    assert_eq!(bad_terms, vec!["good"]);
    let bad_reasons: Vec<&str> = bad["reasons"]
        .as_array()
        .expect("reasons must be an array")
        .iter()
        .map(|item| item.as_str().expect("reason must be a string"))
        .collect();
    assert!(
        bad_reasons
            .iter()
            .any(|reason| reason.contains("not valid UTF-8")),
        "expected invalid UTF-8 reason, got: {bad_reasons:?}"
    );
}
