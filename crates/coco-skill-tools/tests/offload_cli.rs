//! End-to-end CLI tests for `coco-skill-tools run` and `coco-skill-tools out`.
#![forbid(unsafe_code)]

use std::fs::{self, File};
use std::io::{BufWriter, Write};
use std::path::{Path, PathBuf};
use std::process::{Command, Output};
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::{Duration, Instant};

const BIN_PATH: &str = env!("CARGO_BIN_EXE_coco-skill-tools");
const HEADER_PREFIX: &str = "# coco-skill-tools:run-log v1 id=";

static TEMP_DIR_COUNTER: AtomicU64 = AtomicU64::new(0);

struct TempDirGuard {
    path: PathBuf,
}

impl TempDirGuard {
    fn new(label: &str) -> Self {
        let sequence = TEMP_DIR_COUNTER.fetch_add(1, Ordering::Relaxed);
        let path = std::env::temp_dir().join(format!(
            "coco-offload-test-{label}-{}-{sequence}",
            std::process::id()
        ));
        let _ = fs::remove_dir_all(&path);
        fs::create_dir_all(&path).expect("failed to create temporary test directory");
        Self { path }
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

fn exit_code(output: &Output) -> i32 {
    output.status.code().expect("process exited via signal")
}

fn stdout_text(output: &Output) -> String {
    String::from_utf8_lossy(&output.stdout).into_owned()
}

fn stderr_text(output: &Output) -> String {
    String::from_utf8_lossy(&output.stderr).into_owned()
}

fn parse_metric<'a>(summary: &'a str, key: &str) -> &'a str {
    let prefix = format!("{key}: ");
    summary
        .lines()
        .find_map(|line| line.strip_prefix(&prefix))
        .unwrap_or_else(|| panic!("missing '{key}: ' line in summary:\n{summary}"))
}

#[cfg(unix)]
fn noisy_5000_line_expected_bytes() -> u64 {
    let mut total = 0u64;
    for index in 1..=5000u64 {
        let line = if matches!(index, 1234 | 3456 | 4999) {
            format!("line {index} ERROR code=E17\n")
        } else {
            format!("line {index} normal output payload ok\n")
        };
        total += line.len() as u64;
    }
    total
}

#[test]
fn help_exits_zero_for_run_and_out() {
    let run_help = Command::new(BIN_PATH)
        .args(["run", "--help"])
        .output()
        .expect("failed to run `run --help`");
    assert_eq!(exit_code(&run_help), 0);
    assert!(stdout_text(&run_help).contains("--out-dir"));
    assert!(stdout_text(&run_help).contains("--summary-lines"));
    assert!(stdout_text(&run_help).contains(".gitignore"));
    assert!(stdout_text(&run_help).contains("*"));

    let out_help = Command::new(BIN_PATH)
        .args(["out", "--help"])
        .output()
        .expect("failed to run `out --help`");
    assert_eq!(exit_code(&out_help), 0);
    assert!(stdout_text(&out_help).contains("grep"));
    assert!(stdout_text(&out_help).contains("lines"));
    assert!(stdout_text(&out_help).contains("list"));
    assert!(stdout_text(&out_help).contains("clean"));
    assert!(stdout_text(&out_help).contains("200"));
    assert!(stdout_text(&out_help).contains("64"));
}

