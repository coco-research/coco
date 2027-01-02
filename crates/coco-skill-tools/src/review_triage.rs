//! Read-only unified-diff risk classifier (`review-triage`, stdlib only).
#![forbid(unsafe_code)]

use crate::CliOutput;

/// Dispatch CLI arguments for `coco-skill-tools review-triage`.
pub fn run_cli(_args: &[String]) -> CliOutput {
    CliOutput::error("review-triage is not yet implemented".to_owned())
}
