//! Isolated skill trigger evaluator (`trigger-eval`) with a dual consent gate.
#![forbid(unsafe_code)]

use std::collections::{BTreeMap, BTreeSet};
use std::ffi::OsStr;
use std::fmt::Write as _;
use std::fs::{self, File, OpenOptions};
use std::io::{ErrorKind, Read, Write};
use std::path::{Component, Path, PathBuf};
use std::process::{Command, Stdio};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::mpsc;
use std::thread;
use std::time::{Duration, Instant};

use coco_core::json::{parse_json, JsonNumber, JsonValue, MAX_CLI_JSON_BYTES};

use crate::run_budget::sha256_hex;
use crate::CliOutput;

/// Default number of evaluation runs per prompt case.
pub const DEFAULT_RUNS: u64 = 3;
/// Minimum allowed number of evaluation runs per prompt case.
pub const MIN_RUNS: u64 = 1;
/// Maximum allowed number of evaluation runs per prompt case.
pub const MAX_RUNS: u64 = 50;

/// Default per-run timeout in seconds.
pub const DEFAULT_TIMEOUT_SECS: u64 = 60;
/// Minimum allowed per-run timeout in seconds.
pub const MIN_TIMEOUT_SECS: u64 = 1;
/// Maximum allowed per-run timeout in seconds.
pub const MAX_TIMEOUT_SECS: u64 = 600;

const MAX_SKILL_BYTES: usize = 1_048_576;
const VERSION_TIMEOUT_SECS: u64 = 15;
const PIPE_DRAIN_TIMEOUT: Duration = Duration::from_secs(2);
const TEMP_DIR_ATTEMPTS: usize = 32;
const POLL_INTERVAL_MS: u64 = 20;
const KNOWN_CASE_KEYS: &[&str] = &["id", "prompt", "should_fire"];
const RESULTS_JSON_NAME: &str = "trigger-results.json";
const REPORT_MD_NAME: &str = "trigger-report.md";

const USAGE: &str = "usage: coco-skill-tools trigger-eval --skill <path> --cases <cases.json> [--runs <N>] [--timeout-secs <S>] [--claude-bin <path>] [--out-dir <dir>] [--yes] [--allow-live-provider]";

static TEMP_SEQUENCE: AtomicU64 = AtomicU64::new(0);

/// Parsed configuration for a `trigger-eval` invocation.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct TriggerEvalConfig {
    /// Path to a skill directory containing `SKILL.md` or directly to `SKILL.md`.
    pub skill_path: PathBuf,
    /// Path to the JSON array of prompt evaluation cases.
    pub cases_path: PathBuf,
    /// Number of runs executed for each prompt case.
    pub runs: u64,
    /// Maximum runtime in seconds allowed for each prompt run.
    pub timeout_secs: u64,
    /// Executable path or name used by the live CLI runner.
    pub claude_bin: PathBuf,
    /// Optional directory where `trigger-results.json` and `trigger-report.md` are written.
    pub out_dir: Option<PathBuf>,
    /// Confirmation flag required to leave dry-run preview mode.
    pub yes: bool,
    /// Explicit live-provider consent flag required alongside `yes` in the CLI.
    pub allow_live_provider: bool,
}

/// Request payload passed to a [`PromptRunner`] for a single isolated run.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct PromptRunRequest {
    /// Prompt text for the current case.
    pub prompt: String,
    /// Validated skill slug from YAML frontmatter.
    pub skill_slug: String,
    /// Isolated temporary project root directory.
    pub scratch_project: PathBuf,
    /// Isolated temporary `HOME` directory.
    pub scratch_home: PathBuf,
    /// Read-only installed `SKILL.md` path inside `scratch_project`.
    pub installed_skill_path: PathBuf,
    /// Per-run timeout budget in seconds.
    pub timeout_secs: u64,
}

/// Captured exit code and stdout stream from a single prompt run.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct StreamOutput {
    /// Process exit status code (`0` indicates normal completion).
    pub exit_code: i32,
    /// Raw stdout text expected to contain line-delimited JSON objects.
    pub stdout: String,
}

/// Outcome returned by [`PromptRunner::run_prompt`].
pub type PromptRunOutcome = Result<StreamOutput, String>;

/// Abstraction over prompt execution so tests run entirely in-process.
pub trait PromptRunner {
    /// Return the CLI version identifier recorded in output artifacts.
    fn cli_version(&self) -> Result<String, String>;
    /// Execute one prompt inside the isolated scratch environment.
    fn run_prompt(&self, request: &PromptRunRequest) -> PromptRunOutcome;
}

/// Process-backed runner invoked by the CLI only after dual consent checks pass.
struct ProcessClaudeRunner {
    claude_bin: PathBuf,
}

impl ProcessClaudeRunner {
    fn new(claude_bin: PathBuf) -> Self {
        Self { claude_bin }
    }
}

impl PromptRunner for ProcessClaudeRunner {
    fn cli_version(&self) -> Result<String, String> {
        let output = run_bounded_command(
            &self.claude_bin,
            &["--version"],
            None,
            &[],
            VERSION_TIMEOUT_SECS,
        )?;
        if output.exit_code != 0 {
            return Err(format!(
                "failed to query CLI version from {}: exit code {}",
                self.claude_bin.display(),
                output.exit_code
            ));
        }
        let version = output
            .stdout
            .lines()
            .map(str::trim)
            .find(|line| !line.is_empty())
            .ok_or_else(|| {
                format!(
                    "failed to query CLI version from {}: empty output",
                    self.claude_bin.display()
                )
            })?;
        Ok(version.to_owned())
    }

    fn run_prompt(&self, request: &PromptRunRequest) -> PromptRunOutcome {
        let config_dir = request.scratch_home.join(".claude");
        let envs = [
            ("HOME", request.scratch_home.as_os_str()),
            ("CLAUDE_CONFIG_DIR", config_dir.as_os_str()),
        ];
        let args = [
            "-p",
            "--output-format",
            "stream-json",
            "--verbose",
            "--",
            request.prompt.as_str(),
        ];
        run_bounded_command(
            &self.claude_bin,
            &args,
            Some(&request.scratch_project),
            &envs,
            request.timeout_secs,
        )
    }
}

enum ParsedCli {
    Help,
    Config(TriggerEvalConfig),
}

struct PinnedSkill {
    source_path: PathBuf,
    skill_dir: PathBuf,
    skill_file: PathBuf,
    slug: String,
    bytes: Vec<u8>,
    sha256_before: String,
}

struct EvalCase {
    id: String,
    prompt: String,
    should_fire: bool,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
enum RunClassification {
    Fired,
    NotFired,
    Errored,
}

struct CaseResult {
    id: String,
    prompt: String,
    should_fire: bool,
    fired: u64,
    not_fired: u64,
    errored: u64,
    completed: u64,
}

struct EvalSummary {
    skill_path: PathBuf,
    skill_slug: String,
    skill_sha256_before: String,
    installed_skill_sha256: String,
    skill_sha256_after: String,
    cli_version: String,
    runs_per_case: u64,
    timeout_secs: u64,
    planned_runs: u64,
    completed_runs: u64,
    errored_runs: u64,
    completed_pos: u64,
    pos_fired: u64,
    pos_not_fired: u64,
    completed_neg: u64,
    neg_fired: u64,
    neg_not_fired: u64,
    recall: String,
    recall_rate: Option<String>,
    false_fire_rate: String,
    false_fire_rate_decimal: Option<String>,
    verdict: String,
    exit_code: u8,
    cases: Vec<CaseResult>,
}

struct ScratchWorkspace {
    root: PathBuf,
    scratch_home: PathBuf,
    scratch_project: PathBuf,
    installed_skill_path: PathBuf,
    locked_dirs: Vec<PathBuf>,
    locked_files: Vec<PathBuf>,
}

impl ScratchWorkspace {
    fn create(skill: &PinnedSkill) -> Result<Self, String> {
        let root = create_unique_temp_dir("coco-trigger-eval")?;
        let scratch_home = root.join("home");
        let scratch_home_claude = scratch_home.join(".claude");
        let scratch_project = root.join("project");
        let installed_skill_dir = scratch_project
            .join(".claude")
            .join("skills")
            .join(&skill.slug);
        let installed_skill_path = installed_skill_dir.join("SKILL.md");

        let mut workspace = Self {
            root,
            scratch_home,
            scratch_project,
            installed_skill_path,
            locked_dirs: Vec::new(),
            locked_files: Vec::new(),
        };

        fs::create_dir_all(&scratch_home_claude)
            .map_err(|error| format!("failed to create isolated HOME directory: {error}"))?;
        fs::create_dir_all(&installed_skill_dir)
            .map_err(|error| format!("failed to create isolated skill directory: {error}"))?;
        workspace.locked_dirs.push(installed_skill_dir.clone());

        fs::write(&workspace.installed_skill_path, &skill.bytes)
            .map_err(|error| format!("failed to write isolated SKILL.md: {error}"))?;
        workspace
            .locked_files
            .push(workspace.installed_skill_path.clone());

        copy_skill_siblings(
            &skill.skill_dir,
            &installed_skill_dir,
            true,
            &mut workspace.locked_dirs,
            &mut workspace.locked_files,
        )?;

        workspace.apply_readonly_permissions()?;
        Ok(workspace)
    }

