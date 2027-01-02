//! End-to-end CLI and in-process runner tests for `coco-skill-tools trigger-eval`.
#![forbid(unsafe_code)]

use std::collections::BTreeMap;
use std::fs;
use std::path::{Path, PathBuf};
use std::process::{Command, Output};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::Mutex;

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
