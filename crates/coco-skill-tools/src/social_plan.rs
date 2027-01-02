//! Offline, read-only validator for social content plans.
#![forbid(unsafe_code)]

use std::collections::{BTreeMap, BTreeSet};
use std::fs::{self, File};
use std::io::Read;
use std::path::{Path, PathBuf};

use coco_core::json::{JsonNumber, JsonValue, MAX_CLI_JSON_BYTES};

use crate::CliOutput;

/// Maximum allowed input file size in bytes (4 MiB).
pub const MAX_INPUT_FILE_BYTES: usize = 4 * 1024 * 1024;

/// Maximum number of distinct hidden Unicode code points listed in one violation.
const MAX_REPORTED_HIDDEN_CODE_POINTS: usize = 16;

/// Reserve one byte for the trailing newline written by `main.rs`.
const MAX_JSON_OUTPUT_BYTES: usize = MAX_CLI_JSON_BYTES - 1;

const USAGE: &str = "usage: coco-skill-tools check-social-plan --facts <facts.md> --plan <plan.md> --limits <platform-limits.md> [--json]";

const FORBIDDEN_UNBACKED_CLAIMS: &[&str] = &[
    "guaranteed reach",
    "go viral",
    "going viral",
    "viral growth",
    "guaranteed growth",
    "10x your",
    "skyrocket",
    "explode your",
    "boost engagement by",
    "guaranteed impressions",
    "guaranteed followers",
    "double your reach",
    "triple your traffic",
];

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

struct ParsedArgs {
    facts_path: Option<PathBuf>,
    plan_path: Option<PathBuf>,
    limits_path: Option<PathBuf>,
    json: bool,
    show_help: bool,
}

#[derive(Clone, Copy, Debug)]
struct LimitColumns {
    platform: usize,
    max_chars: usize,
    verified_date: usize,
    source_url: usize,
}

#[derive(Debug)]
struct PendingEntry {
    id: String,
    platform: Option<String>,
    sources: Vec<String>,
    body_lines: Vec<String>,
    in_metadata_header: bool,
    is_thread_container: bool,
}

#[derive(Debug)]
struct ExtractedNumber<'a> {
    raw: &'a str,
    normalized: String,
}

#[derive(Debug)]
struct StructuredLimitDraft {
    platform: String,
    max_chars: Option<String>,
    verified_date: Option<String>,
    source_url: Option<String>,
    saw_limit_field: bool,
}

/// Execute the `check-social-plan` subcommand against CLI `args`.
pub fn run_cli(args: &[String]) -> CliOutput {
    let parsed = match parse_args(args) {
        Ok(parsed) => parsed,
        Err(error) => return CliOutput::error(error),
    };
    if parsed.show_help {
        return CliOutput::ok(USAGE.to_owned());
    }

    let facts_path = parsed.facts_path.as_deref().expect("validated --facts");
    let plan_path = parsed.plan_path.as_deref().expect("validated --plan");
    let limits_path = parsed.limits_path.as_deref().expect("validated --limits");

    let facts_text = match read_regular_utf8_file(facts_path, "--facts") {
        Ok(text) => text,
        Err(error) => return CliOutput::error(error),
    };
    let limits_text = match read_regular_utf8_file(limits_path, "--limits") {
        Ok(text) => text,
        Err(error) => return CliOutput::error(error),
    };
    let plan_text = match read_regular_utf8_file(plan_path, "--plan") {
        Ok(text) => text,
        Err(error) => return CliOutput::error(error),
    };

    let facts = match parse_facts(&facts_text) {
        Ok(facts) => facts,
        Err(error) => return CliOutput::error(format!("invalid --facts file: {error}")),
    };
    let limits = match parse_limits(&limits_text) {
        Ok(limits) => limits,
        Err(error) => return CliOutput::error(format!("invalid --limits file: {error}")),
    };
    let posts = match parse_plan(&plan_text) {
        Ok(posts) => posts,
        Err(error) => return CliOutput::error(format!("invalid --plan file: {error}")),
    };

    let report = validate_plan(&facts, &limits, &posts);
    let exit_code = if report.violations.is_empty() { 0 } else { 1 };
    let stdout = if parsed.json {
        match format_report_json(&report) {
            Ok(encoded) => encoded,
            Err(error) => return CliOutput::error(error),
        }
    } else {
        format_report_text(&report)
    };

    CliOutput {
        exit_code,
        stdout,
        stderr: String::new(),
    }
}

fn parse_args(args: &[String]) -> Result<ParsedArgs, String> {
    let mut facts_path: Option<PathBuf> = None;
    let mut plan_path: Option<PathBuf> = None;
    let mut limits_path: Option<PathBuf> = None;
    let mut json = false;
    let mut index = 0usize;

    while index < args.len() {
        match args[index].as_str() {
            "-h" | "--help" => {
                return Ok(ParsedArgs {
                    facts_path: None,
                    plan_path: None,
                    limits_path: None,
                    json: false,
                    show_help: true,
                });
            }
            "--facts" => {
                assign_path_flag(&mut facts_path, args, index, "--facts")?;
                index += 2;
            }
            "--plan" => {
                assign_path_flag(&mut plan_path, args, index, "--plan")?;
                index += 2;
            }
            "--limits" => {
                assign_path_flag(&mut limits_path, args, index, "--limits")?;
                index += 2;
            }
            "--json" => {
                if json {
                    return Err(format!("duplicate --json argument\n{USAGE}"));
                }
                json = true;
                index += 1;
            }
            other => {
                return Err(format!(
                    "unknown argument for check-social-plan: {}\n{USAGE}",
                    escape_display_text(other)
                ));
            }
        }
    }

    if facts_path.is_none() || plan_path.is_none() || limits_path.is_none() {
        return Err(format!(
            "missing required flag(s); --facts, --plan, and --limits are all required\n{USAGE}"
        ));
    }

    Ok(ParsedArgs {
        facts_path,
        plan_path,
        limits_path,
        json,
        show_help: false,
    })
}

fn assign_path_flag(
    slot: &mut Option<PathBuf>,
    args: &[String],
    index: usize,
    flag_name: &str,
) -> Result<(), String> {
    if slot.is_some() {
        return Err(format!("duplicate {flag_name} argument\n{USAGE}"));
    }
    let Some(value) = args.get(index + 1) else {
        return Err(format!("missing value for {flag_name}\n{USAGE}"));
    };
    if value.is_empty() {
        return Err(format!("{flag_name} must not be empty\n{USAGE}"));
    }
    *slot = Some(PathBuf::from(value));
    Ok(())
}

