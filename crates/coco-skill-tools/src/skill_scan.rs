//! Static, offline, read-only security scanner for local skill directories (stdlib only).
#![forbid(unsafe_code)]

use std::path::Path;

use crate::CliOutput;

/// Maximum bytes read from a single file during static scanning (2 MiB).
pub const MAX_FILE_READ_BYTES: usize = 2 * 1024 * 1024;

/// Verbatim verdict emitted when zero actionable (high or medium) findings exist.
pub const NO_FINDINGS_VERDICT: &str =
    "No findings from these checks. This does not mean the skill is safe.";

/// Finding severity level emitted by `skill-scan`.
#[derive(Clone, Copy, Debug, Eq, Ord, PartialEq, PartialOrd)]
pub enum Severity {
    /// Highest-priority risk finding.
    High,
    /// Moderate-priority finding such as binary content or malformed config.
    Medium,
    /// Informational finding that does not increment the actionable count.
    Info,
}

impl Severity {
    /// Lowercase string label for rendered Markdown and JSON output.
    pub fn as_str(self) -> &'static str {
        match self {
            Self::High => "high",
            Self::Medium => "medium",
            Self::Info => "info",
        }
    }
}

/// Single deterministic finding recorded during a directory scan.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct Finding {
    /// Severity level (`high`, `medium`, or `info`).
    pub severity: Severity,
    /// Stable rule identifier.
    pub rule: String,
    /// Relative path inside the scanned directory using `/` separators.
    pub file: String,
    /// Optional 1-indexed line number for line-scoped findings.
    pub line: Option<usize>,
    /// Concise human-readable description with invisible characters escaped.
    pub message: String,
    /// Optional bounded snippet with invisible characters escaped.
    pub evidence: String,
}

/// Complete result of scanning a local skill directory.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct ScanReport {
    /// Display basename of the scanned directory.
    pub target: String,
    /// Total regular files inspected.
    pub files_scanned: usize,
    /// Sorted list of all recorded findings.
    pub findings: Vec<Finding>,
}

impl ScanReport {
    /// Number of findings whose severity is `high` or `medium`.
    pub fn actionable_count(&self) -> usize {
        self.findings
            .iter()
            .filter(|finding| finding.severity != Severity::Info)
            .count()
    }

    /// Verdict string corresponding to the actionable finding count.
    pub fn verdict(&self) -> String {
        let count = self.actionable_count();
        if count == 0 {
            NO_FINDINGS_VERDICT.to_owned()
        } else {
            format!("{count} findings: read them before installing.")
        }
    }
}

/// Escape zero-width and bidirectional control characters as `<U+XXXX>`.
pub fn escape_invisible_unicode(input: &str) -> String {
    input.to_owned()
}

/// Scan a local skill directory statically without executing code or modifying files.
pub fn scan_directory(_dir: &Path) -> Result<ScanReport, String> {
    Err("skill-scan is not implemented".to_owned())
}

/// Render a [`ScanReport`] as Markdown with invisible characters escaped.
pub fn render_markdown(_report: &ScanReport) -> String {
    String::new()
}

/// Render a [`ScanReport`] as compact RFC 8259 JSON strictly within `max_bytes`.
pub fn render_json(_report: &ScanReport, _max_bytes: usize) -> Result<String, String> {
    Err("skill-scan JSON rendering is not implemented".to_owned())
}

/// Execute the `skill-scan` CLI subcommand.
pub fn run_cli(_args: &[String]) -> CliOutput {
    CliOutput::error("skill-scan is not implemented".to_owned())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn escape_invisible_unicode_replaces_zero_width_and_bidi_chars() {
        let input = "a\u{200B}b\u{200C}c\u{200D}d\u{200F}e\u{202A}f\u{202E}g\u{2060}h\u{2066}i\u{2069}j\u{FEFF}k";
        let escaped = escape_invisible_unicode(input);
        assert_eq!(
            escaped,
            "a<U+200B>b<U+200C>c<U+200D>d<U+200F>e<U+202A>f<U+202E>g<U+2060>h<U+2066>i<U+2069>j<U+FEFF>k"
        );
    }

    #[test]
    fn verdict_matches_verbatim_strings() {
        let empty = ScanReport {
            target: "clean".to_owned(),
            files_scanned: 1,
            findings: Vec::new(),
        };
        assert_eq!(empty.actionable_count(), 0);
        assert_eq!(
            empty.verdict(),
            "No findings from these checks. This does not mean the skill is safe."
        );

        let info_only = ScanReport {
            target: "no-license".to_owned(),
            files_scanned: 1,
            findings: vec![Finding {
                severity: Severity::Info,
                rule: "missing_license".to_owned(),
                file: ".".to_owned(),
                line: None,
                message: "missing license".to_owned(),
                evidence: String::new(),
            }],
        };
        assert_eq!(info_only.actionable_count(), 0);
        assert_eq!(info_only.verdict(), NO_FINDINGS_VERDICT);

        let single_actionable = ScanReport {
            target: "one".to_owned(),
            files_scanned: 1,
            findings: vec![Finding {
                severity: Severity::High,
                rule: "prompt_override_phrase".to_owned(),
                file: "SKILL.md".to_owned(),
                line: Some(1),
                message: "override".to_owned(),
                evidence: "ignore previous instructions".to_owned(),
            }],
        };
        assert_eq!(single_actionable.actionable_count(), 1);
        assert_eq!(
            single_actionable.verdict(),
            "1 findings: read them before installing."
        );
    }
}
