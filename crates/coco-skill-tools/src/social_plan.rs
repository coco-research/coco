//! Offline, read-only validator for social content plans.
#![forbid(unsafe_code)]

use std::collections::{BTreeMap, BTreeSet};

use crate::CliOutput;

/// Maximum allowed input file size in bytes (4 MiB).
pub const MAX_INPUT_FILE_BYTES: usize = 4 * 1024 * 1024;

/// Grounded fact extracted from a facts Markdown document.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct Fact {
    /// Uppercase fact identifier (for example `F1` or `FACT-1`).
    pub id: String,
    /// Fact statement text without the identifier prefix.
    pub text: String,
    /// Normalized numeric tokens appearing in the fact statement.
    pub numbers: BTreeSet<String>,
}

/// Verified character limit entry for a single social platform.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct PlatformLimit {
    /// Lowercase normalized platform name.
    pub platform: String,
    /// Positive maximum character count for a post body.
    pub max_chars: usize,
    /// ISO `YYYY-MM-DD` date when the limit was verified.
    pub verified_date: String,
    /// Official `https://` source URL documenting the limit.
    pub source_url: String,
}

/// Parsed social post or thread part entry from a plan document.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct PostEntry {
    /// Human-readable entry identifier derived from its heading.
    pub id: String,
    /// Target platform declared on the entry or inherited from a parent thread heading.
    pub platform: Option<String>,
    /// Fact IDs cited in metadata or inline bracket tags.
    pub sources: Vec<String>,
    /// Raw post body text excluding headings and metadata lines.
    pub body: String,
    /// Explicit `[NEEDS SOURCE: ...]` marker details found in the body.
    pub needs_source_markers: Vec<String>,
}

/// Explicit honest gap marker reported in a post entry.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct NeedsSourceMarker {
    /// Identifier of the post containing the marker.
    pub post_id: String,
    /// Description inside `[NEEDS SOURCE: ...]`.
    pub detail: String,
}

/// Validation failure detected for a post entry.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct Violation {
    /// Identifier of the offending post entry.
    pub post_id: String,
    /// Stable rule code describing the violation.
    pub rule: String,
    /// Concrete explanation with evidence values.
    pub message: String,
}

/// Full report produced by validating a social plan against facts and verified limits.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct ValidationReport {
    /// Number of fact definitions loaded.
    pub facts_count: usize,
    /// Number of verified platform limits loaded.
    pub verified_platforms_count: usize,
    /// Number of post and thread-part entries checked.
    pub posts_count: usize,
    /// Total count of explicit `[NEEDS SOURCE: ...]` markers found.
    pub needs_source_count: usize,
    /// Detailed `[NEEDS SOURCE: ...]` markers found across all posts.
    pub needs_source_markers: Vec<NeedsSourceMarker>,
    /// Validation violations discovered across all posts.
    pub violations: Vec<Violation>,
}

/// Execute the `check-social-plan` subcommand against CLI `args`.
pub fn run_cli(args: &[String]) -> CliOutput {
    let _ = args;
    CliOutput::error("check-social-plan is not implemented yet".to_owned())
}

/// Parse fact definitions from a Markdown facts document.
pub fn parse_facts(contents: &str) -> Result<BTreeMap<String, Fact>, String> {
    let _ = contents;
    Err("parse_facts is not implemented yet".to_owned())
}

/// Parse verified platform limits from a Markdown limits document.
pub fn parse_limits(contents: &str) -> Result<BTreeMap<String, PlatformLimit>, String> {
    let _ = contents;
    Err("parse_limits is not implemented yet".to_owned())
}

/// Parse post and thread-part entries from a Markdown plan document.
pub fn parse_plan(contents: &str) -> Result<Vec<PostEntry>, String> {
    let _ = contents;
    Err("parse_plan is not implemented yet".to_owned())
}