fn read_regular_utf8_file(path: &Path, flag_name: &str) -> Result<String, String> {
    let display = escape_display_text(&path.to_string_lossy());
    let symlink_meta = fs::symlink_metadata(path).map_err(|error| {
        format!(
            "failed to inspect {flag_name} ({display}): {}",
            escape_display_text(&error.to_string())
        )
    })?;
    if symlink_meta.file_type().is_symlink() {
        return Err(format!("{flag_name} must not be a symlink: {display}"));
    }
    if !symlink_meta.is_file() {
        return Err(format!("{flag_name} must be a regular file: {display}"));
    }
    if symlink_meta.len() > MAX_INPUT_FILE_BYTES as u64 {
        return Err(format!(
            "{flag_name} exceeds maximum file size of {MAX_INPUT_FILE_BYTES} bytes: {display}"
        ));
    }

    let file = File::open(path).map_err(|error| {
        format!(
            "failed to open {flag_name} ({display}): {}",
            escape_display_text(&error.to_string())
        )
    })?;
    let file_meta = file.metadata().map_err(|error| {
        format!(
            "failed to inspect {flag_name} ({display}): {}",
            escape_display_text(&error.to_string())
        )
    })?;
    if !file_meta.is_file() {
        return Err(format!("{flag_name} must be a regular file: {display}"));
    }

    let max_read_bytes = (MAX_INPUT_FILE_BYTES as u64).saturating_add(1);
    let mut bytes = Vec::new();
    file.take(max_read_bytes)
        .read_to_end(&mut bytes)
        .map_err(|error| {
            format!(
                "failed to read {flag_name} ({display}): {}",
                escape_display_text(&error.to_string())
            )
        })?;
    if bytes.len() > MAX_INPUT_FILE_BYTES {
        return Err(format!(
            "{flag_name} exceeds maximum file size of {MAX_INPUT_FILE_BYTES} bytes: {display}"
        ));
    }

    String::from_utf8(bytes).map_err(|error| {
        format!(
            "{flag_name} must be valid UTF-8 ({display}): {}",
            escape_display_text(&error.to_string())
        )
    })
}

/// Parse fact definitions from a Markdown facts document.
pub fn parse_facts(contents: &str) -> Result<BTreeMap<String, Fact>, String> {
    let mut facts: BTreeMap<String, Fact> = BTreeMap::new();
    let mut in_code_fence = false;
    let mut active_bullet_fact_id: Option<String> = None;

    for raw_line in contents.lines() {
        let trimmed = raw_line.trim();
        if is_code_fence(trimmed) {
            in_code_fence = !in_code_fence;
            active_bullet_fact_id = None;
            continue;
        }
        if in_code_fence {
            continue;
        }
        if trimmed.is_empty() {
            active_bullet_fact_id = None;
            continue;
        }

        if let Some((fact_id, fact_text, is_bullet)) = extract_fact_definition(trimmed) {
            if facts.contains_key(&fact_id) {
                return Err(format!(
                    "duplicate fact ID \"{}\"",
                    escape_display_text(&fact_id)
                ));
            }
            let numbers = collect_normalized_numbers(&fact_text, false);
            facts.insert(
                fact_id.clone(),
                Fact {
                    id: fact_id.clone(),
                    text: fact_text,
                    numbers,
                },
            );
            active_bullet_fact_id = is_bullet.then_some(fact_id);
            continue;
        }

        let is_indented = raw_line.starts_with("  ") || raw_line.starts_with('\t');
        let is_structural = trimmed.starts_with('#') || trimmed.starts_with('|');
        if is_indented && !is_structural {
            if let Some(fact_id) = active_bullet_fact_id.as_deref() {
                if let Some(fact) = facts.get_mut(fact_id) {
                    if !fact.text.is_empty() {
                        fact.text.push(' ');
                    }
                    fact.text.push_str(trimmed);
                    fact.numbers = collect_normalized_numbers(&fact.text, false);
                }
            }
        } else {
            active_bullet_fact_id = None;
        }
    }

    if facts.is_empty() {
        return Err("no fact definitions found (expected IDs such as F1 or FACT-1)".to_owned());
    }

    Ok(facts)
}

fn extract_fact_definition(trimmed: &str) -> Option<(String, String, bool)> {
    if trimmed.starts_with('|') {
        let cells = split_markdown_table_row(trimmed);
        if cells.len() < 2 || is_markdown_separator_row(&cells) {
            return None;
        }
        let candidate_id = strip_fact_id_wrappers(&cells[0]);
        if !is_fact_id(candidate_id) {
            return None;
        }
        let text = cells[1..]
            .iter()
            .map(|cell| cell.trim())
            .filter(|cell| !cell.is_empty())
            .collect::<Vec<_>>()
            .join(" | ");
        return Some((candidate_id.to_owned(), text, false));
    }

    let (without_bullet, is_bullet) = strip_bullet_prefix(trimmed);

    if let Some((id, rest)) = parse_bracketed_fact_prefix(without_bullet) {
        return Some((id.to_owned(), rest.to_owned(), is_bullet));
    }
    if let Some((id, rest)) = parse_bold_fact_prefix(without_bullet) {
        return Some((id.to_owned(), rest.to_owned(), is_bullet));
    }
    if let Some((id, rest)) = parse_colon_fact_prefix(without_bullet) {
        return Some((id.to_owned(), rest.to_owned(), is_bullet));
    }
    None
}

fn strip_bullet_prefix(line: &str) -> (&str, bool) {
    for prefix in ["- ", "* ", "+ "] {
        if let Some(rest) = line.strip_prefix(prefix) {
            return (rest.trim_start(), true);
        }
    }
    (line, false)
}

fn parse_bracketed_fact_prefix(line: &str) -> Option<(&str, &str)> {
    let working = line.strip_prefix("**").unwrap_or(line);
    let inner = working.strip_prefix('[')?;
    let close = inner.find(']')?;
    let candidate = inner[..close].trim();
    if !is_fact_id(candidate) {
        return None;
    }
    let after_bracket = &inner[close + 1..];
    let after_bold = after_bracket
        .strip_prefix(":**")
        .or_else(|| after_bracket.strip_prefix("**"))
        .unwrap_or(after_bracket);
    let text = strip_fact_separator(after_bold);
    Some((candidate, text))
}

fn parse_bold_fact_prefix(line: &str) -> Option<(&str, &str)> {
    let inner = line.strip_prefix("**")?;
    let close = inner.find("**")?;
    let raw_id = inner[..close].trim().trim_end_matches(':').trim();
    if !is_fact_id(raw_id) {
        return None;
    }
    let after_bold = &inner[close + 2..];
    let text = strip_fact_separator(after_bold);
    Some((raw_id, text))
}

fn parse_colon_fact_prefix(line: &str) -> Option<(&str, &str)> {
    let colon = line.find(':')?;
    let candidate = line[..colon].trim();
    if !is_fact_id(candidate) {
        return None;
    }
    Some((candidate, line[colon + 1..].trim()))
}

fn strip_fact_separator(text: &str) -> &str {
    let trimmed = text.trim_start();
    if let Some(rest) = trimmed.strip_prefix(':') {
        return rest.trim();
    }
    if let Some(rest) = trimmed.strip_prefix("- ") {
        return rest.trim();
    }
    trimmed.trim()
}

