//! Command output offload (`run` and `out`) subcommands (stdlib only).
#![forbid(unsafe_code)]

use crate::CliOutput;

/// Default directory used to store captured command output logs.
pub const DEFAULT_OUT_DIR: &str = ".coco/out";

/// Default maximum number of lines emitted in a `run` summary.
pub const DEFAULT_SUMMARY_LINES: usize = 60;

/// Maximum permitted value for `--summary-lines`.
pub const MAX_SUMMARY_LINES: usize = 60;

/// Exact line-1 header prefix written to every tool-owned run log.
pub const LOG_HEADER_PREFIX: &str = "# coco-skill-tools:run-log v1 id=";

/// Validate that a run log identifier contains only ASCII letters, digits, `_`, or `-`.
pub fn is_valid_id(id: &str) -> bool {
    let _ = id;
    false
}

/// Format the exact line-1 header expected for a run log with `id`.
pub fn format_log_header(id: &str) -> String {
    format!("{LOG_HEADER_PREFIX}{id}")
}

/// Execute the `run` subcommand to capture command output into a log file and print a compact summary.
pub fn run_command(args: &[String]) -> CliOutput {
    let _ = args;
    CliOutput::error("run subcommand is not yet implemented".to_owned())
}

/// Execute the `out` subcommand to inspect, list, or safely clean captured run logs.
pub fn out_command(args: &[String]) -> CliOutput {
    let _ = args;
    CliOutput::error("out subcommand is not yet implemented".to_owned())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn id_validation_accepts_safe_ids_and_rejects_traversal() {
        assert!(is_valid_id("1700000000-42-0"));
        assert!(is_valid_id("abc_DEF-123"));

        for invalid in [
            "",
            ".",
            "..",
            "../escape",
            "nested/id",
            "nested\\id",
            ".hidden",
            "has space",
            "with.dot",
            "nul\0byte",
            "unicode-\u{00e9}",
        ] {
            assert!(!is_valid_id(invalid), "expected invalid id: {invalid:?}");
        }
    }

    #[test]
    fn format_log_header_matches_exact_contract() {
        assert_eq!(
            format_log_header("1700000000-9-1"),
            "# coco-skill-tools:run-log v1 id=1700000000-9-1"
        );
    }
}
