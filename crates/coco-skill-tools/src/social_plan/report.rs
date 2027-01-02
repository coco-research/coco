//! Markdown/JSON reporting and CLI entry point for `coco-skill-tools check-social-plan`.
#![forbid(unsafe_code)]

use std::fmt::Write as _;
use std::path::PathBuf;
use std::time::{SystemTime, UNIX_EPOCH};

use coco_core::json::{JsonNumber, JsonValue, MAX_CLI_JSON_BYTES};

use crate::CliOutput;

use super::checks::{verify_social_plan, PlanStatus, ValidationReport};
use super::parse::{
    escape_display_text, parse_fact_sheet, parse_platform_limits, read_bounded_utf8_file,
    CalendarDate,
};
use super::plan_parse::parse_social_plan;

/// Reserve one byte for the trailing newline emitted by `main.rs`.
const MAX_JSON_OUTPUT_BYTES: usize = MAX_CLI_JSON_BYTES - 1;

const USAGE: &str = "usage: coco-skill-tools check-social-plan --facts <facts.md> --plan <plan.md> --limits <platform-limits.md> [--json] [--as-of YYYY-MM-DD]";

const REVIEW_NOTE_CAVEAT: &str =
    "The human-review word list will never be complete; a person must still read every post.";

const HELP: &str = "\
usage: coco-skill-tools check-social-plan --facts <facts.md> --plan <plan.md> --limits <platform-limits.md> [--json] [--as-of YYYY-MM-DD]

options:
  --facts <path>         Verified fact sheet Markdown file (required)
  --plan <path>          Social content plan Markdown file (required)
  --limits <path>        Verified platform character limits Markdown file (required)
  --as-of <YYYY-MM-DD>   Reference UTC date for limit freshness checks (default: today UTC)
  --json                 Emit bounded JSON instead of Markdown
  -h, --help             Show this help text

exit codes:
  0  pass (zero violations and zero open [NEEDS SOURCE: ...] gaps)
  1  violations found (takes precedence over open gaps)
  2  usage, input, symlink, size, UTF-8, future-date, or parse error
  3  plan not ready (open [NEEDS SOURCE: ...] gaps remain with zero violations)";

/// Summary counts paired with a [`ValidationReport`] for report rendering.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct ReportCounts {
    /// Number of verified fact definitions loaded.
    pub facts_count: usize,
    /// Number of fact definitions rejected under P9 markers.
    pub rejected_facts_count: usize,
    /// Number of verified platform limit rows loaded.
    pub verified_platforms_count: usize,
    /// Number of post and thread-part entries checked.
    pub posts_count: usize,
}

struct ParsedArgs {
    facts_path: PathBuf,
    plan_path: PathBuf,
    limits_path: PathBuf,
    as_of: Option<CalendarDate>,
    json: bool,
}

/// Execute the `check-social-plan` subcommand against CLI arguments.
pub fn run_cli(args: &[String]) -> CliOutput {
    match execute(args) {
        Ok((exit_code, stdout)) => CliOutput {
            exit_code,
            stdout,
            stderr: String::new(),
        },
        Err(stderr) => CliOutput::error(stderr),
    }
}

fn execute(args: &[String]) -> Result<(u8, String), String> {
    let Some(parsed) = parse_args(args)? else {
        return Ok((0, HELP.to_owned()));
    };
    let today = parsed.as_of.map_or_else(system_utc_date, Ok)?;
    let facts_text = read_bounded_utf8_file(&parsed.facts_path, "--facts")?;
    let limits_text = read_bounded_utf8_file(&parsed.limits_path, "--limits")?;
    let plan_text = read_bounded_utf8_file(&parsed.plan_path, "--plan")?;

    let facts =
        parse_fact_sheet(&facts_text).map_err(|err| format!("invalid --facts file: {err}"))?;
    let limits = parse_platform_limits(&limits_text, today)
        .map_err(|err| format!("invalid --limits file: {err}"))?;
    let plan =
        parse_social_plan(&plan_text).map_err(|err| format!("invalid --plan file: {err}"))?;

    let report = verify_social_plan(&plan, &facts, &limits);
    let counts = ReportCounts {
        facts_count: facts.facts.len(),
        rejected_facts_count: facts.rejected.len(),
        verified_platforms_count: limits.limits.len(),
        posts_count: plan.posts.len(),
    };

    let stdout = if parsed.json {
        render_json(&report, counts)?
    } else {
        render_markdown(&report, counts)
    };
    Ok((report.exit_code(), stdout))
}

