//! End-to-end CLI and in-process runner tests for `coco-skill-tools trigger-eval`.
#![forbid(unsafe_code)]

use std::collections::BTreeMap;
use std::fs;
use std::path::{Path, PathBuf};
use std::process::{Command, Output};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::Mutex;
use std::time::{Duration, Instant};

use coco_core::json::{parse_json, MAX_CLI_JSON_BYTES};
use coco_skill_tools::run_budget::sha256_hex;
use coco_skill_tools::trigger_eval::{
    run_with_runner, PromptRunOutcome, PromptRunRequest, PromptRunner, StreamOutput,
    TriggerEvalConfig,
};

const BIN_PATH: &str = env!("CARGO_BIN_EXE_coco-skill-tools");

static TEMP_DIR_COUNTER: AtomicU64 = AtomicU64::new(0);

struct TempDirGuard {
    path: PathBuf,
}

impl TempDirGuard {
    fn new(label: &str) -> Self {
        let sequence = TEMP_DIR_COUNTER.fetch_add(1, Ordering::Relaxed);
        let path = std::env::temp_dir().join(format!(
            "coco-trigger-eval-test-{label}-{}-{sequence}",
            std::process::id()
        ));
        let _ = fs::remove_dir_all(&path);
        fs::create_dir_all(&path).expect("failed to create temporary test directory");
        Self { path }
    }

    fn path(&self) -> &Path {
        &self.path
    }

    fn write_skill(&self, slug: &str, body: &str) -> (PathBuf, String) {
        let skill_dir = self.path.join("skills").join(slug);
        fs::create_dir_all(&skill_dir).expect("failed to create skill directory");
        let content = format!("---\nname: {slug}\ndescription: test skill\n---\n\n{body}\n");
        let skill_file = skill_dir.join("SKILL.md");
        fs::write(&skill_file, content.as_bytes()).expect("failed to write SKILL.md");
        fs::write(skill_dir.join("notes.txt"), b"helper asset\n")
            .expect("failed to write sibling skill asset");
        let hash = sha256_hex(content.as_bytes());
        (skill_dir, hash)
    }

    fn write_cases(&self, json_text: &str) -> PathBuf {
        let cases_path = self.path.join("cases.json");
        fs::write(&cases_path, json_text.as_bytes()).expect("failed to write cases.json");
        cases_path
    }

    fn write_canary_bin(&self, marker_path: &Path) -> PathBuf {
        let script_path = self.path.join("claude-canary.sh");
        let script = format!(
            "#!/bin/sh\necho spawned >> \"{}\"\nexit 99\n",
            marker_path.display()
        );
        fs::write(&script_path, script.as_bytes()).expect("failed to write canary script");
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            let mut perms = fs::metadata(&script_path)
                .expect("canary metadata")
                .permissions();
            perms.set_mode(0o755);
            fs::set_permissions(&script_path, perms).expect("failed to chmod canary script");
        }
        script_path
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

fn skill_fire_stream(slug: &str) -> String {
    format!(
        "{{\"type\":\"system\",\"subtype\":\"init\"}}\n\
         {{\"type\":\"assistant\",\"message\":{{\"content\":[{{\"type\":\"tool_use\",\"name\":\"Skill\",\"input\":{{\"skill\":\"{slug}\"}}}}]}}}}\n\
         {{\"type\":\"result\",\"subtype\":\"success\"}}\n"
    )
}

fn skill_no_fire_stream(slug: &str) -> String {
    format!(
        "{{\"type\":\"system\",\"subtype\":\"init\"}}\n\
         {{\"type\":\"assistant\",\"message\":{{\"content\":[{{\"type\":\"text\",\"text\":\"Mentioning {slug} without invoking it.\"}}]}}}}\n\
         {{\"type\":\"result\",\"subtype\":\"success\"}}\n"
    )
}

struct StubState {
    calls: usize,
    counts_by_prompt: BTreeMap<String, usize>,
    observed_installed_paths: Vec<PathBuf>,
    observed_scratch_projects: Vec<PathBuf>,
    observed_readonly: Vec<bool>,
    observed_slug_matches: Vec<bool>,
    observed_hash_matches: Vec<bool>,
}

struct StubPromptRunner {
    version: Result<String, String>,
    expected_slug: String,
    expected_hash: String,
    outcomes_by_prompt: BTreeMap<String, Vec<PromptRunOutcome>>,
    mutate_source_on_call: Option<(usize, PathBuf)>,
    state: Mutex<StubState>,
}

impl StubPromptRunner {
    fn new(
        version: &str,
        expected_slug: &str,
        expected_hash: &str,
        outcomes_by_prompt: BTreeMap<String, Vec<PromptRunOutcome>>,
    ) -> Self {
        Self {
            version: Ok(version.to_owned()),
            expected_slug: expected_slug.to_owned(),
            expected_hash: expected_hash.to_owned(),
            outcomes_by_prompt,
            mutate_source_on_call: None,
            state: Mutex::new(StubState {
                calls: 0,
                counts_by_prompt: BTreeMap::new(),
                observed_installed_paths: Vec::new(),
                observed_scratch_projects: Vec::new(),
                observed_readonly: Vec::new(),
                observed_slug_matches: Vec::new(),
                observed_hash_matches: Vec::new(),
            }),
        }
    }

    fn call_count(&self) -> usize {
        self.state.lock().expect("stub lock").calls
    }
}

impl PromptRunner for StubPromptRunner {
    fn cli_version(&self) -> Result<String, String> {
        self.version.clone()
    }

    fn run_prompt(&self, request: &PromptRunRequest) -> PromptRunOutcome {
        let mut state = self.state.lock().expect("stub lock");
        state.calls += 1;
        let call_index = state.calls;
        let prompt_index = state
            .counts_by_prompt
            .entry(request.prompt.clone())
            .or_insert(0);
        let run_idx = *prompt_index;
        *prompt_index += 1;

        let expected_rel = PathBuf::from(".claude")
            .join("skills")
            .join(&self.expected_slug)
            .join("SKILL.md");
        let expected_installed = request.scratch_project.join(expected_rel);
        let meta = fs::symlink_metadata(&expected_installed).expect("installed skill must exist");
        assert!(meta.is_file() && !meta.file_type().is_symlink());
        let bytes = fs::read(&expected_installed).expect("read installed skill");

        state
            .observed_installed_paths
            .push(request.installed_skill_path.clone());
        state
            .observed_scratch_projects
            .push(request.scratch_project.clone());
        state.observed_readonly.push(meta.permissions().readonly());
        state.observed_slug_matches.push(
            request.skill_slug == self.expected_slug
                && request.installed_skill_path == expected_installed,
        );
        state
            .observed_hash_matches
            .push(sha256_hex(&bytes) == self.expected_hash);

        if let Some((trigger_call, ref source_path)) = self.mutate_source_on_call {
            if call_index == trigger_call {
                fs::write(source_path, b"---\nname: sample-skill\n---\nmutated\n")
                    .expect("failed to mutate source SKILL.md");
            }
        }

        self.outcomes_by_prompt
            .get(&request.prompt)
            .and_then(|list| list.get(run_idx))
            .cloned()
            .unwrap_or_else(|| Err("unexpected stub prompt".to_owned()))
    }
}

fn four_case_json() -> &'static str {
    r#"[
  {"id": "T1", "prompt": "run sample workflow one", "should_fire": true},
  {"id": "T2", "prompt": "run sample workflow two", "should_fire": true},
  {"id": "N1", "prompt": "unrelated question one", "should_fire": false},
  {"id": "N2", "prompt": "unrelated question two", "should_fire": false}
]"#
}