#[cfg(unix)]
#[test]
fn run_captures_5000_lines_preserves_exit_code_and_supports_grep_and_lines() {
    let temp = TempDirGuard::new("noisy-5000");
    let out_dir = temp.path().join("captured-out");
    let script = concat!(
        "awk 'BEGIN { ",
        "for (i = 1; i <= 5000; i++) { ",
        "if (i == 1234 || i == 3456 || i == 4999) { ",
        "printf \"line %d ERROR code=E17\\n\", i ",
        "} else { ",
        "printf \"line %d normal output payload ok\\n\", i ",
        "} } exit 3 }'"
    );

    let run_output = Command::new(BIN_PATH)
        .arg("run")
        .arg("--out-dir")
        .arg(&out_dir)
        .args(["--", "sh", "-c", script])
        .output()
        .expect("failed to execute run subcommand");

    assert_eq!(
        exit_code(&run_output),
        3,
        "stderr: {}",
        stderr_text(&run_output)
    );

    let summary = stdout_text(&run_output);
    let summary_lines: Vec<&str> = summary.lines().collect();
    assert!(
        summary_lines.len() <= 60,
        "summary exceeded 60 lines ({}):\n{summary}",
        summary_lines.len()
    );

    let expected_total_bytes = noisy_5000_line_expected_bytes();
    let run_id = parse_metric(&summary, "id");
    let exit_metric: u8 = parse_metric(&summary, "exit_code")
        .parse()
        .expect("exit_code must be u8");
    let total_lines: u64 = parse_metric(&summary, "total_lines")
        .parse()
        .expect("total_lines must be u64");
    let total_bytes: u64 = parse_metric(&summary, "total_bytes")
        .parse()
        .expect("total_bytes must be u64");
    let printed_bytes: u64 = parse_metric(&summary, "printed_bytes")
        .parse()
        .expect("printed_bytes must be u64");
    let error_count: u64 = parse_metric(&summary, "error_fail_warn_count")
        .parse()
        .expect("error_fail_warn_count must be u64");

    assert_eq!(exit_metric, 3);
    assert_eq!(total_lines, 5000);
    assert_eq!(total_bytes, expected_total_bytes);
    assert_eq!(printed_bytes, run_output.stdout.len() as u64);
    assert!(printed_bytes < total_bytes);
    assert_eq!(error_count, 3);
    assert!(summary.contains("line 1 normal output payload ok"));
    assert!(summary.contains("line 5000 normal output payload ok"));
    assert!(summary.contains("omitted"));

    use std::os::unix::fs::PermissionsExt;
    let mode = fs::symlink_metadata(&out_dir)
        .expect("out-dir must exist")
        .permissions()
        .mode();
    assert_eq!(mode & 0o777, 0o700, "expected out-dir mode 0700");

    let grep_output = Command::new(BIN_PATH)
        .arg("out")
        .arg("--out-dir")
        .arg(&out_dir)
        .args(["grep", run_id, "ERROR code=E17"])
        .output()
        .expect("failed to execute out grep");
    assert_eq!(exit_code(&grep_output), 0);
    let grep_stdout = stdout_text(&grep_output);
    let grep_lines: Vec<&str> = grep_stdout.lines().collect();
    assert_eq!(
        grep_lines,
        vec![
            "1234: line 1234 ERROR code=E17",
            "3456: line 3456 ERROR code=E17",
            "4999: line 4999 ERROR code=E17",
        ]
    );

    let slice_output = Command::new(BIN_PATH)
        .arg("out")
        .arg("--out-dir")
        .arg(&out_dir)
        .args(["lines", run_id, "4998", "5000"])
        .output()
        .expect("failed to execute out lines");
    assert_eq!(exit_code(&slice_output), 0);
    let slice_stdout = stdout_text(&slice_output);
    let slice_lines: Vec<&str> = slice_stdout.lines().collect();
    assert_eq!(
        slice_lines,
        vec![
            "4998: line 4998 normal output payload ok",
            "4999: line 4999 ERROR code=E17",
            "5000: line 5000 normal output payload ok",
        ]
    );

    let list_output = Command::new(BIN_PATH)
        .arg("out")
        .arg("--out-dir")
        .arg(&out_dir)
        .arg("list")
        .output()
        .expect("failed to execute out list");
    assert_eq!(exit_code(&list_output), 0);
    assert!(stdout_text(&list_output).contains(run_id));
}

#[cfg(unix)]
#[test]
fn run_captures_large_stdout_and_stderr_without_deadlock() {
    let temp = TempDirGuard::new("large-dual-stream");
    let out_dir = temp.path().join("out");
    let script = concat!(
        "awk 'BEGIN { ",
        "for (i = 1; i <= 4000; i++) { ",
        "printf \"stdout-line-%04d-%060d\\n\", i, i; ",
        "printf \"stderr-warn-%04d-%060d\\n\", i, i > \"/dev/stderr\" ",
        "} }'"
    );

    let output = Command::new(BIN_PATH)
        .arg("run")
        .arg("--out-dir")
        .arg(&out_dir)
        .args(["--summary-lines", "25", "--", "sh", "-c", script])
        .output()
        .expect("failed to execute dual-stream run");

    assert_eq!(exit_code(&output), 0, "stderr: {}", stderr_text(&output));
    let summary = stdout_text(&output);
    assert!(summary.lines().count() <= 25);
    assert_eq!(parse_metric(&summary, "total_lines"), "8000");
    assert_eq!(parse_metric(&summary, "error_fail_warn_count"), "4000");
}

