//! End-to-end CLI tests for `coco-skill-tools run` and `coco-skill-tools out`.
#![forbid(unsafe_code)]

use std::fs;
use std::path::{Path, PathBuf};
use std::process::{Command, Output};
use std::sync::atomic::{AtomicU64, Ordering};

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

    let out_help = Command::new(BIN_PATH)
        .args(["out", "--help"])
        .output()
        .expect("failed to run `out --help`");
    assert_eq!(exit_code(&out_help), 0);
    assert!(stdout_text(&out_help).contains("grep"));
    assert!(stdout_text(&out_help).contains("lines"));
    assert!(stdout_text(&out_help).contains("list"));
    assert!(stdout_text(&out_help).contains("clean"));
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