#[test]
fn dual_gate_canary_blocks_all_unauthorized_cli_invocations() {
    let temp = TempDirGuard::new("dual-gate-canary");
    let (skill_dir, skill_hash) = temp.write_skill("sample-skill", "Instructions here.");
    let cases_path = temp.write_cases(four_case_json());
    let marker_path = temp.path().join("canary-ran.marker");
    let canary_bin = temp.write_canary_bin(&marker_path);

    // (a) --yes WITHOUT --allow-live-provider -> exit 2, stderr names --allow-live-provider, 0 spawns
    let out_yes_only = Command::new(BIN_PATH)
        .args(["trigger-eval", "--skill"])
        .arg(&skill_dir)
        .arg("--cases")
        .arg(&cases_path)
        .arg("--claude-bin")
        .arg(&canary_bin)
        .arg("--yes")
        .output()
        .expect("failed to run trigger-eval --yes");
    assert_eq!(
        exit_code(&out_yes_only),
        2,
        "stderr: {}",
        stderr_text(&out_yes_only)
    );
    assert!(
        stderr_text(&out_yes_only).contains("--allow-live-provider"),
        "expected stderr to name --allow-live-provider, got: {}",
        stderr_text(&out_yes_only)
    );
    assert!(!marker_path.exists(), "canary spawned for --yes only");

    // (b) --allow-live-provider WITHOUT --yes -> exit 0 dry-run, 0 spawns
    let out_allow_only = Command::new(BIN_PATH)
        .args(["trigger-eval", "--skill"])
        .arg(&skill_dir)
        .arg("--cases")
        .arg(&cases_path)
        .arg("--claude-bin")
        .arg(&canary_bin)
        .arg("--allow-live-provider")
        .output()
        .expect("failed to run trigger-eval --allow-live-provider");
    assert_eq!(
        exit_code(&out_allow_only),
        0,
        "stderr: {}",
        stderr_text(&out_allow_only)
    );
    assert!(stdout_text(&out_allow_only).contains(&skill_hash));
    assert!(stdout_text(&out_allow_only).contains("planned_runs: 12"));
    assert!(
        !marker_path.exists(),
        "canary spawned for --allow-live-provider only"
    );

    // (c) neither flag -> exit 0 dry-run, 0 spawns
    let out_neither = Command::new(BIN_PATH)
        .args(["trigger-eval", "--skill"])
        .arg(&skill_dir)
        .arg("--cases")
        .arg(&cases_path)
        .arg("--claude-bin")
        .arg(&canary_bin)
        .output()
        .expect("failed to run trigger-eval dry-run");
    assert_eq!(
        exit_code(&out_neither),
        0,
        "stderr: {}",
        stderr_text(&out_neither)
    );
    assert!(stdout_text(&out_neither).contains("planned_runs: 12"));
    assert!(stdout_text(&out_neither).contains("sample-skill"));
    assert!(
        !marker_path.exists(),
        "canary spawned without consent flags"
    );

    // (d) --stub-mode --yes -> exit 2 unknown flag, 0 spawns
    let out_stub_flag = Command::new(BIN_PATH)
        .args(["trigger-eval", "--skill"])
        .arg(&skill_dir)
        .arg("--cases")
        .arg(&cases_path)
        .arg("--claude-bin")
        .arg(&canary_bin)
        .args(["--stub-mode", "--yes"])
        .output()
        .expect("failed to run trigger-eval --stub-mode --yes");
    assert_eq!(
        exit_code(&out_stub_flag),
        2,
        "stderr: {}",
        stderr_text(&out_stub_flag)
    );
    assert!(
        stderr_text(&out_stub_flag).contains("--stub-mode"),
        "expected unknown option error naming --stub-mode, got: {}",
        stderr_text(&out_stub_flag)
    );
    assert!(
        !marker_path.exists(),
        "canary spawned for --stub-mode --yes"
    );
}

#[test]
fn cli_help_and_invalid_options_behave_fail_closed() {
    let temp = TempDirGuard::new("cli-invalid");
    let (skill_dir, _hash) = temp.write_skill("sample-skill", "Body.");
    let cases_path = temp.write_cases(four_case_json());
    let out_inside_skill = skill_dir.join("results");

    let help = Command::new(BIN_PATH)
        .args(["trigger-eval", "--help"])
        .output()
        .expect("failed to run --help");
    assert_eq!(exit_code(&help), 0);
    assert!(stdout_text(&help).contains("trigger-eval"));
    assert!(stdout_text(&help).contains("--allow-live-provider"));

    for bad_args in [
        vec!["trigger-eval", "--skill", "missing"],
        vec!["trigger-eval", "--cases", "cases.json"],
        vec![
            "trigger-eval",
            "--skill",
            skill_dir.to_str().unwrap(),
            "--cases",
            cases_path.to_str().unwrap(),
            "--runs",
            "0",
        ],
        vec![
            "trigger-eval",
            "--skill",
            skill_dir.to_str().unwrap(),
            "--cases",
            cases_path.to_str().unwrap(),
            "--runs",
            "51",
        ],
        vec![
            "trigger-eval",
            "--skill",
            skill_dir.to_str().unwrap(),
            "--cases",
            cases_path.to_str().unwrap(),
            "--timeout-secs",
            "0",
        ],
        vec![
            "trigger-eval",
            "--skill",
            skill_dir.to_str().unwrap(),
            "--cases",
            cases_path.to_str().unwrap(),
            "--timeout-secs",
            "601",
        ],
        vec![
            "trigger-eval",
            "--skill",
            skill_dir.to_str().unwrap(),
            "--cases",
            cases_path.to_str().unwrap(),
            "--out-dir",
            out_inside_skill.to_str().unwrap(),
        ],
    ] {
        let output = Command::new(BIN_PATH)
            .args(&bad_args)
            .output()
            .expect("failed to run bad args");
        assert_eq!(
            exit_code(&output),
            2,
            "expected exit 2 for {bad_args:?}, got stderr: {}",
            stderr_text(&output)
        );
    }
}