fn strip_fact_id_wrappers(cell: &str) -> &str {
    let mut text = cell.trim();
    loop {
        let next = text
            .strip_prefix("**")
            .and_then(|s| s.strip_suffix("**"))
            .or_else(|| text.strip_prefix('`').and_then(|s| s.strip_suffix('`')))
            .or_else(|| text.strip_prefix('[').and_then(|s| s.strip_suffix(']')))
            .map(str::trim);
        match next {
            Some(stripped) => text = stripped,
            None => break,
        }
    }
    text
}

fn is_fact_id(token: &str) -> bool {
    if let Some(digits) = token.strip_prefix('F') {
        if !digits.is_empty() && digits.bytes().all(|byte| byte.is_ascii_digit()) {
            return true;
        }
    }
    let Some((prefix, digits)) = token.split_once('-') else {
        return false;
    };
    !prefix.is_empty()
        && !digits.is_empty()
        && prefix.bytes().all(|byte| byte.is_ascii_uppercase())
        && digits.bytes().all(|byte| byte.is_ascii_digit())
}

/// Parse verified platform limits from a Markdown limits document.
pub fn parse_limits(contents: &str) -> Result<BTreeMap<String, PlatformLimit>, String> {
    let mut limits: BTreeMap<String, PlatformLimit> = BTreeMap::new();
    let mut in_code_fence = false;
    let mut table_columns: Option<LimitColumns> = None;
    let mut active_draft: Option<StructuredLimitDraft> = None;

    for raw_line in contents.lines() {
        let trimmed = raw_line.trim();
        if is_code_fence(trimmed) {
            in_code_fence = !in_code_fence;
            table_columns = None;
            continue;
        }
        if in_code_fence {
            continue;
        }

        if trimmed.starts_with('|') {
            flush_limit_draft(&mut active_draft, &mut limits)?;
            let cells = split_markdown_table_row(trimmed);
            if is_markdown_separator_row(&cells) {
                continue;
            }
            if let Some(detected) = detect_limit_header(&cells) {
                table_columns = Some(detected);
                continue;
            }

            let limit = if let Some(columns) = table_columns {
                parse_limit_row_with_columns(&cells, columns)?
            } else if cells.len() >= 4 {
                build_platform_limit(&cells[0], &cells[1], &cells[2], &cells[3])?
            } else {
                continue;
            };
            insert_unique_limit(&mut limits, limit)?;
            continue;
        }

        table_columns = None;
        if trimmed.is_empty() {
            continue;
        }

        if let Some((_level, title)) = parse_markdown_heading(trimmed) {
            flush_limit_draft(&mut active_draft, &mut limits)?;
            let candidate = strip_inline_wrappers(title);
            if !candidate.is_empty() && !candidate.contains(char::is_whitespace) {
                active_draft = Some(StructuredLimitDraft {
                    platform: candidate.to_owned(),
                    max_chars: None,
                    verified_date: None,
                    source_url: None,
                    saw_limit_field: false,
                });
            }
            continue;
        }

        if let Some(draft) = active_draft.as_mut() {
            if let Some((key, value)) = parse_metadata_pair(trimmed) {
                match key.as_str() {
                    "max_chars" | "char_limit" | "character_limit" | "max_characters" => {
                        draft.max_chars = Some(value.to_owned());
                        draft.saw_limit_field = true;
                    }
                    "verified_date" | "date_verified" | "last_verified" | "verified" => {
                        draft.verified_date = Some(value.to_owned());
                        draft.saw_limit_field = true;
                    }
                    "source_url" | "official_url" | "source" | "url" => {
                        draft.source_url = Some(value.to_owned());
                        draft.saw_limit_field = true;
                    }
                    _ => {}
                }
            }
        }
    }

    flush_limit_draft(&mut active_draft, &mut limits)?;

    if limits.is_empty() {
        return Err(
            "no verified platform limits found (expected table with platform, max_chars, verified_date, source_url)"
                .to_owned(),
        );
    }

    Ok(limits)
}

fn flush_limit_draft(
    draft_slot: &mut Option<StructuredLimitDraft>,
    limits: &mut BTreeMap<String, PlatformLimit>,
) -> Result<(), String> {
    let Some(draft) = draft_slot.take() else {
        return Ok(());
    };
    if !draft.saw_limit_field {
        return Ok(());
    }
    let limit = build_platform_limit(
        &draft.platform,
        draft.max_chars.as_deref().unwrap_or(""),
        draft.verified_date.as_deref().unwrap_or(""),
        draft.source_url.as_deref().unwrap_or(""),
    )?;
    insert_unique_limit(limits, limit)
}

fn detect_limit_header(cells: &[String]) -> Option<LimitColumns> {
    let mut platform = None;
    let mut max_chars = None;
    let mut verified_date = None;
    let mut source_url = None;

    for (index, cell) in cells.iter().enumerate() {
        let normalized = strip_inline_wrappers(cell)
            .to_ascii_lowercase()
            .replace([' ', '-'], "_");
        match normalized.as_str() {
            "platform" | "network" | "channel" => platform = Some(index),
            "max_chars" | "char_limit" | "character_limit" | "max_characters" | "limit" => {
                max_chars = Some(index);
            }
            "verified_date" | "verified" | "date_verified" | "last_verified" => {
                verified_date = Some(index);
            }
            "source_url" | "url" | "source" | "official_url" => source_url = Some(index),
            _ => {}
        }
    }

    Some(LimitColumns {
        platform: platform?,
        max_chars: max_chars?,
        verified_date: verified_date?,
        source_url: source_url?,
    })
}

fn parse_limit_row_with_columns(
    cells: &[String],
    columns: LimitColumns,
) -> Result<PlatformLimit, String> {
    let required_len = columns
        .platform
        .max(columns.max_chars)
        .max(columns.verified_date)
        .max(columns.source_url)
        + 1;
    if cells.len() < required_len {
        return Err(format!(
            "unverified platform limit row has {} columns, expected at least {required_len}",
            cells.len()
        ));
    }
    build_platform_limit(
        &cells[columns.platform],
        &cells[columns.max_chars],
        &cells[columns.verified_date],
        &cells[columns.source_url],
    )
}

