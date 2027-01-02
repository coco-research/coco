//! Native Rust helper subcommands for Coco skills (`wcag-contrast`, `run-budget`, etc.).
#![forbid(unsafe_code)]

pub mod publish_safety_check;
pub mod run_budget;
pub mod wcag_contrast;

const USAGE: &str = "usage: coco-skill-tools <subcommand> [args...]\n\n\
subcommands:\n  wcag-contrast <fg> <bg> [--json]\n  run-budget [--project-root <dir>]\n\n\
options:\n  -h, --help     Show help\n  -V, --version  Show version";

/// Structured CLI output carrying exit code, stdout, and stderr.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct CliOutput {
    pub exit_code: u8,
    pub stdout: String,
    pub stderr: String,
}

/// Dispatch CLI arguments and bounded stdin bytes to the requested subcommand.
pub fn dispatch(args: &[String], stdin: &[u8]) -> CliOutput {
    let mk = |exit_code, stdout, stderr| CliOutput {
        exit_code,
        stdout,
        stderr,
    };
    let err = |m: String| mk(2, String::new(), format!("error: {m}\n"));
    let Some((first, rest)) = args.split_first() else {
        return err(USAGE.into());
    };
    let ver = format!(
        "coco-skill-tools {} ({} {})\n",
        env!("CARGO_PKG_VERSION"),
        coco_core::CRATE_NAME,
        coco_core::VERSION
    );
    match first.as_str() {
        "-h" | "--help" => mk(0, format!("{USAGE}\n"), String::new()),
        "-V" | "--version" => mk(0, ver, String::new()),
        "wcag-contrast" => wcag_contrast::run_cli(rest)
            .map_or_else(err, |s| mk(0, format!("{s}\n"), String::new())),
        "run-budget" => run_budget::run_cli(rest, stdin),
        o => err(format!("unknown subcommand: {o}\n{USAGE}")),
    }
}

/// Dispatch CLI arguments for non-stdin subcommands (`R0a` compatibility).
pub fn run_cli(args: &[String]) -> Result<String, String> {
    let out = dispatch(args, &[]);
    if out.exit_code == 0 {
        Ok(out.stdout.trim_end_matches('\n').to_owned())
    } else {
        let msg = out.stderr.trim_end_matches('\n');
        Err(msg.strip_prefix("error: ").unwrap_or(msg).to_owned())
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
        assert!(run_cli(&vec_s(&["--help"]))
            .unwrap()
            .contains("wcag-contrast"));
        assert!(run_cli(&vec_s(&["--version"]))
            .unwrap()
            .contains("coco-core"));
        assert!(run_cli(&[]).is_err());
        assert!(run_cli(&vec_s(&["nope"])).is_err());
    }
}
