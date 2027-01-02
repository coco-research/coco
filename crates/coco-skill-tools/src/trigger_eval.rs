//! Isolated skill trigger evaluator (`trigger-eval`) with a dual consent gate.
#![forbid(unsafe_code)]

use std::path::PathBuf;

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

/// Entry point for `coco-skill-tools trigger-eval`.
pub fn run_cli(_args: &[String]) -> CliOutput {
    CliOutput {
        exit_code: 1,
        stdout: String::new(),
        stderr: "trigger-eval is not implemented yet".to_owned(),
    }
}

/// Run dry-run preview or execute isolated trigger evaluation using `runner`.
///
/// The CLI calls this with the process runner only after both `--yes` and
/// `--allow-live-provider` have been verified.
pub fn run_with_runner<R: PromptRunner>(_config: &TriggerEvalConfig, _runner: &R) -> CliOutput {
    CliOutput {
        exit_code: 1,
        stdout: String::new(),
        stderr: "trigger-eval is not implemented yet".to_owned(),
    }
}