fn build_platform_limit(
    raw_platform: &str,
    raw_max_chars: &str,
    raw_verified_date: &str,
    raw_source_url: &str,
) -> Result<PlatformLimit, String> {
    let platform = strip_inline_wrappers(raw_platform).to_ascii_lowercase();
    if platform.is_empty() || platform.chars().any(char::is_whitespace) {
        return Err(format!(
            "unverified platform limit entry: invalid platform name \"{}\"",
            escape_display_text(raw_platform.trim())
        ));
    }

    let cleaned_max = strip_inline_wrappers(raw_max_chars).replace(',', "");
    let max_chars = cleaned_max.parse::<usize>().ok().filter(|value| *value > 0);
    let Some(max_chars) = max_chars else {
        return Err(format!(
            "unverified platform limit entry for \"{}\": max_chars must be a positive integer, got \"{}\"",
            escape_display_text(&platform),
            escape_display_text(raw_max_chars.trim())
        ));
    };

    let verified_date = strip_inline_wrappers(raw_verified_date);
    if !is_valid_iso_date(verified_date) {
        return Err(format!(
            "unverified platform limit entry for \"{}\": missing or invalid verified_date \"{}\" (expected YYYY-MM-DD)",
            escape_display_text(&platform),
            escape_display_text(verified_date)
        ));
    }

    let source_url = extract_markdown_link_url(strip_inline_wrappers(raw_source_url));
    if !is_valid_https_url(source_url) {
        return Err(format!(
            "unverified platform limit entry for \"{}\": source_url must be a valid https:// URL, got \"{}\"",
            escape_display_text(&platform),
            escape_display_text(source_url)
        ));
    }

    Ok(PlatformLimit {
        platform,
        max_chars,
        verified_date: verified_date.to_owned(),
        source_url: source_url.to_owned(),
    })
}

fn insert_unique_limit(
    limits: &mut BTreeMap<String, PlatformLimit>,
    limit: PlatformLimit,
) -> Result<(), String> {
    if limits.contains_key(&limit.platform) {
        return Err(format!(
            "duplicate verified platform limit entry for \"{}\"",
            escape_display_text(&limit.platform)
        ));
    }
    limits.insert(limit.platform.clone(), limit);
    Ok(())
}

fn is_valid_iso_date(value: &str) -> bool {
    let bytes = value.as_bytes();
    if bytes.len() != 10 || bytes[4] != b'-' || bytes[7] != b'-' {
        return false;
    }
    let year_str = &value[0..4];
    let month_str = &value[5..7];
    let day_str = &value[8..10];
    if !year_str.bytes().all(|b| b.is_ascii_digit())
        || !month_str.bytes().all(|b| b.is_ascii_digit())
        || !day_str.bytes().all(|b| b.is_ascii_digit())
    {
        return false;
    }
    let Ok(year) = year_str.parse::<u32>() else {
        return false;
    };
    let Ok(month) = month_str.parse::<u32>() else {
        return false;
    };
    let Ok(day) = day_str.parse::<u32>() else {
        return false;
    };
    if year < 1970 {
        return false;
    }
    let is_leap = (year % 4 == 0 && year % 100 != 0) || (year % 400 == 0);
    let max_day = match month {
        1 | 3 | 5 | 7 | 8 | 10 | 12 => 31,
        4 | 6 | 9 | 11 => 30,
        2 if is_leap => 29,
        2 => 28,
        _ => return false,
    };
    (1..=max_day).contains(&day)
}

fn extract_markdown_link_url(text: &str) -> &str {
    let Some(without_open) = text.strip_prefix('[') else {
        return text;
    };
    let Some(sep) = without_open.find("](") else {
        return text;
    };
    let rest = &without_open[sep + 2..];
    rest.strip_suffix(')').map(str::trim).unwrap_or(text)
}

fn is_valid_https_url(url: &str) -> bool {
    let Some(rest) = url.strip_prefix("https://") else {
        return false;
    };
    if rest.is_empty()
        || rest
            .chars()
            .any(|ch| ch.is_ascii_whitespace() || ch.is_control())
    {
        return false;
    }
    let host_end = rest.find(['/', '?', '#']).unwrap_or(rest.len());
    let host = &rest[..host_end];
    !host.is_empty()
        && host.contains('.')
        && !host.starts_with('.')
        && !host.ends_with('.')
        && host.split('.').all(|label| !label.is_empty())
}

/// Parse post and thread-part entries from a Markdown plan document.
pub fn parse_plan(contents: &str) -> Result<Vec<PostEntry>, String> {
    let mut posts: Vec<PostEntry> = Vec::new();
    let mut in_code_fence = false;
    let mut thread_heading_level: Option<usize> = None;
    let mut thread_platform: Option<String> = None;
    let mut active_entry: Option<PendingEntry> = None;

    for raw_line in contents.lines() {
        let trimmed = raw_line.trim();
        if is_code_fence(trimmed) {
            in_code_fence = !in_code_fence;
            if let Some(entry) = active_entry.as_mut() {
                entry.in_metadata_header = false;
                entry.body_lines.push(raw_line.to_owned());
            }
            continue;
        }

        if !in_code_fence {
            if let Some((level, title)) = parse_markdown_heading(trimmed) {
                if level >= 2 {
                    flush_pending_entry(&mut active_entry, &mut posts);
                    if let Some(parent_level) = thread_heading_level {
                        if level <= parent_level {
                            thread_heading_level = None;
                            thread_platform = None;
                        }
                    }

                    let in_thread = thread_heading_level.is_some();
                    if is_thread_part_heading(title, in_thread) {
                        active_entry = Some(PendingEntry {
                            id: title.to_owned(),
                            platform: thread_platform.clone(),
                            sources: Vec::new(),
                            body_lines: Vec::new(),
                            in_metadata_header: true,
                            is_thread_container: false,
                        });
                    } else if is_thread_container_heading(title) {
                        thread_heading_level = Some(level);
                        thread_platform = None;
                        active_entry = Some(PendingEntry {
                            id: title.to_owned(),
                            platform: None,
                            sources: Vec::new(),
                            body_lines: Vec::new(),
                            in_metadata_header: true,
                            is_thread_container: true,
                        });
                    } else if is_post_heading(title) {
                        active_entry = Some(PendingEntry {
                            id: title.to_owned(),
                            platform: None,
                            sources: Vec::new(),
                            body_lines: Vec::new(),
                            in_metadata_header: true,
                            is_thread_container: false,
                        });
                    }
                    continue;
                }
            }
        }

        let Some(entry) = active_entry.as_mut() else {
            continue;
        };

        if !in_code_fence && entry.in_metadata_header {
            if trimmed.is_empty() {
                continue;
            }
            if let Some((key, value)) = parse_metadata_pair(trimmed) {
                match key.as_str() {
                    "platform" => {
                        let normalized = strip_inline_wrappers(value).to_ascii_lowercase();
                        let platform = (!normalized.is_empty()).then_some(normalized);
                        if entry.is_thread_container {
                            thread_platform = platform.clone();
                        }
                        entry.platform = platform;
                        continue;
                    }
                    "sources" | "source" | "facts" => {
                        for source in parse_sources_value(value) {
                            push_unique(&mut entry.sources, source);
                        }
                        continue;
                    }
                    _ => {}
                }
            }
            entry.in_metadata_header = false;
        }

        entry.body_lines.push(raw_line.to_owned());
    }

    flush_pending_entry(&mut active_entry, &mut posts);

    if posts.is_empty() {
        return Err(
            "no post or thread-part entries found (expected headings such as '## Post 1' or '### Thread Part 1/3')"
                .to_owned(),
        );
    }

    Ok(posts)
}