#[cfg(unix)]
#[test]
fn symlinked_skill_and_out_dir_are_rejected_fail_closed() {
    use std::os::unix::fs::symlink;

    let temp = TempDirGuard::new("symlinks");
    let (skill_dir, _hash) = temp.write_skill("sample-skill", "Body.");
    let cases_path = temp.write_cases(four_case_json());
    let link_skill = temp.path().join("linked-skill");
    symlink(&skill_dir, &link_skill).expect("create skill symlink");

    let real_out = temp.path().join("real-out");
    fs::create_dir_all(&real_out).expect("create real out dir");
    let link_out = temp.path().join("linked-out");
    symlink(&real_out, &link_out).expect("create out dir symlink");

    let out_skill_link = Command::new(BIN_PATH)
        .args(["trigger-eval", "--skill"])
        .arg(&link_skill)
        .arg("--cases")
        .arg(&cases_path)
        .output()
        .expect("run symlinked skill");
    assert_ne!(exit_code(&out_skill_link), 0);

    let out_dir_link = Command::new(BIN_PATH)
        .args(["trigger-eval", "--skill"])
        .arg(&skill_dir)
        .arg("--cases")
        .arg(&cases_path)
        .arg("--out-dir")
        .arg(&link_out)
        .output()
        .expect("run symlinked out dir");
    assert_eq!(exit_code(&out_dir_link), 2);
}

#[test]
fn stub_runner_four_by_three_matrix_and_dry_run_accounting() {
    let temp = TempDirGuard::new("matrix-4x3");
    let (skill_dir, skill_hash) = temp.write_skill("sample-skill", "Do the sample workflow.");
    let cases_path = temp.write_cases(four_case_json());
    let out_dir = temp.path().join("artifacts");

    let mut outcomes = BTreeMap::new();
    let fire = Ok(StreamOutput {
        exit_code: 0,
        stdout: skill_fire_stream("sample-skill"),
    });
    let no_fire = Ok(StreamOutput {
        exit_code: 0,
        stdout: skill_no_fire_stream("sample-skill"),
    });
    // T1: 3/3 fired
    outcomes.insert(
        "run sample workflow one".to_owned(),
        vec![fire.clone(), fire.clone(), fire.clone()],
    );
    // T2: 1/3 fired
    outcomes.insert(
        "run sample workflow two".to_owned(),
        vec![no_fire.clone(), fire.clone(), no_fire.clone()],
    );
    // N1: 0/3 fired
    outcomes.insert(
        "unrelated question one".to_owned(),
        vec![no_fire.clone(), no_fire.clone(), no_fire.clone()],
    );
    // N2: 1/3 fired
    outcomes.insert(
        "unrelated question two".to_owned(),
        vec![no_fire.clone(), no_fire.clone(), fire.clone()],
    );

    let dry_runner = StubPromptRunner::new(
        "claude-test 1.2.3",
        "sample-skill",
        &skill_hash,
        outcomes.clone(),
    );
    let dry_config = TriggerEvalConfig {
        skill_path: skill_dir.clone(),
        cases_path: cases_path.clone(),
        runs: 3,
        timeout_secs: 60,
        claude_bin: PathBuf::from("claude"),
        out_dir: Some(out_dir.clone()),
        yes: false,
        allow_live_provider: false,
    };
    let dry_output = run_with_runner(&dry_config, &dry_runner);
    assert_eq!(dry_output.exit_code, 0, "stderr: {}", dry_output.stderr);
    assert_eq!(dry_runner.call_count(), 0);
    assert!(dry_output.stdout.contains("planned_runs: 12"));
    assert!(dry_output.stdout.contains(&skill_hash));
    assert!(dry_output.stdout.contains("positive_cases: 2"));
    assert!(dry_output.stdout.contains("negative_cases: 2"));
    assert!(!out_dir.exists(), "dry-run must not write artifacts");

    let live_runner =
        StubPromptRunner::new("claude-test 1.2.3", "sample-skill", &skill_hash, outcomes);
    let live_config = TriggerEvalConfig {
        yes: true,
        ..dry_config
    };
    let live_output = run_with_runner(&live_config, &live_runner);
    assert_eq!(live_output.exit_code, 0, "stderr: {}", live_output.stderr);
    assert_eq!(live_runner.call_count(), 12);

    {
        let state = live_runner.state.lock().expect("stub lock");
        assert_eq!(state.observed_installed_paths.len(), 12);
        assert!(state.observed_readonly.iter().all(|flag| *flag));
        assert!(state.observed_slug_matches.iter().all(|flag| *flag));
        assert!(state.observed_hash_matches.iter().all(|flag| *flag));
        for scratch in &state.observed_scratch_projects {
            assert!(
                !scratch.exists(),
                "scratch dir leaked: {}",
                scratch.display()
            );
        }
    }

    let json_bytes = fs::read(out_dir.join("trigger-results.json")).expect("read results JSON");
    assert!(json_bytes.len() <= MAX_CLI_JSON_BYTES);
    let parsed = parse_json(&json_bytes, MAX_CLI_JSON_BYTES).expect("valid results JSON");
    let root = parsed.as_object().expect("JSON root must be object");
    assert_eq!(root["skill_slug"].as_str(), Some("sample-skill"));
    assert_eq!(
        root["skill_sha256_before"].as_str(),
        Some(skill_hash.as_str())
    );
    assert_eq!(
        root["installed_skill_sha256"].as_str(),
        Some(skill_hash.as_str())
    );
    assert_eq!(
        root["skill_sha256_after"].as_str(),
        Some(skill_hash.as_str())
    );
    assert_eq!(root["cli_version"].as_str(), Some("claude-test 1.2.3"));
    assert_eq!(root["planned_runs"].as_u64(), Some(12));
    assert_eq!(root["completed_runs"].as_u64(), Some(12));
    assert_eq!(root["errored_runs"].as_u64(), Some(0));
    assert_eq!(root["recall"].as_str(), Some("4/6"));
    assert_eq!(root["recall_rate"].as_str(), Some("0.6667"));
    assert_eq!(root["false_fire_rate"].as_str(), Some("1/6"));
    assert_eq!(root["false_fire_rate_decimal"].as_str(), Some("0.1667"));
    assert_eq!(root["verdict"].as_str(), Some("MEASURED"));

    let report = fs::read_to_string(out_dir.join("trigger-report.md")).expect("read report MD");
    assert!(report.contains("claude-test 1.2.3"));
    assert!(report.contains("4/6"));
    assert!(report.contains("0.6667"));
    assert!(report.contains("1/6"));
    assert!(report.contains("0.1667"));
    assert!(report.contains("3 / 3 (errored: 0)"));
    assert!(report.contains("1 / 3 (errored: 0)"));
    assert!(report.contains("0 / 3 (errored: 0)"));
    assert!(!report.to_ascii_lowercase().contains("all models"));
    let json_text = String::from_utf8_lossy(&json_bytes);
    assert!(!json_text.to_ascii_lowercase().contains("all models"));
}

