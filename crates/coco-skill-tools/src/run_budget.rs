//! PreToolUse runtime budget guard (`AC-19`, strict fail-closed policy enforcement).
#![forbid(unsafe_code)]

use std::path::Path;

use crate::CliOutput;

/// Maximum permitted `max_minutes` value (24 hours).
pub const MAX_MINUTES: u64 = 1_440;

/// Default consecutive identical call limit when `repeat_limit` is omitted.
pub const DEFAULT_REPEAT_LIMIT: u64 = 3;

/// Run `run-budget [--project-root <dir>]` using the current system clock.
pub fn run_cli(_args: &[String], _stdin: &[u8]) -> CliOutput {
    CliOutput::err(2, "error: run-budget not implemented\n".to_owned())
}

/// Evaluate `.coco/run-budget.json` against a PreToolUse JSON payload at `now_unix_secs`.
pub fn evaluate_with_now(_project_root: &Path, _stdin: &[u8], _now_unix_secs: u64) -> CliOutput {
    CliOutput::err(2, "error: run-budget not implemented\n".to_owned())
}