fn flush_pending_entry(entry_slot: &mut Option<PendingEntry>, posts: &mut Vec<PostEntry>) {
    let Some(mut entry) = entry_slot.take() else {
        return;
    };
    trim_body_lines(&mut entry.body_lines);
    let body = entry.body_lines.join("\n");

    if entry.is_thread_container && body.is_empty() {
        return;
    }

    for cited_id in extract_inline_fact_citations(&body) {
        push_unique(&mut entry.sources, cited_id);
    }
    let needs_source_markers = extract_needs_source_markers(&body);

    posts.push(PostEntry {
        id: entry.id,
        platform: entry.platform,
        sources: entry.sources,
        body,
        needs_source_markers,
    });
}

fn trim_body_lines(lines: &mut Vec<String>) {
    while lines.first().is_some_and(|line| line.trim().is_empty()) {
        lines.remove(0);
    }
    while lines
        .last()
        .is_some_and(|line| line.trim().is_empty() || is_horizontal_rule(line.trim()))
    {
        lines.pop();
    }
}

fn is_horizontal_rule(trimmed: &str) -> bool {
    if trimmed.len() < 3 {
        return false;
    }
    let mut chars = trimmed.chars();
    let Some(first) = chars.next() else {
        return false;
    };
    matches!(first, '-' | '*' | '_') && chars.all(|ch| ch == first)
}

fn is_thread_part_heading(title: &str, in_thread: bool) -> bool {
    let lower = title.to_ascii_lowercase();
    if starts_with_keyword(&lower, "thread part") {
        return true;
    }
    in_thread && starts_with_keyword(&lower, "part")
}

fn is_thread_container_heading(title: &str) -> bool {
    let lower = title.to_ascii_lowercase();
    starts_with_keyword(&lower, "thread") && !starts_with_keyword(&lower, "thread part")
}

fn is_post_heading(title: &str) -> bool {
    let lower = title.to_ascii_lowercase();
    starts_with_keyword(&lower, "post")
}

fn starts_with_keyword(lower: &str, keyword: &str) -> bool {
    let Some(rest) = lower.strip_prefix(keyword) else {
        return false;
    };
    match rest.chars().next() {
        None => true,
        Some(ch) => ch.is_ascii_whitespace() || matches!(ch, ':' | '-' | '#'),
    }
}

fn parse_sources_value(value: &str) -> Vec<String> {
    let mut sources = Vec::new();
    for raw_token in value.split(|ch: char| ch == ',' || ch == ';' || ch.is_ascii_whitespace()) {
        let token = strip_fact_id_wrappers(raw_token);
        if token.is_empty() {
            continue;
        }
        let lower = token.to_ascii_lowercase();
        if matches!(lower.as_str(), "none" | "n/a" | "na") {
            continue;
        }
        sources.push(token.to_owned());
    }
    sources
}

fn parse_metadata_pair(trimmed: &str) -> Option<(String, &str)> {
    let (without_bullet, _is_bullet) = strip_bullet_prefix(trimmed);
    let colon = without_bullet.find(':')?;
    let raw_key = without_bullet[..colon].trim();
    let raw_value = without_bullet[colon + 1..].trim();
    let key = raw_key
        .trim_matches(|ch: char| ch == '*' || ch == '_' || ch == '`')
        .trim()
        .to_ascii_lowercase()
        .replace([' ', '-'], "_");
    let value = raw_value
        .strip_prefix("**")
        .or_else(|| raw_value.strip_prefix("__"))
        .unwrap_or(raw_value)
        .trim();
    if key.is_empty() {
        return None;
    }
    Some((key, value))
}

fn parse_markdown_heading(trimmed: &str) -> Option<(usize, &str)> {
    let level = trimmed.bytes().take_while(|byte| *byte == b'#').count();
    if !(1..=6).contains(&level) {
        return None;
    }
    let rest = trimmed[level..].strip_prefix(' ')?;
    let title = rest.trim().trim_end_matches('#').trim();
    (!title.is_empty()).then_some((level, title))
}

fn is_code_fence(trimmed: &str) -> bool {
    trimmed.starts_with("```") || trimmed.starts_with("~~~")
}

fn split_markdown_table_row(trimmed: &str) -> Vec<String> {
    let inner = trimmed
        .strip_prefix('|')
        .unwrap_or(trimmed)
        .strip_suffix('|')
        .unwrap_or(trimmed.strip_prefix('|').unwrap_or(trimmed));
    inner
        .split('|')
        .map(|cell| cell.trim().to_owned())
        .collect()
}

fn is_markdown_separator_row(cells: &[String]) -> bool {
    !cells.is_empty()
        && cells.iter().all(|cell| {
            let trimmed = cell.trim();
            !trimmed.is_empty()
                && trimmed
                    .chars()
                    .all(|ch| ch == '-' || ch == ':' || ch.is_ascii_whitespace())
                && trimmed.contains('-')
        })
}

fn strip_inline_wrappers(text: &str) -> &str {
    let mut current = text.trim();
    loop {
        let next = current
            .strip_prefix("**")
            .and_then(|s| s.strip_suffix("**"))
            .or_else(|| {
                current
                    .strip_prefix("__")
                    .and_then(|s| s.strip_suffix("__"))
            })
            .or_else(|| current.strip_prefix('`').and_then(|s| s.strip_suffix('`')))
            .map(str::trim);
        match next {
            Some(stripped) => current = stripped,
            None => break,
        }
    }
    current
}

fn push_unique(items: &mut Vec<String>, value: String) {
    if !items.iter().any(|existing| existing == &value) {
        items.push(value);
    }
}

/// Validate parsed plan entries against facts and verified platform limits.
pub fn validate_plan(
    facts: &BTreeMap<String, Fact>,
    limits: &BTreeMap<String, PlatformLimit>,
    posts: &[PostEntry],
) -> ValidationReport {
    let mut violations = Vec::new();
    let mut needs_source_markers = Vec::new();

    for post in posts {
        validate_post_hidden_unicode(post, &mut violations);
        validate_post_platform_and_limit(post, limits, &mut violations);
        validate_post_facts_and_numbers(post, facts, &mut violations);
        validate_post_growth_claims(post, &mut violations);

        let markers = if post.needs_source_markers.is_empty() {
            extract_needs_source_markers(&post.body)
        } else {
            post.needs_source_markers.clone()
        };
        for detail in markers {
            needs_source_markers.push(NeedsSourceMarker {
                post_id: post.id.clone(),
                detail,
            });
        }
    }

    ValidationReport {
        facts_count: facts.len(),
        verified_platforms_count: limits.len(),
        posts_count: posts.len(),
        needs_source_count: needs_source_markers.len(),
        needs_source_markers,
        violations,
    }
}

fn is_terminal_control(ch: char) -> bool {
    matches!(ch as u32, 0x00..=0x1F | 0x7F..=0x9F)
}