#[test]
fn out_clean_deletes_only_header_and_id_matched_logs_and_protects_all_others() {
    let temp = TempDirGuard::new("clean-survival");
    let out_dir = temp.path().join("out");
    fs::create_dir_all(&out_dir).expect("failed to create out dir");

    let victim_path = temp.path().join("victim.log");
    let victim_bytes = b"victim file must survive untouched\n";
    fs::write(&victim_path, victim_bytes).expect("failed to write victim file");

    let owned_one = out_dir.join("coco-run-owned-one.log");
    let owned_two = out_dir.join("coco-run-owned-two.log");
    fs::write(
        &owned_one,
        format!("{HEADER_PREFIX}owned-one\nfirst owned line\n"),
    )
    .expect("failed to write owned_one");
    fs::write(
        &owned_two,
        format!("{HEADER_PREFIX}owned-two\nsecond owned line\n"),
    )
    .expect("failed to write owned_two");

    let app_log = out_dir.join("app-server.log");
    let app_bytes = b"application server log line\n";
    fs::write(&app_log, app_bytes).expect("failed to write app-server.log");

    let notes_log = out_dir.join("notes.log");
    let notes_bytes = b"personal debugging notes\n";
    fs::write(&notes_log, notes_bytes).expect("failed to write notes.log");

    let headerless = out_dir.join("coco-run-foreign.log");
    let headerless_bytes = b"no header here at all\n";
    fs::write(&headerless, headerless_bytes).expect("failed to write headerless file");

    let mismatched = out_dir.join("coco-run-wrong-id.log");
    let mismatched_bytes = format!("{HEADER_PREFIX}other-id\nspoofed header\n");
    fs::write(&mismatched, &mismatched_bytes).expect("failed to write mismatched file");

    let extra_trailing = out_dir.join("coco-run-extra-text.log");
    let extra_trailing_bytes = format!("{HEADER_PREFIX}extra-text trailing\nspoofed\n");
    fs::write(&extra_trailing, &extra_trailing_bytes).expect("failed to write extra-text file");

    #[cfg(unix)]
    let link_path = {
        let link = out_dir.join("coco-run-link.log");
        std::os::unix::fs::symlink(Path::new("../victim.log"), &link)
            .expect("failed to create symlink");
        link
    };

    let list_output = Command::new(BIN_PATH)
        .arg("out")
        .arg("--out-dir")
        .arg(&out_dir)
        .arg("list")
        .output()
        .expect("failed to run out list");
    assert_eq!(exit_code(&list_output), 0);
    let listed = stdout_text(&list_output);
    assert!(listed.contains("owned-one"));
    assert!(listed.contains("owned-two"));
    assert!(!listed.contains("foreign"));
    assert!(!listed.contains("wrong-id"));
    assert!(!listed.contains("extra-text"));
    assert!(!listed.contains("link"));

    let clean_output = Command::new(BIN_PATH)
        .arg("out")
        .arg("--out-dir")
        .arg(&out_dir)
        .arg("clean")
        .output()
        .expect("failed to run out clean");
    assert_eq!(exit_code(&clean_output), 0);

    assert!(!owned_one.exists(), "owned_one should be removed");
    assert!(!owned_two.exists(), "owned_two should be removed");
    assert_eq!(fs::read(&app_log).unwrap(), app_bytes);
    assert_eq!(fs::read(&notes_log).unwrap(), notes_bytes);
    assert_eq!(fs::read(&headerless).unwrap(), headerless_bytes);
    assert_eq!(fs::read(&mismatched).unwrap(), mismatched_bytes.as_bytes());
    assert_eq!(
        fs::read(&extra_trailing).unwrap(),
        extra_trailing_bytes.as_bytes()
    );
    assert_eq!(fs::read(&victim_path).unwrap(), victim_bytes);
    #[cfg(unix)]
    assert!(
        fs::symlink_metadata(&link_path)
            .expect("symlink entry should remain")
            .file_type()
            .is_symlink(),
        "symlink must not be deleted"
    );
}

