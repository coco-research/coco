//! CLI parsing, dry-run billing disclosure, isolated runner wiring, and orchestration.
#![forbid(unsafe_code)]

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::sync::Mutex;
use std::time::Duration;

use coco_core::json::MAX_CLI_JSON_BYTES;

use super::artifacts::{validate_out_dir, write_artifacts};
use super::env::{build_sanitized_env, SanitizedEnvSpec};
use super::exec::{build_claude_args, run_isolated_command, verify_claude_cli};
use super::inputs::{load_cases, load_skill_spec, SkillSpec};
use super::report::{
    escape_display_text, format_summary_stdout, render_report_markdown, render_results_json,
};
use super::sandbox::ScratchWorkspace;
use super::stream::{
    build_summary, execute_eval_cases, EvalCase, PromptRunOutcome, PromptRunRequest, PromptRunner,
    SkillIntegrityPin, StreamOutput,
};
use crate::CliOutput;

/// Default number of runs executed for each evaluation case.
pub const DEFAULT_RUNS: u64 = 3;
/// Minimum allowed number of runs executed for each evaluation case.
pub const MIN_RUNS: u64 = 1;
/// Maximum allowed number of runs executed for each evaluation case.
pub const MAX_RUNS: u64 = 50;

/// Default timeout per prompt run in seconds.
pub const DEFAULT_TIMEOUT_SECS: u64 = 60;
/// Minimum allowed timeout per prompt run in seconds.
pub const MIN_TIMEOUT_SECS: u64 = 1;
/// Maximum allowed timeout per prompt run in seconds.
pub const MAX_TIMEOUT_SECS: u64 = 600;

const VERSION_TIMEOUT_SECS: u64 = 60;
const BILLING_DISCLOSURE: &str =
    "billing: scratch HOME has no signed-in plan; live execution is billed to your API key";
const USAGE: &str = "\
usage: coco-skill-tools trigger-eval --skill <path> --cases <cases.json> --max-budget-usd <amount> [--runs <N>] [--timeout-secs <S>] [--claude-bin <path>] [--auth-env <VAR>] [--out-dir <dir>] [--yes] [--allow-live-provider]

Billing:
  Isolated runs execute under a clean scratch HOME with no signed-in plan, so
  live runs are billed directly to your API key (for example ANTHROPIC_API_KEY).
  --max-budget-usd <amount> is required (positive finite decimal USD cap per
  prompt run; aggregate spend cap across all runs is planned_runs * amount)
  and passed directly to the Claude CLI as --max-budget-usd <amount>.

Consent:
  Default mode is dry-run (no subprocesses spawned, zero API spend).
  Live execution requires BOTH --yes AND --allow-live-provider.";

/// Parsed configuration for a `trigger-eval` invocation.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct TriggerEvalConfig {
    /// Path to a skill directory containing `SKILL.md` or directly to `SKILL.md`.
    pub skill_path: PathBuf,
    /// Path to the JSON array of prompt evaluation cases.
    pub cases_path: PathBuf,
    /// Required positive finite decimal USD budget cap passed to `--max-budget-usd`.
    pub max_budget_usd: String,
    /// Number of runs executed for each prompt case.
    pub runs: u64,
    /// Maximum runtime in seconds allowed for each prompt run.
    pub timeout_secs: u64,
    /// Executable path or name used by the live CLI runner.
    pub claude_bin: PathBuf,
    /// Optional allow-listed auth env variable name forwarded to the isolated CLI.
    pub auth_env: Option<String>,
    /// Optional directory where `trigger-results.json` and `trigger-report.md` are written.
    pub out_dir: Option<PathBuf>,
    /// Confirmation flag required alongside `allow_live_provider` to leave dry-run mode.
    pub yes: bool,
    /// Explicit live-provider consent flag required alongside `yes` to run live evaluations.
    pub allow_live_provider: bool,
}

enum ParsedCli {
    Help,
    Config(TriggerEvalConfig),
}

struct ProcessClaudeRunner {
    claude_bin: PathBuf,
    auth_env_var: Option<String>,
    verified: Mutex<bool>,
}

impl ProcessClaudeRunner {
    fn new(claude_bin: PathBuf, auth_env_var: Option<String>) -> Self {
        Self {
            claude_bin,
            auth_env_var,
            verified: Mutex::new(false),
        }
    }
}

impl PromptRunner for ProcessClaudeRunner {
    fn cli_version(&self) -> Result<String, String> {
        let info = verify_claude_cli(&self.claude_bin, Duration::from_secs(VERSION_TIMEOUT_SECS))?;
        let mut verified = self
            .verified
            .lock()
            .map_err(|_| "claude CLI verification lock poisoned".to_owned())?;
        *verified = true;
        Ok(info.version)
    }