fn is_invisible_bidi_or_tag(ch: char) -> bool {
    matches!(
        ch as u32,
        0x00AD
            | 0x061C
            | 0x180E
            | 0x200B..=0x200F
            | 0x202A..=0x202E
            | 0x2060..=0x2069
            | 0x3164
            | 0xFEFF
            | 0xE0000..=0xE007F
            | 0xE0100..=0xE01EF
    )
}

fn is_emoji_base_or_modifier(ch: char) -> bool {
    matches!(
        ch as u32,
        0x2194..=0x2199
            | 0x21A9..=0x21AA
            | 0x231A..=0x231B
            | 0x2328
            | 0x23CF
            | 0x23E9..=0x23F3
            | 0x23F8..=0x23FA
            | 0x2600..=0x27BF
            | 0x2934..=0x2935
            | 0x2B05..=0x2B07
            | 0x2B1B..=0x2B1C
            | 0x2B50
            | 0x2B55
            | 0x3030
            | 0x303D
            | 0x3297
            | 0x3299
            | 0x1F000..=0x1FAFF
    )
}

fn is_emoji_zwj_at(chars: &[char], index: usize) -> bool {
    if chars[index] != '\u{200D}' || index == 0 || index + 1 >= chars.len() {
        return false;
    }
    let mut prev_index = index - 1;
    if chars[prev_index] == '\u{FE0F}' {
        if prev_index == 0 {
            return false;
        }
        prev_index -= 1;
    }
    is_emoji_base_or_modifier(chars[prev_index]) && is_emoji_base_or_modifier(chars[index + 1])
}

fn format_code_point(ch: char) -> String {
    let code = ch as u32;
    if code <= 0xFFFF {
        format!("<U+{code:04X}>")
    } else {
        format!("<U+{code:05X}>")
    }
}

fn escape_display_text(text: &str) -> String {
    if !text
        .chars()
        .any(|ch| is_terminal_control(ch) || is_invisible_bidi_or_tag(ch))
    {
        return text.to_owned();
    }
    let chars: Vec<char> = text.chars().collect();
    let mut output = String::with_capacity(text.len());
    for (index, &ch) in chars.iter().enumerate() {
        let is_hidden = is_invisible_bidi_or_tag(ch) && !is_emoji_zwj_at(&chars, index);
        if is_terminal_control(ch) || is_hidden {
            output.push_str(&format_code_point(ch));
        } else {
            output.push(ch);
        }
    }
    output
}

fn strip_hidden_unicode(text: &str) -> String {
    if !text.chars().any(is_invisible_bidi_or_tag) {
        return text.to_owned();
    }
    let chars: Vec<char> = text.chars().collect();
    let mut output = String::with_capacity(text.len());
    for (index, &ch) in chars.iter().enumerate() {
        if is_invisible_bidi_or_tag(ch) && !is_emoji_zwj_at(&chars, index) {
            continue;
        }
        output.push(ch);
    }
    output
}

fn collect_hidden_unicode(text: &str, unique: &mut BTreeSet<char>, total_count: &mut usize) {
    if !text.chars().any(is_invisible_bidi_or_tag) {
        return;
    }
    let chars: Vec<char> = text.chars().collect();
    for (index, &ch) in chars.iter().enumerate() {
        if is_invisible_bidi_or_tag(ch) && !is_emoji_zwj_at(&chars, index) {
            *total_count += 1;
            unique.insert(ch);
        }
    }
}

fn validate_post_hidden_unicode(post: &PostEntry, violations: &mut Vec<Violation>) {
    let mut unique: BTreeSet<char> = BTreeSet::new();
    let mut total_count = 0usize;

    collect_hidden_unicode(&post.id, &mut unique, &mut total_count);
    if let Some(platform) = post.platform.as_deref() {
        collect_hidden_unicode(platform, &mut unique, &mut total_count);
    }
    for source in &post.sources {
        collect_hidden_unicode(source, &mut unique, &mut total_count);
    }
    collect_hidden_unicode(&post.body, &mut unique, &mut total_count);

    if total_count == 0 {
        return;
    }

    let mut labels: Vec<String> = unique
        .iter()
        .take(MAX_REPORTED_HIDDEN_CODE_POINTS)
        .map(|&ch| format_code_point(ch))
        .collect();
    if unique.len() > MAX_REPORTED_HIDDEN_CODE_POINTS {
        labels.push(format!(
            "... (+{} more unique)",
            unique.len() - MAX_REPORTED_HIDDEN_CODE_POINTS
        ));
    }

    let noun = if total_count == 1 {
        "character"
    } else {
        "characters"
    };
    violations.push(Violation {
        post_id: post.id.clone(),
        rule: "hidden_unicode".to_owned(),
        message: format!(
            "contains {total_count} hidden non-emoji invisible/bidi/tag Unicode {noun}: {}",
            labels.join(", ")
        ),
    });
}

fn validate_post_platform_and_limit(
    post: &PostEntry,
    limits: &BTreeMap<String, PlatformLimit>,
    violations: &mut Vec<Violation>,
) {
    let Some(raw_platform) = post.platform.as_deref() else {
        violations.push(Violation {
            post_id: post.id.clone(),
            rule: "unverified_platform".to_owned(),
            message: "missing Platform metadata".to_owned(),
        });
        return;
    };
    let platform = raw_platform.trim().to_ascii_lowercase();
    let Some(limit) = limits.get(&platform) else {
        violations.push(Violation {
            post_id: post.id.clone(),
            rule: "unverified_platform".to_owned(),
            message: format!("platform \"{platform}\" is not in verified platform limits"),
        });
        return;
    };

    let publishable = strip_tags_for_char_count(&post.body);
    let actual_chars = publishable.chars().count();
    if actual_chars > limit.max_chars {
        violations.push(Violation {
            post_id: post.id.clone(),
            rule: "exceeds_char_limit".to_owned(),
            message: format!(
                "platform \"{platform}\" body length {actual_chars} exceeds max_chars {}",
                limit.max_chars
            ),
        });
    }
}