#[test]
fn out_negative_cases_fail_closed_without_panic() {
    let temp = TempDirGuard::new("negative");
    let out_dir = temp.path().join("out");
    fs::create_dir_all(&out_dir).expect("failed to create out dir");

    let valid_id = "sample-1";
    fs::write(
        out_dir.join("coco-run-sample-1.log"),
        format!("{HEADER_PREFIX}{valid_id}\nalpha\nbeta\ngamma\n"),
    )
    .expect("failed to write sample log");

    let missing = Command::new(BIN_PATH)
        .arg("out")
        .arg("--out-dir")
        .arg(&out_dir)
        .args(["grep", "nonexistent", "x"])
        .output()
        .expect("failed to execute missing grep");
    assert_eq!(exit_code(&missing), 1);
    assert!(!stderr_text(&missing).contains("panicked"));

    let traversal = Command::new(BIN_PATH)
        .arg("out")
        .arg("--out-dir")
        .arg(&out_dir)
        .args(["grep", "../escape", "x"])
        .output()
        .expect("failed to execute traversal grep");
    assert_ne!(exit_code(&traversal), 0);
    assert!(!stderr_text(&traversal).contains("panicked"));

    let out_of_range = Command::new(BIN_PATH)
        .arg("out")
        .arg("--out-dir")
        .arg(&out_dir)
        .args(["lines", valid_id, "9999", "10010"])
        .output()
        .expect("failed to execute out-of-range lines");
    assert_eq!(exit_code(&out_of_range), 1);
    let range_stderr = stderr_text(&out_of_range);
    assert!(range_stderr.contains("9999"));
    assert!(range_stderr.contains("3"));

    for bad_range in [("0", "5"), ("10", "5")] {
        let bad = Command::new(BIN_PATH)
            .arg("out")
            .arg("--out-dir")
            .arg(&out_dir)
            .args(["lines", valid_id, bad_range.0, bad_range.1])
            .output()
            .expect("failed to execute invalid range lines");
        assert_ne!(exit_code(&bad), 0);
    }

    let missing_cmd = Command::new(BIN_PATH)
        .arg("run")
        .arg("--out-dir")
        .arg(&out_dir)
        .arg("--")
        .output()
        .expect("failed to execute missing command run");
    assert_eq!(exit_code(&missing_cmd), 2);

    for bad_lines in ["0", "61", "abc"] {
        let bad = Command::new(BIN_PATH)
            .arg("run")
            .arg("--out-dir")
            .arg(&out_dir)
            .args(["--summary-lines", bad_lines, "--", "echo", "hi"])
            .output()
            .expect("failed to execute invalid summary-lines run");
        assert_eq!(
            exit_code(&bad),
            2,
            "expected exit 2 for --summary-lines {bad_lines}"
        );
    }

    let clamped = Command::new(BIN_PATH)
        .arg("out")
        .arg("--out-dir")
        .arg(&out_dir)
        .args(["lines", valid_id, "2", "100"])
        .output()
        .expect("failed to execute clamped lines");
    assert_eq!(exit_code(&clamped), 0);
    assert_eq!(stdout_text(&clamped), "2: beta\n3: gamma\n");

    let no_match = Command::new(BIN_PATH)
        .arg("out")
        .arg("--out-dir")
        .arg(&out_dir)
        .args(["grep", valid_id, "DOES_NOT_EXIST"])
        .output()
        .expect("failed to execute zero-match grep");
    assert_eq!(exit_code(&no_match), 0);
    assert!(stdout_text(&no_match).is_empty());

    let absent_dir = temp.path().join("does-not-exist");
    let absent_list = Command::new(BIN_PATH)
        .arg("out")
        .arg("--out-dir")
        .arg(&absent_dir)
        .arg("list")
        .output()
        .expect("failed to execute list on missing out-dir");
    assert_eq!(exit_code(&absent_list), 0);
    assert!(stdout_text(&absent_list).is_empty());

    let absent_clean = Command::new(BIN_PATH)
        .arg("out")
        .arg("--out-dir")
        .arg(&absent_dir)
        .arg("clean")
        .output()
        .expect("failed to execute clean on missing out-dir");
    assert_eq!(exit_code(&absent_clean), 0);
}

#[cfg(unix)]
#[test]
fn symlinked_out_dir_is_refused_for_run_and_out() {
    let temp = TempDirGuard::new("symlink-out-dir");
    let real_dir = temp.path().join("real");
    fs::create_dir_all(&real_dir).expect("failed to create real dir");
    let symlink_dir = temp.path().join("link-out");
    std::os::unix::fs::symlink(&real_dir, &symlink_dir).expect("failed to create out-dir symlink");

    let run_output = Command::new(BIN_PATH)
        .arg("run")
        .arg("--out-dir")
        .arg(&symlink_dir)
        .args(["--", "sh", "-c", "echo hi"])
        .output()
        .expect("failed to execute run against symlinked out-dir");
    assert_eq!(exit_code(&run_output), 2);
    assert!(stderr_text(&run_output)
        .to_ascii_lowercase()
        .contains("symlink"));

    let clean_output = Command::new(BIN_PATH)
        .arg("out")
        .arg("--out-dir")
        .arg(&symlink_dir)
        .arg("clean")
        .output()
        .expect("failed to execute out clean against symlinked out-dir");
    assert_eq!(exit_code(&clean_output), 2);
    assert!(stderr_text(&clean_output)
        .to_ascii_lowercase()
        .contains("symlink"));

    assert!(fs::read_dir(&real_dir).unwrap().next().is_none());
}

