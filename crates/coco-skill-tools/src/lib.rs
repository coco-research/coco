//! Native Rust helper subcommands for Coco skills (`wcag-contrast`, `run-budget`, `skill-scan`, `review-triage`).
#![forbid(unsafe_code)]

pub mod publish_safety_check;
pub mod review_triage;
pub mod run_budget;
pub mod shell_patterns;
pub mod skill_scan;
pub mod wcag_contrast;

const USAGE: &str = "\
usage: coco-skill-tools <subcommand> [args...]

subcommands:
  wcag-contrast <fg> <bg> [--json]
  run-budget [--project-root <dir>]
  skill-scan <dir> [--json] [--out <report.md>]
  review-triage [--diff-file <path> | --base <ref>] [--repo <dir>] [--out <review-triage.md>] [--json]";

/// Structured result produced by dispatching a CLI subcommand.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct CliOutput {
    /// Process exit status code (`0` on success or allow, `2` on error or block).
    pub exit_code: u8,
    /// Text to write to standard output when non-empty.
    pub stdout: String,
    /// Text to write to standard error when non-empty.
    pub stderr: String,
}

impl CliOutput {
    /// Construct a successful output with stdout text.
    pub fn ok(stdout: String) -> Self {
        Self {
            exit_code: 0,
            stdout,
            stderr: String::new(),
        }
    }

    /// Construct a successful output with no stdout or stderr text.
    pub fn silent_ok() -> Self {
        Self {
            exit_code: 0,
            stdout: String::new(),
            stderr: String::new(),
        }
    }

    /// Construct a failing or blocked output with exit code `2` and stderr text.
    pub fn error(stderr: String) -> Self {
        Self {
            exit_code: 2,
            stdout: String::new(),
            stderr,
        }
    }
}

/// Dispatch CLI arguments and raw stdin bytes to the requested subcommand.
pub fn dispatch(args: &[String], stdin: &[u8]) -> CliOutput {
    let Some((first, rest)) = args.split_first() else {
        return CliOutput::error(USAGE.to_owned());
    };
    match first.as_str() {
        "-h" | "--help" => CliOutput::ok(USAGE.to_owned()),
        "-V" | "--version" => CliOutput::ok(format!(
            "coco-skill-tools {} ({} {})",
            env!("CARGO_PKG_VERSION"),
            coco_core::CRATE_NAME,
            coco_core::VERSION
        )),
        "wcag-contrast" => match wcag_contrast::run_cli(rest) {
            Ok(stdout) => CliOutput::ok(stdout),
            Err(stderr) => CliOutput::error(stderr),
        },
        "run-budget" => run_budget::run_cli(rest, stdin),
        "skill-scan" => skill_scan::run_cli(rest),
        "review-triage" => review_triage::run_cli(rest),
        other => CliOutput::error(format!("unknown subcommand: {other}\n{USAGE}")),
    }
}

/// Dispatch CLI arguments without stdin bytes for compatibility callers.
pub fn run_cli(args: &[String]) -> Result<String, String> {
    let output = dispatch(args, &[]);
    if output.exit_code == 0 {
        Ok(output.stdout)
    } else {
        Err(output.stderr)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn owned_args(items: &[&str]) -> Vec<String> {
        items.iter().map(|item| (*item).to_owned()).collect()
    }

    #[test]
    fn subcommand_dispatches_wcag_contrast_and_version() {
        let out = run_cli(&owned_args(&["wcag-contrast", "#777", "#fff"])).unwrap();
        assert_eq!(
            out,
            "4.5:1 (AA normal: FAIL, AA large: PASS, AA UI: PASS, AAA normal: FAIL, AAA large: FAIL)"
        );
        let json_out = run_cli(&owned_args(&["wcag-contrast", "#777", "#fff", "--json"])).unwrap();
        assert!(json_out.contains("\"ratio\":4.4781") && json_out.contains("\"aa_normal\":false"));
        let help = run_cli(&owned_args(&["--help"])).unwrap();
        assert!(help.contains("wcag-contrast"));
        assert!(help.contains("run-budget"));
        assert!(help.contains("skill-scan"));
        assert!(help.contains("review-triage"));
        assert!(run_cli(&owned_args(&["--version"]))
            .unwrap()
            .contains("coco-core"));
        assert!(run_cli(&[]).is_err());
        assert!(run_cli(&owned_args(&["nope"])).is_err());
    }
}