/// Render a human-readable Markdown report with all untrusted strings escaped.
pub fn render_markdown(report: &ValidationReport, counts: ReportCounts) -> String {
    let status = report.status();
    let status_line = match status {
        PlanStatus::Pass => "Status: PASS (exit 0, ready)",
        PlanStatus::Violations => "Status: FAIL (violations, exit 1, not ready)",
        PlanStatus::OpenGaps => "Status: NOT READY (open gaps, exit 3, not ready)",
    };

    let mut out = format!("# Social Plan Verification Report\n\n{status_line}\n\n");
    for (label, value) in [
        ("Verified facts", counts.facts_count),
        ("Rejected facts", counts.rejected_facts_count),
        ("Verified platforms", counts.verified_platforms_count),
        ("Posts checked", counts.posts_count),
        ("Violations", report.violations.len()),
        ("Human review notes", report.review_notes.len()),
        ("Open gaps", report.open_gaps.len()),
        ("No-claim posts", report.no_claim_posts.len()),
        ("Stale limit warnings", report.stale_warnings.len()),
    ] {
        let _ = writeln!(out, "- {label}: {value}");
    }

    write_section(
        &mut out,
        "Stale Limit Warnings",
        None,
        &report.stale_warnings,
        |warning| {
            format!(
                "{} (verified {}, line {}): {}",
                escape_display_text(&warning.platform),
                warning.verified_date,
                warning.line,
                escape_display_text(&warning.message)
            )
        },
    );
    write_section(
        &mut out,
        "No-Claim Posts (Human Review)",
        None,
        &report.no_claim_posts,
        |post| {
            format!(
                "Post {} (line {}): {}",
                post.index,
                post.line,
                escape_display_text(&post.title)
            )
        },
    );
    let gap_note = if status == PlanStatus::Violations {
        "Open gaps remain; exit code 1 takes precedence over exit code 3 while violations exist."
    } else {
        "Plan is not ready (exit code 3) until every gap is resolved or removed."
    };
    write_section(
        &mut out,
        "Open Gaps ([NEEDS SOURCE])",
        Some(gap_note),
        &report.open_gaps,
        |gap| {
            let scope = if gap.post_index == 0 {
                "Preamble".to_owned()
            } else {
                format!("Post {}", gap.post_index)
            };
            format!(
                "{scope} (line {}): [NEEDS SOURCE: {}]",
                gap.line,
                escape_display_text(&gap.description)
            )
        },
    );
    write_section(
        &mut out,
        "Human Review Notes",
        Some(REVIEW_NOTE_CAVEAT),
        &report.review_notes,
        |note| {
            format!(
                "{} (line {}): {}",
                escape_display_text(&note.scope),
                note.line,
                escape_display_text(&note.message)
            )
        },
    );
    write_section(
        &mut out,
        "Violations",
        None,
        &report.violations,
        |violation| {
            format!(
                "[{}] {} (line {}): {}",
                violation.kind,
                escape_display_text(&violation.scope),
                violation.line,
                escape_display_text(&violation.message)
            )
        },
    );

    if report.review_notes.is_empty() {
        let _ = writeln!(out, "\nNote: {REVIEW_NOTE_CAVEAT}");
    }

    out.trim_end().to_owned()
}

fn write_section<T>(
    out: &mut String,
    heading: &str,
    note: Option<&str>,
    items: &[T],
    format_item: impl Fn(&T) -> String,
) {
    if items.is_empty() {
        return;
    }
    let _ = writeln!(out, "\n## {heading}");
    if let Some(text) = note {
        let _ = writeln!(out, "{text}");
    }
    for item in items {
        let _ = writeln!(out, "- {}", format_item(item));
    }
}