#[test]
fn stub_runner_positive_only_reports_not_measured_without_percentage() {
    let temp = TempDirGuard::new("positive-only");
    let (skill_dir, skill_hash) = temp.write_skill("sample-skill", "Body.");
    let cases_path = temp.write_cases(
        r#"[
  {"id": "P1", "prompt": "trigger me", "should_fire": true}
]"#,
    );
    let out_dir = temp.path().join("artifacts");

    let mut outcomes = BTreeMap::new();
    outcomes.insert(
        "trigger me".to_owned(),
        vec![Ok(StreamOutput {
            exit_code: 0,
            stdout: skill_fire_stream("sample-skill"),
        })],
    );
    let runner = StubPromptRunner::new("claude-test 1.2.3", "sample-skill", &skill_hash, outcomes);
    let config = TriggerEvalConfig {
        skill_path: skill_dir,
        cases_path,
        runs: 1,
        timeout_secs: 60,
        claude_bin: PathBuf::from("claude"),
        out_dir: Some(out_dir.clone()),
        yes: true,
        allow_live_provider: false,
    };
    let output = run_with_runner(&config, &runner);
    assert_eq!(output.exit_code, 0, "stderr: {}", output.stderr);

    let json_bytes = fs::read(out_dir.join("trigger-results.json")).expect("read JSON");
    let parsed = parse_json(&json_bytes, MAX_CLI_JSON_BYTES).expect("valid JSON");
    let root = parsed.as_object().expect("root object");
    assert_eq!(root["recall"].as_str(), Some("1/1"));
    assert_eq!(root["false_fire_rate"].as_str(), Some("not measured"));

    let report = fs::read_to_string(out_dir.join("trigger-report.md")).expect("read report");
    assert!(report.contains("not measured"));
    assert!(!report.contains('%'));
    assert!(!String::from_utf8_lossy(&json_bytes).contains('%'));
}

#[test]
fn stub_runner_partial_errors_are_not_counted_as_not_fired() {
    let temp = TempDirGuard::new("partial-errors");
    let (skill_dir, skill_hash) = temp.write_skill("sample-skill", "Body.");
    let cases_path = temp.write_cases(four_case_json());
    let out_dir = temp.path().join("artifacts");

    let fire = Ok(StreamOutput {
        exit_code: 0,
        stdout: skill_fire_stream("sample-skill"),
    });
    let no_fire = Ok(StreamOutput {
        exit_code: 0,
        stdout: skill_no_fire_stream("sample-skill"),
    });
    let mut outcomes = BTreeMap::new();
    outcomes.insert(
        "run sample workflow one".to_owned(),
        vec![fire.clone(), Err("timeout".to_owned())],
    );
    outcomes.insert(
        "run sample workflow two".to_owned(),
        vec![
            no_fire.clone(),
            Ok(StreamOutput {
                exit_code: 0,
                stdout: "not json at all\n".to_owned(),
            }),
        ],
    );
    outcomes.insert(
        "unrelated question one".to_owned(),
        vec![
            no_fire.clone(),
            Ok(StreamOutput {
                exit_code: 1,
                stdout: skill_fire_stream("sample-skill"),
            }),
        ],
    );
    outcomes.insert(
        "unrelated question two".to_owned(),
        vec![
            no_fire.clone(),
            Ok(StreamOutput {
                exit_code: 0,
                stdout: String::new(),
            }),
        ],
    );

    let runner = StubPromptRunner::new("claude-test 1.2.3", "sample-skill", &skill_hash, outcomes);
    let config = TriggerEvalConfig {
        skill_path: skill_dir,
        cases_path,
        runs: 2,
        timeout_secs: 60,
        claude_bin: PathBuf::from("claude"),
        out_dir: Some(out_dir.clone()),
        yes: true,
        allow_live_provider: false,
    };
    let output = run_with_runner(&config, &runner);
    assert_eq!(output.exit_code, 1);

    let json_bytes = fs::read(out_dir.join("trigger-results.json")).expect("read JSON");
    let parsed = parse_json(&json_bytes, MAX_CLI_JSON_BYTES).expect("valid JSON");
    let root = parsed.as_object().expect("root object");
    assert_eq!(root["planned_runs"].as_u64(), Some(8));
    assert_eq!(root["completed_runs"].as_u64(), Some(4));
    assert_eq!(root["errored_runs"].as_u64(), Some(4));
    assert_eq!(root["completed_pos"].as_u64(), Some(2));
    assert_eq!(root["pos_fired"].as_u64(), Some(1));
    assert_eq!(root["pos_not_fired"].as_u64(), Some(1));
    assert_eq!(root["completed_neg"].as_u64(), Some(2));
    assert_eq!(root["neg_fired"].as_u64(), Some(0));
    assert_eq!(root["neg_not_fired"].as_u64(), Some(2));
    assert_eq!(root["recall"].as_str(), Some("1/2"));
    assert_eq!(root["recall_rate"].as_str(), Some("0.5000"));
    assert_eq!(root["false_fire_rate"].as_str(), Some("0/2"));
    let verdict = root["verdict"].as_str().expect("verdict string");
    assert!(verdict.contains("PARTIAL"), "unexpected verdict: {verdict}");
    assert!(
        verdict.contains("4 run errors"),
        "unexpected verdict: {verdict}"
    );
}