    fn apply_readonly_permissions(&self) -> Result<(), String> {
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            for file_path in &self.locked_files {
                fs::set_permissions(file_path, fs::Permissions::from_mode(0o444)).map_err(
                    |error| {
                        format!(
                            "failed to set read-only permissions on {}: {error}",
                            file_path.display()
                        )
                    },
                )?;
            }
            for dir_path in self.locked_dirs.iter().rev() {
                fs::set_permissions(dir_path, fs::Permissions::from_mode(0o555)).map_err(
                    |error| {
                        format!(
                            "failed to set read-only permissions on {}: {error}",
                            dir_path.display()
                        )
                    },
                )?;
            }
        }
        #[cfg(not(unix))]
        {
            for file_path in &self.locked_files {
                let mut perms = fs::metadata(file_path)
                    .map_err(|error| {
                        format!(
                            "failed to read metadata for {}: {error}",
                            file_path.display()
                        )
                    })?
                    .permissions();
                perms.set_readonly(true);
                fs::set_permissions(file_path, perms).map_err(|error| {
                    format!(
                        "failed to set read-only permissions on {}: {error}",
                        file_path.display()
                    )
                })?;
            }
        }
        Ok(())
    }
}

impl Drop for ScratchWorkspace {
    fn drop(&mut self) {
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            for dir_path in &self.locked_dirs {
                let _ = fs::set_permissions(dir_path, fs::Permissions::from_mode(0o755));
            }
            for file_path in &self.locked_files {
                let _ = fs::set_permissions(file_path, fs::Permissions::from_mode(0o644));
            }
        }
        #[cfg(not(unix))]
        {
            for file_path in &self.locked_files {
                if let Ok(meta) = fs::metadata(file_path) {
                    let mut perms = meta.permissions();
                    perms.set_readonly(false);
                    let _ = fs::set_permissions(file_path, perms);
                }
            }
        }
        let _ = fs::remove_dir_all(&self.root);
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

    if config.yes && !config.allow_live_provider {
        return CliOutput::error(
            "refusing to execute external provider runs without --allow-live-provider; pass both --yes and --allow-live-provider to run live evaluations".to_owned(),
        );
    }

    if !config.yes {
        return run_dry_run(&config);
    }

    let runner = ProcessClaudeRunner::new(config.claude_bin.clone());
    run_with_runner(&config, &runner)
}

