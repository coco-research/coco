//! Native Rust helper subcommands for Coco skills (`wcag-contrast`, `publish-safety-check`).
#![forbid(unsafe_code)]

pub mod publish_safety_check;
pub mod wcag_contrast;

const USAGE: &str = "usage: coco-skill-tools <subcommand> [args...]\n\nsubcommands:\n  wcag-contrast <fg> <bg> [--json]\n  publish-safety-check [file|-] [--text <text>] [--blocklist <path>] [--no-default-blocklist] [--redacted]";

/// Exit status and captured standard streams for a CLI subcommand invocation.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct CliOutcome {
    /// Process exit code (`0` clean/ok, `1` findings reported, `2` error).
    pub code: u8,
    /// Captured standard output text.
    pub stdout: String,
    /// Captured standard error text.
    pub stderr: String,
}

impl CliOutcome {
    /// Construct a [`CliOutcome`] from an exit code and stream strings.
    pub fn new(code: u8, stdout: impl Into<String>, stderr: impl Into<String>) -> Self {
        Self {
            code,
            stdout: stdout.into(),
            stderr: stderr.into(),
        }
    }
}

/// Dispatch CLI arguments and return exact exit code (`0`, `1`, or `2`) and streams.
pub fn run_cli_outcome(args: &[String]) -> CliOutcome {
    if let Some((_, rest)) = args
        .split_first()
        .filter(|(f, _)| f.as_str() == "publish-safety-check")
    {
        return publish_safety_check::cli::run_cli(rest);
    }
    match run_cli(args) {
        Ok(out) => CliOutcome::new(0, format!("{out}\n"), ""),
        Err(err) => CliOutcome::new(2, "", format!("error: {err}\n")),
    }
}

/// Dispatch CLI arguments to the requested skill helper subcommand.
///
/// For distinct finding exit codes (`0` clean, `1` findings, `2` error), use [`run_cli_outcome`].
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
            if out.code == 0 {
                Ok(out.stdout.trim_end_matches('\n').to_owned())
            } else if out.code == 1 {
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
        let psc = run_cli_outcome(&vec_s(&[
            "publish-safety-check",
            "--no-default-blocklist",
            "--text",
            "Clean release notes.",
        ]));
        assert_eq!(
            psc,
            CliOutcome::new(0, "0 hits. Nothing was changed.\n", "")
        );
        assert!(run_cli(&[]).is_err());
        assert!(run_cli(&vec_s(&["nope"])).is_err());
    }
}