/// Serialize a bounded RFC 8259 JSON report with all untrusted strings escaped.
pub fn render_json(report: &ValidationReport, counts: ReportCounts) -> Result<String, String> {
    let status = report.status();
    let exit_code = status.exit_code();
    let status_name = match status {
        PlanStatus::Pass => "pass",
        PlanStatus::Violations => "violations",
        PlanStatus::OpenGaps => "open_gaps",
    };

    let json_date = |date: CalendarDate| JsonValue::String(date.to_string());
    let warnings = json_list(&report.stale_warnings, |warning| {
        Ok(json_object([
            ("platform", json_escaped(&warning.platform)),
            ("verified_date", json_date(warning.verified_date)),
            ("cutoff_date", json_date(warning.cutoff_date)),
            ("line", json_usize(warning.line)?),
            ("message", json_escaped(&warning.message)),
        ]))
    })?;
    let no_claims = json_list(&report.no_claim_posts, |post| {
        Ok(json_object([
            ("post_index", json_usize(post.index)?),
            ("line", json_usize(post.line)?),
            ("title", json_escaped(&post.title)),
        ]))
    })?;
    let gaps = json_list(&report.open_gaps, |gap| {
        Ok(json_object([
            ("post_index", json_usize(gap.post_index)?),
            ("line", json_usize(gap.line)?),
            ("detail", json_escaped(&gap.description)),
        ]))
    })?;
    let review_notes = json_list(&report.review_notes, |note| {
        Ok(json_object([
            ("scope", json_escaped(&note.scope)),
            ("line", json_usize(note.line)?),
            ("message", json_escaped(&note.message)),
        ]))
    })?;
    let violations = json_list(&report.violations, |violation| {
        Ok(json_object([
            ("kind", JsonValue::String(violation.kind.to_string())),
            ("scope", json_escaped(&violation.scope)),
            ("line", json_usize(violation.line)?),
            ("message", json_escaped(&violation.message)),
        ]))
    })?;

    let mut root = std::collections::BTreeMap::from([
        (
            "status".to_owned(),
            JsonValue::String(status_name.to_owned()),
        ),
        (
            "exit_code".to_owned(),
            JsonValue::Number(JsonNumber::U64(exit_code.into())),
        ),
        ("ready".to_owned(), JsonValue::Bool(exit_code == 0)),
        ("stale_warnings".to_owned(), warnings),
        ("no_claim_posts".to_owned(), no_claims),
        ("needs_source_markers".to_owned(), gaps),
        ("review_notes".to_owned(), review_notes),
        (
            "review_note_caveat".to_owned(),
            JsonValue::String(REVIEW_NOTE_CAVEAT.to_owned()),
        ),
        ("violations".to_owned(), violations),
    ]);
    for (key, value) in [
        ("facts_count", counts.facts_count),
        ("rejected_facts_count", counts.rejected_facts_count),
        ("verified_platforms_count", counts.verified_platforms_count),
        ("posts_count", counts.posts_count),
        ("violations_count", report.violations.len()),
        ("review_notes_count", report.review_notes.len()),
        ("needs_source_count", report.open_gaps.len()),
        ("no_claim_posts_count", report.no_claim_posts.len()),
        ("stale_warnings_count", report.stale_warnings.len()),
    ] {
        root.insert(key.to_owned(), json_usize(value)?);
    }

    let encoded = JsonValue::Object(root)
        .to_json()
        .map_err(|err| format!("failed to encode JSON report: {err}"))?;
    if encoded.len() > MAX_JSON_OUTPUT_BYTES {
        return Err(format!(
            "JSON report exceeds max output size ({MAX_JSON_OUTPUT_BYTES} bytes): {} bytes",
            encoded.len()
        ));
    }
    Ok(encoded)
}

fn json_list<T>(
    items: &[T],
    build: impl Fn(&T) -> Result<JsonValue, String>,
) -> Result<JsonValue, String> {
    items
        .iter()
        .map(build)
        .collect::<Result<Vec<_>, String>>()
        .map(JsonValue::Array)
}

fn json_object<const N: usize>(entries: [(&str, JsonValue); N]) -> JsonValue {
    JsonValue::Object(
        entries
            .into_iter()
            .map(|(key, value)| (key.to_owned(), value))
            .collect(),
    )
}

fn json_escaped(value: &str) -> JsonValue {
    JsonValue::String(escape_display_text(value))
}

fn json_usize(value: usize) -> Result<JsonValue, String> {
    u64::try_from(value)
        .map(|num| JsonValue::Number(JsonNumber::U64(num)))
        .map_err(|_| format!("count exceeds JSON u64 range: {value}"))
}