/// Run dry-run preview or execute isolated trigger evaluation using `runner`.
///
/// The CLI calls this with the process runner only after both `--yes` and
/// `--allow-live-provider` have been verified.
pub fn run_with_runner<R: PromptRunner>(config: &TriggerEvalConfig, runner: &R) -> CliOutput {
    if let Err(message) = validate_config_bounds(config) {
        return config_error(message);
    }

    if !config.yes {
        return run_dry_run(config);
    }

    let skill = match load_pinned_skill(&config.skill_path) {
        Ok(skill) => skill,
        Err(message) => return runtime_error(message),
    };
    let cases = match load_cases(&config.cases_path) {
        Ok(cases) => cases,
        Err(message) => return config_error(message),
    };
    if let Some(ref out_dir) = config.out_dir {
        if let Err(message) = validate_out_dir(out_dir, &skill.skill_dir) {
            return config_error(message);
        }
    }
    let planned_runs = match (cases.len() as u64).checked_mul(config.runs) {
        Some(total) => total,
        None => return config_error("planned run count overflow".to_owned()),
    };

    let workspace = match ScratchWorkspace::create(&skill) {
        Ok(workspace) => workspace,
        Err(message) => return runtime_error(message),
    };
    let installed_skill_sha256 = match verify_installed_skill(
        &workspace.scratch_project,
        &workspace.installed_skill_path,
        &skill.sha256_before,
    ) {
        Ok(hash) => hash,
        Err(message) => return runtime_error(message),
    };

    let cli_version = match runner.cli_version() {
        Ok(version) if !version.trim().is_empty() => version.trim().to_owned(),
        Ok(_) => return runtime_error("runner returned an empty CLI version".to_owned()),
        Err(message) => {
            return runtime_error(format!("failed to determine CLI version: {message}"))
        }
    };

    let mut case_results = Vec::with_capacity(cases.len());
    for case in &cases {
        let mut fired = 0u64;
        let mut not_fired = 0u64;
        let mut errored = 0u64;

        for _ in 0..config.runs {
            let request = PromptRunRequest {
                prompt: case.prompt.clone(),
                skill_slug: skill.slug.clone(),
                scratch_project: workspace.scratch_project.clone(),
                scratch_home: workspace.scratch_home.clone(),
                installed_skill_path: workspace.installed_skill_path.clone(),
                timeout_secs: config.timeout_secs,
            };
            let outcome = runner.run_prompt(&request);
            match classify_stream_outcome(outcome, &skill.slug) {
                RunClassification::Fired => fired += 1,
                RunClassification::NotFired => not_fired += 1,
                RunClassification::Errored => errored += 1,
            }
        }

        let completed = fired + not_fired;
        case_results.push(CaseResult {
            id: case.id.clone(),
            prompt: case.prompt.clone(),
            should_fire: case.should_fire,
            fired,
            not_fired,
            errored,
            completed,
        });
    }

    let skill_sha256_after = match read_and_hash_source_skill(&skill.skill_file) {
        Ok(hash) => hash,
        Err(message) => return runtime_error(message),
    };
    if skill_sha256_after != skill.sha256_before {
        return runtime_error(format!(
            "source SKILL.md changed during evaluation (sha256 before={}, after={skill_sha256_after})",
            skill.sha256_before
        ));
    }

    let summary = match build_summary(
        skill,
        installed_skill_sha256,
        skill_sha256_after,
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
        let json_text = match render_results_json(&summary) {
            Ok(text) => text,
            Err(message) => return runtime_error(message),
        };
        let report_text = render_report_markdown(&summary);
        if let Err(message) = write_artifacts(out_dir, &json_text, &report_text) {
            return runtime_error(message);
        }
    }

    let stdout = format_summary_stdout(&summary);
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

fn run_dry_run(config: &TriggerEvalConfig) -> CliOutput {
    if let Err(message) = validate_config_bounds(config) {
        return config_error(message);
    }
    let skill = match load_pinned_skill(&config.skill_path) {
        Ok(skill) => skill,
        Err(message) => return runtime_error(message),
    };
    let cases = match load_cases(&config.cases_path) {
        Ok(cases) => cases,
        Err(message) => return config_error(message),
    };
    if let Some(ref out_dir) = config.out_dir {
        if let Err(message) = validate_out_dir(out_dir, &skill.skill_dir) {
            return config_error(message);
        }
    }
    let planned_runs = match (cases.len() as u64).checked_mul(config.runs) {
        Some(total) => total,
        None => return config_error("planned run count overflow".to_owned()),
    };

    let positive_cases = cases.iter().filter(|case| case.should_fire).count() as u64;
    let negative_cases = cases.len() as u64 - positive_cases;

    let stdout = format!(
        "mode: dry-run\n\
skill_path: {}\n\
skill_slug: {}\n\
skill_sha256_before: {}\n\
positive_cases: {positive_cases}\n\
negative_cases: {negative_cases}\n\
runs_per_case: {}\n\
planned_runs: {planned_runs}",
        escape_display_text(&skill.source_path.display().to_string()),
        escape_display_text(&skill.slug),
        escape_display_text(&skill.sha256_before),
        config.runs,
    );
    CliOutput::ok(stdout)
}

fn parse_args(args: &[String]) -> Result<ParsedCli, String> {
    let mut skill_path: Option<PathBuf> = None;
    let mut cases_path: Option<PathBuf> = None;
    let mut runs: Option<u64> = None;
    let mut timeout_secs: Option<u64> = None;
    let mut claude_bin: Option<PathBuf> = None;
    let mut out_dir: Option<PathBuf> = None;
    let mut yes = false;
    let mut allow_live_provider = false;

    let mut index = 0usize;
    while index < args.len() {
        let arg = args[index].as_str();
        match arg {
            "-h" | "--help" => return Ok(ParsedCli::Help),
            "--skill" => {
                let value = next_required_value(args, &mut index, "--skill")?;
                assign_once(&mut skill_path, PathBuf::from(value), "--skill")?;
            }
            "--cases" => {
                let value = next_required_value(args, &mut index, "--cases")?;
                assign_once(&mut cases_path, PathBuf::from(value), "--cases")?;
            }
            "--runs" => {
                let raw = next_required_value(args, &mut index, "--runs")?;
                let parsed = parse_bounded_u64(raw, "--runs", MIN_RUNS, MAX_RUNS)?;
                assign_once(&mut runs, parsed, "--runs")?;
            }
            "--timeout-secs" => {
                let raw = next_required_value(args, &mut index, "--timeout-secs")?;
                let parsed =
                    parse_bounded_u64(raw, "--timeout-secs", MIN_TIMEOUT_SECS, MAX_TIMEOUT_SECS)?;
                assign_once(&mut timeout_secs, parsed, "--timeout-secs")?;
            }
            "--claude-bin" => {
                let value = next_required_value(args, &mut index, "--claude-bin")?;
                assign_once(&mut claude_bin, PathBuf::from(value), "--claude-bin")?;
            }
            "--out-dir" => {
                let value = next_required_value(args, &mut index, "--out-dir")?;
                assign_once(&mut out_dir, PathBuf::from(value), "--out-dir")?;
            }
            "--yes" => {
                yes = true;
            }
            "--allow-live-provider" => {
                allow_live_provider = true;
            }
            other => {
                return Err(format!("unknown option: {other}"));
            }
        }
        index += 1;
    }

    let skill_path = skill_path.ok_or_else(|| "missing required option: --skill".to_owned())?;
    let cases_path = cases_path.ok_or_else(|| "missing required option: --cases".to_owned())?;

    let config = TriggerEvalConfig {
        skill_path,
        cases_path,
        runs: runs.unwrap_or(DEFAULT_RUNS),
        timeout_secs: timeout_secs.unwrap_or(DEFAULT_TIMEOUT_SECS),
        claude_bin: claude_bin.unwrap_or_else(|| PathBuf::from("claude")),
        out_dir,
        yes,
        allow_live_provider,
    };
    validate_config_bounds(&config)?;
    Ok(ParsedCli::Config(config))
}

fn next_required_value<'a>(
    args: &'a [String],
    index: &mut usize,
    flag: &str,
) -> Result<&'a str, String> {
    *index += 1;
    let value = args
        .get(*index)
        .ok_or_else(|| format!("missing value for {flag}"))?;
    if value.is_empty() {
        return Err(format!("{flag} value must not be empty"));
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
    if !raw.bytes().all(|byte| byte.is_ascii_digit()) {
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
    Ok(())
}

fn load_pinned_skill(skill_path: &Path) -> Result<PinnedSkill, String> {
    let meta = fs::symlink_metadata(skill_path)
        .map_err(|error| format!("cannot read --skill path {}: {error}", skill_path.display()))?;
    if meta.file_type().is_symlink() {
        return Err(format!(
            "refusing symlink --skill path: {}",
            skill_path.display()
        ));
    }

    let (raw_dir, raw_file) = if meta.is_dir() {
        let candidate = skill_path.join("SKILL.md");
        let file_meta = fs::symlink_metadata(&candidate)
            .map_err(|error| format!("cannot read SKILL.md at {}: {error}", candidate.display()))?;
        if file_meta.file_type().is_symlink() || !file_meta.is_file() {
            return Err(format!(
                "SKILL.md must be a regular non-symlink file: {}",
                candidate.display()
            ));
        }
        (skill_path.to_path_buf(), candidate)
    } else if meta.is_file() {
        if skill_path.file_name() != Some(OsStr::new("SKILL.md")) {
            return Err(format!(
                "--skill file must be named SKILL.md, got: {}",
                skill_path.display()
            ));
        }
        let parent = match skill_path.parent() {
            Some(parent) if !parent.as_os_str().is_empty() => parent.to_path_buf(),
            _ => PathBuf::from("."),
        };
        let parent_meta = fs::symlink_metadata(&parent).map_err(|error| {
            format!(
                "cannot read skill parent directory {}: {error}",
                parent.display()
            )
        })?;
        if parent_meta.file_type().is_symlink() || !parent_meta.is_dir() {
            return Err(format!(
                "skill parent directory must be a non-symlink directory: {}",
                parent.display()
            ));
        }
        (parent, skill_path.to_path_buf())
    } else {
        return Err(format!(
            "--skill must be a directory or regular SKILL.md file: {}",
            skill_path.display()
        ));
    };

    let skill_dir = fs::canonicalize(&raw_dir).map_err(|error| {
        format!(
            "failed to canonicalize skill directory {}: {error}",
            raw_dir.display()
        )
    })?;
    let skill_file = fs::canonicalize(&raw_file).map_err(|error| {
        format!(
            "failed to canonicalize SKILL.md {}: {error}",
            raw_file.display()
        )
    })?;
    if !skill_file.starts_with(&skill_dir) {
        return Err(format!(
            "SKILL.md escapes skill directory: {}",
            skill_file.display()
        ));
    }

    let bytes = read_bounded_regular_file(&skill_file, MAX_SKILL_BYTES, "SKILL.md")?;
    let text = std::str::from_utf8(&bytes)
        .map_err(|_| format!("SKILL.md is not valid UTF-8: {}", skill_file.display()))?;
    let slug = parse_skill_slug(text)?;
    let sha256_before = sha256_hex(&bytes);

    Ok(PinnedSkill {
        source_path: skill_file.clone(),
        skill_dir,
        skill_file,
        slug,
        bytes,
        sha256_before,
    })
}

fn parse_skill_slug(content: &str) -> Result<String, String> {
    let mut lines = content.lines();
    let Some(first_line) = lines.next() else {
        return Err("SKILL.md is empty; missing YAML frontmatter".to_owned());
    };
    if first_line.trim_end_matches('\r') != "---" {
        return Err("SKILL.md must start with YAML frontmatter delimiter '---'".to_owned());
    }

    let mut found_closing = false;
    let mut slug: Option<String> = None;

    for raw_line in lines {
        let line = raw_line.trim_end_matches('\r');
        if line == "---" {
            found_closing = true;
            break;
        }
        if let Some(rest) = line.strip_prefix("name:") {
            if slug.is_some() {
                return Err("SKILL.md frontmatter contains duplicate 'name:' key".to_owned());
            }
            let trimmed = rest.trim_matches(|ch: char| ch == ' ' || ch == '\t');
            let unquoted = strip_matching_quotes(trimmed);
            validate_skill_slug(unquoted)?;
            slug = Some(unquoted.to_owned());
        }
    }

    if !found_closing {
        return Err("SKILL.md YAML frontmatter is missing closing '---'".to_owned());
    }
    slug.ok_or_else(|| "SKILL.md frontmatter is missing required 'name:' slug".to_owned())
}

fn strip_matching_quotes(value: &str) -> &str {
    if value.len() >= 2 {
        let bytes = value.as_bytes();
        let first = bytes[0];
        let last = bytes[bytes.len() - 1];
        if (first == b'"' && last == b'"') || (first == b'\'' && last == b'\'') {
            return &value[1..value.len() - 1];
        }
    }
    value
}

fn validate_skill_slug(slug: &str) -> Result<(), String> {
    if slug.is_empty() {
        return Err("SKILL.md frontmatter 'name:' slug must not be empty".to_owned());
    }
    if !slug
        .bytes()
        .all(|byte| byte.is_ascii_lowercase() || byte.is_ascii_digit() || byte == b'-')
    {
        return Err(format!(
            "invalid SKILL.md frontmatter 'name:' slug '{slug}': must match ^[a-z0-9-]+$"
        ));
    }
    Ok(())
}

fn read_bounded_regular_file(
    path: &Path,
    max_bytes: usize,
    label: &str,
) -> Result<Vec<u8>, String> {
    let meta = fs::symlink_metadata(path)
        .map_err(|error| format!("failed to inspect {label} {}: {error}", path.display()))?;
    if meta.file_type().is_symlink() || !meta.is_file() {
        return Err(format!(
            "{label} must be a regular non-symlink file: {}",
            path.display()
        ));
    }

    let mut file = File::open(path)
        .map_err(|error| format!("failed to open {label} {}: {error}", path.display()))?;
    let mut buffer = Vec::new();
    let max_read = (max_bytes as u64).saturating_add(1);
    Read::by_ref(&mut file)
        .take(max_read)
        .read_to_end(&mut buffer)
        .map_err(|error| format!("failed to read {label} {}: {error}", path.display()))?;
    if buffer.len() > max_bytes {
        return Err(format!(
            "{label} exceeds limit of {max_bytes} bytes: {}",
            path.display()
        ));
    }
    Ok(buffer)
}

fn read_and_hash_source_skill(skill_file: &Path) -> Result<String, String> {
    let bytes = read_bounded_regular_file(skill_file, MAX_SKILL_BYTES, "source SKILL.md")?;
    Ok(sha256_hex(&bytes))
}

fn verify_installed_skill(
    scratch_project: &Path,
    installed_skill_path: &Path,
    expected_sha256: &str,
) -> Result<String, String> {
    let meta = fs::symlink_metadata(installed_skill_path).map_err(|error| {
        format!(
            "installed SKILL.md is missing at {}: {error}",
            installed_skill_path.display()
        )
    })?;
    if meta.file_type().is_symlink() || !meta.is_file() {
        return Err(format!(
            "installed SKILL.md must be a regular non-symlink file: {}",
            installed_skill_path.display()
        ));
    }

    let canonical_project = fs::canonicalize(scratch_project).map_err(|error| {
        format!(
            "failed to canonicalize scratch project {}: {error}",
            scratch_project.display()
        )
    })?;
    let canonical_installed = fs::canonicalize(installed_skill_path).map_err(|error| {
        format!(
            "failed to canonicalize installed SKILL.md {}: {error}",
            installed_skill_path.display()
        )
    })?;
    if !canonical_installed.starts_with(&canonical_project) {
        return Err(format!(
            "installed SKILL.md escapes scratch project: {}",
            canonical_installed.display()
        ));
    }

    let bytes =
        read_bounded_regular_file(&canonical_installed, MAX_SKILL_BYTES, "installed SKILL.md")?;
    let actual_sha256 = sha256_hex(&bytes);
    if actual_sha256 != expected_sha256 {
        return Err(format!(
            "installed SKILL.md sha256 mismatch (expected={expected_sha256}, actual={actual_sha256})"
        ));
    }
    Ok(actual_sha256)
}

fn load_cases(cases_path: &Path) -> Result<Vec<EvalCase>, String> {
    let bytes = read_bounded_regular_file(cases_path, MAX_CLI_JSON_BYTES, "cases JSON")?;
    let parsed = parse_json(&bytes, MAX_CLI_JSON_BYTES)
        .map_err(|error| format!("invalid cases JSON {}: {error}", cases_path.display()))?;
    parse_cases_value(&parsed)
}

fn parse_cases_value(value: &JsonValue) -> Result<Vec<EvalCase>, String> {
    let items = value
        .as_array()
        .ok_or_else(|| "cases JSON must be a non-empty array".to_owned())?;
    if items.is_empty() {
        return Err("cases JSON must not be empty".to_owned());
    }

    let mut cases = Vec::with_capacity(items.len());
    let mut seen_ids = BTreeSet::new();

    for (index, item) in items.iter().enumerate() {
        let object = item
            .as_object()
            .ok_or_else(|| format!("cases[{index}] must be a JSON object"))?;
        for key in object.keys() {
            if !KNOWN_CASE_KEYS.contains(&key.as_str()) {
                return Err(format!("cases[{index}] contains unknown key '{key}'"));
            }
        }

        let prompt = object
            .get("prompt")
            .and_then(JsonValue::as_str)
            .ok_or_else(|| format!("cases[{index}].prompt must be a non-empty string"))?;
        if prompt.trim().is_empty() {
            return Err(format!("cases[{index}].prompt must not be empty"));
        }

        let should_fire = object
            .get("should_fire")
            .and_then(JsonValue::as_bool)
            .ok_or_else(|| format!("cases[{index}].should_fire must be a boolean"))?;

        let id = match object.get("id") {
            Some(id_value) => {
                let raw_id = id_value
                    .as_str()
                    .ok_or_else(|| format!("cases[{index}].id must be a non-empty string"))?;
                if raw_id.trim().is_empty() {
                    return Err(format!("cases[{index}].id must not be empty"));
                }
                raw_id.to_owned()
            }
            None => format!("case-{}", index + 1),
        };

        if !seen_ids.insert(id.clone()) {
            return Err(format!("cases[{index}] duplicates case id '{id}'"));
        }

        cases.push(EvalCase {
            id,
            prompt: prompt.to_owned(),
            should_fire,
        });
    }

    Ok(cases)
}

fn validate_out_dir(out_dir: &Path, canonical_skill_dir: &Path) -> Result<(), String> {
    if out_dir.as_os_str().is_empty() {
        return Err("--out-dir must not be empty".to_owned());
    }

    match fs::symlink_metadata(out_dir) {
        Ok(meta) => {
            if meta.file_type().is_symlink() {
                return Err(format!("refusing symlink --out-dir: {}", out_dir.display()));
            }
            if !meta.is_dir() {
                return Err(format!(
                    "--out-dir must be a directory: {}",
                    out_dir.display()
                ));
            }
            for name in [RESULTS_JSON_NAME, REPORT_MD_NAME] {
                let artifact = out_dir.join(name);
                if let Ok(file_meta) = fs::symlink_metadata(&artifact) {
                    if file_meta.file_type().is_symlink() || !file_meta.is_file() {
                        return Err(format!(
                            "refusing non-regular artifact target: {}",
                            artifact.display()
                        ));
                    }
                }
            }
        }
        Err(error) if error.kind() == ErrorKind::NotFound => {}
        Err(error) => {
            return Err(format!(
                "cannot inspect --out-dir {}: {error}",
                out_dir.display()
            ));
        }
    }

    let resolved_out = resolve_path_for_containment(out_dir)?;
    if resolved_out.starts_with(canonical_skill_dir) {
        return Err(format!(
            "--out-dir must not reside inside the skill directory ({})",
            canonical_skill_dir.display()
        ));
    }
    Ok(())
}

fn resolve_path_for_containment(path: &Path) -> Result<PathBuf, String> {
    let absolute = if path.is_absolute() {
        path.to_path_buf()
    } else {
        std::env::current_dir()
            .map_err(|error| format!("failed to resolve current directory: {error}"))?
            .join(path)
    };

    let mut existing = absolute.as_path();
    let mut suffix_parts = Vec::new();
    while !existing.exists() {
        let Some(name) = existing.file_name() else {
            break;
        };
        suffix_parts.push(name.to_os_string());
        let Some(parent) = existing.parent() else {
            break;
        };
        existing = parent;
    }

    let mut resolved = fs::canonicalize(existing).map_err(|error| {
        format!(
            "failed to canonicalize path {}: {error}",
            existing.display()
        )
    })?;
    for part in suffix_parts.into_iter().rev() {
        let part_path = Path::new(&part);
        for component in part_path.components() {
            match component {
                Component::Normal(segment) => resolved.push(segment),
                Component::CurDir => {}
                Component::ParentDir => {
                    resolved.pop();
                }
                Component::RootDir | Component::Prefix(_) => {}
            }
        }
    }
    Ok(resolved)
}

fn create_unique_temp_dir(prefix: &str) -> Result<PathBuf, String> {
    let base = std::env::temp_dir();
    let pid = std::process::id();
    for _ in 0..TEMP_DIR_ATTEMPTS {
        let seq = TEMP_SEQUENCE.fetch_add(1, Ordering::Relaxed);
        let candidate = base.join(format!("{prefix}-{pid}-{seq}"));
        match fs::create_dir(&candidate) {
            Ok(()) => return Ok(candidate),
            Err(error) if error.kind() == ErrorKind::AlreadyExists => continue,
            Err(error) => {
                return Err(format!(
                    "failed to create isolated temp directory {}: {error}",
                    candidate.display()
                ));
            }
        }
    }
    Err("failed to allocate a unique temporary scratch directory".to_owned())
}

fn copy_skill_siblings(
    source_dir: &Path,
    dest_dir: &Path,
    is_root: bool,
    locked_dirs: &mut Vec<PathBuf>,
    locked_files: &mut Vec<PathBuf>,
) -> Result<(), String> {
    let entries = fs::read_dir(source_dir).map_err(|error| {
        format!(
            "failed to list skill directory {}: {error}",
            source_dir.display()
        )
    })?;
    for entry in entries {
        let entry = entry.map_err(|error| {
            format!(
                "failed to read entry in skill directory {}: {error}",
                source_dir.display()
            )
        })?;
        let file_name = entry.file_name();
        let source_path = entry.path();
        let meta = fs::symlink_metadata(&source_path).map_err(|error| {
            format!(
                "failed to inspect skill entry {}: {error}",
                source_path.display()
            )
        })?;
        if meta.file_type().is_symlink() {
            return Err(format!(
                "refusing symlink inside skill directory: {}",
                source_path.display()
            ));
        }
        if is_root && file_name == OsStr::new("SKILL.md") {
            continue;
        }
        let dest_path = dest_dir.join(&file_name);
        if meta.is_dir() {
            fs::create_dir(&dest_path).map_err(|error| {
                format!(
                    "failed to create scratch subdirectory {}: {error}",
                    dest_path.display()
                )
            })?;
            locked_dirs.push(dest_path.clone());
            copy_skill_siblings(&source_path, &dest_path, false, locked_dirs, locked_files)?;
        } else if meta.is_file() {
            let contents = read_bounded_regular_file(&source_path, MAX_SKILL_BYTES, "skill asset")?;
            fs::write(&dest_path, contents).map_err(|error| {
                format!(
                    "failed to copy skill asset to {}: {error}",
                    dest_path.display()
                )
            })?;
            locked_files.push(dest_path);
        } else {
            return Err(format!(
                "refusing non-regular entry inside skill directory: {}",
                source_path.display()
            ));
        }
    }
    Ok(())
}

fn run_bounded_command(
    bin: &Path,
    args: &[&str],
    current_dir: Option<&Path>,
    envs: &[(&str, &OsStr)],
    timeout_secs: u64,
) -> PromptRunOutcome {
    let mut command = Command::new(bin);
    command
        .args(args)
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped());
    if let Some(dir) = current_dir {
        command.current_dir(dir);
    }
    for (key, value) in envs {
        command.env(key, value);
    }

    let mut child = command
        .spawn()
        .map_err(|error| format!("failed to spawn {}: {error}", bin.display()))?;

    let mut stdout_pipe = child
        .stdout
        .take()
        .ok_or_else(|| "failed to capture subprocess stdout".to_owned())?;
    let mut stderr_pipe = child
        .stderr
        .take()
        .ok_or_else(|| "failed to capture subprocess stderr".to_owned())?;

    let (stdout_tx, stdout_rx) = mpsc::channel();
    thread::spawn(move || {
        let mut buffer = Vec::new();
        let limit = (MAX_CLI_JSON_BYTES as u64).saturating_add(1);
        let result = stdout_pipe
            .by_ref()
            .take(limit)
            .read_to_end(&mut buffer)
            .map(|_| buffer);
        let _ = stdout_tx.send(result);
    });

    let (stderr_tx, stderr_rx) = mpsc::channel();
    thread::spawn(move || {
        let mut sink = std::io::sink();
        let _ = std::io::copy(&mut stderr_pipe, &mut sink);
        let _ = stderr_tx.send(());
    });

    let deadline = Instant::now() + Duration::from_secs(timeout_secs);
    let status = loop {
        match child.try_wait() {
            Ok(Some(status)) => break status,
            Ok(None) => {
                if Instant::now() >= deadline {
                    let _ = child.kill();
                    let _ = child.wait();
                    return Err(format!("command timed out after {timeout_secs}s"));
                }
                thread::sleep(Duration::from_millis(POLL_INTERVAL_MS));
            }
            Err(error) => {
                let _ = child.kill();
                let _ = child.wait();
                return Err(format!("failed waiting on {}: {error}", bin.display()));
            }
        }
    };

    let exit_code = status
        .code()
        .ok_or_else(|| "subprocess terminated by signal".to_owned())?;

    // Wait only briefly for reader threads so a descendant holding inherited
    // pipes open cannot hang evaluation indefinitely; threads detach on timeout.
    let drain_deadline = Instant::now() + PIPE_DRAIN_TIMEOUT;
    let stdout_bytes = match stdout_rx.recv_timeout(PIPE_DRAIN_TIMEOUT) {
        Ok(result) => {
            result.map_err(|error| format!("failed reading subprocess stdout: {error}"))?
        }
        Err(mpsc::RecvTimeoutError::Timeout) => {
            return Err("timed out draining subprocess stdout".to_owned());
        }
        Err(mpsc::RecvTimeoutError::Disconnected) => {
            return Err("stdout reader thread exited unexpectedly".to_owned());
        }
    };
    if let Some(remaining) = drain_deadline.checked_duration_since(Instant::now()) {
        let _ = stderr_rx.recv_timeout(remaining);
    }

    if stdout_bytes.len() > MAX_CLI_JSON_BYTES {
        return Err(format!(
            "subprocess stdout exceeded limit of {MAX_CLI_JSON_BYTES} bytes"
        ));
    }
    let stdout = String::from_utf8(stdout_bytes)
        .map_err(|_| "subprocess stdout was not valid UTF-8".to_owned())?;
    Ok(StreamOutput { exit_code, stdout })
}

