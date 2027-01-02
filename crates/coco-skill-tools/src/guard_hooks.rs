//! Fail-closed `guard-config` and `guard-destructive` PreToolUse hooks (stdlib only).
#![forbid(unsafe_code)]

use crate::CliOutput;

/// Which guard policy to enforce.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum GuardMode {
    /// Block modifications to configured `protected_paths`.
    Config,
    /// Block destructive shell commands and configured `production_markers`.
    Destructive,
}

/// Normalized relative path entry from `protected_paths` in `.coco/guard.json`.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct ProtectedPath {
    /// Normalized forward-slash relative path without leading `./` or trailing `/`.
    pub normalized: String,
    /// True when the configured entry ended with `/` and must match as a directory prefix.
    pub dir_prefix: bool,
}

/// Parsed configuration loaded from `.coco/guard.json`.
#[derive(Clone, Debug, Default, Eq, PartialEq)]
pub struct GuardConfig {
    /// Relative paths protected from edits and mutating shell commands by `guard-config`.
    pub protected_paths: Vec<ProtectedPath>,
    /// Case-insensitive substrings blocked in shell commands by `guard-destructive`.
    pub production_markers: Vec<String>,
}

/// Return whether the CLI entry point should read bounded stdin bytes for `args`.
pub fn should_read_stdin(_args: &[String]) -> bool {
    false
}

/// Execute the `guard-config` subcommand against `args` and raw PreToolUse `stdin`.
pub fn run_config_cli(args: &[String], stdin: &[u8]) -> CliOutput {
    run_cli(GuardMode::Config, args, stdin)
}

/// Execute the `guard-destructive` subcommand against `args` and raw PreToolUse `stdin`.
pub fn run_destructive_cli(args: &[String], stdin: &[u8]) -> CliOutput {
    run_cli(GuardMode::Destructive, args, stdin)
}

/// Execute the selected guard subcommand against `args` and raw PreToolUse `stdin`.
pub fn run_cli(_mode: GuardMode, _args: &[String], _stdin: &[u8]) -> CliOutput {
    CliOutput::silent_ok()
}

/// Return whether `raw_value` of `COCO_GUARD_ALLOW` explicitly bypasses `mode`.
pub fn is_bypass_value(_mode: GuardMode, _raw_value: &str) -> bool {
    false
}

/// Parse and validate `.coco/guard.json` bytes into a [`GuardConfig`].
pub fn parse_guard_config(_bytes: &[u8]) -> Result<GuardConfig, String> {
    Err("not implemented".to_owned())
}

/// Escape terminal control characters and invisible, bidi, or tag Unicode as `<U+XXXX>`.
pub fn escape_stderr_text(text: &str) -> String {
    text.to_owned()
}

/// Strip invisible, bidi, and tag Unicode characters and join backslash line continuations.
pub fn normalize_command(raw: &str) -> String {
    raw.to_owned()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn bypass_values_are_scoped_and_case_insensitive() {
        assert!(is_bypass_value(GuardMode::Config, "config"));
        assert!(is_bypass_value(GuardMode::Config, "  CONFIG "));
        assert!(is_bypass_value(GuardMode::Config, "All"));
        assert!(!is_bypass_value(GuardMode::Config, "destructive"));
        assert!(!is_bypass_value(GuardMode::Config, ""));
        assert!(is_bypass_value(GuardMode::Destructive, "destructive"));
        assert!(is_bypass_value(GuardMode::Destructive, "all"));
        assert!(!is_bypass_value(GuardMode::Destructive, "config"));
        assert!(!is_bypass_value(GuardMode::Destructive, "config,all"));
    }

    #[test]
    fn stderr_escaping_replaces_control_and_invisible_unicode() {
        let raw = "a\u{0000}\u{001b}[31m\u{007f}\u{0085}\u{009f}\u{00ad}\u{061c}\u{180e}\u{200b}\u{200f}\u{202a}\u{202e}\u{2060}\u{2069}\u{3164}\u{feff}\u{e0001}\u{e0100}z";
        let escaped = escape_stderr_text(raw);
        assert_eq!(
            escaped,
            "a<U+0000><U+001B>[31m<U+007F><U+0085><U+009F><U+00AD><U+061C><U+180E><U+200B><U+200F><U+202A><U+202E><U+2060><U+2069><U+3164><U+FEFF><U+E0001><U+E0100>z"
        );
    }

    #[test]
    fn normalize_command_strips_hidden_chars_and_joins_line_continuations() {
        assert_eq!(normalize_command("s\u{200b}ed -i"), "sed -i");
        assert_eq!(
            normalize_command("git \\\n reset --hard"),
            "git  reset --hard"
        );
        assert_eq!(
            normalize_command("git \\\r\n push -\u{2060}f"),
            "git  push -f"
        );
        assert_eq!(normalize_command("\u{feff}\u{e0041}rm -rf /"), "rm -rf /");
    }

    #[test]
    fn parse_guard_config_validates_keys_and_entries() {
        let defaults = parse_guard_config(b"{}").unwrap();
        assert!(defaults.protected_paths.is_empty());
        assert!(defaults.production_markers.is_empty());

        let parsed = parse_guard_config(
            br#"{"protected_paths":["./.eslintrc.json",".github/workflows/"],"production_markers":["prod-cluster"]}"#,
        )
        .unwrap();
        assert_eq!(
            parsed.protected_paths,
            vec![
                ProtectedPath {
                    normalized: ".eslintrc.json".to_owned(),
                    dir_prefix: false,
                },
                ProtectedPath {
                    normalized: ".github/workflows".to_owned(),
                    dir_prefix: true,
                },
            ]
        );
        assert_eq!(parsed.production_markers, vec!["prod-cluster".to_owned()]);

        for invalid in [
            &b"[]"[..],
            br#"{"protected_path":["a"]}"#,
            br#"{"protected_paths":"a"}"#,
            br#"{"protected_paths":[""]}"#,
            br#"{"protected_paths":["../secret"]}"#,
            br#"{"protected_paths":["a/../b"]}"#,
            br#"{"protected_paths":["/etc/passwd"]}"#,
            br#"{"protected_paths":[123]}"#,
            br#"{"production_markers":[""]}"#,
            br#"{"production_markers":["\u200b"]}"#,
            br#"{"production_markers":[42]}"#,
        ] {
            assert!(
                parse_guard_config(invalid).is_err(),
                "expected config to fail: {}",
                String::from_utf8_lossy(invalid)
            );
        }
    }
}