    fn run_prompt(&self, request: &PromptRunRequest) -> PromptRunOutcome {
        let verified = self
            .verified
            .lock()
            .map_err(|_| "claude CLI verification lock poisoned".to_owned())?;
        if !*verified {
            return Err("claude CLI has not passed flag verification".to_owned());
        }
        drop(verified);

        let parent_env: BTreeMap<String, String> = std::env::vars_os()
            .filter_map(|(k, v)| Some((k.into_string().ok()?, v.into_string().ok()?)))
            .collect();
        let spec = SanitizedEnvSpec {
            scratch_home: &request.scratch_home,
            scratch_tmp: &request.scratch_tmp,
            scratch_config: &request.scratch_config,
            auth_env_var: self.auth_env_var.as_deref(),
        };
        let env = build_sanitized_env(&spec, &parent_env)?;
        let args = build_claude_args(&request.prompt, &request.max_budget_usd)?;
        let out = run_isolated_command(
            &self.claude_bin,
            &args,
            &request.scratch_project,
            &env,
            Duration::from_secs(request.timeout_secs),
            MAX_CLI_JSON_BYTES,
        )?;
        StreamOutput::from_bytes(out.exit_code, &out.stdout)
    }
}

/// Entry point for `coco-skill-tools trigger-eval`.
pub fn run_cli(args: &[String]) -> CliOutput {
    let config = match parse_args(args) {
        Ok(ParsedCli::Help) => return CliOutput::ok(USAGE.to_owned()),
        Ok(ParsedCli::Config(config)) => config,
        Err(message) => {
            return CliOutput::error(format!("{}\n{USAGE}", escape_display_text(&message)));
        }
    };
    if !config.yes || !config.allow_live_provider {
        return run_dry_run(&config);
    }
    let runner = ProcessClaudeRunner::new(config.claude_bin.clone(), config.auth_env.clone());
    run_with_runner(&config, &runner)
}

/// Execute dry-run preview or run an isolated evaluation with `runner`.
pub fn run_with_runner<R: PromptRunner>(config: &TriggerEvalConfig, runner: &R) -> CliOutput {
    if let Err(message) = validate_config_bounds(config) {
        return config_error(message);
    }
    if !config.yes || !config.allow_live_provider {
        return run_dry_run(config);
    }
    let (skill, cases, planned_runs, workspace) = match prepare_inputs(config) {
        Ok(prepared) => prepared,
        Err(output) => return output,
    };
    let cli_version = match runner.cli_version() {
        Ok(version) if !version.trim().is_empty() => version.trim().to_owned(),
        Ok(_) => return runtime_error("runner returned an empty CLI version".to_owned()),
        Err(message) => return runtime_error(format!("failed to verify CLI: {message}")),
    };
    let installed_skill_path = workspace.skill_dir().join("SKILL.md");
    let make_request = |case: &EvalCase| PromptRunRequest {
        prompt: case.prompt.clone(),
        skill_slug: skill.slug.clone(),
        scratch_project: workspace.root().to_path_buf(),
        scratch_home: workspace.root().to_path_buf(),
        scratch_tmp: workspace.tmp_dir().to_path_buf(),
        scratch_config: workspace.config_dir().to_path_buf(),
        installed_skill_path: installed_skill_path.clone(),
        timeout_secs: config.timeout_secs,
        max_budget_usd: config.max_budget_usd.clone(),
    };
    let case_results =
        match execute_eval_cases(&cases, config.runs, &skill.slug, make_request, runner) {
            Ok(results) => results,
            Err(message) => return runtime_error(message),
        };
    let (source_after, scratch_after) = match workspace.verify_after(&skill.skill_dir) {
        Ok(hashes) => hashes,
        Err(message) => return runtime_error(format!("integrity check failed: {message}")),
    };
    let pin = workspace.integrity();
    if pin.source_before != pin.scratch_before
        || source_after != pin.source_before
        || scratch_after != pin.scratch_before
    {
        return runtime_error(format!(
            "integrity check failed: skill hashes diverged (source_before={}, installed_before={}, source_after={}, installed_after={})",
            pin.source_before, pin.scratch_before, source_after, scratch_after
        ));
    }
    let integrity = SkillIntegrityPin {
        skill_path: skill.source_path,
        skill_slug: skill.slug,
        skill_sha256_before: pin.source_before.clone(),
        installed_skill_sha256: pin.scratch_before.clone(),
        skill_sha256_after: source_after,
    };
    let summary = match build_summary(
        integrity,
        cli_version,
        config.runs,
        config.timeout_secs,
        planned_runs,
        case_results,
    ) {
        Ok(summary) => summary,
        Err(message) => return runtime_error(message),
    };
    if let Some(ref out_dir) = config.out_dir {
        let json_text = match render_results_json(&summary, &config.max_budget_usd) {
            Ok(text) => text,
            Err(message) => return runtime_error(message),
        };
        let report_text = render_report_markdown(&summary, &config.max_budget_usd);
        if let Err(message) = write_artifacts(out_dir, &skill.skill_dir, &json_text, &report_text) {
            return runtime_error(message);
        }
    }
    let stdout = format_summary_stdout(&summary, &config.max_budget_usd);
    let stderr = if summary.exit_code == 0 {
        String::new()
    } else {
        format!(
            "trigger-eval verdict: {}",
            escape_display_text(&summary.verdict)
        )
    };
    CliOutput {
        exit_code: summary.exit_code,
        stdout,
        stderr,
    }
}