fn classify_stream_outcome(outcome: PromptRunOutcome, skill_slug: &str) -> RunClassification {
    let output = match outcome {
        Ok(output) => output,
        Err(_) => return RunClassification::Errored,
    };
    if output.exit_code != 0 || output.stdout.len() > MAX_CLI_JSON_BYTES {
        return RunClassification::Errored;
    }

    let mut parsed_lines = 0usize;
    let mut fired = false;
    for raw_line in output.stdout.lines() {
        let line = raw_line.trim();
        if line.is_empty() {
            continue;
        }
        let Ok(value) = parse_json(line.as_bytes(), MAX_CLI_JSON_BYTES) else {
            return RunClassification::Errored;
        };
        if !matches!(value, JsonValue::Object(_)) {
            return RunClassification::Errored;
        }
        parsed_lines += 1;
        if contains_skill_trigger(&value, skill_slug) {
            fired = true;
        }
    }

    if parsed_lines == 0 {
        RunClassification::Errored
    } else if fired {
        RunClassification::Fired
    } else {
        RunClassification::NotFired
    }
}

fn contains_skill_trigger(value: &JsonValue, skill_slug: &str) -> bool {
    match value {
        JsonValue::Object(map) => {
            let direct_event = map.get("skill").and_then(JsonValue::as_str) == Some(skill_slug)
                && map.get("triggered").and_then(JsonValue::as_bool) == Some(true);
            if direct_event {
                return true;
            }

            let is_skill_tool = map.get("name").and_then(JsonValue::as_str) == Some("Skill")
                && map
                    .get("type")
                    .and_then(JsonValue::as_str)
                    .is_none_or(|kind| kind == "tool_use")
                && map
                    .get("input")
                    .and_then(JsonValue::as_object)
                    .and_then(|input| input.get("skill"))
                    .and_then(JsonValue::as_str)
                    == Some(skill_slug);
            if is_skill_tool {
                return true;
            }

            map.values()
                .any(|child| contains_skill_trigger(child, skill_slug))
        }
        JsonValue::Array(items) => items
            .iter()
            .any(|child| contains_skill_trigger(child, skill_slug)),
        _ => false,
    }
}