#[test]
fn stub_runner_all_positives_errored_reports_unmeasured_failed() {
    let temp = TempDirGuard::new("all-pos-errored");
    let (skill_dir, skill_hash) = temp.write_skill("sample-skill", "Body.");
    let cases_path = temp.write_cases(
        r#"[
  {"id": "T1", "prompt": "pos prompt", "should_fire": true},
  {"id": "N1", "prompt": "neg prompt", "should_fire": false}
]"#,
    );
    let out_dir = temp.path().join("artifacts");

    let mut outcomes = BTreeMap::new();
    outcomes.insert(
        "pos prompt".to_owned(),
        vec![Err("spawn failure".to_owned()), Err("timeout".to_owned())],
    );
    outcomes.insert(
        "neg prompt".to_owned(),
        vec![
            Ok(StreamOutput {
                exit_code: 0,
                stdout: skill_no_fire_stream("sample-skill"),
            }),
            Ok(StreamOutput {
                exit_code: 0,
                stdout: skill_no_fire_stream("sample-skill"),
            }),
        ],
    );

    let runner = StubPromptRunner::new("claude-test 1.2.3", "sample-skill", &skill_hash, outcomes);
    let config = TriggerEvalConfig {
        skill_path: skill_dir,
        cases_path,
        runs: 2,
        timeout_secs: 60,
        claude_bin: PathBuf::from("claude"),
        out_dir: Some(out_dir.clone()),
        yes: true,
        allow_live_provider: false,
    };
    let output = run_with_runner(&config, &runner);
    assert_eq!(output.exit_code, 1);

    let json_bytes = fs::read(out_dir.join("trigger-results.json")).expect("read JSON");
    let parsed = parse_json(&json_bytes, MAX_CLI_JSON_BYTES).expect("valid JSON");
    let root = parsed.as_object().expect("root object");
    assert_eq!(root["recall"].as_str(), Some("unmeasured"));
    assert_eq!(root["completed_pos"].as_u64(), Some(0));
    assert_eq!(root["errored_runs"].as_u64(), Some(2));
    assert_eq!(root["verdict"].as_str(), Some("UNMEASURED / FAILED"));
    assert!(!root["verdict"].as_str().unwrap().contains("PASS"));

    let report = fs::read_to_string(out_dir.join("trigger-report.md")).expect("read report");
    assert!(report.contains("unmeasured"));
    assert!(report.contains("UNMEASURED / FAILED"));
    assert!(!report.contains('%'));
}

#[test]
fn stub_runner_fails_closed_if_source_skill_mutates_during_eval() {
    let temp = TempDirGuard::new("source-mutated");
    let (skill_dir, skill_hash) = temp.write_skill("sample-skill", "Original body.");
    let cases_path = temp.write_cases(
        r#"[
  {"id": "T1", "prompt": "pos prompt", "should_fire": true}
]"#,
    );
    let mut outcomes = BTreeMap::new();
    outcomes.insert(
        "pos prompt".to_owned(),
        vec![Ok(StreamOutput {
            exit_code: 0,
            stdout: skill_fire_stream("sample-skill"),
        })],
    );
    let mut runner =
        StubPromptRunner::new("claude-test 1.2.3", "sample-skill", &skill_hash, outcomes);
    runner.mutate_source_on_call = Some((1, skill_dir.join("SKILL.md")));
    let config = TriggerEvalConfig {
        skill_path: skill_dir,
        cases_path,
        runs: 1,
        timeout_secs: 60,
        claude_bin: PathBuf::from("claude"),
        out_dir: None,
        yes: true,
        allow_live_provider: false,
    };
    let output = run_with_runner(&config, &runner);
    assert_eq!(output.exit_code, 1);
    assert!(
        output.stderr.contains("changed") || output.stderr.contains("sha256"),
        "unexpected stderr: {}",
        output.stderr
    );
}

struct PidFileGuard {
    pid_file: PathBuf,
}

impl Drop for PidFileGuard {
    fn drop(&mut self) {
        if let Ok(text) = fs::read_to_string(&self.pid_file) {
            let pid = text.trim();
            if !pid.is_empty() && pid.bytes().all(|byte| byte.is_ascii_digit()) {
                let _ = Command::new("kill").args(["-9", pid]).output();
            }
        }
    }
}

fn write_executable_script(dir: &Path, name: &str, body: &str) -> PathBuf {
    let script_path = dir.join(name);
    fs::write(&script_path, body.as_bytes()).expect("failed to write executable script");
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        let mut perms = fs::metadata(&script_path)
            .expect("script metadata")
            .permissions();
        perms.set_mode(0o755);
        fs::set_permissions(&script_path, perms).expect("failed to chmod script");
    }
    script_path
}

