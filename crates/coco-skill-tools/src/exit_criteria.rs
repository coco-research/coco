//! Read-only linter for agent exit criteria in Markdown definitions (stdlib only).
#![forbid(unsafe_code)]

use std::path::Path;

use crate::CliOutput;

/// Minimum number of binary checkable criteria required for a passing definition.
pub const MIN_CHECKABLE_CRITERIA: usize = 3;

/// Exact prompt emitted when an agent definition is blank or generic boilerplate.
pub const NEEDS_INPUT_PROMPT: &str = "[NEEDS INPUT: what is this agent's task?]";

/// Lint outcome for a single Markdown agent definition.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct FileReport {
    /// Display path of the inspected Markdown file.
    pub path: String,
    /// `"PASS"` or `"FAIL"`.
    pub status: &'static str,
    /// Whether a `"Done when"` section was detected.
    pub has_done_when: bool,
    /// Whether the file was blank or matched generic boilerplate.
    pub needs_input: bool,
    /// Prompt or note associated with the outcome.
    pub message: String,
    /// Total list items collected from `"Done when"` sections.
    pub criteria_count: usize,
    /// Number of `"Done when"` items that are concrete and free of vague terms.
    pub checkable_count: usize,
    /// Total vague term occurrences found across `"Done when"` items.
    pub vague_count: usize,
    /// Sorted unique vague terms detected in `"Done when"` items.
    pub vague_terms: Vec<String>,
    /// Failure reasons when `status` is `"FAIL"`.
    pub reasons: Vec<String>,
}

/// Aggregated lint outcome across one file or a directory tree.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct LintReport {
    /// `true` only when every linted file passed.
    pub passed: bool,
    /// Total number of Markdown files linted.
    pub total_files: usize,
    /// Number of files with status `"PASS"`.
    pub passed_files: usize,
    /// Number of files with status `"FAIL"`.
    pub failed_files: usize,
    /// `true` when JSON output dropped trailing entries to honor the size cap.
    pub truncated: bool,
    /// Per-file reports sorted deterministically by relative path.
    pub files: Vec<FileReport>,
}

/// Execute the `lint-exit-criteria` subcommand against CLI `args`.
pub fn run_cli(_args: &[String]) -> CliOutput {
    CliOutput::error("lint-exit-criteria is not yet implemented".to_owned())
}

/// Lint the raw Markdown text of one agent definition without filesystem I/O.
pub fn lint_markdown(path: String, _content: &str) -> FileReport {
    FileReport {
        path,
        status: "FAIL",
        has_done_when: false,
        needs_input: false,
        message: String::new(),
        criteria_count: 0,
        checkable_count: 0,
        vague_count: 0,
        vague_terms: Vec::new(),
        reasons: vec!["not yet implemented".to_owned()],
    }
}

/// Lint a single Markdown file or directory tree strictly read-only.
pub fn lint_path(_target: &Path) -> Result<LintReport, String> {
    Err("lint-exit-criteria is not yet implemented".to_owned())
}