#[allow(clippy::too_many_arguments)]
fn build_summary(
    skill: PinnedSkill,
    installed_skill_sha256: String,
    skill_sha256_after: String,
    cli_version: String,
    runs_per_case: u64,
    timeout_secs: u64,
    planned_runs: u64,
    cases: Vec<CaseResult>,
) -> Result<EvalSummary, String> {
    let mut pos_fired = 0u64;
    let mut pos_not_fired = 0u64;
    let mut neg_fired = 0u64;
    let mut neg_not_fired = 0u64;
    let mut errored_runs = 0u64;

    for case in &cases {
        errored_runs = errored_runs
            .checked_add(case.errored)
            .ok_or_else(|| "errored_runs overflow".to_owned())?;
        if case.should_fire {
            pos_fired = pos_fired
                .checked_add(case.fired)
                .ok_or_else(|| "pos_fired overflow".to_owned())?;
            pos_not_fired = pos_not_fired
                .checked_add(case.not_fired)
                .ok_or_else(|| "pos_not_fired overflow".to_owned())?;
        } else {
            neg_fired = neg_fired
                .checked_add(case.fired)
                .ok_or_else(|| "neg_fired overflow".to_owned())?;
            neg_not_fired = neg_not_fired
                .checked_add(case.not_fired)
                .ok_or_else(|| "neg_not_fired overflow".to_owned())?;
        }
    }

    let completed_pos = pos_fired
        .checked_add(pos_not_fired)
        .ok_or_else(|| "completed_pos overflow".to_owned())?;
    let completed_neg = neg_fired
        .checked_add(neg_not_fired)
        .ok_or_else(|| "completed_neg overflow".to_owned())?;
    let completed_runs = completed_pos
        .checked_add(completed_neg)
        .ok_or_else(|| "completed_runs overflow".to_owned())?;
    let accounted_total = completed_runs
        .checked_add(errored_runs)
        .ok_or_else(|| "accounted run count overflow".to_owned())?;
    if accounted_total != planned_runs {
        return Err(format!(
            "internal accounting mismatch: completed ({completed_runs}) + errored ({errored_runs}) != planned ({planned_runs})"
        ));
    }

    let (recall, recall_rate) = if completed_pos == 0 {
        ("unmeasured".to_owned(), None)
    } else {
        let rate = pos_fired as f64 / completed_pos as f64;
        (
            format!("{pos_fired}/{completed_pos}"),
            Some(format!("{rate:.4}")),
        )
    };

    let (false_fire_rate, false_fire_rate_decimal) = if completed_neg == 0 {
        ("not measured".to_owned(), None)
    } else {
        let rate = neg_fired as f64 / completed_neg as f64;
        (
            format!("{neg_fired}/{completed_neg}"),
            Some(format!("{rate:.4}")),
        )
    };

    let (verdict, exit_code) = if completed_pos == 0 {
        ("UNMEASURED / FAILED".to_owned(), 1)
    } else if errored_runs > 0 {
        (format!("PARTIAL ({errored_runs} run errors)"), 1)
    } else {
        ("MEASURED".to_owned(), 0)
    };

    Ok(EvalSummary {
        skill_path: skill.source_path,
        skill_slug: skill.slug,
        skill_sha256_before: skill.sha256_before,
        installed_skill_sha256,
        skill_sha256_after,
        cli_version,
        runs_per_case,
        timeout_secs,
        planned_runs,
        completed_runs,
        errored_runs,
        completed_pos,
        pos_fired,
        pos_not_fired,
        completed_neg,
        neg_fired,
        neg_not_fired,
        recall,
        recall_rate,
        false_fire_rate,
        false_fire_rate_decimal,
        verdict,
        exit_code,
        cases,
    })
}