#[cfg(unix)]
#[test]
fn argv0_aliases_dispatch_to_run_and_out() {
    let temp = TempDirGuard::new("argv0-alias");
    let out_dir = temp.path().join("out");
    let coco_run = temp.path().join("coco-run");
    let coco_out = temp.path().join("coco-out");
    std::os::unix::fs::symlink(BIN_PATH, &coco_run).expect("failed to symlink coco-run");
    std::os::unix::fs::symlink(BIN_PATH, &coco_out).expect("failed to symlink coco-out");

    let run_output = Command::new(&coco_run)
        .arg("--out-dir")
        .arg(&out_dir)
        .args(["--", "sh", "-c", "printf 'alias hello\\n'"])
        .output()
        .expect("failed to invoke coco-run alias");
    assert_eq!(
        exit_code(&run_output),
        0,
        "stderr: {}",
        stderr_text(&run_output)
    );
    let run_stdout = stdout_text(&run_output);
    let id = parse_metric(&run_stdout, "id");

    let list_output = Command::new(&coco_out)
        .arg("--out-dir")
        .arg(&out_dir)
        .arg("list")
        .output()
        .expect("failed to invoke coco-out alias");
    assert_eq!(exit_code(&list_output), 0);
    assert!(stdout_text(&list_output).contains(id));
}

#[cfg(unix)]
#[test]
fn run_handles_empty_output_and_unterminated_last_line_and_tight_summary_cap() {
    let temp = TempDirGuard::new("edge-outputs");
    let out_dir = temp.path().join("out");

    let empty = Command::new(BIN_PATH)
        .arg("run")
        .arg("--out-dir")
        .arg(&out_dir)
        .args(["--", "sh", "-c", "true"])
        .output()
        .expect("failed to run empty command");
    assert_eq!(exit_code(&empty), 0);
    let empty_summary = stdout_text(&empty);
    assert_eq!(parse_metric(&empty_summary, "total_lines"), "0");
    assert_eq!(parse_metric(&empty_summary, "total_bytes"), "0");
    assert_eq!(parse_metric(&empty_summary, "error_fail_warn_count"), "0");
    assert_eq!(
        parse_metric(&empty_summary, "printed_bytes"),
        empty.stdout.len().to_string()
    );

    let unterminated = Command::new(BIN_PATH)
        .arg("run")
        .arg("--out-dir")
        .arg(&out_dir)
        .args([
            "--summary-lines",
            "10",
            "--",
            "sh",
            "-c",
            "printf 'warn no trailing newline'",
        ])
        .output()
        .expect("failed to run unterminated command");
    assert_eq!(exit_code(&unterminated), 0);
    let unterminated_summary = stdout_text(&unterminated);
    assert!(unterminated_summary.lines().count() <= 10);
    assert_eq!(parse_metric(&unterminated_summary, "total_lines"), "1");
    assert_eq!(parse_metric(&unterminated_summary, "total_bytes"), "24");
    assert_eq!(
        parse_metric(&unterminated_summary, "error_fail_warn_count"),
        "1"
    );
    assert_eq!(
        parse_metric(&unterminated_summary, "printed_bytes"),
        unterminated.stdout.len().to_string()
    );
}

#[test]
fn run_creates_out_dir_gitignore_preventing_git_add_and_clean_preserves_it() {
    let temp = TempDirGuard::new("gitignore-repo");
    let repo_dir = temp.path();

    let init = Command::new("git")
        .args(["-c", "core.hooksPath=/dev/null", "init", "-q"])
        .current_dir(repo_dir)
        .output()
        .expect("failed to run git init");
    assert_eq!(exit_code(&init), 0, "stderr: {}", stderr_text(&init));

    fs::write(repo_dir.join("README.md"), "repo fixture\n").expect("failed to write README");

    let add_init = Command::new("git")
        .args(["-c", "core.hooksPath=/dev/null", "add", "README.md"])
        .current_dir(repo_dir)
        .output()
        .expect("failed to stage README");
    assert_eq!(exit_code(&add_init), 0);

    let commit_init = Command::new("git")
        .args([
            "-c",
            "core.hooksPath=/dev/null",
            "-c",
            "user.name=Test User",
            "-c",
            "user.email=test@example.com",
            "commit",
            "-q",
            "-m",
            "init",
        ])
        .current_dir(repo_dir)
        .output()
        .expect("failed to create initial commit");
    assert_eq!(
        exit_code(&commit_init),
        0,
        "stderr: {}",
        stderr_text(&commit_init)
    );

    let run_output = Command::new(BIN_PATH)
        .args(["run", "--", "echo", "SECRET_TOKEN_123"])
        .current_dir(repo_dir)
        .output()
        .expect("failed to execute run in git repo");
    assert_eq!(
        exit_code(&run_output),
        0,
        "stderr: {}",
        stderr_text(&run_output)
    );

    let out_dir = repo_dir.join(".coco/out");
    let gitignore_path = out_dir.join(".gitignore");
    assert_eq!(
        fs::read_to_string(&gitignore_path).expect("expected .coco/out/.gitignore"),
        "*\n"
    );

    let has_run_log = fs::read_dir(&out_dir)
        .expect("failed to read .coco/out")
        .filter_map(Result::ok)
        .any(|entry| {
            entry
                .file_name()
                .to_str()
                .is_some_and(|name| name.starts_with("coco-run-") && name.ends_with(".log"))
        });
    assert!(has_run_log, "expected a saved coco-run-*.log file");

    let add_all = Command::new("git")
        .args(["-c", "core.hooksPath=/dev/null", "add", "-A"])
        .current_dir(repo_dir)
        .output()
        .expect("failed to run git add -A");
    assert_eq!(exit_code(&add_all), 0, "stderr: {}", stderr_text(&add_all));

    let status = Command::new("git")
        .args(["-c", "core.hooksPath=/dev/null", "status", "--porcelain"])
        .current_dir(repo_dir)
        .output()
        .expect("failed to run git status");
    assert_eq!(exit_code(&status), 0);
    let status_text = stdout_text(&status);
    assert!(
        !status_text.contains(".coco/out/coco-run-"),
        "saved run log must not be staged or untracked:\n{status_text}"
    );
    assert!(
        status_text.trim().is_empty(),
        "expected clean git status after git add -A, got:\n{status_text}"
    );

    let list_output = Command::new(BIN_PATH)
        .args(["out", "list"])
        .current_dir(repo_dir)
        .output()
        .expect("failed to execute out list");
    assert_eq!(exit_code(&list_output), 0);
    assert!(!stdout_text(&list_output).contains(".gitignore"));

    let clean_output = Command::new(BIN_PATH)
        .args(["out", "clean"])
        .current_dir(repo_dir)
        .output()
        .expect("failed to execute out clean");
    assert_eq!(exit_code(&clean_output), 0);
    assert_eq!(
        fs::read_to_string(&gitignore_path).expect("out clean must keep .gitignore"),
        "*\n"
    );
}