fn is_forbidden_display_char(ch: char) -> bool {
    let code = ch as u32;
    matches!(
        code,
        0x0000..=0x001F
            | 0x007F..=0x009F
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

fn assert_no_forbidden_display_chars(text: &str, label: &str, allow_newline: bool) {
    assert!(
        !text.as_bytes().contains(&0x1B),
        "{label} leaked raw ESC byte 0x1B: {text:?}"
    );
    for ch in text.chars() {
        if allow_newline && ch == '\n' {
            continue;
        }
        assert!(
            !is_forbidden_display_char(ch),
            "{label} leaked forbidden char U+{:04X}: {text:?}",
            ch as u32
        );
    }
}

#[test]
fn escapes_control_invisible_bidi_tag_and_markdown_chars_in_rendered_outputs() {
    let temp = TempDirGuard::new("escape-display");
    let (skill_dir, skill_hash) = temp.write_skill("sample-skill", "Body.");
    let cases_json = r#"[
  {
    "id": "T\u001b[31m1\u200b\udb40\udc41|x`y",
    "prompt": "run\u0000\u000a\u000d\u001b[31m\u007f\u0085\u009f\u00ad\u061c\u180e\u200b\u200f\u202a\u202e\u2060\u2069\u3164\ufeff\udb40\udc41\udb40\udd00|a`b",
    "should_fire": true
  },
  {
    "id": "N1",
    "prompt": "plain negative",
    "should_fire": false
  }
]"#;
    let cases_path = temp.write_cases(cases_json);
    let out_dir = temp.path().join("artifacts");
    let expected_raw_prompt = "run\u{0000}\n\r\u{001B}[31m\u{007F}\u{0085}\u{009F}\u{00AD}\u{061C}\u{180E}\u{200B}\u{200F}\u{202A}\u{202E}\u{2060}\u{2069}\u{3164}\u{FEFF}\u{E0041}\u{E0100}|a`b";

    let mut outcomes = BTreeMap::new();
    outcomes.insert(
        expected_raw_prompt.to_owned(),
        vec![Ok(StreamOutput {
            exit_code: 0,
            stdout: skill_fire_stream("sample-skill"),
        })],
    );
    outcomes.insert(
        "plain negative".to_owned(),
        vec![Ok(StreamOutput {
            exit_code: 0,
            stdout: skill_no_fire_stream("sample-skill"),
        })],
    );

    let dirty_version = "claude\x1b[31m-1.0\u{200B}\u{202E}\u{E0041}`bad`";
    let runner = StubPromptRunner::new(dirty_version, "sample-skill", &skill_hash, outcomes);
    let config = TriggerEvalConfig {
        skill_path: skill_dir,
        cases_path,
        runs: 1,
        timeout_secs: 60,
        claude_bin: PathBuf::from("claude"),
        out_dir: Some(out_dir.clone()),
        yes: true,
        allow_live_provider: false,
    };

    let output = run_with_runner(&config, &runner);
    assert_eq!(output.exit_code, 0, "stderr: {}", output.stderr);
    assert_eq!(
        runner.call_count(),
        2,
        "runner must receive the unescaped original prompt"
    );

    assert_no_forbidden_display_chars(&output.stdout, "stdout", true);
    assert_no_forbidden_display_chars(&output.stderr, "stderr", true);
    assert!(output.stdout.contains("<U+001B>"));
    assert!(output.stdout.contains("<U+200B>"));
    assert!(output.stdout.contains("<U+202E>"));
    assert!(output.stdout.contains("<U+E0041>"));

    let report = fs::read_to_string(out_dir.join("trigger-report.md")).expect("read report MD");
    assert_no_forbidden_display_chars(&report, "trigger-report.md", true);
    assert!(report.contains("<U+001B>"));
    assert!(report.contains("<U+200B>"));
    assert!(report.contains("<U+E0041>"));
    assert!(report.contains("<U+E0100>"));
    assert!(
        report.contains("T<U+001B>[31m1<U+200B><U+E0041>\\|x\\`y"),
        "expected escaped markdown table id cell, got:\n{report}"
    );
    assert!(
        report.contains("\\|a\\`b"),
        "expected escaped markdown table prompt cell, got:\n{report}"
    );
    assert!(
        report.contains("`` claude<U+001B>[31m-1.0<U+200B><U+202E><U+E0041>`bad` ``"),
        "expected fenced inline code for cli_version containing backticks, got:\n{report}"
    );

    let json_bytes = fs::read(out_dir.join("trigger-results.json")).expect("read results JSON");
    let json_text = String::from_utf8(json_bytes.clone()).expect("valid UTF-8 results JSON");
    assert_no_forbidden_display_chars(&json_text, "trigger-results.json", false);
    assert!(json_text.contains("<U+001B>"));
    assert!(json_text.contains("<U+200B>"));
    assert!(json_text.contains("<U+E0041>"));
    assert!(json_text.contains("<U+E0100>"));
    assert!(!json_text.contains("\\u001b"));
    assert!(!json_text.contains("\\u001B"));
    let parsed = parse_json(&json_bytes, MAX_CLI_JSON_BYTES).expect("valid JSON");
    let root = parsed.as_object().expect("JSON object root");
    let parsed_version = root["cli_version"].as_str().expect("cli_version string");
    assert_no_forbidden_display_chars(parsed_version, "json cli_version", false);
    let parsed_cases = root["cases"].as_array().expect("cases array");
    let first_case = parsed_cases[0].as_object().expect("first case object");
    assert_no_forbidden_display_chars(
        first_case["id"].as_str().expect("case id"),
        "json case id",
        false,
    );
    assert_no_forbidden_display_chars(
        first_case["prompt"].as_str().expect("case prompt"),
        "json case prompt",
        false,
    );
}

#[cfg(unix)]
#[test]
fn cli_escapes_control_and_invisible_chars_in_version_and_stderr() {
    let temp = TempDirGuard::new("cli-escape");
    let (skill_dir, _skill_hash) = temp.write_skill("sample-skill", "Body.");
    let cases_path = temp.write_cases(
        r#"[
  {"id": "T1", "prompt": "trigger me", "should_fire": true}
]"#,
    );
    let out_dir = temp.path().join("artifacts");

    let bad_flag = "--bad\x1b[31m\u{200B}\u{E0041}";
    let err_out = Command::new(BIN_PATH)
        .args(["trigger-eval", bad_flag])
        .output()
        .expect("run unknown option");
    assert_eq!(exit_code(&err_out), 2);
    let err_stderr = stderr_text(&err_out);
    assert_no_forbidden_display_chars(&err_stderr, "unknown option stderr", true);
    assert!(err_stderr.contains("<U+001B>"));
    assert!(err_stderr.contains("<U+200B>"));
    assert!(err_stderr.contains("<U+E0041>"));

    let dup_cases = temp.path().join("dup-cases.json");
    fs::write(
        &dup_cases,
        br#"[{"id":"a\u001b[31m\u200b","prompt":"x","should_fire":true},{"id":"a\u001b[31m\u200b","prompt":"y","should_fire":false}]"#,
    )
    .expect("write dup cases");
    let dup_out = Command::new(BIN_PATH)
        .args(["trigger-eval", "--skill"])
        .arg(&skill_dir)
        .arg("--cases")
        .arg(&dup_cases)
        .output()
        .expect("run dup cases");
    assert_eq!(exit_code(&dup_out), 2);
    let dup_stderr = stderr_text(&dup_out);
    assert_no_forbidden_display_chars(&dup_stderr, "dup case stderr", true);
    assert!(dup_stderr.contains("<U+001B>"));
    assert!(dup_stderr.contains("<U+200B>"));

    let fake_bin = write_executable_script(
        temp.path(),
        "fake-claude-escape.sh",
        "#!/bin/sh\n\
if [ \"$1\" = \"--version\" ]; then\n\
  printf 'claude\\033[31m\\342\\200\\213\\363\\240\\201\\201 1.0\\n'\n\
  exit 0\n\
fi\n\
printf '%s\\n' '{\"type\":\"assistant\",\"message\":{\"content\":[{\"type\":\"tool_use\",\"name\":\"Skill\",\"input\":{\"skill\":\"sample-skill\"}}]}}'\n\
exit 0\n",
    );
    let live_out = Command::new(BIN_PATH)
        .args(["trigger-eval", "--skill"])
        .arg(&skill_dir)
        .arg("--cases")
        .arg(&cases_path)
        .arg("--claude-bin")
        .arg(&fake_bin)
        .arg("--out-dir")
        .arg(&out_dir)
        .args(["--runs", "1", "--yes", "--allow-live-provider"])
        .output()
        .expect("run fake claude escape");
    assert_eq!(
        exit_code(&live_out),
        0,
        "stderr: {}",
        stderr_text(&live_out)
    );
    let out_stdout = stdout_text(&live_out);
    assert_no_forbidden_display_chars(&out_stdout, "cli stdout", true);
    assert!(out_stdout.contains("<U+001B>"));
    assert!(out_stdout.contains("<U+200B>"));
    assert!(out_stdout.contains("<U+E0041>"));

    let report = fs::read_to_string(out_dir.join("trigger-report.md")).expect("read report MD");
    assert_no_forbidden_display_chars(&report, "cli report MD", true);
    let json_text =
        fs::read_to_string(out_dir.join("trigger-results.json")).expect("read results JSON");
    assert_no_forbidden_display_chars(&json_text, "cli results JSON", false);
}