fn render_results_json(summary: &EvalSummary) -> Result<String, String> {
    let mut root = BTreeMap::new();
    root.insert(
        "skill_path".to_owned(),
        JsonValue::String(escape_display_text(
            &summary.skill_path.display().to_string(),
        )),
    );
    root.insert(
        "skill_slug".to_owned(),
        JsonValue::String(escape_display_text(&summary.skill_slug)),
    );
    root.insert(
        "skill_sha256_before".to_owned(),
        JsonValue::String(escape_display_text(&summary.skill_sha256_before)),
    );
    root.insert(
        "installed_skill_sha256".to_owned(),
        JsonValue::String(escape_display_text(&summary.installed_skill_sha256)),
    );
    root.insert(
        "skill_sha256_after".to_owned(),
        JsonValue::String(escape_display_text(&summary.skill_sha256_after)),
    );
    root.insert(
        "cli_version".to_owned(),
        JsonValue::String(escape_display_text(&summary.cli_version)),
    );
    root.insert(
        "runs_per_case".to_owned(),
        JsonValue::Number(JsonNumber::U64(summary.runs_per_case)),
    );
    root.insert(
        "timeout_secs".to_owned(),
        JsonValue::Number(JsonNumber::U64(summary.timeout_secs)),
    );
    root.insert(
        "planned_runs".to_owned(),
        JsonValue::Number(JsonNumber::U64(summary.planned_runs)),
    );
    root.insert(
        "completed_runs".to_owned(),
        JsonValue::Number(JsonNumber::U64(summary.completed_runs)),
    );
    root.insert(
        "errored_runs".to_owned(),
        JsonValue::Number(JsonNumber::U64(summary.errored_runs)),
    );
    root.insert(
        "completed_pos".to_owned(),
        JsonValue::Number(JsonNumber::U64(summary.completed_pos)),
    );
    root.insert(
        "pos_fired".to_owned(),
        JsonValue::Number(JsonNumber::U64(summary.pos_fired)),
    );
    root.insert(
        "pos_not_fired".to_owned(),
        JsonValue::Number(JsonNumber::U64(summary.pos_not_fired)),
    );
    root.insert(
        "completed_neg".to_owned(),
        JsonValue::Number(JsonNumber::U64(summary.completed_neg)),
    );
    root.insert(
        "neg_fired".to_owned(),
        JsonValue::Number(JsonNumber::U64(summary.neg_fired)),
    );
    root.insert(
        "neg_not_fired".to_owned(),
        JsonValue::Number(JsonNumber::U64(summary.neg_not_fired)),
    );
    root.insert(
        "recall".to_owned(),
        JsonValue::String(summary.recall.clone()),
    );
    root.insert(
        "recall_rate".to_owned(),
        match &summary.recall_rate {
            Some(rate) => JsonValue::String(rate.clone()),
            None => JsonValue::Null,
        },
    );
    root.insert(
        "false_fire_rate".to_owned(),
        JsonValue::String(summary.false_fire_rate.clone()),
    );
    root.insert(
        "false_fire_rate_decimal".to_owned(),
        match &summary.false_fire_rate_decimal {
            Some(rate) => JsonValue::String(rate.clone()),
            None => JsonValue::Null,
        },
    );
    root.insert(
        "verdict".to_owned(),
        JsonValue::String(escape_display_text(&summary.verdict)),
    );

    let mut case_values = Vec::with_capacity(summary.cases.len());
    for case in &summary.cases {
        let mut entry = BTreeMap::new();
        entry.insert(
            "id".to_owned(),
            JsonValue::String(escape_display_text(&case.id)),
        );
        entry.insert(
            "prompt".to_owned(),
            JsonValue::String(escape_display_text(&case.prompt)),
        );
        entry.insert("should_fire".to_owned(), JsonValue::Bool(case.should_fire));
        entry.insert(
            "fired".to_owned(),
            JsonValue::Number(JsonNumber::U64(case.fired)),
        );
        entry.insert(
            "not_fired".to_owned(),
            JsonValue::Number(JsonNumber::U64(case.not_fired)),
        );
        entry.insert(
            "errored".to_owned(),
            JsonValue::Number(JsonNumber::U64(case.errored)),
        );
        entry.insert(
            "completed".to_owned(),
            JsonValue::Number(JsonNumber::U64(case.completed)),
        );
        case_values.push(JsonValue::Object(entry));
    }
    root.insert("cases".to_owned(), JsonValue::Array(case_values));

    let json = JsonValue::Object(root)
        .to_json()
        .map_err(|error| format!("failed to serialize trigger results JSON: {error}"))?;
    if json.len() > MAX_CLI_JSON_BYTES {
        return Err(format!(
            "trigger results JSON exceeds limit of {MAX_CLI_JSON_BYTES} bytes"
        ));
    }
    parse_json(json.as_bytes(), MAX_CLI_JSON_BYTES)
        .map_err(|error| format!("serialized trigger results JSON failed validation: {error}"))?;
    Ok(json)
}

