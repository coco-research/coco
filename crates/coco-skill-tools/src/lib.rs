//! Native Rust helper subcommands for Coco skills (`wcag-contrast`, `run-budget`, `run`, `out`, `lint-exit-criteria`).
#![forbid(unsafe_code)]

pub mod exit_criteria;
pub mod offload;
pub mod pr_split;
pub mod publish_safety_check;
pub mod review_pin;
pub mod run_budget;
pub mod wcag_contrast;

const USAGE: &str = "\
usage: coco-skill-tools <subcommand> [args...]

subcommands:
  wcag-contrast <fg> <bg> [--json]
  run-budget [--project-root <dir>]
  run [--out-dir <dir>] [--summary-lines <N>] -- <cmd> [args...]
  out [--out-dir <dir>] <grep <id> <pat> | lines <id> <from> <to> | list | clean>
  lint-exit-criteria <path-or-dir> [--json]";

/// Structured result produced by dispatching a CLI subcommand.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct CliOutput {
    /// Process exit status code (`0` on success or allow, `1` on lint failure, `2` on error or block).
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

/// Resolve an optional executable basename alias from `argv[0]` to its subcommand name.
pub fn alias_subcommand(program_name: &str) -> Option<&'static str> {
    let file_name = std::path::Path::new(program_name)
        .file_name()
        .and_then(|name| name.to_str())?;
    #[cfg(windows)]
    let file_name = file_name.strip_suffix(".exe").unwrap_or(file_name);
    match file_name {
        "coco-run" => Some("run"),
        "coco-out" => Some("out"),
        _ => None,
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
        "run" => offload::run_command(rest),
        "out" => offload::out_command(rest),
        "lint-exit-criteria" => exit_criteria::run_cli(rest),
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
        assert!(help.contains("run [--out-dir <dir>]"));
        assert!(help.contains("out [--out-dir <dir>]"));
        assert!(help.contains("lint-exit-criteria"));
        assert_eq!(alias_subcommand("coco-run"), Some("run"));
        assert_eq!(alias_subcommand("/usr/local/bin/coco-out"), Some("out"));
        assert_eq!(alias_subcommand("coco-skill-tools"), None);
        assert!(run_cli(&owned_args(&["--version"]))
            .unwrap()
            .contains("coco-core"));
        assert!(run_cli(&[]).is_err());
        assert!(run_cli(&owned_args(&["nope"])).is_err());
    }
}