#[cfg(unix)]
#[test]
fn cli_does_not_hang_when_grandchild_holds_stdout_after_exit() {
    let temp = TempDirGuard::new("pipe-drain-exit");
    let (skill_dir, _skill_hash) = temp.write_skill("sample-skill", "Body.");
    let cases_path = temp.write_cases(
        r#"[
  {"id": "T1", "prompt": "trigger me", "should_fire": true}
]"#,
    );
    let out_dir = temp.path().join("artifacts");
    let pid_file = temp.path().join("grandchild-exit.pid");
    let _pid_guard = PidFileGuard {
        pid_file: pid_file.clone(),
    };

    let script = format!(
        "#!/bin/sh\n\
if [ \"$1\" = \"--version\" ]; then\n\
  echo 'fake-claude 1.0'\n\
  exit 0\n\
fi\n\
sleep 10 &\n\
echo $! > \"{}\"\n\
printf '%s\\n' '{{\"type\":\"assistant\",\"message\":{{\"content\":[{{\"type\":\"tool_use\",\"name\":\"Skill\",\"input\":{{\"skill\":\"sample-skill\"}}}}]}}}}'\n\
exit 0\n",
        pid_file.display()
    );
    let fake_bin = write_executable_script(temp.path(), "fake-grandchild-exit.sh", &script);

    let start = Instant::now();
    let output = Command::new(BIN_PATH)
        .args(["trigger-eval", "--skill"])
        .arg(&skill_dir)
        .arg("--cases")
        .arg(&cases_path)
        .arg("--claude-bin")
        .arg(&fake_bin)
        .arg("--out-dir")
        .arg(&out_dir)
        .args([
            "--runs",
            "1",
            "--timeout-secs",
            "2",
            "--yes",
            "--allow-live-provider",
        ])
        .output()
        .expect("run grandchild exit test");
    let elapsed = start.elapsed();

    assert!(
        elapsed < Duration::from_secs(6),
        "expected bounded pipe drain well under 10s grandchild sleep, took {elapsed:?}"
    );
    assert_eq!(exit_code(&output), 1, "stderr: {}", stderr_text(&output));
    let json_bytes = fs::read(out_dir.join("trigger-results.json")).expect("read results JSON");
    let parsed = parse_json(&json_bytes, MAX_CLI_JSON_BYTES).expect("valid JSON");
    let root = parsed.as_object().expect("JSON root object");
    assert_eq!(root["errored_runs"].as_u64(), Some(1));
    assert_eq!(root["verdict"].as_str(), Some("UNMEASURED / FAILED"));
}

#[cfg(unix)]
#[test]
fn cli_does_not_hang_when_grandchild_holds_stdout_after_timeout() {
    let temp = TempDirGuard::new("pipe-drain-timeout");
    let (skill_dir, _skill_hash) = temp.write_skill("sample-skill", "Body.");
    let cases_path = temp.write_cases(
        r#"[
  {"id": "T1", "prompt": "trigger me", "should_fire": true}
]"#,
    );
    let out_dir = temp.path().join("artifacts");
    let pid_file = temp.path().join("grandchild-timeout.pid");
    let _pid_guard = PidFileGuard {
        pid_file: pid_file.clone(),
    };

    let script = format!(
        "#!/bin/sh\n\
if [ \"$1\" = \"--version\" ]; then\n\
  echo 'fake-claude 1.0'\n\
  exit 0\n\
fi\n\
sleep 10 &\n\
echo $! > \"{}\"\n\
exec sleep 10\n",
        pid_file.display()
    );
    let fake_bin = write_executable_script(temp.path(), "fake-grandchild-timeout.sh", &script);

    let start = Instant::now();
    let output = Command::new(BIN_PATH)
        .args(["trigger-eval", "--skill"])
        .arg(&skill_dir)
        .arg("--cases")
        .arg(&cases_path)
        .arg("--claude-bin")
        .arg(&fake_bin)
        .arg("--out-dir")
        .arg(&out_dir)
        .args([
            "--runs",
            "1",
            "--timeout-secs",
            "1",
            "--yes",
            "--allow-live-provider",
        ])
        .output()
        .expect("run grandchild timeout test");
    let elapsed = start.elapsed();

    assert!(
        elapsed < Duration::from_secs(5),
        "expected timed-out child with grandchild pipe to return promptly, took {elapsed:?}"
    );
    assert_eq!(exit_code(&output), 1, "stderr: {}", stderr_text(&output));
    let json_bytes = fs::read(out_dir.join("trigger-results.json")).expect("read results JSON");
    let parsed = parse_json(&json_bytes, MAX_CLI_JSON_BYTES).expect("valid JSON");
    let root = parsed.as_object().expect("JSON root object");
    assert_eq!(root["errored_runs"].as_u64(), Some(1));
    assert_eq!(root["verdict"].as_str(), Some("UNMEASURED / FAILED"));
}

#[cfg(unix)]
#[test]
fn cli_does_not_hang_when_version_grandchild_holds_stdout() {
    let temp = TempDirGuard::new("pipe-drain-version");
    let (skill_dir, _skill_hash) = temp.write_skill("sample-skill", "Body.");
    let cases_path = temp.write_cases(
        r#"[
  {"id": "T1", "prompt": "trigger me", "should_fire": true}
]"#,
    );
    let pid_file = temp.path().join("grandchild-version.pid");
    let _pid_guard = PidFileGuard {
        pid_file: pid_file.clone(),
    };

    let script = format!(
        "#!/bin/sh\n\
sleep 10 &\n\
echo $! > \"{}\"\n\
echo 'fake-claude 1.0'\n\
exit 0\n",
        pid_file.display()
    );
    let fake_bin = write_executable_script(temp.path(), "fake-grandchild-version.sh", &script);

    let start = Instant::now();
    let output = Command::new(BIN_PATH)
        .args(["trigger-eval", "--skill"])
        .arg(&skill_dir)
        .arg("--cases")
        .arg(&cases_path)
        .arg("--claude-bin")
        .arg(&fake_bin)
        .args([
            "--runs",
            "1",
            "--timeout-secs",
            "2",
            "--yes",
            "--allow-live-provider",
        ])
        .output()
        .expect("run grandchild version test");
    let elapsed = start.elapsed();

    assert!(
        elapsed < Duration::from_secs(6),
        "expected bounded version pipe drain well under 10s grandchild sleep, took {elapsed:?}"
    );
    assert_eq!(exit_code(&output), 1, "stderr: {}", stderr_text(&output));
}