fn render_report_markdown(summary: &EvalSummary) -> String {
    let recall_line = match &summary.recall_rate {
        Some(rate) => format!("{} ({rate})", summary.recall),
        None => summary.recall.clone(),
    };
    let false_fire_line = match &summary.false_fire_rate_decimal {
        Some(rate) => format!("{} ({rate})", summary.false_fire_rate),
        None => summary.false_fire_rate.clone(),
    };

    let mut report = String::new();
    report.push_str("# Trigger Evaluation Report\n\n");
    report.push_str(&format!(
        "- skill_slug: {}\n",
        format_markdown_code_span(&summary.skill_slug)
    ));
    report.push_str(&format!(
        "- skill_path: {}\n",
        format_markdown_code_span(&summary.skill_path.display().to_string())
    ));
    report.push_str(&format!(
        "- cli_version: {}\n",
        format_markdown_code_span(&summary.cli_version)
    ));
    report.push_str(&format!(
        "- skill_sha256_before: {}\n",
        format_markdown_code_span(&summary.skill_sha256_before)
    ));
    report.push_str(&format!(
        "- installed_skill_sha256: {}\n",
        format_markdown_code_span(&summary.installed_skill_sha256)
    ));
    report.push_str(&format!(
        "- skill_sha256_after: {}\n",
        format_markdown_code_span(&summary.skill_sha256_after)
    ));
    report.push_str(&format!("- runs_per_case: `{}`\n", summary.runs_per_case));
    report.push_str(&format!("- timeout_secs: `{}`\n", summary.timeout_secs));
    report.push_str("\nResults apply only to the recorded CLI version and prompt set above.\n\n");
    report.push_str("## Summary\n\n");
    report.push_str(&format!("- planned_runs: `{}`\n", summary.planned_runs));
    report.push_str(&format!("- completed_runs: `{}`\n", summary.completed_runs));
    report.push_str(&format!("- errored_runs: `{}`\n", summary.errored_runs));
    report.push_str(&format!(
        "- recall: {}\n",
        format_markdown_code_span(&recall_line)
    ));
    report.push_str(&format!(
        "- false_fire_rate: {}\n",
        format_markdown_code_span(&false_fire_line)
    ));
    report.push_str(&format!(
        "- verdict: {}\n\n",
        format_markdown_code_span(&summary.verdict)
    ));
    report.push_str("## Per-Prompt Results\n\n");
    report.push_str("| id | expected | outcome | prompt |\n");
    report.push_str("| --- | --- | --- | --- |\n");
    for case in &summary.cases {
        let expected = if case.should_fire {
            "positive"
        } else {
            "negative"
        };
        let safe_id = escape_markdown_cell(&case.id);
        let safe_prompt = escape_markdown_cell(&case.prompt);
        report.push_str(&format!(
            "| {safe_id} | {expected} | {} / {} (errored: {}) | {safe_prompt} |\n",
            case.fired, case.completed, case.errored
        ));
    }
    report
}