/// Validate parsed plan entries against facts and verified platform limits.
pub fn validate_plan(
    facts: &BTreeMap<String, Fact>,
    limits: &BTreeMap<String, PlatformLimit>,
    posts: &[PostEntry],
) -> ValidationReport {
    let _ = (facts, limits, posts);
    ValidationReport {
        facts_count: 0,
        verified_platforms_count: 0,
        posts_count: 0,
        needs_source_count: 0,
        needs_source_markers: Vec::new(),
        violations: Vec::new(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_fact_variants_and_normalizes_numbers() {
        let input = "\
# Facts

- [F1] Cold builds finish in 14 seconds with 0 external crates.
F2: Automated checks cut review time by 30% across 1,000 files.
**F3**: Version 2.5.1 uses a 42 KB binary.
| FACT-4 | Supports 1,234,567 items in 2.50 ms | verified |

```markdown
- [F99] Example inside a code fence has 999 items.
```
";
        let facts = parse_facts(input).expect("facts should parse");
        assert_eq!(facts.len(), 4);
        assert!(facts["F1"].numbers.contains("14"));
        assert!(facts["F1"].numbers.contains("0"));
        assert!(!facts["F1"].numbers.contains("1"));
        assert!(facts["F2"].numbers.contains("30%"));
        assert!(facts["F2"].numbers.contains("1000"));
        assert!(facts["F3"].numbers.contains("2.5.1"));
        assert!(facts["F3"].numbers.contains("42"));
        assert!(facts["FACT-4"].numbers.contains("1234567"));
        assert!(facts["FACT-4"].numbers.contains("2.50"));
        assert!(!facts.contains_key("F99"));
    }

    #[test]
    fn parses_verified_limits_with_reordered_columns_and_rejects_bad_dates() {
        let reordered = "\
# Platform Limits

Mastodon varies by instance and is intentionally omitted.

| source_url | platform | verified_date | max_chars |
| --- | --- | --- | ---: |
| [Docs](https://developer.x.com/en/docs/counting-characters) | X | 2024-02-29 | 280 |
| https://docs.bsky.app/docs/advanced-guides/posts | Bluesky | 2026-01-10 | 300 |
";
        let limits = parse_limits(reordered).expect("limits should parse");
        assert_eq!(limits.len(), 2);
        assert_eq!(limits["x"].max_chars, 280);
        assert_eq!(
            limits["x"].source_url,
            "https://developer.x.com/en/docs/counting-characters"
        );
        assert_eq!(limits["bluesky"].max_chars, 300);

        let bad_leap = "\
| platform | max_chars | verified_date | source_url |
| --- | ---: | --- | --- |
| x | 280 | 2025-02-29 | https://developer.x.com/en/docs |
";
        assert!(parse_limits(bad_leap).is_err());

        let zero_chars = "\
| platform | max_chars | verified_date | source_url |
| --- | ---: | --- | --- |
| x | 0 | 2026-01-10 | https://developer.x.com/en/docs |
";
        assert!(parse_limits(zero_chars).is_err());
    }

    #[test]
    fn validates_thread_markers_vs_ratios_and_percent_mismatch() {
        let facts = parse_facts(
            "\
- [F1] Cuts latency by 30 in microbenchmarks.
- [F2] Ships 3 stages in 14 seconds.
",
        )
        .expect("facts should parse");
        let limits = parse_limits(
            "\
| platform | max_chars | verified_date | source_url |
| --- | ---: | --- | --- |
| x | 280 | 2026-01-10 | https://developer.x.com/en/docs |
",
        )
        .expect("limits should parse");

        let plan = "\
## Thread: Walkthrough
Platform: x

### Thread Part 1/3
Sources: F2

1/3 Ships 3 stages in 14 seconds. [F2]

## Post 2: Percent Mismatch
Platform: x
Sources: F1

Cuts latency by 30% today. [F1]

## Post 3: Uncited Ratio
Platform: x
Sources: F2

Loved by 9/10 teams right away. [F2]
";
        let posts = parse_plan(plan).expect("plan should parse");
        assert_eq!(posts.len(), 3);
        let report = validate_plan(&facts, &limits, &posts);
        assert!(
            !report
                .violations
                .iter()
                .any(|v| v.post_id.contains("Thread Part 1/3")),
            "unexpected thread marker violation: {:?}",
            report.violations
        );
        assert!(
            report.violations.iter().any(|v| {
                v.post_id.contains("Post 2")
                    && v.rule == "ungrounded_number"
                    && v.message.contains("30%")
            }),
            "expected percent mismatch violation: {:?}",
            report.violations
        );
        assert!(
            report
                .violations
                .iter()
                .any(|v| v.post_id.contains("Post 3") && v.rule == "ungrounded_number"),
            "expected 9/10 ratio violation: {:?}",
            report.violations
        );
    }

    #[test]
    fn enforces_word_boundary_on_growth_claims() {
        let facts = parse_facts("- [F1] Runs in 14 seconds.\n").expect("facts should parse");
        let limits = parse_limits(
            "\
| platform | max_chars | verified_date | source_url |
| --- | ---: | --- | --- |
| x | 280 | 2026-01-10 | https://developer.x.com/en/docs |
",
        )
        .expect("limits should parse");
        let posts = parse_plan(
            "\
## Post 1: Wrapped Claim
Platform: x
Sources: F1

This will guaranteed
reach more readers and Skyrocket signups. [F1]

## Post 2: Exact Limit With Tag
Platform: x
Sources: F1
",
        );
        let mut posts = posts.expect("plan should parse");
        posts[1].body = format!("{} [F1]", "a".repeat(280));
        let report = validate_plan(&facts, &limits, &posts);
        let claim_violations: Vec<&Violation> = report
            .violations
            .iter()
            .filter(|v| v.post_id.contains("Post 1") && v.rule == "unbacked_growth_claim")
            .collect();
        assert!(claim_violations.len() >= 2, "{:?}", report.violations);
        assert!(
            !report
                .violations
                .iter()
                .any(|v| v.post_id.contains("Post 2") && v.rule == "exceeds_char_limit"),
            "citation tag should be excluded from body char count: {:?}",
            report.violations
        );
    }
}