fn prepare_inputs(
    config: &TriggerEvalConfig,
) -> Result<(SkillSpec, Vec<EvalCase>, u64, ScratchWorkspace), CliOutput> {
    let skill = load_skill_spec(&config.skill_path).map_err(runtime_error)?;
    let cases = load_cases(&config.cases_path).map_err(config_error)?;
    if let Some(ref out_dir) = config.out_dir {
        validate_out_dir(out_dir, &skill.skill_dir).map_err(config_error)?;
    }
    let planned_runs = (cases.len() as u64)
        .checked_mul(config.runs)
        .ok_or_else(|| config_error("planned run count overflow".to_owned()))?;
    let workspace =
        ScratchWorkspace::create(&skill.skill_dir, &skill.slug).map_err(runtime_error)?;
    Ok((skill, cases, planned_runs, workspace))
}

fn run_dry_run(config: &TriggerEvalConfig) -> CliOutput {
    if let Err(message) = validate_config_bounds(config) {
        return config_error(message);
    }
    let (skill, cases, planned_runs, workspace) = match prepare_inputs(config) {
        Ok(prepared) => prepared,
        Err(output) => return output,
    };
    let positive_cases = cases.iter().filter(|case| case.should_fire).count() as u64;
    let negative_cases = cases.len() as u64 - positive_cases;
    let escaped_budget = escape_display_text(&config.max_budget_usd);
    let stdout = format!(
        "mode: dry-run (no live provider calls executed)\n\
{BILLING_DISCLOSURE}\n\
skill_path: {}\n\
skill_slug: {}\n\
skill_sha256_before: {}\n\
positive_cases: {positive_cases}\n\
negative_cases: {negative_cases}\n\
cases: {}\n\
runs_per_case: {}\n\
planned_runs: {} * {} = {planned_runs}\n\
max_budget_usd: {escaped_budget} (per run; aggregate cap across {planned_runs} runs = {planned_runs} * {escaped_budget})\n\
live_consent: pass both --yes and --allow-live-provider to execute live runs",
        escape_display_text(&skill.source_path.display().to_string()),
        escape_display_text(&skill.slug),
        escape_display_text(&workspace.integrity().source_before),
        cases.len(),
        config.runs,
        cases.len(),
        config.runs,
    );
    CliOutput::ok(stdout)
}

fn config_error(message: String) -> CliOutput {
    CliOutput::error(escape_display_text(&message))
}

fn runtime_error(stderr: String) -> CliOutput {
    CliOutput {
        exit_code: 1,
        stdout: String::new(),
        stderr: escape_display_text(&stderr),
    }
}