fn encode_report_json_with_limit(
    _report: &LintReport,
    _max_bytes: usize,
) -> Result<String, String> {
    Err("lint-exit-criteria is not yet implemented".to_owned())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn word_boundaries_distinguish_substrings_and_hyphenated_phrases() {
        let content = "\
# Release helper
Verify release artifacts before tagging.

## Done when
- goodbye message is logged to docs/release.md
- appropriateness check outputs 0 errors
- `cargo test` exits 0 with 0 failures
";
        let report = lint_markdown("release.md".to_owned(), content);
        assert_eq!(report.status, "PASS", "report: {report:?}");
        assert_eq!(report.vague_count, 0);
        assert!(report.vague_terms.is_empty());
        assert_eq!(report.checkable_count, 3);

        let hyphen_content = "\
# Docs reviewer
Review docs changes.

## Done when
- summary is high-quality
- notes are high quality
- `cargo test` exits 0
";
        let hyphen_report = lint_markdown("docs.md".to_owned(), hyphen_content);
        assert_eq!(hyphen_report.status, "FAIL");
        assert_eq!(hyphen_report.vague_count, 2);
        assert!(hyphen_report
            .vague_terms
            .contains(&"high-quality".to_owned()));
        assert!(hyphen_report
            .vague_terms
            .contains(&"high quality".to_owned()));
        assert_eq!(hyphen_report.checkable_count, 1);
    }

    #[test]
    fn detects_all_forbidden_vague_terms_and_counts_repeats() {
        let content = "\
# Audit agent
Inspect repository outputs.

## Done when
- Output is good and good
- Solution is robust, appropriate, thorough, and comprehensive
- Report is high quality and high-quality
";
        let report = lint_markdown("audit.md".to_owned(), content);
        assert_eq!(report.status, "FAIL");
        assert_eq!(report.vague_count, 8);
        assert_eq!(report.checkable_count, 0);
        assert_eq!(
            report.vague_terms,
            vec![
                "appropriate",
                "comprehensive",
                "good",
                "high quality",
                "high-quality",
                "robust",
                "thorough",
            ]
        );
    }

    #[test]
    fn supports_bold_label_and_numbered_checklist_items() {
        let content = "\
# Check agent
Check service health.

**Done when:**
1. `curl -sf http://localhost/health` exits 0
2) response is written to out/health.json
- [x] latency is <= 200ms
Not done if:
- any check times out
";
        let report = lint_markdown("health.md".to_owned(), content);
        assert_eq!(report.status, "PASS", "report: {report:?}");
        assert!(report.has_done_when);
        assert_eq!(report.criteria_count, 3);
        assert_eq!(report.checkable_count, 3);
        assert_eq!(report.vague_count, 0);
    }

    #[test]
    fn strips_yaml_frontmatter_for_valid_and_generic_agents() {
        let valid = "\
---
name: migration-auditor
description: Check SQL migrations
---
Audit SQL migrations under db/migrations/.

Done when:
- `sqlcheck db/migrations` exits 0
- summary written to report.md
- 0 syntax errors reported
";
        let valid_report = lint_markdown("valid.md".to_owned(), valid);
        assert_eq!(valid_report.status, "PASS", "report: {valid_report:?}");
        assert!(!valid_report.needs_input);
        assert_eq!(valid_report.checkable_count, 3);

        let generic = "\
---
name: helper
---
You are a helpful assistant.
";
        let generic_report = lint_markdown("generic.md".to_owned(), generic);
        assert_eq!(generic_report.status, "FAIL");
        assert!(generic_report.needs_input);
        assert_eq!(generic_report.message, NEEDS_INPUT_PROMPT);
        assert_eq!(generic_report.criteria_count, 0);
        assert_eq!(generic_report.checkable_count, 0);
        assert_eq!(generic_report.vague_count, 0);
    }

    #[test]
    fn requires_at_least_three_binary_checkable_items() {
        let two_items = "\
# Small agent
Check build status.

## Done when
- `cargo check` exits 0
- report written to build.log
";
        let report = lint_markdown("two.md".to_owned(), two_items);
        assert_eq!(report.status, "FAIL");
        assert!(report.has_done_when);
        assert_eq!(report.criteria_count, 2);
        assert_eq!(report.checkable_count, 2);
        assert_eq!(report.vague_count, 0);
    }

    #[test]
    fn ignores_headings_inside_fenced_code_blocks() {
        let content = "\
# Example agent
Validate markdown templates.

## Example
```markdown
## Done when
- `cargo test` exits 0
- writes report.md
- 0 warnings
```
";
        let report = lint_markdown("fenced.md".to_owned(), content);
        assert_eq!(report.status, "FAIL");
        assert!(!report.has_done_when);
        assert!(report
            .reasons
            .iter()
            .any(|reason| reason.contains("Done when")));
    }

    #[test]
    fn treats_empty_and_whitespace_only_files_as_needs_input() {
        for raw in ["", "   \n\t\n", "---\nname: blank\n---\n   \n"] {
            let report = lint_markdown("blank.md".to_owned(), raw);
            assert_eq!(report.status, "FAIL");
            assert!(report.needs_input);
            assert_eq!(report.message, NEEDS_INPUT_PROMPT);
            assert_eq!(report.criteria_count, 0);
            assert_eq!(report.checkable_count, 0);
            assert_eq!(report.vague_count, 0);
        }
    }

    #[test]
    fn recognizes_concrete_path_numeric_and_outcome_checks_without_false_positives() {
        let content = "\
# Concrete agent
Check formatting rules.

## Done when
- Code is clean
- Choices are clear and/or simple
- returns exit 0 on valid input
- writes output.json
- 100% of fixtures verified
";
        let report = lint_markdown("concrete.md".to_owned(), content);
        assert_eq!(report.status, "PASS", "report: {report:?}");
        assert_eq!(report.criteria_count, 5);
        assert_eq!(report.checkable_count, 3);
        assert_eq!(report.vague_count, 0);
    }

    #[test]
    fn detects_generic_boilerplate_variants_and_not_concrete_tasks() {
        for generic in [
            "You are a helpful assistant.\n",
            "You are an AI assistant.\n",
            "Be helpful.\n",
            "Help the user.\n",
            "# Helper\n\nYou are a helpful assistant.\n",
        ] {
            let report = lint_markdown("generic.md".to_owned(), generic);
            assert_eq!(report.status, "FAIL", "input: {generic:?}");
            assert!(report.needs_input, "input: {generic:?}");
            assert_eq!(report.message, NEEDS_INPUT_PROMPT);
            assert_eq!(report.criteria_count, 0);
            assert_eq!(report.checkable_count, 0);
            assert_eq!(report.vague_count, 0);
        }

        let concrete = lint_markdown(
            "task.md".to_owned(),
            "Audit SQL migrations in db/migrations/.\n",
        );
        assert_eq!(concrete.status, "FAIL");
        assert!(!concrete.needs_input);
        assert!(!concrete.has_done_when);
    }

    #[test]
    fn json_serialization_truncates_cleanly_at_byte_limit() {
        let report = LintReport {
            passed: false,
            total_files: 3,
            passed_files: 1,
            failed_files: 2,
            truncated: false,
            files: vec![
                lint_markdown("a.md".to_owned(), "You are a helpful assistant."),
                lint_markdown("b.md".to_owned(), "You are a helpful assistant."),
                lint_markdown("c.md".to_owned(), "You are a helpful assistant."),
            ],
        };
        let encoded =
            encode_report_json_with_limit(&report, 260).expect("should fit with truncation");
        assert!(encoded.len() <= 260, "len was {}", encoded.len());
        let parsed = coco_core::json::parse_json(encoded.as_bytes(), 260)
            .expect("truncated JSON must still parse strictly");
        let root = parsed.as_object().expect("root must be object");
        assert_eq!(root["truncated"].as_bool(), Some(true));
        assert_eq!(root["total_files"].as_u64(), Some(3));
        assert!(root["files"].as_array().unwrap().len() < 3);
    }
}
