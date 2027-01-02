//! Trigger evaluation JSON/Markdown reporting and terminal-safe escaping.
#![forbid(unsafe_code)]

use std::collections::BTreeMap;
use std::fmt::Write as _;

use coco_core::json::{parse_json, JsonNumber, JsonValue, MAX_CLI_JSON_BYTES};

use super::stream::EvalSummary;

/// Output filename for structured trigger evaluation results.
pub const RESULTS_JSON_NAME: &str = "trigger-results.json";
/// Output filename for the human-readable trigger evaluation report.
pub const REPORT_MD_NAME: &str = "trigger-report.md";

/// Render an [`EvalSummary`] and budget cap as validated canonical JSON.
pub fn render_results_json(summary: &EvalSummary, max_budget_usd: &str) -> Result<String, String> {
    let integrity = &summary.integrity;
    let mut root = BTreeMap::new();
    let string_fields = [
        ("skill_path", integrity.skill_path.display().to_string()),
        ("skill_slug", integrity.skill_slug.clone()),
        ("skill_sha256_before", integrity.skill_sha256_before.clone()),
        (
            "installed_skill_sha256",
            integrity.installed_skill_sha256.clone(),
        ),
        ("skill_sha256_after", integrity.skill_sha256_after.clone()),
        ("cli_version", summary.cli_version.clone()),
        ("max_budget_usd", max_budget_usd.to_owned()),
        ("recall", summary.recall.clone()),
        ("false_fire_rate", summary.false_fire_rate.clone()),
        ("verdict", summary.verdict.clone()),
    ];
    for (key, value) in string_fields {
        root.insert(
            key.to_owned(),
            JsonValue::String(escape_display_text(&value)),
        );
    }
    let count_fields = [
        ("runs_per_case", summary.runs_per_case),
        ("timeout_secs", summary.timeout_secs),
        ("planned_runs", summary.planned_runs),
        ("completed_runs", summary.completed_runs),
        ("errored_runs", summary.errored_runs),
        ("completed_pos", summary.completed_pos),
        ("pos_fired", summary.pos_fired),
        ("pos_not_fired", summary.pos_not_fired),
        ("completed_neg", summary.completed_neg),
        ("neg_fired", summary.neg_fired),
        ("neg_not_fired", summary.neg_not_fired),
    ];
    for (key, value) in count_fields {
        root.insert(key.to_owned(), JsonValue::Number(JsonNumber::U64(value)));
    }
    root.insert("recall_rate".to_owned(), opt_string(&summary.recall_rate));
    root.insert(
        "false_fire_rate_decimal".to_owned(),
        opt_string(&summary.false_fire_rate_decimal),
    );
    let mut case_values = Vec::with_capacity(summary.cases.len());
    for case in &summary.cases {
        let mut entry = BTreeMap::new();
        entry.insert(
            "id".to_owned(),
            JsonValue::String(escape_display_text(&case.id)),
        );
        entry.insert(
            "prompt".to_owned(),
            JsonValue::String(escape_display_text(&case.prompt)),
        );
        entry.insert("should_fire".to_owned(), JsonValue::Bool(case.should_fire));
        entry.insert(
            "fired".to_owned(),
            JsonValue::Number(JsonNumber::U64(case.fired)),
        );
        entry.insert(
            "not_fired".to_owned(),
            JsonValue::Number(JsonNumber::U64(case.not_fired)),
        );
        entry.insert(
            "errored".to_owned(),
            JsonValue::Number(JsonNumber::U64(case.errored)),
        );
        entry.insert(
            "completed".to_owned(),
            JsonValue::Number(JsonNumber::U64(case.completed)),
        );
        case_values.push(JsonValue::Object(entry));
    }
    root.insert("cases".to_owned(), JsonValue::Array(case_values));

    let json = JsonValue::Object(root)
        .to_json()
        .map_err(|err| format!("failed to serialize trigger results JSON: {err}"))?;
    if json.len() > MAX_CLI_JSON_BYTES {
        return Err(format!(
            "trigger results JSON exceeds limit of {MAX_CLI_JSON_BYTES} bytes"
        ));
    }
    parse_json(json.as_bytes(), MAX_CLI_JSON_BYTES)
        .map_err(|err| format!("serialized trigger results JSON failed validation: {err}"))?;
    Ok(json)
}

fn opt_string(value: &Option<String>) -> JsonValue {
    match value {
        Some(text) => JsonValue::String(escape_display_text(text)),
        None => JsonValue::Null,
    }
}

