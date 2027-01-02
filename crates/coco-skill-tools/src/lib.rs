//! Native Rust helper subcommands for Coco skills (`wcag-contrast`, `publish-safety-check`).
#![forbid(unsafe_code)]

pub mod publish_safety_check;
pub mod wcag_contrast;

const USAGE: &str = "usage: coco-skill-tools <subcommand> [args...]\n\nsubcommands:\n  wcag-contrast <fg> <bg> [--json]\n  publish-safety-check [file|-] [--text <text>] [--blocklist <path>] [--no-default-blocklist] [--redacted]";

/// Structured result produced by dispatching a CLI subcommand.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct CliOutput {
    /// Process exit status code (`0` on success or allow, `1` on findings, `2` on error or block).
    pub exit_code: u8,
    /// Text to write to standard output when non-empty.
    pub stdout: String,
    /// Text to write to standard error when non-empty.
    pub stderr: String,
}

impl CliOutput {
    /// Construct a successful output with stdout text.
    pub fn ok(stdout: String) -> Self {
        Self::with_exit_code(0, stdout, "")
    }

    /// Construct a successful output with no stdout or stderr text.
    pub fn silent_ok() -> Self {
        Self::with_exit_code(0, "", "")
    }

    /// Construct a failing or blocked output with exit code `2` and stderr text.
    pub fn error(stderr: String) -> Self {
        Self::with_exit_code(2, "", stderr)
    }

    /// Construct a [`CliOutput`] with an explicit exit code and stream strings.
    pub fn with_exit_code(
        exit_code: u8,
        stdout: impl Into<String>,
        stderr: impl Into<String>,
    ) -> Self {
        Self {
            exit_code,
            stdout: stdout.into(),
            stderr: stderr.into(),
        }
    }
}

/// Dispatch CLI arguments and return exact exit code (`0`, `1`, or `2`) and streams.
pub fn run_cli_output(args: &[String]) -> CliOutput {
    if let Some((_, rest)) = args
        .split_first()
        .filter(|(f, _)| f.as_str() == "publish-safety-check")
    {
        return publish_safety_check::cli::run_cli(rest);
    }
    match run_cli(args) {
        Ok(out) => CliOutput::ok(format!("{out}\n")),
        Err(err) => CliOutput::error(format!("error: {err}\n")),
    }
}

/// Dispatch CLI arguments to the requested skill helper subcommand.
///
/// For distinct finding exit codes (`0` clean, `1` findings, `2` error), use [`run_cli_output`].
pub fn run_cli(args: &[String]) -> Result<String, String> {
    let Some((first, rest)) = args.split_first() else {
        return Err(USAGE.to_owned());
    };
    match first.as_str() {
        "-h" | "--help" => Ok(USAGE.to_owned()),
        "-V" | "--version" => Ok(format!(
            "coco-skill-tools {} ({} {})",
            env!("CARGO_PKG_VERSION"),
            coco_core::CRATE_NAME,
            coco_core::VERSION
        )),
        "wcag-contrast" => wcag_contrast::run_cli(rest),
        "publish-safety-check" => {
            let out = publish_safety_check::cli::run_cli(rest);
            if out.exit_code == 0 {
                Ok(out.stdout.trim_end_matches('\n').to_owned())
            } else if out.exit_code == 1 {
                Err(out.stdout.trim_end_matches('\n').to_owned())
            } else {
                Err(out.stderr.trim_end_matches('\n').to_owned())
            }
        }
        other => Err(format!("unknown subcommand: {other}\n{USAGE}")),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn vec_s(xs: &[&str]) -> Vec<String> {
        xs.iter().map(|s| (*s).to_owned()).collect()
    }

    #[test]
    fn subcommand_dispatches_wcag_contrast_and_version() {
        let out = run_cli(&vec_s(&["wcag-contrast", "#777", "#fff"])).unwrap();
        assert_eq!(
            out,
            "4.5:1 (AA normal: FAIL, AA large: PASS, AA UI: PASS, AAA normal: FAIL, AAA large: FAIL)"
        );
        let js = run_cli(&vec_s(&["wcag-contrast", "#777", "#fff", "--json"])).unwrap();
        assert!(js.contains("\"ratio\":4.4781") && js.contains("\"aa_normal\":false"));
        let help = run_cli(&vec_s(&["--help"])).unwrap();
        assert!(help.contains("wcag-contrast") && help.contains("publish-safety-check"));
        assert!(run_cli(&vec_s(&["--version"]))
            .unwrap()
            .contains("coco-core"));
        let psc = run_cli_output(&vec_s(&[
            "publish-safety-check",
            "--no-default-blocklist",
            "--text",
            "Clean release notes.",
        ]));
        assert_eq!(psc, CliOutput::ok("0 hits. Nothing was changed.\n".into()));
        assert!(run_cli(&[]).is_err());
        assert!(run_cli(&vec_s(&["nope"])).is_err());
    }
}