#[test]
fn cli_handles_missing_folder_bad_bytes_huge_input_and_killed_program() {
    let temp = TempDirGuard::new("adversarial-basics");
    let (skill_dir, _skill_hash) = temp.write_skill("sample-skill", "Body.");
    let valid_cases = temp.write_cases(
        r#"[
  {"id": "T1", "prompt": "trigger me", "should_fire": true}
]"#,
    );

    // Missing folder (--skill /nonexistent)
    let missing_skill = temp.path().join("does-not-exist");
    let missing_out = Command::new(BIN_PATH)
        .args(["trigger-eval", "--skill"])
        .arg(&missing_skill)
        .arg("--cases")
        .arg(&valid_cases)
        .output()
        .expect("run missing skill");
    assert_eq!(exit_code(&missing_out), 1);
    assert!(!stderr_text(&missing_out).is_empty());

    // Bad bytes: invalid UTF-8 SKILL.md
    let bad_utf8_skill_dir = temp.path().join("bad-utf8-skill");
    fs::create_dir_all(&bad_utf8_skill_dir).expect("create bad utf8 skill dir");
    fs::write(bad_utf8_skill_dir.join("SKILL.md"), [0xFF, 0xFE, 0x80])
        .expect("write bad utf8 SKILL.md");
    let bad_skill_out = Command::new(BIN_PATH)
        .args(["trigger-eval", "--skill"])
        .arg(&bad_utf8_skill_dir)
        .arg("--cases")
        .arg(&valid_cases)
        .output()
        .expect("run bad utf8 skill");
    assert_eq!(exit_code(&bad_skill_out), 1);
    assert!(
        stderr_text(&bad_skill_out).contains("UTF-8"),
        "stderr: {}",
        stderr_text(&bad_skill_out)
    );

    // Bad bytes: invalid UTF-8 cases.json
    let bad_utf8_cases = temp.path().join("bad-utf8-cases.json");
    fs::write(&bad_utf8_cases, [b'[', 0xFF, b']']).expect("write bad utf8 cases.json");
    let bad_cases_out = Command::new(BIN_PATH)
        .args(["trigger-eval", "--skill"])
        .arg(&skill_dir)
        .arg("--cases")
        .arg(&bad_utf8_cases)
        .output()
        .expect("run bad utf8 cases");
    assert_eq!(exit_code(&bad_cases_out), 2);
    assert!(
        stderr_text(&bad_cases_out).contains("UTF-8"),
        "stderr: {}",
        stderr_text(&bad_cases_out)
    );

    // Huge input: cases.json > MAX_CLI_JSON_BYTES
    let huge_cases = temp.path().join("huge-cases.json");
    let mut huge_bytes = Vec::with_capacity(MAX_CLI_JSON_BYTES + 1);
    huge_bytes.push(b'[');
    huge_bytes.resize(MAX_CLI_JSON_BYTES + 1, b' ');
    fs::write(&huge_cases, &huge_bytes).expect("write huge cases.json");
    let huge_cases_out = Command::new(BIN_PATH)
        .args(["trigger-eval", "--skill"])
        .arg(&skill_dir)
        .arg("--cases")
        .arg(&huge_cases)
        .output()
        .expect("run huge cases");
    assert_eq!(exit_code(&huge_cases_out), 2);
    assert!(
        stderr_text(&huge_cases_out).contains("exceeds limit"),
        "stderr: {}",
        stderr_text(&huge_cases_out)
    );

    #[cfg(unix)]
    {
        // Huge input: stream-json stdout > MAX_CLI_JSON_BYTES
        let huge_stream_file = temp.path().join("huge-stream.jsonl");
        let padding = "x".repeat(MAX_CLI_JSON_BYTES + 1024);
        let huge_stream = format!("{{\"type\":\"assistant\",\"text\":\"{padding}\"}}\n");
        fs::write(&huge_stream_file, huge_stream.as_bytes()).expect("write huge stream file");
        let huge_out_dir = temp.path().join("huge-artifacts");
        let huge_bin = write_executable_script(
            temp.path(),
            "fake-huge-stdout.sh",
            &format!(
                "#!/bin/sh\nif [ \"$1\" = \"--version\" ]; then echo 'fake 1.0'; exit 0; fi\ncat \"{}\"\nexit 0\n",
                huge_stream_file.display()
            ),
        );
        let huge_stdout_out = Command::new(BIN_PATH)
            .args(["trigger-eval", "--skill"])
            .arg(&skill_dir)
            .arg("--cases")
            .arg(&valid_cases)
            .arg("--claude-bin")
            .arg(&huge_bin)
            .arg("--out-dir")
            .arg(&huge_out_dir)
            .args(["--runs", "1", "--yes", "--allow-live-provider"])
            .output()
            .expect("run huge stdout");
        assert_eq!(exit_code(&huge_stdout_out), 1);
        let parsed = parse_json(
            &fs::read(huge_out_dir.join("trigger-results.json")).expect("read huge JSON"),
            MAX_CLI_JSON_BYTES,
        )
        .expect("valid huge JSON");
        assert_eq!(
            parsed.as_object().unwrap()["errored_runs"].as_u64(),
            Some(1)
        );
        assert_eq!(
            parsed.as_object().unwrap()["verdict"].as_str(),
            Some("UNMEASURED / FAILED")
        );

        // Killed program (self-terminated by SIGTERM)
        let killed_out_dir = temp.path().join("killed-artifacts");
        let killed_bin = write_executable_script(
            temp.path(),
            "fake-killed.sh",
            "#!/bin/sh\nif [ \"$1\" = \"--version\" ]; then echo 'fake 1.0'; exit 0; fi\nkill -TERM $$\n",
        );
        let killed_out = Command::new(BIN_PATH)
            .args(["trigger-eval", "--skill"])
            .arg(&skill_dir)
            .arg("--cases")
            .arg(&valid_cases)
            .arg("--claude-bin")
            .arg(&killed_bin)
            .arg("--out-dir")
            .arg(&killed_out_dir)
            .args(["--runs", "1", "--yes", "--allow-live-provider"])
            .output()
            .expect("run killed program");
        assert_eq!(exit_code(&killed_out), 1);
        let parsed_killed = parse_json(
            &fs::read(killed_out_dir.join("trigger-results.json")).expect("read killed JSON"),
            MAX_CLI_JSON_BYTES,
        )
        .expect("valid killed JSON");
        assert_eq!(
            parsed_killed.as_object().unwrap()["errored_runs"].as_u64(),
            Some(1)
        );
        assert_eq!(
            parsed_killed.as_object().unwrap()["verdict"].as_str(),
            Some("UNMEASURED / FAILED")
        );
    }
}