fn validate_post_facts_and_numbers(
    post: &PostEntry,
    facts: &BTreeMap<String, Fact>,
    violations: &mut Vec<Violation>,
) {
    let mut cited_ids = post.sources.clone();
    for inline_id in extract_inline_fact_citations(&post.body) {
        push_unique(&mut cited_ids, inline_id);
    }

    let mut valid_cited_ids: Vec<String> = Vec::new();
    let mut grounded_numbers: BTreeSet<&str> = BTreeSet::new();

    for fact_id in cited_ids {
        match facts.get(&fact_id) {
            Some(fact) => {
                for number in &fact.numbers {
                    grounded_numbers.insert(number.as_str());
                }
                valid_cited_ids.push(fact_id);
            }
            None => {
                violations.push(Violation {
                    post_id: post.id.clone(),
                    rule: "unknown_fact_id".to_owned(),
                    message: format!("unknown fact ID \"{fact_id}\" is not defined in facts file"),
                });
            }
        }
    }

    let normalized_body = strip_hidden_unicode(&post.body);
    let body_without_citations = strip_fact_citation_tags(&normalized_body);
    let mut reported_numbers: BTreeSet<String> = BTreeSet::new();
    for line in body_without_citations.lines() {
        for number in extract_numbers(line, true) {
            if grounded_numbers.contains(number.normalized.as_str()) {
                continue;
            }
            if !reported_numbers.insert(number.normalized.clone()) {
                continue;
            }
            let message = if valid_cited_ids.is_empty() {
                format!(
                    "number \"{}\" is not grounded in any cited fact (post cites no valid facts)",
                    number.raw
                )
            } else {
                format!(
                    "number \"{}\" is not grounded in cited facts ({})",
                    number.raw,
                    valid_cited_ids.join(", ")
                )
            };
            violations.push(Violation {
                post_id: post.id.clone(),
                rule: "ungrounded_number".to_owned(),
                message,
            });
        }
    }
}

fn validate_post_growth_claims(post: &PostEntry, violations: &mut Vec<Violation>) {
    let without_hidden = strip_hidden_unicode(&post.body);
    let normalized = collapse_whitespace_lowercase(&without_hidden);
    for phrase in FORBIDDEN_UNBACKED_CLAIMS {
        if contains_phrase_with_leading_boundary(&normalized, phrase) {
            violations.push(Violation {
                post_id: post.id.clone(),
                rule: "unbacked_growth_claim".to_owned(),
                message: format!("contains unbacked growth or virality claim \"{phrase}\""),
            });
        }
    }
}

fn collapse_whitespace_lowercase(text: &str) -> String {
    let mut output = String::with_capacity(text.len());
    let mut prev_was_space = true;
    for ch in text.chars() {
        if ch.is_whitespace() {
            if !prev_was_space {
                output.push(' ');
                prev_was_space = true;
            }
        } else {
            for lower in ch.to_lowercase() {
                output.push(lower);
            }
            prev_was_space = false;
        }
    }
    if output.ends_with(' ') {
        output.pop();
    }
    output
}

fn contains_phrase_with_leading_boundary(haystack: &str, needle: &str) -> bool {
    let mut offset = 0usize;
    while let Some(pos) = haystack[offset..].find(needle) {
        let absolute = offset + pos;
        let has_boundary = absolute == 0
            || !haystack[..absolute]
                .chars()
                .next_back()
                .is_some_and(char::is_alphanumeric);
        if has_boundary {
            return true;
        }
        let step = haystack[absolute..]
            .chars()
            .next()
            .map_or(1, char::len_utf8);
        offset = absolute + step;
    }
    false
}

fn collect_normalized_numbers(text: &str, skip_thread_markers: bool) -> BTreeSet<String> {
    let mut numbers = BTreeSet::new();
    for line in text.lines() {
        for extracted in extract_numbers(line, skip_thread_markers) {
            numbers.insert(extracted.normalized);
        }
    }
    numbers
}

fn extract_numbers(line: &str, skip_thread_markers: bool) -> Vec<ExtractedNumber<'_>> {
    let bytes = line.as_bytes();
    let mut results = Vec::new();
    let mut index = 0usize;

    while index < bytes.len() {
        if !bytes[index].is_ascii_digit() {
            index += 1;
            continue;
        }

        if skip_thread_markers {
            if let Some(marker_end) = match_thread_marker_end(line, index) {
                index = marker_end;
                continue;
            }
        }

        let mut end = consume_ascii_digits(bytes, index);
        loop {
            if end < bytes.len()
                && bytes[end] == b','
                && end + 3 < bytes.len()
                && bytes[end + 1..end + 4]
                    .iter()
                    .all(|byte| byte.is_ascii_digit())
                && (end + 4 == bytes.len() || !bytes[end + 4].is_ascii_digit())
            {
                end += 4;
                continue;
            }
            if end < bytes.len()
                && bytes[end] == b'.'
                && end + 1 < bytes.len()
                && bytes[end + 1].is_ascii_digit()
            {
                end = consume_ascii_digits(bytes, end + 1);
                continue;
            }
            break;
        }
        if end < bytes.len() && bytes[end] == b'%' {
            end += 1;
        }

        let raw = &line[index..end];
        results.push(ExtractedNumber {
            raw,
            normalized: raw.replace(',', ""),
        });
        index = end;
    }

    results
}

fn match_thread_marker_end(line: &str, start: usize) -> Option<usize> {
    let bytes = line.as_bytes();
    let num_end = consume_ascii_digits(bytes, start);
    if num_end == start || num_end >= bytes.len() || bytes[num_end] != b'/' {
        return None;
    }
    let den_start = num_end + 1;
    let den_end = consume_ascii_digits(bytes, den_start);
    if den_end == den_start {
        return None;
    }

    let prev = if start == 0 {
        None
    } else {
        line[..start].chars().next_back()
    };
    let next = line[den_end..].chars().next();

    let prev_blocks = prev.is_some_and(|ch| {
        ch.is_ascii_alphanumeric() || matches!(ch, '$' | '£' | '€' | '.' | ',' | '/' | '-')
    });
    let next_blocks = next
        .is_some_and(|ch| ch.is_ascii_alphanumeric() || matches!(ch, '%' | '.' | ',' | '/' | '-'));
    if prev_blocks || next_blocks {
        return None;
    }

    let numerator = line[start..num_end].parse::<u64>().ok()?;
    let denominator = line[den_start..den_end].parse::<u64>().ok()?;
    if numerator == 0 || denominator < 2 || numerator > denominator {
        return None;
    }

    let wrapped = matches!(
        (prev, next),
        (Some('('), Some(')')) | (Some('['), Some(']'))
    );
    let prefix = line[..start].trim();
    let prefix_lower = prefix.to_ascii_lowercase();
    let at_line_start = (prefix.is_empty() || matches!(prefix_lower.as_str(), "thread" | "part"))
        && matches!(next, None | Some(':') | Some(' ') | Some('\t'));
    let suffix = line[den_end..].trim();
    let at_line_end = suffix.is_empty() || suffix == ".";

    (wrapped || at_line_start || at_line_end).then_some(den_end)
}

fn consume_ascii_digits(bytes: &[u8], start: usize) -> usize {
    let mut index = start;
    while index < bytes.len() && bytes[index].is_ascii_digit() {
        index += 1;
    }
    index
}

fn extract_inline_fact_citations(body: &str) -> Vec<String> {
    let mut ids = Vec::new();
    let mut cursor = 0usize;

    while let Some(rel_open) = body[cursor..].find('[') {
        let open = cursor + rel_open;
        let Some(rel_close) = body[open + 1..].find(']') else {
            break;
        };
        let close = open + 1 + rel_close;
        let inner = &body[open + 1..close];
        if let Some(parsed_ids) = parse_bracket_citation_ids(inner) {
            for fact_id in parsed_ids {
                push_unique(&mut ids, fact_id);
            }
        }
        cursor = close + 1;
    }

    ids
}