fn parse_args(args: &[String]) -> Result<ParsedCli, String> {
    let mut skill_path: Option<PathBuf> = None;
    let mut cases_path: Option<PathBuf> = None;
    let mut max_budget_usd: Option<String> = None;
    let mut runs: Option<u64> = None;
    let mut timeout_secs: Option<u64> = None;
    let mut claude_bin: Option<PathBuf> = None;
    let mut auth_env: Option<String> = None;
    let mut out_dir: Option<PathBuf> = None;
    let mut yes = false;
    let mut allow_live_provider = false;

    let mut index = 0usize;
    while index < args.len() {
        match args[index].as_str() {
            "-h" | "--help" => return Ok(ParsedCli::Help),
            "--skill" => assign_once(
                &mut skill_path,
                PathBuf::from(next_val(args, &mut index, "--skill")?),
                "--skill",
            )?,
            "--cases" => assign_once(
                &mut cases_path,
                PathBuf::from(next_val(args, &mut index, "--cases")?),
                "--cases",
            )?,
            "--max-budget-usd" => assign_once(
                &mut max_budget_usd,
                next_val(args, &mut index, "--max-budget-usd")?.to_owned(),
                "--max-budget-usd",
            )?,
            "--runs" => assign_once(
                &mut runs,
                parse_bounded_u64(
                    next_val(args, &mut index, "--runs")?,
                    "--runs",
                    MIN_RUNS,
                    MAX_RUNS,
                )?,
                "--runs",
            )?,
            "--timeout-secs" => assign_once(
                &mut timeout_secs,
                parse_bounded_u64(
                    next_val(args, &mut index, "--timeout-secs")?,
                    "--timeout-secs",
                    MIN_TIMEOUT_SECS,
                    MAX_TIMEOUT_SECS,
                )?,
                "--timeout-secs",
            )?,
            "--claude-bin" => assign_once(
                &mut claude_bin,
                PathBuf::from(next_val(args, &mut index, "--claude-bin")?),
                "--claude-bin",
            )?,
            "--auth-env" => assign_once(
                &mut auth_env,
                next_val(args, &mut index, "--auth-env")?.to_owned(),
                "--auth-env",
            )?,
            "--out-dir" => assign_once(
                &mut out_dir,
                PathBuf::from(next_val(args, &mut index, "--out-dir")?),
                "--out-dir",
            )?,
            "--yes" => yes = true,
            "--allow-live-provider" => allow_live_provider = true,
            other => return Err(format!("unknown option: {other}")),
        }
        index += 1;
    }

    let config = TriggerEvalConfig {
        skill_path: skill_path.ok_or_else(|| "missing required option: --skill".to_owned())?,
        cases_path: cases_path.ok_or_else(|| "missing required option: --cases".to_owned())?,
        max_budget_usd: max_budget_usd
            .ok_or_else(|| "missing required option: --max-budget-usd".to_owned())?,
        runs: runs.unwrap_or(DEFAULT_RUNS),
        timeout_secs: timeout_secs.unwrap_or(DEFAULT_TIMEOUT_SECS),
        claude_bin: claude_bin.unwrap_or_else(|| PathBuf::from("claude")),
        auth_env,
        out_dir,
        yes,
        allow_live_provider,
    };
    validate_config_bounds(&config)?;
    Ok(ParsedCli::Config(config))
}

fn next_val<'a>(args: &'a [String], index: &mut usize, flag: &str) -> Result<&'a str, String> {
    *index += 1;
    let value = args
        .get(*index)
        .ok_or_else(|| format!("missing value for {flag}"))?;
    if value.is_empty() {
        return Err(format!("{flag} value must not be empty"));
    }
    if value == "-h" || value.starts_with("--") {
        return Err(format!("missing value for {flag}"));
    }
    Ok(value.as_str())
}

fn assign_once<T>(slot: &mut Option<T>, value: T, flag: &str) -> Result<(), String> {
    if slot.is_some() {
        return Err(format!("duplicate option: {flag}"));
    }
    *slot = Some(value);
    Ok(())
}

fn parse_bounded_u64(raw: &str, flag: &str, min: u64, max: u64) -> Result<u64, String> {
    if raw.is_empty() || !raw.bytes().all(|b| b.is_ascii_digit()) {
        return Err(format!("{flag} must be an integer between {min} and {max}"));
    }
    let value = raw
        .parse::<u64>()
        .map_err(|_| format!("{flag} must be an integer between {min} and {max}"))?;
    if value < min || value > max {
        return Err(format!(
            "{flag} must be between {min} and {max}, got {value}"
        ));
    }
    Ok(value)
}