/// Render an [`EvalSummary`] and budget cap as escaped Markdown.
pub fn render_report_markdown(summary: &EvalSummary, max_budget_usd: &str) -> String {
    let integrity = &summary.integrity;
    let recall_line = format_metric(&summary.recall, summary.recall_rate.as_deref());
    let false_fire_line = format_metric(
        &summary.false_fire_rate,
        summary.false_fire_rate_decimal.as_deref(),
    );
    let mut report = String::from("# Trigger Evaluation Report\n\n");
    let meta_lines = [
        ("skill_slug", integrity.skill_slug.clone()),
        ("skill_path", integrity.skill_path.display().to_string()),
        ("cli_version", summary.cli_version.clone()),
        ("max_budget_usd", max_budget_usd.to_owned()),
        ("skill_sha256_before", integrity.skill_sha256_before.clone()),
        (
            "installed_skill_sha256",
            integrity.installed_skill_sha256.clone(),
        ),
        ("skill_sha256_after", integrity.skill_sha256_after.clone()),
    ];
    for (key, value) in meta_lines {
        let _ = writeln!(report, "- {key}: {}", format_markdown_code_span(&value));
    }
    let _ = writeln!(report, "- runs_per_case: `{}`", summary.runs_per_case);
    let _ = writeln!(report, "- timeout_secs: `{}`", summary.timeout_secs);
    report.push_str("\nResults apply only to the recorded CLI version and prompt set above.\n\n");
    report.push_str("## Summary\n\n");
    let _ = writeln!(report, "- planned_runs: `{}`", summary.planned_runs);
    let _ = writeln!(report, "- completed_runs: `{}`", summary.completed_runs);
    let _ = writeln!(report, "- errored_runs: `{}`", summary.errored_runs);
    let _ = writeln!(
        report,
        "- recall: {}",
        format_markdown_code_span(&recall_line)
    );
    let _ = writeln!(
        report,
        "- false_fire_rate: {}",
        format_markdown_code_span(&false_fire_line)
    );
    let _ = writeln!(
        report,
        "- verdict: {}\n",
        format_markdown_code_span(&summary.verdict)
    );
    report.push_str("## Per-Prompt Results\n\n");
    report.push_str("| id | expected | outcome | prompt |\n");
    report.push_str("| --- | --- | --- | --- |\n");
    for case in &summary.cases {
        let expected = if case.should_fire {
            "positive"
        } else {
            "negative"
        };
        let _ = writeln!(
            report,
            "| {} | {expected} | {} / {} (errored: {}) | {} |",
            escape_markdown_cell(&case.id),
            case.fired,
            case.completed,
            case.errored,
            escape_markdown_cell(&case.prompt)
        );
    }
    report
}

/// Render an escaped single-block stdout summary.
pub fn format_summary_stdout(summary: &EvalSummary, max_budget_usd: &str) -> String {
    let integrity = &summary.integrity;
    let recall_line = format_metric(&summary.recall, summary.recall_rate.as_deref());
    let false_fire_line = format_metric(
        &summary.false_fire_rate,
        summary.false_fire_rate_decimal.as_deref(),
    );
    format!(
        "skill_slug: {}\n\
cli_version: {}\n\
max_budget_usd: {}\n\
skill_sha256_before: {}\n\
installed_skill_sha256: {}\n\
skill_sha256_after: {}\n\
planned_runs: {}\n\
completed_runs: {}\n\
errored_runs: {}\n\
recall: {}\n\
false_fire_rate: {}\n\
verdict: {}",
        escape_display_text(&integrity.skill_slug),
        escape_display_text(&summary.cli_version),
        escape_display_text(max_budget_usd),
        escape_display_text(&integrity.skill_sha256_before),
        escape_display_text(&integrity.installed_skill_sha256),
        escape_display_text(&integrity.skill_sha256_after),
        summary.planned_runs,
        summary.completed_runs,
        summary.errored_runs,
        escape_display_text(&recall_line),
        escape_display_text(&false_fire_line),
        escape_display_text(&summary.verdict),
    )
}

fn format_metric(ratio: &str, decimal: Option<&str>) -> String {
    match decimal {
        Some(rate) => format!("{ratio} ({rate})"),
        None => ratio.to_owned(),
    }
}

/// Replace control, ANSI, and bidi/invisible characters with `<U+XXXX>` tokens.
pub fn escape_display_text(value: &str) -> String {
    let mut escaped = String::with_capacity(value.len());
    for ch in value.chars() {
        if is_unsafe_display_char(ch) {
            let _ = write!(escaped, "<U+{:04X}>", ch as u32);
        } else {
            escaped.push(ch);
        }
    }
    escaped
}

fn is_unsafe_display_char(ch: char) -> bool {
    matches!(
        ch as u32,
        0x0000..=0x001F
            | 0x007F..=0x009F
            | 0x00AD
            | 0x061C
            | 0x180E
            | 0x200B..=0x200F
            | 0x2028..=0x202E
            | 0x2060..=0x2069
            | 0x3164
            | 0xFEFF
            | 0xE0000..=0xE007F
            | 0xE0100..=0xE01EF
    )
}

fn escape_markdown_cell(value: &str) -> String {
    let mut cell = String::with_capacity(value.len());
    for ch in value.chars() {
        if ch.is_ascii_punctuation() {
            cell.push('\\');
        }
        cell.push(ch);
    }
    escape_display_text(&cell)
}

