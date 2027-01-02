//! Native Rust helper subcommands for Coco skills (`wcag-contrast`, etc.).
#![forbid(unsafe_code)]

pub mod pr_split;
pub mod publish_safety_check;
pub mod review_pin;
pub mod wcag_contrast;

const USAGE: &str = "usage: coco-skill-tools <subcommand> [args...]\n\nsubcommands:\n  wcag-contrast <fg> <bg> [--json]";

/// Dispatch CLI arguments to the requested skill helper subcommand.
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