#[test]
fn run_preserves_existing_gitignore_and_refuses_symlinked_gitignore() {
    let temp = TempDirGuard::new("gitignore-existing");
    let out_dir = temp.path().join("out");
    fs::create_dir_all(&out_dir).expect("failed to create out dir");
    let gitignore_path = out_dir.join(".gitignore");
    let custom_rules = "# custom rules\n*.keep\n";
    fs::write(&gitignore_path, custom_rules).expect("failed to write custom .gitignore");

    let run_output = Command::new(BIN_PATH)
        .arg("run")
        .arg("--out-dir")
        .arg(&out_dir)
        .args(["--", "echo", "hello"])
        .output()
        .expect("failed to run with existing .gitignore");
    assert_eq!(
        exit_code(&run_output),
        0,
        "stderr: {}",
        stderr_text(&run_output)
    );
    assert_eq!(
        fs::read_to_string(&gitignore_path).expect("failed to read .gitignore"),
        custom_rules
    );

    #[cfg(unix)]
    {
        let sym_out_dir = temp.path().join("sym-out");
        fs::create_dir_all(&sym_out_dir).expect("failed to create sym-out dir");
        let target_path = temp.path().join("target-gitignore");
        fs::write(&target_path, "keep\n").expect("failed to write target file");
        std::os::unix::fs::symlink(&target_path, sym_out_dir.join(".gitignore"))
            .expect("failed to symlink .gitignore");

        let refused = Command::new(BIN_PATH)
            .arg("run")
            .arg("--out-dir")
            .arg(&sym_out_dir)
            .args(["--", "echo", "blocked"])
            .output()
            .expect("failed to run with symlinked .gitignore");
        assert_eq!(exit_code(&refused), 2);
        assert!(stderr_text(&refused)
            .to_ascii_lowercase()
            .contains("symlink"));
        assert_eq!(
            fs::read_to_string(&target_path).expect("failed to read target file"),
            "keep\n"
        );
    }
}

#[cfg(unix)]
#[test]
fn run_does_not_hang_when_background_child_inherits_pipes() {
    let temp = TempDirGuard::new("bg-child-drain");
    let out_dir = temp.path().join("out");

    let started = Instant::now();
    let output = Command::new(BIN_PATH)
        .arg("run")
        .arg("--out-dir")
        .arg(&out_dir)
        .args(["--", "sh", "-c", "sleep 6 & echo started"])
        .output()
        .expect("failed to execute run with background child");
    let elapsed = started.elapsed();

    assert!(
        elapsed < Duration::from_millis(4500),
        "run waited too long for background child: {elapsed:?}"
    );
    assert_eq!(exit_code(&output), 0, "stderr: {}", stderr_text(&output));

    let summary = stdout_text(&output);
    assert!(
        summary.lines().count() <= 60,
        "summary exceeded 60 lines:\n{summary}"
    );
    assert!(
        summary.contains("started"),
        "summary missed child output:\n{summary}"
    );
    assert!(
        summary.contains(
            "a background program is still writing, output after this point is not saved"
        ),
        "summary missed background writer warning:\n{summary}"
    );
    assert_eq!(
        parse_metric(&summary, "printed_bytes"),
        output.stdout.len().to_string()
    );
}