fn parse_bracket_citation_ids(inner: &str) -> Option<Vec<String>> {
    let tokens: Vec<&str> = inner
        .split(|ch: char| ch == ',' || ch == ';' || ch.is_ascii_whitespace())
        .filter(|token| !token.is_empty())
        .collect();
    if tokens.is_empty() {
        return None;
    }
    if tokens.iter().all(|token| is_fact_id(token)) {
        Some(tokens.into_iter().map(str::to_owned).collect())
    } else {
        None
    }
}

fn extract_needs_source_markers(body: &str) -> Vec<String> {
    let mut markers = Vec::new();
    let mut cursor = 0usize;

    while let Some(rel_open) = body[cursor..].find('[') {
        let open = cursor + rel_open;
        let Some(rel_close) = body[open + 1..].find(']') else {
            break;
        };
        let close = open + 1 + rel_close;
        let inner = body[open + 1..close].trim();
        if let Some(detail) = strip_needs_source_prefix(inner) {
            markers.push(detail.to_owned());
        }
        cursor = close + 1;
    }

    markers
}

fn strip_needs_source_prefix(inner: &str) -> Option<&str> {
    const PREFIX: &str = "needs source:";
    if inner.len() < PREFIX.len() {
        return None;
    }
    let head = inner.get(..PREFIX.len())?;
    head.eq_ignore_ascii_case(PREFIX)
        .then(|| inner[PREFIX.len()..].trim())
}

fn strip_fact_citation_tags(body: &str) -> String {
    strip_bracket_tags(body, false)
}

fn strip_tags_for_char_count(body: &str) -> String {
    let stripped = strip_bracket_tags(body, true);
    let mut lines = Vec::new();
    for raw_line in stripped.lines() {
        let collapsed = collapse_horizontal_spaces(raw_line);
        if !collapsed.is_empty() {
            lines.push(collapsed);
        }
    }
    lines.join("\n")
}

fn strip_bracket_tags(body: &str, also_strip_needs_source: bool) -> String {
    let mut output = String::with_capacity(body.len());
    let mut cursor = 0usize;

    while let Some(rel_open) = body[cursor..].find('[') {
        let open = cursor + rel_open;
        output.push_str(&body[cursor..open]);
        let Some(rel_close) = body[open + 1..].find(']') else {
            output.push_str(&body[open..]);
            return output;
        };
        let close = open + 1 + rel_close;
        let inner = &body[open + 1..close];
        let is_citation = parse_bracket_citation_ids(inner).is_some();
        let is_needs_source =
            also_strip_needs_source && strip_needs_source_prefix(inner.trim()).is_some();
        if !is_citation && !is_needs_source {
            output.push_str(&body[open..=close]);
        }
        cursor = close + 1;
    }

    output.push_str(&body[cursor..]);
    output
}

fn collapse_horizontal_spaces(line: &str) -> String {
    let mut output = String::with_capacity(line.len());
    let mut prev_space = true;
    for ch in line.chars() {
        if ch == ' ' || ch == '\t' {
            if !prev_space {
                output.push(' ');
                prev_space = true;
            }
        } else {
            output.push(ch);
            prev_space = false;
        }
    }
    if output.ends_with(' ') {
        output.pop();
    }
    output
}

fn format_report_json(report: &ValidationReport) -> Result<String, String> {
    let mut root = BTreeMap::new();
    root.insert(
        "facts_count".to_owned(),
        JsonValue::Number(JsonNumber::U64(report.facts_count as u64)),
    );
    root.insert(
        "needs_source_count".to_owned(),
        JsonValue::Number(JsonNumber::U64(report.needs_source_count as u64)),
    );
    let markers = report
        .needs_source_markers
        .iter()
        .map(|marker| {
            let mut obj = BTreeMap::new();
            obj.insert(
                "detail".to_owned(),
                JsonValue::String(escape_display_text(&marker.detail)),
            );
            obj.insert(
                "post_id".to_owned(),
                JsonValue::String(escape_display_text(&marker.post_id)),
            );
            JsonValue::Object(obj)
        })
        .collect();
    root.insert("needs_source_markers".to_owned(), JsonValue::Array(markers));
    root.insert(
        "ok".to_owned(),
        JsonValue::Bool(report.violations.is_empty()),
    );
    root.insert(
        "posts_count".to_owned(),
        JsonValue::Number(JsonNumber::U64(report.posts_count as u64)),
    );
    root.insert(
        "verified_platforms_count".to_owned(),
        JsonValue::Number(JsonNumber::U64(report.verified_platforms_count as u64)),
    );
    root.insert(
        "violation_count".to_owned(),
        JsonValue::Number(JsonNumber::U64(report.violations.len() as u64)),
    );
    let violations = report
        .violations
        .iter()
        .map(|violation| {
            let mut obj = BTreeMap::new();
            obj.insert(
                "message".to_owned(),
                JsonValue::String(escape_display_text(&violation.message)),
            );
            obj.insert(
                "post_id".to_owned(),
                JsonValue::String(escape_display_text(&violation.post_id)),
            );
            obj.insert(
                "rule".to_owned(),
                JsonValue::String(escape_display_text(&violation.rule)),
            );
            JsonValue::Object(obj)
        })
        .collect();
    root.insert("violations".to_owned(), JsonValue::Array(violations));

    let encoded = JsonValue::Object(root).to_json().map_err(|error| {
        format!(
            "failed to serialize validation report JSON: {}",
            escape_display_text(&error.to_string())
        )
    })?;
    if encoded.len() > MAX_JSON_OUTPUT_BYTES {
        return Err(format!(
            "validation report JSON ({} bytes) exceeds maximum CLI output size of {MAX_JSON_OUTPUT_BYTES} bytes",
            encoded.len()
        ));
    }
    Ok(encoded)
}

fn format_report_text(report: &ValidationReport) -> String {
    let status = if report.violations.is_empty() {
        "PASS"
    } else {
        "FAIL"
    };
    let mut lines = vec![format!(
        "{status}: {} posts checked against {} facts and {} verified platforms ({} violations, {} needs_source_count)",
        report.posts_count,
        report.facts_count,
        report.verified_platforms_count,
        report.violations.len(),
        report.needs_source_count
    )];
    for violation in &report.violations {
        lines.push(format!(
            "- [{}] {}: {}",
            escape_display_text(&violation.post_id),
            escape_display_text(&violation.rule),
            escape_display_text(&violation.message)
        ));
    }
    for marker in &report.needs_source_markers {
        lines.push(format!(
            "needs-source [{}]: {}",
            escape_display_text(&marker.post_id),
            escape_display_text(&marker.detail)
        ));
    }
    lines.join("\n")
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