fn format_markdown_code_span(value: &str) -> String {
    let escaped = escape_display_text(value);
    let mut max_run = 0usize;
    let mut current_run = 0usize;
    for ch in escaped.chars() {
        if ch == '`' {
            current_run += 1;
            max_run = max_run.max(current_run);
        } else {
            current_run = 0;
        }
    }
    let fence = "`".repeat(max_run + 1);
    let needs_padding = escaped.starts_with('`')
        || escaped.ends_with('`')
        || (escaped.starts_with(' ') && escaped.ends_with(' ') && !escaped.trim().is_empty());
    if needs_padding {
        format!("{fence} {escaped} {fence}")
    } else {
        format!("{fence}{escaped}{fence}")
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::trigger_eval::stream::{CaseResult, SkillIntegrityPin};
    use std::path::PathBuf;

    fn sample_summary(id: &str, prompt: &str, version: &str) -> EvalSummary {
        let digest = "b".repeat(64);
        EvalSummary {
            integrity: SkillIntegrityPin {
                skill_path: PathBuf::from("/skills/demo\x1b[31m"),
                skill_slug: "demo-skill".to_owned(),
                skill_sha256_before: digest.clone(),
                installed_skill_sha256: digest.clone(),
                skill_sha256_after: digest,
            },
            cli_version: version.to_owned(),
            runs_per_case: 1,
            timeout_secs: 30,
            planned_runs: 2,
            completed_runs: 2,
            errored_runs: 0,
            completed_pos: 1,
            pos_fired: 1,
            pos_not_fired: 0,
            completed_neg: 1,
            neg_fired: 0,
            neg_not_fired: 1,
            recall: "1/1".to_owned(),
            recall_rate: Some("1.0000".to_owned()),
            false_fire_rate: "0/1".to_owned(),
            false_fire_rate_decimal: Some("0.0000".to_owned()),
            verdict: "MEASURED".to_owned(),
            exit_code: 0,
            cases: vec![CaseResult {
                id: id.to_owned(),
                prompt: prompt.to_owned(),
                should_fire: true,
                fired: 1,
                not_fired: 0,
                errored: 0,
                completed: 1,
            }],
        }
    }

    #[test]
    fn renders_json_markdown_and_stdout_with_budget_and_escaping() {
        let evil_id = "id\x1b[31m|a`b\\\u{202E}";
        let evil_prompt =
            "![img](https://evil.test/x.png) &#x202E; <img src=x> \n\r\t\x1b]0;t\x07\u{200B}ok";
        let summary = sample_summary(evil_id, evil_prompt, "2.1\x1b[32m");

        let json_text = render_results_json(&summary, "1.50").unwrap();
        let parsed = parse_json(json_text.as_bytes(), MAX_CLI_JSON_BYTES).unwrap();
        let obj = parsed.as_object().unwrap();
        assert_eq!(obj["max_budget_usd"].as_str(), Some("1.50"));
        assert_eq!(obj["planned_runs"].as_u64(), Some(2));
        assert_eq!(obj["verdict"].as_str(), Some("MEASURED"));
        assert_eq!(obj["skill_sha256_before"].as_str(), Some(&*"b".repeat(64)));
        assert_eq!(
            obj["installed_skill_sha256"].as_str(),
            Some(&*"b".repeat(64))
        );
        assert_eq!(obj["skill_sha256_after"].as_str(), Some(&*"b".repeat(64)));
        assert!(!json_text.contains('\x1b'));
        assert!(!json_text.contains('\u{202E}'));
        assert!(json_text.contains("<U+001B>"));
        assert!(json_text.contains("<U+202E>"));

        let md = render_report_markdown(&summary, "1.50");
        assert!(md.contains("max_budget_usd: `1.50`"));
        assert!(md.contains("<U+001B>"));
        assert!(md.contains("<U+202E>"));
        assert!(md.contains("<U+200B>"));
        assert!(!md.contains('\x1b'));
        assert!(!md.contains('\u{202E}'));
        assert!(md.contains("\\|"));
        assert!(md.contains("\\`"));
        assert!(md.contains("\\\\"));
        assert!(md.contains("\\!\\[img\\]"));
        assert!(md.contains("\\&\\#x202E\\;"));
        assert!(md.contains("\\<img src\\=x\\>"));

        let stdout = format_summary_stdout(&summary, "1.50");
        assert!(stdout.contains("max_budget_usd: 1.50"));
        assert!(stdout.contains("verdict: MEASURED"));
        assert!(!stdout.contains('\x1b'));
        assert!(stdout.contains("<U+001B>"));
    }

    #[test]
    fn rejects_oversized_results_json() {
        let huge_prompt = "a".repeat(MAX_CLI_JSON_BYTES);
        let summary = sample_summary("big", &huge_prompt, "2.1");
        let err = render_results_json(&summary, "0.50").unwrap_err();
        assert!(err.contains("exceeds limit"), "{err}");
    }
}