#[test]
fn out_grep_and_lines_cap_output_to_200_lines_and_64_kib_with_remaining_count() {
    let temp = TempDirGuard::new("out-caps");
    let out_dir = temp.path().join("out");
    fs::create_dir_all(&out_dir).expect("failed to create out dir");

    let id = "big-200k";
    let log_path = out_dir.join(format!("coco-run-{id}.log"));
    {
        let file = File::create(&log_path).expect("failed to create 200k log");
        let mut writer = BufWriter::new(file);
        writeln!(writer, "{HEADER_PREFIX}{id}").expect("failed to write header");
        for index in 1..=200_000u64 {
            writeln!(writer, "line {index} payload example").expect("failed to write log line");
        }
        writer.flush().expect("failed to flush 200k log");
    }

    let grep_output = Command::new(BIN_PATH)
        .arg("out")
        .arg("--out-dir")
        .arg(&out_dir)
        .args(["grep", id, "e"])
        .output()
        .expect("failed to run capped out grep");
    assert_eq!(exit_code(&grep_output), 0);
    let grep_stdout = stdout_text(&grep_output);
    let grep_lines: Vec<&str> = grep_stdout.lines().collect();
    assert!(
        grep_lines.len() <= 201,
        "expected <= 201 grep lines, got {}",
        grep_lines.len()
    );
    assert!(
        grep_output.stdout.len() <= 66_000,
        "expected <= 66000 grep bytes, got {}",
        grep_output.stdout.len()
    );
    assert_eq!(
        grep_lines.last().copied(),
        Some("199800 more matches, narrow the pattern or use out lines")
    );

    let slice_output = Command::new(BIN_PATH)
        .arg("out")
        .arg("--out-dir")
        .arg(&out_dir)
        .args(["lines", id, "1", "200000"])
        .output()
        .expect("failed to run capped out lines");
    assert_eq!(exit_code(&slice_output), 0);
    let slice_stdout = stdout_text(&slice_output);
    let slice_lines: Vec<&str> = slice_stdout.lines().collect();
    assert!(
        slice_lines.len() <= 201,
        "expected <= 201 slice lines, got {}",
        slice_lines.len()
    );
    assert!(
        slice_output.stdout.len() <= 66_000,
        "expected <= 66000 slice bytes, got {}",
        slice_output.stdout.len()
    );
    assert_eq!(
        slice_lines.last().copied(),
        Some("199800 more lines in range, request a smaller range with out lines")
    );

    let wide_id = "wide-bytes";
    let wide_path = out_dir.join(format!("coco-run-{wide_id}.log"));
    {
        let file = File::create(&wide_path).expect("failed to create wide log");
        let mut writer = BufWriter::new(file);
        writeln!(writer, "{HEADER_PREFIX}{wide_id}").expect("failed to write header");
        let filler = "e".repeat(390);
        for index in 1..=250u64 {
            writeln!(writer, "{index:03} {filler}").expect("failed to write wide line");
        }
        writer.flush().expect("failed to flush wide log");
    }

    let wide_grep = Command::new(BIN_PATH)
        .arg("out")
        .arg("--out-dir")
        .arg(&out_dir)
        .args(["grep", wide_id, "e"])
        .output()
        .expect("failed to run byte-capped out grep");
    assert_eq!(exit_code(&wide_grep), 0);
    assert!(wide_grep.stdout.len() <= 66_000);
    let wide_grep_stdout = stdout_text(&wide_grep);
    let wide_grep_lines: Vec<&str> = wide_grep_stdout.lines().collect();
    assert!(
        wide_grep_lines.len() < 201,
        "expected byte cap to trigger before 200 lines, got {}",
        wide_grep_lines.len()
    );
    let expected_grep_rem = 250 - (wide_grep_lines.len() - 1);
    let expected_grep_footer =
        format!("{expected_grep_rem} more matches, narrow the pattern or use out lines");
    assert_eq!(
        wide_grep_lines.last().copied(),
        Some(expected_grep_footer.as_str())
    );

    let wide_slice = Command::new(BIN_PATH)
        .arg("out")
        .arg("--out-dir")
        .arg(&out_dir)
        .args(["lines", wide_id, "1", "250"])
        .output()
        .expect("failed to run byte-capped out lines");
    assert_eq!(exit_code(&wide_slice), 0);
    assert!(wide_slice.stdout.len() <= 66_000);
    let wide_slice_stdout = stdout_text(&wide_slice);
    let wide_slice_lines: Vec<&str> = wide_slice_stdout.lines().collect();
    assert!(wide_slice_lines.len() < 201);
    let expected_slice_rem = 250 - (wide_slice_lines.len() - 1);
    let expected_slice_footer =
        format!("{expected_slice_rem} more lines in range, request a smaller range with out lines");
    assert_eq!(
        wide_slice_lines.last().copied(),
        Some(expected_slice_footer.as_str())
    );
}