fn parse_args(args: &[String]) -> Result<Option<ParsedArgs>, String> {
    let mut facts_path: Option<PathBuf> = None;
    let mut plan_path: Option<PathBuf> = None;
    let mut limits_path: Option<PathBuf> = None;
    let mut as_of: Option<CalendarDate> = None;
    let mut json = false;
    let mut idx = 0usize;

    while idx < args.len() {
        match args[idx].as_str() {
            "-h" | "--help" => return Ok(None),
            flag @ ("--facts" | "--plan" | "--limits") => {
                let slot = match flag {
                    "--facts" => &mut facts_path,
                    "--plan" => &mut plan_path,
                    _ => &mut limits_path,
                };
                if slot.is_some() {
                    return Err(format!("duplicate {flag} argument\n{USAGE}"));
                }
                *slot = Some(PathBuf::from(next_flag_value(args, idx, flag)?));
                idx += 2;
            }
            "--as-of" => {
                if as_of.is_some() {
                    return Err(format!("duplicate --as-of argument\n{USAGE}"));
                }
                let value = next_flag_value(args, idx, "--as-of")?;
                let date = CalendarDate::parse_iso(value).ok_or_else(|| {
                    format!(
                        "invalid --as-of date \"{}\"\n{USAGE}",
                        escape_display_text(value)
                    )
                })?;
                as_of = Some(date);
                idx += 2;
            }
            "--json" => {
                if json {
                    return Err(format!("duplicate --json argument\n{USAGE}"));
                }
                json = true;
                idx += 1;
            }
            other => {
                return Err(format!(
                    "unknown argument: {}\n{USAGE}",
                    escape_display_text(other)
                ));
            }
        }
    }

    let facts_path =
        facts_path.ok_or_else(|| format!("missing required --facts argument\n{USAGE}"))?;
    let plan_path =
        plan_path.ok_or_else(|| format!("missing required --plan argument\n{USAGE}"))?;
    let limits_path =
        limits_path.ok_or_else(|| format!("missing required --limits argument\n{USAGE}"))?;

    Ok(Some(ParsedArgs {
        facts_path,
        plan_path,
        limits_path,
        as_of,
        json,
    }))
}

fn next_flag_value<'a>(args: &'a [String], idx: usize, flag: &str) -> Result<&'a str, String> {
    let Some(value) = args.get(idx + 1) else {
        return Err(format!("missing value for {flag}\n{USAGE}"));
    };
    if value.is_empty() {
        return Err(format!("{flag} must not be empty\n{USAGE}"));
    }
    Ok(value.as_str())
}

fn system_utc_date() -> Result<CalendarDate, String> {
    let duration = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_err(|err| format!("system clock is before 1970-01-01 UTC: {err}"))?;
    let days = i64::try_from(duration.as_secs() / 86_400)
        .map_err(|_| "system clock day count overflows supported range".to_owned())?;
    civil_from_days(days)
}

fn civil_from_days(days_since_epoch: i64) -> Result<CalendarDate, String> {
    let shifted = days_since_epoch
        .checked_add(719_468)
        .ok_or_else(|| "system clock date overflows supported range".to_owned())?;
    let era = shifted.div_euclid(146_097);
    let doe = shifted.rem_euclid(146_097);
    let yoe = (doe - doe / 1_460 + doe / 36_524 - doe / 146_096) / 365;
    let base_year = yoe + era * 400;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let day = doy - (153 * mp + 2) / 5 + 1;
    let month = if mp < 10 { mp + 3 } else { mp - 9 };
    let year = base_year + i64::from(month <= 2);
    if !(1970..=9999).contains(&year) {
        return Err(format!("system clock year {year} is outside 1970..=9999"));
    }
    let date = CalendarDate {
        year: u32::try_from(year).map_err(|_| "invalid system UTC year".to_owned())?,
        month: u8::try_from(month).map_err(|_| "invalid system UTC month".to_owned())?,
        day: u8::try_from(day).map_err(|_| "invalid system UTC day".to_owned())?,
    };
    if !date.is_valid() {
        return Err(format!("computed invalid system UTC date: {date}"));
    }
    Ok(date)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::social_plan::checks::OpenGap;

    #[test]
    fn civil_from_days_matches_known_dates_and_bounds() {
        let cases = [
            (0, "1970-01-01"),
            (11_016, "2000-02-29"),
            (19_782, "2024-02-29"),
            (20_820, "2027-01-02"),
            (2_932_896, "9999-12-31"),
        ];
        for (days, want) in cases {
            assert_eq!(civil_from_days(days).unwrap().to_string(), want);
        }
        assert!(civil_from_days(-1).is_err());
        assert!(civil_from_days(2_932_897).is_err());
        assert!(system_utc_date().is_ok());
    }

    #[test]
    fn render_json_rejects_oversized_payload() {
        let mut report = ValidationReport::default();
        report.open_gaps.push(OpenGap {
            post_index: 1,
            line: 1,
            description: "x".repeat(MAX_CLI_JSON_BYTES),
        });
        let counts = ReportCounts {
            facts_count: 1,
            rejected_facts_count: 0,
            verified_platforms_count: 1,
            posts_count: 1,
        };
        let err = render_json(&report, counts).unwrap_err();
        assert!(err.contains("max output size"), "{err}");
    }
}