fn validate_config_bounds(config: &TriggerEvalConfig) -> Result<(), String> {
    if config.skill_path.as_os_str().is_empty() {
        return Err("--skill must not be empty".to_owned());
    }
    if config.cases_path.as_os_str().is_empty() {
        return Err("--cases must not be empty".to_owned());
    }
    let _ = build_claude_args("budget-check", &config.max_budget_usd)?;
    if config.runs < MIN_RUNS || config.runs > MAX_RUNS {
        return Err(format!(
            "--runs must be between {MIN_RUNS} and {MAX_RUNS}, got {}",
            config.runs
        ));
    }
    if config.timeout_secs < MIN_TIMEOUT_SECS || config.timeout_secs > MAX_TIMEOUT_SECS {
        return Err(format!(
            "--timeout-secs must be between {MIN_TIMEOUT_SECS} and {MAX_TIMEOUT_SECS}, got {}",
            config.timeout_secs
        ));
    }
    if config.claude_bin.as_os_str().is_empty() {
        return Err("--claude-bin must not be empty".to_owned());
    }
    if let Some(ref auth_var) = config.auth_env {
        let dummy = Path::new("/nonexistent-coco-check");
        let spec = SanitizedEnvSpec {
            scratch_home: dummy,
            scratch_tmp: dummy,
            scratch_config: dummy,
            auth_env_var: Some(auth_var.as_str()),
        };
        let _ = build_sanitized_env(&spec, &BTreeMap::new())?;
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::trigger_eval::artifacts::tests::{create_private_dir, write_private_file, TestDir};
    use crate::trigger_eval::exec::REQUIRED_CLAUDE_FLAGS;
    use crate::trigger_eval::report::{REPORT_MD_NAME, RESULTS_JSON_NAME};
    use crate::trigger_eval::stream::StubRunner;
    use coco_core::json::parse_json;
    use std::fs;

    const SLUG: &str = "demo-skill";
    const SKILL_MD: &[u8] = b"---\nname: demo-skill\ndescription: demo\n---\n# Demo\n";
    const FIRE_STREAM: &str = "{\"type\":\"system\",\"subtype\":\"init\"}\n\
{\"type\":\"assistant\",\"message\":{\"role\":\"assistant\",\"content\":[{\"type\":\"tool_use\",\"id\":\"t1\",\"name\":\"Skill\",\"input\":{\"skill\":\"demo-skill\"}}]}}\n\
{\"type\":\"result\",\"subtype\":\"success\",\"is_error\":false}\n";
    const NO_FIRE_STREAM: &str = "{\"type\":\"system\",\"subtype\":\"init\"}\n\
{\"type\":\"assistant\",\"message\":{\"role\":\"assistant\",\"content\":[{\"type\":\"text\",\"text\":\"no\"}]}}\n\
{\"type\":\"result\",\"subtype\":\"success\",\"is_error\":false}\n";
    const SPOOF_STREAM: &str = "{\"skill\":\"demo-skill\",\"triggered\":true}\n\
{\"type\":\"result\",\"subtype\":\"success\",\"is_error\":false}\n";
    const CUT_STREAM: &str = "{\"type\":\"assistant\",\"message\":{\"role\":\"assistant\",\"content\":[{\"type\":\"tool_use\",\"id\":\"t1\",\"name\":\"Skill\",\"input\":{\"skill\":\"demo-skill\"}}]}}\n";

    fn make_fixture(label: &str, cases_bytes: &[u8]) -> (TestDir, PathBuf, PathBuf) {
        let root = TestDir::new(label);
        let skill_dir = root.0.join(SLUG);
        create_private_dir(&skill_dir);
        write_private_file(&skill_dir.join("SKILL.md"), SKILL_MD);
        let cases_path = root.0.join("cases.json");
        write_private_file(&cases_path, cases_bytes);
        (root, skill_dir, cases_path)
    }

    fn default_cases() -> &'static [u8] {
        br#"[{"id":"p1","prompt":"use demo","should_fire":true},{"id":"n1","prompt":"unrelated","should_fire":false}]"#
    }

    fn base_config(skill_path: PathBuf, cases_path: PathBuf) -> TriggerEvalConfig {
        TriggerEvalConfig {
            skill_path,
            cases_path,
            max_budget_usd: "0.75".to_owned(),
            runs: 1,
            timeout_secs: 30,
            claude_bin: PathBuf::from("claude"),
            auth_env: None,
            out_dir: None,
            yes: true,
            allow_live_provider: true,
        }
    }

    fn owned(items: &[&str]) -> Vec<String> {
        items.iter().map(|s| (*s).to_owned()).collect()
    }

    fn ok_stream(text: &str) -> Result<StreamOutput, String> {
        Ok(StreamOutput {
            exit_code: 0,
            stdout: text.to_owned(),
        })
    }

    #[test]
    fn help_discloses_api_key_billing_budget_and_dual_consent() {
        for flag in ["--help", "-h"] {
            let out = run_cli(&owned(&[flag]));
            assert_eq!(out.exit_code, 0);
            assert!(out.stdout.contains("--max-budget-usd"));
            assert!(out.stdout.contains("API key"));
            assert!(out.stdout.contains("scratch HOME"));
            assert!(out.stdout.contains("dry-run"));
            assert!(out.stdout.contains("--yes"));
            assert!(out.stdout.contains("--allow-live-provider"));
        }
    }

    #[test]
    fn missing_or_invalid_budget_and_auth_env_exit_2() {
        let (_root, skill_dir, cases) = make_fixture("budget", default_cases());
        let skill_s = skill_dir.to_str().unwrap();
        let cases_s = cases.to_str().unwrap();

        let missing = run_cli(&owned(&["--skill", skill_s, "--cases", cases_s]));
        assert_eq!(missing.exit_code, 2);
        assert!(missing.stderr.contains("--max-budget-usd"));

        for bad in ["", "0", "0.00", "-1", "+1", "abc", "NaN", "inf", "01", "1."] {
            let out = run_cli(&owned(&[
                "--skill",
                skill_s,
                "--cases",
                cases_s,
                "--max-budget-usd",
                bad,
            ]));
            assert_eq!(out.exit_code, 2, "bad={bad}");
        }

        let bad_auth = run_cli(&owned(&[
            "--skill",
            skill_s,
            "--cases",
            cases_s,
            "--max-budget-usd",
            "0.50",
            "--auth-env",
            "LD_PRELOAD",
        ]));
        assert_eq!(bad_auth.exit_code, 2);
        assert!(bad_auth.stderr.contains("auth env"));

        let missing_val = run_cli(&owned(&[
            "--skill",
            skill_s,
            "--cases",
            cases_s,
            "--max-budget-usd",
            "0.50",
            "--claude-bin",
            "--yes",
            "--allow-live-provider",
        ]));
        assert_eq!(missing_val.exit_code, 2);
        assert!(missing_val
            .stderr
            .contains("missing value for --claude-bin"));
    }

    #[test]
    fn dry_run_discloses_billing_cases_times_runs_and_never_calls_runner() {
        let (root, skill_dir, cases) = make_fixture("dry", default_cases());
        let out_dir = root.0.join("unused-out");
        let skill_s = skill_dir.to_str().unwrap();
        let cases_s = cases.to_str().unwrap();
        let out_s = out_dir.to_str().unwrap();

        for extra in [&[][..], &["--yes"][..], &["--allow-live-provider"][..]] {
            let mut args = vec![
                "--skill",
                skill_s,
                "--cases",
                cases_s,
                "--max-budget-usd",
                "1.25",
                "--runs",
                "4",
                "--out-dir",
                out_s,
            ];
            args.extend_from_slice(extra);
            let out = run_cli(&owned(&args));
            assert_eq!(out.exit_code, 0, "{extra:?}: {}", out.stderr);
            assert!(out
                .stdout
                .contains("mode: dry-run (no live provider calls executed)"));
            assert!(out.stdout.contains(BILLING_DISCLOSURE));
            assert!(out.stdout.contains("planned_runs: 2 * 4 = 8"));
            assert!(out.stdout.contains(
                "max_budget_usd: 1.25 (per run; aggregate cap across 8 runs = 8 * 1.25)"
            ));
            assert!(out.stdout.contains("--yes"));
            assert!(out.stdout.contains("--allow-live-provider"));
            assert!(out.stdout.contains("skill_slug: demo-skill"));
            assert!(out.stdout.contains("skill_sha256_before: "));
            assert!(!out_dir.exists(), "dry-run must not write out_dir");
        }

        let mut cfg = base_config(skill_dir.join("SKILL.md"), cases);
        cfg.allow_live_provider = false;
        let runner = StubRunner::with_handler("stub-1", |_req, _idx| {
            panic!("runner must not be called in dry-run")
        });
        let out = run_with_runner(&cfg, &runner);
        assert_eq!(out.exit_code, 0);
        assert!(runner.recorded_requests().unwrap().is_empty());
    }

    #[test]
    fn stub_runner_pass_writes_atomic_reports_and_passes_request_fields() {
        let (root, skill_dir, cases) = make_fixture("pass", default_cases());
        let out_dir = root.0.join("out");
        let mut cfg = base_config(skill_dir, cases);
        cfg.out_dir = Some(out_dir.clone());
        cfg.max_budget_usd = "2.50".to_owned();

        let runner = StubRunner::from_outcomes(
            "stub-2.1\x1b[31m",
            [ok_stream(FIRE_STREAM), ok_stream(NO_FIRE_STREAM)],
        );
        let out = run_with_runner(&cfg, &runner);
        assert_eq!(out.exit_code, 0, "stderr={}", out.stderr);
        assert!(out.stdout.contains("verdict: MEASURED"));
        assert!(out.stdout.contains("recall: 1/1 (1.0000)"));
        assert!(out.stdout.contains("false_fire_rate: 0/1 (0.0000)"));
        assert!(out.stdout.contains("max_budget_usd: 2.50"));
        assert!(!out.stdout.contains('\x1b'));

        let reqs = runner.recorded_requests().unwrap();
        assert_eq!(reqs.len(), 2);
        for req in &reqs {
            assert_eq!(req.max_budget_usd, "2.50");
            assert_eq!(req.skill_slug, SLUG);
            assert!(req
                .installed_skill_path
                .ends_with(".claude/skills/demo-skill/SKILL.md"));
            assert_eq!(req.scratch_home, req.scratch_project);
            assert!(req.scratch_tmp.starts_with(&req.scratch_home));
            assert!(req.scratch_config.starts_with(&req.scratch_home));
        }

        let json_text = fs::read_to_string(out_dir.join(RESULTS_JSON_NAME)).unwrap();
        let parsed = parse_json(json_text.as_bytes(), MAX_CLI_JSON_BYTES).unwrap();
        let obj = parsed.as_object().unwrap();
        assert_eq!(obj["max_budget_usd"].as_str(), Some("2.50"));
        assert_eq!(obj["verdict"].as_str(), Some("MEASURED"));
        assert_eq!(obj["skill_sha256_before"], obj["installed_skill_sha256"]);
        assert_eq!(obj["skill_sha256_before"], obj["skill_sha256_after"]);
        let md = fs::read_to_string(out_dir.join(REPORT_MD_NAME)).unwrap();
        assert!(md.contains("max_budget_usd: `2.50`"));
        assert!(!md.contains('\x1b'));
        assert!(md.contains("<U+001B>"));
    }

    #[test]
    fn stub_runner_handles_spoof_cut_stream_errors_and_source_mutation() {
        let (root, skill_dir, cases) = make_fixture("spoof", default_cases());
        let cfg = base_config(skill_dir.clone(), cases.clone());

        let r_spoof = StubRunner::from_outcomes(
            "stub-1",
            [ok_stream(SPOOF_STREAM), ok_stream(NO_FIRE_STREAM)],
        );
        let out_spoof = run_with_runner(&cfg, &r_spoof);
        assert_eq!(out_spoof.exit_code, 0);
        assert!(out_spoof.stdout.contains("recall: 0/1 (0.0000)"));

        let r_cut =
            StubRunner::from_outcomes("stub-1", [ok_stream(CUT_STREAM), ok_stream(NO_FIRE_STREAM)]);
        let out_cut = run_with_runner(&cfg, &r_cut);
        assert_eq!(out_cut.exit_code, 1);
        assert!(out_cut.stdout.contains("errored_runs: 1"));
        assert!(out_cut.stdout.contains("UNMEASURED / FAILED"));

        let r_killed = StubRunner::from_outcomes(
            "stub-1",
            [
                Err("killed by timeout".to_owned()),
                ok_stream(NO_FIRE_STREAM),
            ],
        );
        assert_eq!(run_with_runner(&cfg, &r_killed).exit_code, 1);

        let tamper_dir = skill_dir.clone();
        let out_dir = root.0.join("mut-out");
        let mut mut_cfg = base_config(skill_dir, cases);
        mut_cfg.out_dir = Some(out_dir.clone());
        let r_mut = StubRunner::with_handler("stub-1", move |_req, idx| {
            if idx == 0 {
                write_private_file(&tamper_dir.join("extra.txt"), b"mutated");
                ok_stream(FIRE_STREAM)
            } else {
                ok_stream(NO_FIRE_STREAM)
            }
        });
        let out_mut = run_with_runner(&mut_cfg, &r_mut);
        assert_eq!(out_mut.exit_code, 1);
        assert!(out_mut.stderr.contains("integrity check failed"));
        assert!(!out_mut.stdout.contains("MEASURED"));
        assert!(!out_dir.exists());

        // Mutating the installed scratch copy during execution must also fail closed.
        let (root_inst, skill_inst, cases_inst) = make_fixture("inst-tamper", default_cases());
        let inst_out_dir = root_inst.0.join("inst-mut-out");
        let mut inst_cfg = base_config(skill_inst, cases_inst);
        inst_cfg.out_dir = Some(inst_out_dir.clone());
        let r_inst_mut = StubRunner::with_handler("stub-1", move |req, idx| {
            if idx == 0 {
                write_private_file(
                    &req.installed_skill_path,
                    b"---\nname: demo-skill\n---\ntampered\n",
                );
                ok_stream(FIRE_STREAM)
            } else {
                ok_stream(NO_FIRE_STREAM)
            }
        });
        let out_inst = run_with_runner(&inst_cfg, &r_inst_mut);
        assert_eq!(out_inst.exit_code, 1);
        assert!(out_inst.stderr.contains("integrity check failed"));
        assert!(!out_inst.stdout.contains("MEASURED"));
        assert!(!inst_out_dir.exists());
    }

    #[test]
    fn attacker_cases_missing_bad_bytes_huge_and_symlinks() {
        let (root, skill_dir, cases) = make_fixture("atk", default_cases());
        let dummy = StubRunner::from_outcomes("stub", []);
        assert_eq!(
            run_with_runner(&base_config(root.0.join("missing"), cases.clone()), &dummy).exit_code,
            1
        );
        assert_eq!(
            run_with_runner(
                &base_config(skill_dir.clone(), root.0.join("missing.json")),
                &dummy
            )
            .exit_code,
            2
        );

        let bad_bytes = root.0.join("bad-utf8.json");
        write_private_file(&bad_bytes, &[0xff, 0xfe, 0x00]);
        assert_eq!(
            run_with_runner(&base_config(skill_dir.clone(), bad_bytes), &dummy).exit_code,
            2
        );

        let huge_bytes = root.0.join("huge.json");
        write_private_file(&huge_bytes, &vec![b' '; MAX_CLI_JSON_BYTES + 1]);
        assert_eq!(
            run_with_runner(&base_config(skill_dir.clone(), huge_bytes), &dummy).exit_code,
            2
        );

        let mut nested_out = base_config(skill_dir.clone(), cases.clone());
        nested_out.out_dir = Some(skill_dir.join("out"));
        assert_eq!(run_with_runner(&nested_out, &dummy).exit_code, 2);

        #[cfg(unix)]
        {
            let link_cases = root.0.join("link-cases.json");
            std::os::unix::fs::symlink(&cases, &link_cases).unwrap();
            assert_eq!(
                run_with_runner(&base_config(skill_dir.clone(), link_cases), &dummy).exit_code,
                2
            );

            let real_out = root.0.join("real-out");
            create_private_dir(&real_out);
            let link_out = root.0.join("link-out");
            std::os::unix::fs::symlink(&real_out, &link_out).unwrap();
            let mut sym_cfg = base_config(skill_dir.clone(), cases);
            sym_cfg.out_dir = Some(link_out);
            assert_eq!(run_with_runner(&sym_cfg, &dummy).exit_code, 2);

            let fifo = root.0.join("cases.fifo");
            assert!(std::process::Command::new("/usr/bin/mkfifo")
                .arg(&fifo)
                .status()
                .unwrap()
                .success());
            assert_eq!(
                run_with_runner(&base_config(skill_dir, fifo), &dummy).exit_code,
                2
            );
        }
    }

    #[test]
    fn live_cli_wireup_runs_local_stub_script_without_network() {
        let single = br#"[{"id":"p1","prompt":"check","should_fire":true}]"#;
        let (root, skill_dir, single_case) = make_fixture("proc", single);
        let stub = root.0.join("claude-local-stub");
        let help = REQUIRED_CLAUDE_FLAGS.join("  ok\n  ");
        let body = format!(
            "#!/bin/sh\n\
if [ \"$1\" = \"--version\" ]; then printf '2.1.stub\\n'; exit 0; fi\n\
if [ \"$1\" = \"--help\" ]; then printf '  %s  ok\\n' '{help}'; exit 0; fi\n\
env | cut -d= -f1 | while read k; do\n\
  case \"$k\" in PATH|HOME|TMPDIR|LANG|XDG_CONFIG_HOME|CLAUDE_CONFIG_DIR|PWD|SHLVL|_) ;; *) echo \"leaked:$k\" >&2; exit 9 ;; esac\n\
done || exit 9\n\
case \"$HOME\" in *coco-trigger-eval-*) ;; *) echo \"bad home:$HOME\" >&2; exit 8 ;; esac\n\
saw_budget=''\n\
prev=''\n\
for arg in \"$@\"; do\n\
  if [ \"$prev\" = \"--max-budget-usd\" ]; then saw_budget=\"$arg\"; fi\n\
  prev=\"$arg\"\n\
done\n\
if [ \"$saw_budget\" != \"0.42\" ]; then echo \"bad budget:$saw_budget\" >&2; exit 4; fi\n\
cat <<'EOF'\n{FIRE_STREAM}EOF\n"
        );
        write_private_file(&stub, body.as_bytes());
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            fs::set_permissions(&stub, fs::Permissions::from_mode(0o700)).unwrap();
        }
        let unverified = ProcessClaudeRunner::new(stub.clone(), None);
        let dummy_req = PromptRunRequest {
            prompt: "hi".to_owned(),
            skill_slug: SLUG.to_owned(),
            scratch_project: root.0.clone(),
            scratch_home: root.0.clone(),
            scratch_tmp: root.0.clone(),
            scratch_config: root.0.clone(),
            installed_skill_path: skill_dir.join("SKILL.md"),
            timeout_secs: 5,
            max_budget_usd: "0.42".to_owned(),
        };
        assert!(unverified.run_prompt(&dummy_req).is_err());

        let out = run_cli(&owned(&[
            "--skill",
            skill_dir.to_str().unwrap(),
            "--cases",
            single_case.to_str().unwrap(),
            "--max-budget-usd",
            "0.42",
            "--runs",
            "1",
            "--claude-bin",
            stub.to_str().unwrap(),
            "--yes",
            "--allow-live-provider",
        ]));
        assert_eq!(out.exit_code, 0, "stderr={}", out.stderr);
        assert!(out.stdout.contains("cli_version: 2.1.stub"));
        assert!(out.stdout.contains("max_budget_usd: 0.42"));
        assert!(out.stdout.contains("recall: 1/1 (1.0000)"));
    }
}