#[test]
fn out_grep_and_lines_truncate_huge_single_line() {
    let temp = TempDirGuard::new("huge-single-line");
    let out_dir = temp.path().join("out");
    fs::create_dir_all(&out_dir).expect("failed to create out dir");

    let id = "single-100k";
    let log_path = out_dir.join(format!("coco-run-{id}.log"));
    let huge = format!("{} TAIL_MARKER", "x".repeat(100_000));
    fs::write(&log_path, format!("{HEADER_PREFIX}{id}\n{huge}\n"))
        .expect("failed to write 100k single-line log");

    let grep_output = Command::new(BIN_PATH)
        .arg("out")
        .arg("--out-dir")
        .arg(&out_dir)
        .args(["grep", id, "TAIL_MARKER"])
        .output()
        .expect("failed to grep 100k line");
    assert_eq!(exit_code(&grep_output), 0);
    let grep_stdout = stdout_text(&grep_output);
    assert!(
        grep_output.stdout.len() < 1024,
        "expected truncated grep output, got {} bytes",
        grep_output.stdout.len()
    );
    assert!(grep_stdout.contains("... [truncated]"));

    let slice_output = Command::new(BIN_PATH)
        .arg("out")
        .arg("--out-dir")
        .arg(&out_dir)
        .args(["lines", id, "1", "1"])
        .output()
        .expect("failed to slice 100k line");
    assert_eq!(exit_code(&slice_output), 0);
    let slice_stdout = stdout_text(&slice_output);
    assert!(
        slice_output.stdout.len() < 1024,
        "expected truncated lines output, got {} bytes",
        slice_output.stdout.len()
    );
    assert!(slice_stdout.contains("... [truncated]"));
}

#[cfg(unix)]
#[test]
fn control_characters_are_escaped_in_summary_grep_and_lines() {
    let temp = TempDirGuard::new("ansi-escape");
    let out_dir = temp.path().join("out");

    let run_output = Command::new(BIN_PATH)
        .arg("run")
        .arg("--out-dir")
        .arg(&out_dir)
        .args([
            "--",
            "sh",
            "-c",
            "printf '\\033[31mERROR boom\\033[0m\\007\\177\\n'",
        ])
        .output()
        .expect("failed to execute run with control characters");
    assert_eq!(
        exit_code(&run_output),
        0,
        "stderr: {}",
        stderr_text(&run_output)
    );
    for forbidden in [0x1Bu8, 0x07u8, 0x7Fu8] {
        assert!(
            !run_output.stdout.contains(&forbidden),
            "summary emitted raw control byte 0x{forbidden:02X}"
        );
    }
    let summary = stdout_text(&run_output);
    assert_eq!(parse_metric(&summary, "error_fail_warn_count"), "1");
    assert!(summary.contains("<U+001B>[31mERROR boom<U+001B>[0m<U+0007><U+007F>"));
    let run_id = parse_metric(&summary, "id");

    let grep_output = Command::new(BIN_PATH)
        .arg("out")
        .arg("--out-dir")
        .arg(&out_dir)
        .args(["grep", run_id, "boom"])
        .output()
        .expect("failed to grep control-character log");
    assert_eq!(exit_code(&grep_output), 0);
    for forbidden in [0x1Bu8, 0x07u8, 0x7Fu8] {
        assert!(
            !grep_output.stdout.contains(&forbidden),
            "out grep emitted raw control byte 0x{forbidden:02X}"
        );
    }
    assert_eq!(
        stdout_text(&grep_output),
        "1: <U+001B>[31mERROR boom<U+001B>[0m<U+0007><U+007F>\n"
    );

    let slice_output = Command::new(BIN_PATH)
        .arg("out")
        .arg("--out-dir")
        .arg(&out_dir)
        .args(["lines", run_id, "1", "1"])
        .output()
        .expect("failed to slice control-character log");
    assert_eq!(exit_code(&slice_output), 0);
    for forbidden in [0x1Bu8, 0x07u8, 0x7Fu8] {
        assert!(
            !slice_output.stdout.contains(&forbidden),
            "out lines emitted raw control byte 0x{forbidden:02X}"
        );
    }
    assert_eq!(
        stdout_text(&slice_output),
        "1: <U+001B>[31mERROR boom<U+001B>[0m<U+0007><U+007F>\n"
    );
}