fn is_unsafe_display_char(ch: char) -> bool {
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

fn escape_display_text(value: &str) -> String {
    let mut escaped = String::with_capacity(value.len());
    for ch in value.chars() {
        if is_unsafe_display_char(ch) {
            let code = ch as u32;
            let _ = write!(escaped, "<U+{code:04X}>");
        } else {
            escaped.push(ch);
        }
    }
    escaped
}

fn escape_markdown_cell(value: &str) -> String {
    escape_display_text(value)
        .replace('\\', "\\\\")
        .replace('|', "\\|")
        .replace('`', "\\`")
}

fn format_markdown_code_span(value: &str) -> String {
    let escaped = escape_display_text(value);
    let mut max_run = 0usize;
    let mut current_run = 0usize;
    for ch in escaped.chars() {
        if ch == '`' {
            current_run += 1;
            if current_run > max_run {
                max_run = current_run;
            }
        } else {
            current_run = 0;
        }
    }
    let fence = "`".repeat(max_run + 1);
    let needs_padding = escaped.starts_with('`')
        || escaped.ends_with('`')
        || (escaped.starts_with(' ') && escaped.ends_with(' ') && !escaped.trim().is_empty());
    if needs_padding {
        format!("{fence} {escaped} {fence}")
    } else {
        format!("{fence}{escaped}{fence}")
    }
}

fn format_summary_stdout(summary: &EvalSummary) -> String {
    let recall_line = match &summary.recall_rate {
        Some(rate) => format!("{} ({rate})", summary.recall),
        None => summary.recall.clone(),
    };
    let false_fire_line = match &summary.false_fire_rate_decimal {
        Some(rate) => format!("{} ({rate})", summary.false_fire_rate),
        None => summary.false_fire_rate.clone(),
    };
    format!(
        "skill_slug: {}\n\
cli_version: {}\n\
skill_sha256_before: {}\n\
installed_skill_sha256: {}\n\
skill_sha256_after: {}\n\
planned_runs: {}\n\
completed_runs: {}\n\
errored_runs: {}\n\
recall: {}\n\
false_fire_rate: {}\n\
verdict: {}",
        escape_display_text(&summary.skill_slug),
        escape_display_text(&summary.cli_version),
        escape_display_text(&summary.skill_sha256_before),
        escape_display_text(&summary.installed_skill_sha256),
        escape_display_text(&summary.skill_sha256_after),
        summary.planned_runs,
        summary.completed_runs,
        summary.errored_runs,
        escape_display_text(&recall_line),
        escape_display_text(&false_fire_line),
        escape_display_text(&summary.verdict),
    )
}

fn write_artifacts(out_dir: &Path, json_text: &str, report_text: &str) -> Result<(), String> {
    if !out_dir.exists() {
        fs::create_dir_all(out_dir).map_err(|error| {
            format!("failed to create --out-dir {}: {error}", out_dir.display())
        })?;
    }
    let meta = fs::symlink_metadata(out_dir)
        .map_err(|error| format!("failed to inspect --out-dir {}: {error}", out_dir.display()))?;
    if meta.file_type().is_symlink() || !meta.is_dir() {
        return Err(format!(
            "--out-dir must be a non-symlink directory: {}",
            out_dir.display()
        ));
    }

    write_file_atomically(&out_dir.join(RESULTS_JSON_NAME), json_text.as_bytes())?;
    write_file_atomically(&out_dir.join(REPORT_MD_NAME), report_text.as_bytes())?;
    Ok(())
}

fn write_file_atomically(target: &Path, bytes: &[u8]) -> Result<(), String> {
    if let Ok(meta) = fs::symlink_metadata(target) {
        if meta.file_type().is_symlink() || !meta.is_file() {
            return Err(format!(
                "refusing to overwrite non-regular file: {}",
                target.display()
            ));
        }
    }
    let parent = target
        .parent()
        .ok_or_else(|| format!("target path has no parent directory: {}", target.display()))?;
    let file_name = target
        .file_name()
        .and_then(OsStr::to_str)
        .ok_or_else(|| format!("invalid target file name: {}", target.display()))?;
    let pid = std::process::id();

    for _ in 0..TEMP_DIR_ATTEMPTS {
        let seq = TEMP_SEQUENCE.fetch_add(1, Ordering::Relaxed);
        let temp_path = parent.join(format!(".{file_name}.{pid}.{seq}.tmp"));
        let mut file = match OpenOptions::new()
            .write(true)
            .create_new(true)
            .open(&temp_path)
        {
            Ok(file) => file,
            Err(error) if error.kind() == ErrorKind::AlreadyExists => continue,
            Err(error) => {
                return Err(format!(
                    "failed to create temp artifact {}: {error}",
                    temp_path.display()
                ));
            }
        };

        if let Err(error) = file.write_all(bytes).and_then(|()| file.sync_all()) {
            drop(file);
            let _ = fs::remove_file(&temp_path);
            return Err(format!(
                "failed to write temp artifact {}: {error}",
                temp_path.display()
            ));
        }
        drop(file);

        if let Err(error) = fs::rename(&temp_path, target) {
            let _ = fs::remove_file(&temp_path);
            return Err(format!(
                "failed to move artifact into {}: {error}",
                target.display()
            ));
        }
        return Ok(());
    }

    Err(format!(
        "failed to allocate unique temp file for {}",
        target.display()
    ))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn owned(items: &[&str]) -> Vec<String> {
        items.iter().map(|item| (*item).to_owned()).collect()
    }

    #[test]
    fn parses_valid_and_rejects_invalid_frontmatter_slugs() {
        assert_eq!(
            parse_skill_slug("---\nname: my-skill-1\n---\nbody").unwrap(),
            "my-skill-1"
        );
        assert_eq!(
            parse_skill_slug("---\r\nname: \"quoted-skill\"\r\n---\r\nbody").unwrap(),
            "quoted-skill"
        );
        assert_eq!(
            parse_skill_slug("---\nname: 'single-quoted'\n---\nbody").unwrap(),
            "single-quoted"
        );

        for invalid in [
            "",
            "name: missing-delimiters\n",
            "---\nname: missing-close\n",
            "---\ndescription: no name\n---\n",
            "---\nname: \n---\n",
            "---\nname: BadCase\n---\n",
            "---\nname: bad_slug\n---\n",
            "---\nname: ../escape\n---\n",
            "---\nname: one\nname: two\n---\n",
        ] {
            assert!(
                parse_skill_slug(invalid).is_err(),
                "expected error for frontmatter: {invalid:?}"
            );
        }
    }

    #[test]
    fn parses_and_validates_cases_json_strictly() {
        let valid = parse_json(
            br#"[{"prompt":"first","should_fire":true},{"id":"neg","prompt":"second","should_fire":false}]"#,
            MAX_CLI_JSON_BYTES,
        )
        .unwrap();
        let cases = parse_cases_value(&valid).unwrap();
        assert_eq!(cases.len(), 2);
        assert_eq!(cases[0].id, "case-1");
        assert_eq!(cases[1].id, "neg");

        for bad_json in [
            br#"[]"#.as_slice(),
            br#"{}"#.as_slice(),
            br#"[{"prompt":"x","should_fire":true,"extra":1}]"#.as_slice(),
            br#"[{"prompt":"   ","should_fire":true}]"#.as_slice(),
            br#"[{"prompt":"x","should_fire":"yes"}]"#.as_slice(),
            br#"[{"id":"a","prompt":"x","should_fire":true},{"id":"a","prompt":"y","should_fire":false}]"#.as_slice(),
        ] {
            let parsed = parse_json(bad_json, MAX_CLI_JSON_BYTES).unwrap();
            assert!(
                parse_cases_value(&parsed).is_err(),
                "expected error for cases JSON: {}",
                String::from_utf8_lossy(bad_json)
            );
        }
    }

    #[test]
    fn classifies_stream_json_outcomes_without_prose_false_positives() {
        let tool_fire = Ok(StreamOutput {
            exit_code: 0,
            stdout: "{\"type\":\"assistant\",\"message\":{\"content\":[{\"type\":\"tool_use\",\"name\":\"Skill\",\"input\":{\"skill\":\"demo-skill\"}}]}}\n".to_owned(),
        });
        assert_eq!(
            classify_stream_outcome(tool_fire, "demo-skill"),
            RunClassification::Fired
        );

        let direct_fire = Ok(StreamOutput {
            exit_code: 0,
            stdout: "{\"type\":\"skill\",\"skill\":\"demo-skill\",\"triggered\":true}\n".to_owned(),
        });
        assert_eq!(
            classify_stream_outcome(direct_fire, "demo-skill"),
            RunClassification::Fired
        );

        let wrong_slug = Ok(StreamOutput {
            exit_code: 0,
            stdout: "{\"name\":\"Skill\",\"input\":{\"skill\":\"other-skill\"}}\n".to_owned(),
        });
        assert_eq!(
            classify_stream_outcome(wrong_slug, "demo-skill"),
            RunClassification::NotFired
        );

        let prose_only = Ok(StreamOutput {
            exit_code: 0,
            stdout: "{\"type\":\"assistant\",\"text\":\"Skill input demo-skill triggered true\"}\n"
                .to_owned(),
        });
        assert_eq!(
            classify_stream_outcome(prose_only, "demo-skill"),
            RunClassification::NotFired
        );

        let tool_result_ignored = Ok(StreamOutput {
            exit_code: 0,
            stdout: "{\"type\":\"tool_result\",\"name\":\"Skill\",\"input\":{\"skill\":\"demo-skill\"}}\n".to_owned(),
        });
        assert_eq!(
            classify_stream_outcome(tool_result_ignored, "demo-skill"),
            RunClassification::NotFired
        );

        for errored_case in [
            Err("timeout".to_owned()),
            Ok(StreamOutput {
                exit_code: 2,
                stdout: "{\"skill\":\"demo-skill\",\"triggered\":true}\n".to_owned(),
            }),
            Ok(StreamOutput {
                exit_code: 0,
                stdout: "   \n".to_owned(),
            }),
            Ok(StreamOutput {
                exit_code: 0,
                stdout: "{\"ok\":true}\nnot-json\n".to_owned(),
            }),
            Ok(StreamOutput {
                exit_code: 0,
                stdout: "[]\n".to_owned(),
            }),
            Ok(StreamOutput {
                exit_code: 0,
                stdout: "x".repeat(MAX_CLI_JSON_BYTES + 1),
            }),
        ] {
            assert_eq!(
                classify_stream_outcome(errored_case, "demo-skill"),
                RunClassification::Errored
            );
        }
    }

    #[test]
    fn parse_args_rejects_stub_mode_and_duplicates() {
        assert!(parse_args(&owned(&["--skill", "s", "--cases", "c", "--stub-mode"])).is_err());
        assert!(parse_args(&owned(&["--skill", "s", "--skill", "s2", "--cases", "c"])).is_err());
        assert!(parse_args(&owned(&["--skill", "s", "--cases", "c", "--extra"])).is_err());
    }

    #[test]
    fn verify_installed_skill_detects_hash_mismatch() {
        let dir = create_unique_temp_dir("verify-mismatch").unwrap();
        let file = dir.join("SKILL.md");
        fs::write(&file, b"---\nname: sample\n---\nchanged\n").unwrap();
        let err = verify_installed_skill(&dir, &file, "0000").unwrap_err();
        assert!(err.contains("mismatch"));
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn zero_positive_cases_yield_unmeasured_failed_summary_and_valid_json() {
        let skill = PinnedSkill {
            source_path: PathBuf::from("/tmp/skills/demo/SKILL.md"),
            skill_dir: PathBuf::from("/tmp/skills/demo"),
            skill_file: PathBuf::from("/tmp/skills/demo/SKILL.md"),
            slug: "demo".to_owned(),
            bytes: Vec::new(),
            sha256_before: "abc".to_owned(),
        };
        let summary = build_summary(
            skill,
            "abc".to_owned(),
            "abc".to_owned(),
            "cli 1.0".to_owned(),
            2,
            60,
            2,
            vec![CaseResult {
                id: "N1".to_owned(),
                prompt: "negative | prompt".to_owned(),
                should_fire: false,
                fired: 0,
                not_fired: 2,
                errored: 0,
                completed: 2,
            }],
        )
        .unwrap();
        assert_eq!(summary.recall, "unmeasured");
        assert_eq!(summary.recall_rate, None);
        assert_eq!(summary.false_fire_rate, "0/2");
        assert_eq!(summary.false_fire_rate_decimal.as_deref(), Some("0.0000"));
        assert_eq!(summary.verdict, "UNMEASURED / FAILED");
        assert_eq!(summary.exit_code, 1);

        let json = render_results_json(&summary).unwrap();
        assert!(parse_json(json.as_bytes(), MAX_CLI_JSON_BYTES).is_ok());
        assert!(!json.contains('%'));
        let md = render_report_markdown(&summary);
        assert!(md.contains("negative \\| prompt"));
        assert!(!md.contains('%'));
        assert!(!md.to_ascii_lowercase().contains("all models"));
    }

    #[test]
    fn escapes_display_text_and_markdown_code_spans_at_boundaries() {
        let sample = "\u{0000}\u{001F} \u{007E}\u{007F}\u{009F}\u{00A0}\u{00AD}\u{061C}\u{180E}\u{200B}\u{200F}\u{202A}\u{202E}\u{2060}\u{2069}\u{3164}\u{FEFF}\u{E0000}\u{E007F}\u{E0080}\u{E0100}\u{E01EF}\u{E01F0}";
        assert_eq!(
            escape_display_text(sample),
            "<U+0000><U+001F> ~<U+007F><U+009F>\u{00A0}<U+00AD><U+061C><U+180E><U+200B><U+200F><U+202A><U+202E><U+2060><U+2069><U+3164><U+FEFF><U+E0000><U+E007F>\u{E0080}<U+E0100><U+E01EF>\u{E01F0}"
        );
        assert_eq!(escape_markdown_cell("a\\|b`c"), "a\\\\\\|b\\`c");
        assert_eq!(format_markdown_code_span("plain"), "`plain`");
        assert_eq!(format_markdown_code_span("a`b"), "``a`b``");
        assert_eq!(format_markdown_code_span("`edge`"), "`` `edge` ``");
        assert_eq!(format_markdown_code_span(" spaced "), "`  spaced  `");
    }
}
