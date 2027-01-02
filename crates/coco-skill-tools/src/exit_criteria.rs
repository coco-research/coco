//! Read-only linter for agent exit criteria in Markdown definitions (stdlib only).
#![forbid(unsafe_code)]

use std::collections::{BTreeMap, BTreeSet};
use std::fmt::Write as _;
use std::fs::{self, File};
use std::io::Read;
use std::path::{Path, PathBuf};

use coco_core::json::{JsonNumber, JsonValue, MAX_CLI_JSON_BYTES};

use crate::CliOutput;

/// Minimum number of binary checkable criteria required for a passing definition.
pub const MIN_CHECKABLE_CRITERIA: usize = 3;

/// Exact prompt emitted when an agent definition is blank or generic boilerplate.
pub const NEEDS_INPUT_PROMPT: &str = "[NEEDS INPUT: what is this agent's task?]";

const USAGE: &str = "usage: coco-skill-tools lint-exit-criteria <path-or-dir> [--json]";
const BLANK_OR_GENERIC_REASON: &str = "blank or generic agent definition";
const HIDDEN_UNICODE_REASON: &str = "contains hidden invisible or bidi Unicode characters";
const INVALID_UTF8_REASON: &str = "file is not valid UTF-8";
const MAX_AGENT_FILE_BYTES: usize = MAX_CLI_JSON_BYTES;
const MAX_WALK_DEPTH: usize = 64;
/// Reserve 1 byte for the trailing newline written by `println!` in `main.rs`.
const MAX_CLI_JSON_OUTPUT_BYTES: usize = MAX_CLI_JSON_BYTES - 1;

const VAGUE_TERMS: &[&str] = &[
    "good",
    "high quality",
    "high-quality",
    "robust",
    "appropriate",
    "thorough",
    "comprehensive",
];

const OUTCOME_PHRASES: &[&str] = &[
    "exit 0",
    "exits 0",
    "exits with 0",
    "exit code 0",
    "exits with status 0",
    "passes",
    "returns",
    "outputs",
];

const GENERIC_BOILERPLATE_PHRASES: &[&str] = &[
    "you are a helpful assistant",
    "you are a helpful ai assistant",
    "you are an ai assistant",
    "you are an assistant",
    "you are a general assistant",
    "you are a general-purpose assistant",
    "you are a general purpose assistant",
    "be helpful",
    "be a helpful assistant",
    "be helpful and concise",
    "be helpful and accurate",
    "help the user",
    "assist the user",
    "answer questions",
    "answer user questions",
    "help users with their tasks",
    "do whatever the user asks",
];

const SECTION_END_LABELS: &[&str] = &[
    "not done if",
    "not done when",
    "constraints",
    "rules",
    "scope",
    "non-goals",
    "inputs",
    "outputs",
    "notes",
    "escalation",
    "stop when",
    "fail when",
    "failure conditions",
    "verification",
    "examples",
    "references",
    "context",
    "task",
    "goal",
    "objective",
];

const SLASH_CONJUNCTIONS: &[&str] = &[
    "and/or",
    "yes/no",
    "pass/fail",
    "true/false",
    "read/write",
    "input/output",
    "on/off",
    "n/a",
    "either/or",
    "he/she",
    "i/o",
    "ci/cd",
    "ui/ux",
    "w/o",
    "a/b",
];

const KNOWN_FILE_EXTENSIONS: &[&str] = &[
    "md", "markdown", "txt", "json", "jsonl", "yaml", "yml", "toml", "xml", "csv", "tsv", "html",
    "htm", "css", "scss", "js", "jsx", "ts", "tsx", "mjs", "cjs", "py", "rs", "go", "java", "kt",
    "swift", "c", "cc", "cpp", "h", "hpp", "cs", "rb", "php", "sh", "bash", "zsh", "sql", "lock",
    "cfg", "conf", "ini", "env", "log", "diff", "patch", "pdf", "png", "jpg", "jpeg", "svg", "gif",
    "webp", "zip", "tar", "gz", "wasm", "proto", "graphql", "tf", "hcl",
];

const UNIT_SUFFIXES: &[&str] = &[
    "ms", "s", "sec", "secs", "min", "mins", "h", "hr", "hrs", "b", "kb", "mb", "gb", "px", "pt",
    "em", "rem", "x",
];

const NUMERIC_METRIC_LABELS: &[&str] = &[
    "exit", "status", "code", "errors", "warnings", "failures", "tests", "coverage", "count",
    "latency", "retries", "score",
];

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

struct ParsedArgs {
    target: PathBuf,
    json: bool,
    show_help: bool,
}

struct MarkdownTarget {
    display_path: String,
    disk_path: PathBuf,
}

struct LoadedMarkdown {
    content: String,
    invalid_utf8: bool,
}

/// Execute the `lint-exit-criteria` subcommand against CLI `args`.
pub fn run_cli(args: &[String]) -> CliOutput {
    let parsed = match parse_args(args) {
        Ok(parsed) => parsed,
        Err(error) => return CliOutput::error(error),
    };
    if parsed.show_help {
        return CliOutput::ok(USAGE.to_owned());
    }
    let report = match lint_path(&parsed.target) {
        Ok(report) => report,
        Err(error) => return CliOutput::error(error),
    };
    let stdout = if parsed.json {
        match encode_report_json_with_limit(&report, MAX_CLI_JSON_OUTPUT_BYTES) {
            Ok(encoded) => encoded,
            Err(error) => return CliOutput::error(error),
        }
    } else {
        format_text_report(&report)
    };
    CliOutput {
        exit_code: if report.passed { 0 } else { 1 },
        stdout,
        stderr: String::new(),
    }
}

fn parse_args(args: &[String]) -> Result<ParsedArgs, String> {
    let mut target: Option<PathBuf> = None;
    let mut json = false;

    for arg in args {
        match arg.as_str() {
            "-h" | "--help" => {
                return Ok(ParsedArgs {
                    target: PathBuf::new(),
                    json: false,
                    show_help: true,
                });
            }
            "--json" => json = true,
            flag if flag.starts_with('-') => {
                let safe_flag = escape_display_text(flag);
                return Err(format!(
                    "unknown flag for lint-exit-criteria: {safe_flag}\n{USAGE}"
                ));
            }
            value => {
                if value.is_empty() {
                    return Err(format!("path argument must not be empty\n{USAGE}"));
                }
                if target.is_some() {
                    return Err(format!("expected a single <path-or-dir> argument\n{USAGE}"));
                }
                target = Some(PathBuf::from(value));
            }
        }
    }

    let Some(target) = target else {
        return Err(format!("missing <path-or-dir> argument\n{USAGE}"));
    };
    Ok(ParsedArgs {
        target,
        json,
        show_help: false,
    })
}

/// Lint a single Markdown file or directory tree strictly read-only.
pub fn lint_path(target: &Path) -> Result<LintReport, String> {
    let targets = collect_markdown_files(target)?;
    let mut files = Vec::with_capacity(targets.len());
    let mut passed_files = 0usize;
    let mut failed_files = 0usize;

    for entry in targets {
        let loaded = read_bounded_markdown_file(&entry.disk_path, &entry.display_path)?;
        let file_report =
            lint_markdown_with_flags(entry.display_path, &loaded.content, loaded.invalid_utf8);
        if file_report.status == "PASS" {
            passed_files += 1;
        } else {
            failed_files += 1;
        }
        files.push(file_report);
    }

    Ok(LintReport {
        passed: failed_files == 0,
        total_files: files.len(),
        passed_files,
        failed_files,
        truncated: false,
        files,
    })
}

fn collect_markdown_files(target: &Path) -> Result<Vec<MarkdownTarget>, String> {
    let display = target.to_string_lossy();
    let safe_display = escape_display_text(&display);
    let metadata = fs::symlink_metadata(target)
        .map_err(|error| format!("failed to inspect {safe_display}: {error}"))?;
    if metadata.file_type().is_symlink() {
        return Err(format!("refusing to follow symlink: {safe_display}"));
    }

    if metadata.is_file() {
        if !is_markdown_path(target) {
            return Err(format!("expected a .md file or directory: {safe_display}"));
        }
        return Ok(vec![MarkdownTarget {
            display_path: display.into_owned(),
            disk_path: target.to_path_buf(),
        }]);
    }

    if !metadata.is_dir() {
        return Err(format!(
            "target is neither a regular file nor a directory: {safe_display}"
        ));
    }

    let canonical_root = fs::canonicalize(target)
        .map_err(|error| format!("failed to resolve directory {safe_display}: {error}"))?;
    let mut collected = Vec::new();
    walk_directory(&canonical_root, target, String::new(), 0, &mut collected)?;
    collected.sort_by(|left, right| left.display_path.cmp(&right.display_path));

    if collected.is_empty() {
        return Err(format!("no .md files found in {safe_display}"));
    }
    Ok(collected)
}

fn walk_directory(
    canonical_root: &Path,
    current_dir: &Path,
    relative_prefix: String,
    depth: usize,
    collected: &mut Vec<MarkdownTarget>,
) -> Result<(), String> {
    if depth > MAX_WALK_DEPTH {
        return Err(format!(
            "directory nesting exceeded maximum depth of {MAX_WALK_DEPTH}"
        ));
    }

    let current_display = escape_display_text(&current_dir.to_string_lossy());
    let read_dir = fs::read_dir(current_dir)
        .map_err(|error| format!("failed to read directory {current_display}: {error}"))?;
    let mut entries = Vec::new();
    for item in read_dir {
        let entry = item.map_err(|error| {
            format!("failed to read directory entry in {current_display}: {error}")
        })?;
        entries.push((entry.file_name(), entry.path()));
    }
    entries.sort_by(|left, right| left.0.cmp(&right.0));

    for (file_name, entry_path) in entries {
        let segment = file_name.to_string_lossy();
        let relative_path = if relative_prefix.is_empty() {
            segment.into_owned()
        } else {
            format!("{relative_prefix}/{segment}")
        };
        let safe_relative = escape_display_text(&relative_path);

        let metadata = fs::symlink_metadata(&entry_path)
            .map_err(|error| format!("failed to inspect {safe_relative}: {error}"))?;
        if metadata.file_type().is_symlink() {
            return Err(format!("refusing to follow symlink: {safe_relative}"));
        }

        let canonical_entry = fs::canonicalize(&entry_path)
            .map_err(|error| format!("failed to resolve {safe_relative}: {error}"))?;
        if !canonical_entry.starts_with(canonical_root) {
            return Err(format!(
                "refusing to read path outside target directory: {safe_relative}"
            ));
        }

        if metadata.is_dir() {
            walk_directory(
                canonical_root,
                &entry_path,
                relative_path,
                depth + 1,
                collected,
            )?;
        } else if metadata.is_file() && is_markdown_path(&entry_path) {
            collected.push(MarkdownTarget {
                display_path: relative_path,
                disk_path: entry_path,
            });
        }
    }

    Ok(())
}

fn is_markdown_path(path: &Path) -> bool {
    path.extension()
        .and_then(|ext| ext.to_str())
        .is_some_and(|ext| ext.eq_ignore_ascii_case("md"))
}

fn read_bounded_markdown_file(path: &Path, display_path: &str) -> Result<LoadedMarkdown, String> {
    let safe_path = escape_display_text(display_path);
    let file = File::open(path).map_err(|error| format!("failed to open {safe_path}: {error}"))?;
    let metadata = file
        .metadata()
        .map_err(|error| format!("failed to inspect {safe_path}: {error}"))?;
    if !metadata.is_file() {
        return Err(format!("{safe_path} is not a regular file"));
    }

    let max_read_bytes = (MAX_AGENT_FILE_BYTES as u64).saturating_add(1);
    let mut bytes = Vec::new();
    file.take(max_read_bytes)
        .read_to_end(&mut bytes)
        .map_err(|error| format!("failed to read {safe_path}: {error}"))?;
    if bytes.len() > MAX_AGENT_FILE_BYTES {
        return Err(format!(
            "{safe_path} exceeds maximum size of {MAX_AGENT_FILE_BYTES} bytes"
        ));
    }
    match String::from_utf8(bytes) {
        Ok(content) => Ok(LoadedMarkdown {
            content,
            invalid_utf8: false,
        }),
        Err(error) => {
            let lossy = String::from_utf8_lossy(error.as_bytes()).into_owned();
            Ok(LoadedMarkdown {
                content: lossy,
                invalid_utf8: true,
            })
        }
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
        0x203C
            | 0x2049
            | 0x2122
            | 0x2139
            | 0x2194..=0x2199
            | 0x21A9..=0x21AA
            | 0x231A..=0x231B
            | 0x2328
            | 0x23CF
            | 0x23E9..=0x23F3
            | 0x23F8..=0x23FA
            | 0x24C2
            | 0x25AA..=0x25AB
            | 0x25B6
            | 0x25C0
            | 0x25FB..=0x25FE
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

fn escape_display_text(text: &str) -> String {
    let mut escaped = String::with_capacity(text.len());
    for ch in text.chars() {
        if is_terminal_control(ch) || is_invisible_bidi_or_tag(ch) {
            let _ = write!(&mut escaped, "<U+{:04X}>", ch as u32);
        } else {
            escaped.push(ch);
        }
    }
    escaped
}

fn strip_hidden_unicode(content: &str) -> (String, bool) {
    if !content.chars().any(is_invisible_bidi_or_tag) {
        return (content.to_owned(), false);
    }

    let mut cleaned = String::with_capacity(content.len());
    let mut found_hidden = false;
    let mut prev_before_vs16: Option<char> = None;
    let mut prev: Option<char> = None;
    let mut iter = content.chars().peekable();

    while let Some(ch) = iter.next() {
        if is_invisible_bidi_or_tag(ch) {
            let prev_is_emoji = match prev {
                Some('\u{FE0F}') => prev_before_vs16.is_some_and(is_emoji_base_or_modifier),
                Some(previous) => is_emoji_base_or_modifier(previous),
                None => false,
            };
            let next_is_emoji = iter.peek().copied().is_some_and(is_emoji_base_or_modifier);
            if ch == '\u{200D}' && prev_is_emoji && next_is_emoji {
                cleaned.push(ch);
            } else {
                found_hidden = true;
            }
        } else {
            cleaned.push(ch);
        }
        prev_before_vs16 = prev;
        prev = Some(ch);
    }

    (cleaned, found_hidden)
}

/// Lint the raw Markdown text of one agent definition without filesystem I/O.
pub fn lint_markdown(path: String, content: &str) -> FileReport {
    lint_markdown_with_flags(path, content, false)
}

fn lint_markdown_with_flags(path: String, content: &str, invalid_utf8: bool) -> FileReport {
    let safe_path = escape_display_text(&path);
    let (normalized_content, has_hidden_unicode) = strip_hidden_unicode(content);
    let body = strip_yaml_frontmatter(&normalized_content);
    let (has_done_when, criteria) = extract_done_when_criteria(body);

    let mut extra_reasons = Vec::new();
    if invalid_utf8 {
        extra_reasons.push(INVALID_UTF8_REASON.to_owned());
    }
    if has_hidden_unicode {
        extra_reasons.push(HIDDEN_UNICODE_REASON.to_owned());
    }

    if !has_done_when && is_blank_or_generic(body) {
        let mut reasons = vec![BLANK_OR_GENERIC_REASON.to_owned()];
        reasons.extend(extra_reasons);
        return FileReport {
            path: safe_path,
            status: "FAIL",
            has_done_when: false,
            needs_input: true,
            message: NEEDS_INPUT_PROMPT.to_owned(),
            criteria_count: 0,
            checkable_count: 0,
            vague_count: 0,
            vague_terms: Vec::new(),
            reasons,
        };
    }

    if !has_done_when {
        let mut reasons = vec!["missing \"Done when\" section".to_owned()];
        reasons.extend(extra_reasons);
        return FileReport {
            path: safe_path,
            status: "FAIL",
            has_done_when: false,
            needs_input: false,
            message: String::new(),
            criteria_count: 0,
            checkable_count: 0,
            vague_count: 0,
            vague_terms: Vec::new(),
            reasons,
        };
    }

    let mut vague_count = 0usize;
    let mut unique_vague_terms = BTreeSet::new();
    let mut checkable_count = 0usize;

    for criterion in &criteria {
        let (item_vague_count, item_vague_terms) = find_vague_terms(criterion);
        vague_count += item_vague_count;
        unique_vague_terms.extend(item_vague_terms);
        if item_vague_count == 0 && is_binary_checkable(criterion) {
            checkable_count += 1;
        }
    }

    let vague_terms: Vec<String> = unique_vague_terms.into_iter().map(str::to_owned).collect();
    let mut reasons = Vec::new();
    if vague_count > 0 {
        let noun = if vague_count == 1 { "term" } else { "terms" };
        reasons.push(format!(
            "contains {vague_count} vague {noun}: {}",
            vague_terms.join(", ")
        ));
    }
    if checkable_count < MIN_CHECKABLE_CRITERIA {
        reasons.push(format!(
            "fewer than {MIN_CHECKABLE_CRITERIA} binary checkable items (found {checkable_count})"
        ));
    }
    reasons.extend(extra_reasons);

    let status = if reasons.is_empty() { "PASS" } else { "FAIL" };
    FileReport {
        path: safe_path,
        status,
        has_done_when: true,
        needs_input: false,
        message: String::new(),
        criteria_count: criteria.len(),
        checkable_count,
        vague_count,
        vague_terms,
        reasons,
    }
}

fn strip_yaml_frontmatter(content: &str) -> &str {
    let Some((first_line, first_rest_offset)) = next_line_span(content, 0) else {
        return content;
    };
    if first_line.trim_end_matches([' ', '\t', '\r']) != "---" {
        return content;
    }

    let mut offset = first_rest_offset;
    while let Some((line, next_offset)) = next_line_span(content, offset) {
        let trimmed = line.trim_end_matches([' ', '\t', '\r']);
        if trimmed == "---" || trimmed == "..." {
            return &content[next_offset..];
        }
        offset = next_offset;
    }
    content
}

fn next_line_span(text: &str, start: usize) -> Option<(&str, usize)> {
    if start >= text.len() {
        return None;
    }
    let slice = &text[start..];
    match slice.find('\n') {
        Some(rel_newline) => {
            let line = &slice[..rel_newline];
            Some((line, start + rel_newline + 1))
        }
        None => Some((slice, text.len())),
    }
}

fn is_blank_or_generic(body: &str) -> bool {
    let trimmed = body.trim();
    if trimmed.is_empty() {
        return true;
    }
    if has_inline_code_span(trimmed) || has_concrete_path_or_filename(trimmed) {
        return false;
    }

    let content_lines: Vec<&str> = trimmed
        .lines()
        .map(str::trim)
        .filter(|line| !line.is_empty() && parse_atx_heading(line).is_none())
        .collect();
    if content_lines.is_empty() {
        return false;
    }

    let combined = content_lines.join(" ");
    if combined.split_whitespace().count() > 20 {
        return false;
    }

    let sentences: Vec<String> = combined
        .split(['.', '!', '\n'])
        .map(normalize_boilerplate_sentence)
        .filter(|sentence| !sentence.is_empty())
        .collect();
    !sentences.is_empty()
        && sentences
            .iter()
            .all(|sentence| GENERIC_BOILERPLATE_PHRASES.contains(&sentence.as_str()))
}

fn normalize_boilerplate_sentence(raw: &str) -> String {
    let stripped = raw.trim().trim_matches(|ch: char| {
        matches!(ch, '.' | '!' | ',' | ':' | ';' | '"' | '\'' | '*' | '_')
    });
    collapse_whitespace_lower(stripped)
}

fn extract_done_when_criteria(body: &str) -> (bool, Vec<String>) {
    let mut has_done_when = false;
    let mut in_done_when = false;
    let mut fence: Option<(u8, usize)> = None;
    let mut base_indent: Option<usize> = None;
    let mut had_blank_line = false;
    let mut criteria: Vec<String> = Vec::new();

    for raw_line in body.lines() {
        let line = raw_line.strip_suffix('\r').unwrap_or(raw_line);
        if update_fence_state(line, &mut fence) {
            continue;
        }
        if fence.is_some() {
            continue;
        }

        if is_done_when_header(line) {
            has_done_when = true;
            in_done_when = true;
            base_indent = None;
            had_blank_line = false;
            continue;
        }

        if !in_done_when {
            continue;
        }

        if line.trim().is_empty() {
            had_blank_line = true;
            continue;
        }

        if is_section_end_header(line) {
            in_done_when = false;
            base_indent = None;
            had_blank_line = false;
            continue;
        }

        if let Some((indent, item_text)) = parse_list_item(line) {
            let section_base = *base_indent.get_or_insert(indent);
            if indent <= section_base + 1 {
                criteria.push(item_text);
                had_blank_line = false;
            } else if let Some(active) = criteria.last_mut() {
                active.push(' ');
                active.push_str(&item_text);
                had_blank_line = false;
            }
            continue;
        }

        let indent = leading_indent_width(line);
        if !had_blank_line {
            if let (Some(section_base), Some(active)) = (base_indent, criteria.last_mut()) {
                if indent > section_base {
                    active.push(' ');
                    active.push_str(line.trim());
                }
            }
        }
        had_blank_line = false;
    }

    (has_done_when, criteria)
}

fn update_fence_state(line: &str, fence: &mut Option<(u8, usize)>) -> bool {
    let leading_spaces = line.bytes().take_while(|byte| *byte == b' ').count();
    if leading_spaces > 3 {
        return false;
    }
    let rest = &line.as_bytes()[leading_spaces..];
    let Some(&first) = rest.first() else {
        return false;
    };
    if first != b'`' && first != b'~' {
        return false;
    }
    let run_len = rest.iter().take_while(|byte| **byte == first).count();
    if run_len < 3 {
        return false;
    }

    match *fence {
        None => {
            *fence = Some((first, run_len));
            true
        }
        Some((open_char, open_len)) => {
            let after_run = &rest[run_len..];
            let only_whitespace = after_run.iter().all(|byte| matches!(*byte, b' ' | b'\t'));
            if first == open_char && run_len >= open_len && only_whitespace {
                *fence = None;
                true
            } else {
                false
            }
        }
    }
}

fn parse_atx_heading(line: &str) -> Option<&str> {
    let trimmed = line.trim_start_matches(' ');
    let leading_spaces = line.len() - trimmed.len();
    if leading_spaces > 3 {
        return None;
    }
    let hashes = trimmed.bytes().take_while(|byte| *byte == b'#').count();
    if !(1..=6).contains(&hashes) {
        return None;
    }
    let rest = &trimmed[hashes..];
    if !rest.starts_with([' ', '\t']) {
        return None;
    }
    let mut heading = rest.trim();
    if heading.ends_with('#') {
        let without_hashes = heading.trim_end_matches('#');
        if without_hashes.is_empty() || without_hashes.ends_with([' ', '\t']) {
            heading = without_hashes.trim_end();
        }
    }
    Some(heading)
}

fn unwrap_emphasis_label(raw: &str) -> Option<&str> {
    let trimmed = raw.trim();
    let without_outer_colon = trimmed.strip_suffix(':').unwrap_or(trimmed).trim();
    for marker in ["**", "__"] {
        if let Some(inner) = without_outer_colon
            .strip_prefix(marker)
            .and_then(|rest| rest.strip_suffix(marker))
        {
            if !inner.is_empty() && !inner.contains(marker) {
                return Some(inner.trim_end_matches(':').trim());
            }
        }
    }
    None
}

fn is_done_when_header(line: &str) -> bool {
    if let Some(heading) = parse_atx_heading(line) {
        let unwrapped = unwrap_emphasis_label(heading).unwrap_or(heading);
        let cleaned = unwrapped.trim_end_matches(':').trim();
        return collapse_whitespace_lower(cleaned) == "done when";
    }

    if let Some(bold_label) = unwrap_emphasis_label(line) {
        return collapse_whitespace_lower(bold_label) == "done when";
    }

    let trimmed = line.trim();
    if let Some(label) = trimmed.strip_suffix(':') {
        return collapse_whitespace_lower(label.trim()) == "done when";
    }
    false
}

fn is_section_end_header(line: &str) -> bool {
    if parse_atx_heading(line).is_some() {
        return true;
    }
    if unwrap_emphasis_label(line).is_some() {
        return true;
    }
    let trimmed = line.trim();
    if let Some(label) = trimmed.strip_suffix(':') {
        let normalized = collapse_whitespace_lower(label.trim());
        return SECTION_END_LABELS.contains(&normalized.as_str());
    }
    false
}

fn leading_indent_width(line: &str) -> usize {
    let mut width = 0usize;
    for ch in line.chars() {
        match ch {
            ' ' => width += 1,
            '\t' => width += 2,
            _ => break,
        }
    }
    width
}

fn parse_list_item(line: &str) -> Option<(usize, String)> {
    let indent = leading_indent_width(line);
    let trimmed = line.trim_start_matches([' ', '\t']);

    let after_marker = if let Some(rest) = trimmed
        .strip_prefix("- ")
        .or_else(|| trimmed.strip_prefix("* "))
        .or_else(|| trimmed.strip_prefix("+ "))
    {
        rest
    } else {
        let digit_count = trimmed.bytes().take_while(u8::is_ascii_digit).count();
        if digit_count == 0 {
            return None;
        }
        let rest = &trimmed[digit_count..];
        rest.strip_prefix(". ")
            .or_else(|| rest.strip_prefix(") "))?
    };

    let after_checkbox = after_marker
        .strip_prefix("[ ] ")
        .or_else(|| after_marker.strip_prefix("[x] "))
        .or_else(|| after_marker.strip_prefix("[X] "))
        .unwrap_or(after_marker);
    let cleaned = after_checkbox.trim();
    if cleaned.is_empty() {
        return None;
    }
    Some((indent, cleaned.to_owned()))
}

fn find_vague_terms(text: &str) -> (usize, Vec<&'static str>) {
    let normalized = collapse_whitespace_lower(text);
    let mut count = 0usize;
    let mut matched = Vec::new();

    for &term in VAGUE_TERMS {
        let hits = count_phrase_occurrences(&normalized, term);
        if hits > 0 {
            count += hits;
            matched.push(term);
        }
    }
    (count, matched)
}

fn count_phrase_occurrences(haystack: &str, needle: &str) -> usize {
    let mut count = 0usize;
    let mut search_from = 0usize;
    while let Some(rel_pos) = haystack[search_from..].find(needle) {
        let start = search_from + rel_pos;
        let end = start + needle.len();
        let before_is_word = haystack[..start]
            .chars()
            .next_back()
            .is_some_and(is_word_char);
        let after_is_word = haystack[end..].chars().next().is_some_and(is_word_char);
        if !before_is_word && !after_is_word {
            count += 1;
        }
        search_from = end;
    }
    count
}

fn is_word_char(ch: char) -> bool {
    ch.is_alphanumeric() || ch == '_'
}

fn collapse_whitespace_lower(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    let mut saw_whitespace = false;
    for ch in text.chars() {
        if ch.is_whitespace() {
            if !out.is_empty() {
                saw_whitespace = true;
            }
        } else {
            if saw_whitespace {
                out.push(' ');
                saw_whitespace = false;
            }
            for lower in ch.to_lowercase() {
                out.push(lower);
            }
        }
    }
    out
}

fn is_binary_checkable(criterion: &str) -> bool {
    has_command_or_outcome(criterion)
        || has_concrete_path_or_filename(criterion)
        || has_numeric_threshold(criterion)
}

fn has_command_or_outcome(text: &str) -> bool {
    if has_inline_code_span(text) {
        return true;
    }
    let normalized = collapse_whitespace_lower(text);
    OUTCOME_PHRASES
        .iter()
        .any(|phrase| count_phrase_occurrences(&normalized, phrase) > 0)
}

fn has_inline_code_span(text: &str) -> bool {
    let bytes = text.as_bytes();
    let mut index = 0usize;
    while index < bytes.len() {
        if bytes[index] != b'`' {
            index += 1;
            continue;
        }
        let open_end = index
            + bytes[index..]
                .iter()
                .take_while(|byte| **byte == b'`')
                .count();
        let fence_len = open_end - index;
        let mut cursor = open_end;
        let mut closed = false;
        while cursor < bytes.len() {
            if bytes[cursor] != b'`' {
                cursor += 1;
                continue;
            }
            let close_end = cursor
                + bytes[cursor..]
                    .iter()
                    .take_while(|byte| **byte == b'`')
                    .count();
            if close_end - cursor == fence_len {
                if !text[open_end..cursor].trim().is_empty() {
                    return true;
                }
                index = close_end;
                closed = true;
                break;
            }
            cursor = close_end;
        }
        if !closed {
            return false;
        }
    }
    false
}

fn trim_token_delimiters(raw: &str) -> &str {
    let trimmed = raw.trim_matches(|ch: char| {
        matches!(
            ch,
            '(' | ')'
                | '['
                | ']'
                | '{'
                | '}'
                | '<'
                | '>'
                | '"'
                | '\''
                | '`'
                | ','
                | ';'
                | ':'
                | '!'
                | '?'
        )
    });
    trimmed.trim_end_matches('.')
}

fn has_concrete_path_or_filename(text: &str) -> bool {
    for raw_token in text.split_whitespace() {
        let token = trim_token_delimiters(raw_token);
        if token.is_empty() {
            continue;
        }
        if looks_like_slash_path(token) || looks_like_filename(token) {
            return true;
        }
    }
    false
}

fn looks_like_slash_path(token: &str) -> bool {
    if !token.contains('/') || token.contains("://") || token.contains("//") || token == "/" {
        return false;
    }
    let lower = token.to_ascii_lowercase();
    if SLASH_CONJUNCTIONS.contains(&lower.as_str()) {
        return false;
    }
    let is_valid_char = |byte: u8| {
        byte.is_ascii_alphanumeric() || matches!(byte, b'/' | b'.' | b'_' | b'-' | b'+' | b'~')
    };
    if !token.bytes().all(is_valid_char) {
        return false;
    }
    let has_alnum = token.bytes().any(|byte| byte.is_ascii_alphanumeric());
    if !has_alnum {
        return false;
    }
    let non_empty_segments: Vec<&str> = token
        .split('/')
        .filter(|segment| !segment.is_empty())
        .collect();
    !non_empty_segments.is_empty()
}

fn looks_like_filename(token: &str) -> bool {
    if token.starts_with('.') || token.ends_with('.') || !token.contains('.') {
        return false;
    }
    let is_valid_char =
        |byte: u8| byte.is_ascii_alphanumeric() || matches!(byte, b'.' | b'_' | b'-');
    if !token.bytes().all(is_valid_char) {
        return false;
    }
    let Some((stem, extension)) = token.rsplit_once('.') else {
        return false;
    };
    if !stem.bytes().any(|byte| byte.is_ascii_alphanumeric()) {
        return false;
    }
    let lower_ext = extension.to_ascii_lowercase();
    KNOWN_FILE_EXTENSIONS.contains(&lower_ext.as_str())
}

fn has_numeric_threshold(text: &str) -> bool {
    let tokens: Vec<&str> = text
        .split_whitespace()
        .map(trim_token_delimiters)
        .filter(|token| !token.is_empty())
        .collect();

    for (index, token) in tokens.iter().enumerate() {
        if let Some(after_op) = strip_comparison_prefix(token) {
            if !after_op.is_empty() && is_number_or_unit_token(after_op) {
                return true;
            }
            if let Some(next_token) = tokens.get(index + 1) {
                if is_number_or_unit_token(next_token) {
                    return true;
                }
            }
        }

        if is_number_with_unit_or_percent(token) {
            return true;
        }

        if is_plain_number(token) {
            if let Some(next_token) = tokens.get(index + 1) {
                if next_token
                    .bytes()
                    .next()
                    .is_some_and(|byte| byte.is_ascii_alphabetic())
                {
                    return true;
                }
            }
        }

        let lower_label = token.trim_end_matches(':').to_ascii_lowercase();
        if NUMERIC_METRIC_LABELS.contains(&lower_label.as_str()) {
            if let Some(next_token) = tokens.get(index + 1) {
                if is_number_or_unit_token(next_token) {
                    return true;
                }
            }
        }
    }

    false
}

fn strip_comparison_prefix(token: &str) -> Option<&str> {
    for prefix in ["<=", ">=", "==", "!=", "<", ">", "="] {
        if let Some(rest) = token.strip_prefix(prefix) {
            return Some(rest);
        }
    }
    None
}

fn split_leading_number(token: &str) -> Option<(&str, &str)> {
    let bytes = token.as_bytes();
    let mut index = 0usize;
    while index < bytes.len() && bytes[index].is_ascii_digit() {
        index += 1;
    }
    if index == 0 {
        return None;
    }
    if index < bytes.len() && bytes[index] == b'.' {
        let frac_start = index + 1;
        let mut frac_end = frac_start;
        while frac_end < bytes.len() && bytes[frac_end].is_ascii_digit() {
            frac_end += 1;
        }
        if frac_end > frac_start {
            index = frac_end;
        }
    }
    Some((&token[..index], &token[index..]))
}

fn is_plain_number(token: &str) -> bool {
    matches!(split_leading_number(token), Some((_, "")))
}

fn is_number_with_unit_or_percent(token: &str) -> bool {
    let Some((_, suffix)) = split_leading_number(token) else {
        return false;
    };
    if suffix == "%" {
        return true;
    }
    let lower_suffix = suffix.to_ascii_lowercase();
    UNIT_SUFFIXES.contains(&lower_suffix.as_str())
}

fn is_number_or_unit_token(token: &str) -> bool {
    is_plain_number(token) || is_number_with_unit_or_percent(token)
}

fn format_text_report(report: &LintReport) -> String {
    let mut lines = Vec::with_capacity(report.files.len() + 1);
    for file in &report.files {
        let safe_path = escape_display_text(&file.path);
        if file.status == "PASS" {
            lines.push(format!(
                "{safe_path}: PASS (checkable: {}, vague: 0)",
                file.checkable_count
            ));
        } else if file.needs_input {
            let mut details = vec![escape_display_text(&file.message)];
            for reason in &file.reasons {
                if reason != BLANK_OR_GENERIC_REASON {
                    details.push(escape_display_text(reason));
                }
            }
            lines.push(format!(
                "{safe_path}: FAIL (checkable: {}, vague: {}; {})",
                file.checkable_count,
                file.vague_count,
                details.join("; ")
            ));
        } else {
            let escaped_reasons: Vec<String> = file
                .reasons
                .iter()
                .map(|reason| escape_display_text(reason))
                .collect();
            lines.push(format!(
                "{safe_path}: FAIL (checkable: {}, vague: {}; {})",
                file.checkable_count,
                file.vague_count,
                escaped_reasons.join("; ")
            ));
        }
    }
    lines.push(format!(
        "summary: {}/{} passed, {} failed",
        report.passed_files, report.total_files, report.failed_files
    ));
    lines.join("\n")
}

fn encode_report_json_with_limit(report: &LintReport, max_bytes: usize) -> Result<String, String> {
    let full = encode_report_json(report, report.files.len(), report.truncated)?;
    if full.len() <= max_bytes {
        return Ok(full);
    }

    let mut low = 0usize;
    let mut high = report.files.len();
    let mut best: Option<String> = None;

    while low <= high {
        let mid = low + (high - low) / 2;
        let candidate = encode_report_json(report, mid, true)?;
        if candidate.len() <= max_bytes {
            best = Some(candidate);
            low = mid + 1;
        } else if mid == 0 {
            break;
        } else {
            high = mid - 1;
        }
    }

    best.ok_or_else(|| format!("JSON report exceeds maximum size of {max_bytes} bytes"))
}

fn encode_report_json(
    report: &LintReport,
    keep_files: usize,
    truncated: bool,
) -> Result<String, String> {
    let files_json = report.files[..keep_files]
        .iter()
        .map(file_report_to_json)
        .collect();
    let mut root = BTreeMap::new();
    root.insert(
        "failed_files".to_owned(),
        JsonValue::Number(JsonNumber::U64(report.failed_files as u64)),
    );
    root.insert("files".to_owned(), JsonValue::Array(files_json));
    root.insert("passed".to_owned(), JsonValue::Bool(report.passed));
    root.insert(
        "passed_files".to_owned(),
        JsonValue::Number(JsonNumber::U64(report.passed_files as u64)),
    );
    root.insert(
        "total_files".to_owned(),
        JsonValue::Number(JsonNumber::U64(report.total_files as u64)),
    );
    root.insert("truncated".to_owned(), JsonValue::Bool(truncated));
    JsonValue::Object(root)
        .to_json()
        .map_err(|error| format!("failed to serialize lint report JSON: {error}"))
}

fn file_report_to_json(report: &FileReport) -> JsonValue {
    let mut obj = BTreeMap::new();
    obj.insert(
        "checkable_count".to_owned(),
        JsonValue::Number(JsonNumber::U64(report.checkable_count as u64)),
    );
    obj.insert(
        "criteria_count".to_owned(),
        JsonValue::Number(JsonNumber::U64(report.criteria_count as u64)),
    );
    obj.insert(
        "has_done_when".to_owned(),
        JsonValue::Bool(report.has_done_when),
    );
    obj.insert(
        "message".to_owned(),
        JsonValue::String(escape_display_text(&report.message)),
    );
    obj.insert(
        "needs_input".to_owned(),
        JsonValue::Bool(report.needs_input),
    );
    obj.insert(
        "path".to_owned(),
        JsonValue::String(escape_display_text(&report.path)),
    );
    obj.insert(
        "reasons".to_owned(),
        JsonValue::Array(
            report
                .reasons
                .iter()
                .map(|reason| JsonValue::String(escape_display_text(reason)))
                .collect(),
        ),
    );
    obj.insert(
        "status".to_owned(),
        JsonValue::String(escape_display_text(report.status)),
    );
    obj.insert(
        "vague_count".to_owned(),
        JsonValue::Number(JsonNumber::U64(report.vague_count as u64)),
    );
    obj.insert(
        "vague_terms".to_owned(),
        JsonValue::Array(
            report
                .vague_terms
                .iter()
                .map(|term| JsonValue::String(escape_display_text(term)))
                .collect(),
        ),
    );
    JsonValue::Object(obj)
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

    #[test]
    fn escapes_all_control_and_invisible_unicode_ranges() {
        let samples = [
            ('\u{0000}', "<U+0000>"),
            ('\u{000A}', "<U+000A>"),
            ('\u{001B}', "<U+001B>"),
            ('\u{001F}', "<U+001F>"),
            ('\u{007F}', "<U+007F>"),
            ('\u{0085}', "<U+0085>"),
            ('\u{009B}', "<U+009B>"),
            ('\u{00AD}', "<U+00AD>"),
            ('\u{061C}', "<U+061C>"),
            ('\u{180E}', "<U+180E>"),
            ('\u{200B}', "<U+200B>"),
            ('\u{200D}', "<U+200D>"),
            ('\u{200F}', "<U+200F>"),
            ('\u{202E}', "<U+202E>"),
            ('\u{2060}', "<U+2060>"),
            ('\u{2069}', "<U+2069>"),
            ('\u{3164}', "<U+3164>"),
            ('\u{FEFF}', "<U+FEFF>"),
            ('\u{E0041}', "<U+E0041>"),
            ('\u{E0100}', "<U+E0100>"),
            ('\u{E01EF}', "<U+E01EF>"),
        ];
        for (ch, expected) in samples {
            assert_eq!(escape_display_text(&ch.to_string()), expected);
        }
        assert_eq!(escape_display_text("ok/agent-1.md"), "ok/agent-1.md");
    }

    #[test]
    fn blocks_hidden_unicode_in_heading_generic_and_vague_terms() {
        let hidden_heading = "\
# Agent
Check docs/report.md.

## Do\u{200B}ne when
- g\u{00AD}ood output
- `cargo test` exits 0
- writes docs/out.md
- 0 warnings
";
        let report = lint_markdown("heading.md".to_owned(), hidden_heading);
        assert_eq!(report.status, "FAIL");
        assert!(report.has_done_when);
        assert_eq!(report.vague_terms, vec!["good"]);
        assert!(report.reasons.contains(&HIDDEN_UNICODE_REASON.to_owned()));

        let hidden_generic = "You are a hel\u{202E}pful assistant.\n";
        let generic_report = lint_markdown("generic.md".to_owned(), hidden_generic);
        assert_eq!(generic_report.status, "FAIL");
        assert!(generic_report.needs_input);
        assert!(generic_report
            .reasons
            .contains(&HIDDEN_UNICODE_REASON.to_owned()));

        let lone_zwj = "\
# Agent
Check builds.

## Done when
- output is g\u{200D}ood
- `cargo test` exits 0
- writes docs/out.md
- 0 warnings
";
        let zwj_report = lint_markdown("zwj.md".to_owned(), lone_zwj);
        assert_eq!(zwj_report.status, "FAIL");
        assert_eq!(zwj_report.vague_terms, vec!["good"]);
        assert!(zwj_report
            .reasons
            .contains(&HIDDEN_UNICODE_REASON.to_owned()));

        let split_emoji_zwj = "\
# Agent
Icon \u{1F600}\u{200B}\u{200D}\u{1F600} check.

## Done when
- `cargo test` exits 0
- writes docs/out.md
- 0 warnings
";
        let split_report = lint_markdown("split.md".to_owned(), split_emoji_zwj);
        assert_eq!(split_report.status, "FAIL");
        assert!(split_report
            .reasons
            .contains(&HIDDEN_UNICODE_REASON.to_owned()));
    }

    #[test]
    fn allows_emoji_zwj_between_emoji_without_false_positive() {
        let content = "\
# Developer agent \u{1F469}\u{200D}\u{1F4BB}
Maintain release checks \u{2764}\u{FE0F}\u{200D}\u{1F525}.

## Done when
- `cargo test` exits 0
- writes summary to docs/report.md
- 0 compiler warnings on stderr
";
        let report = lint_markdown("emoji.md".to_owned(), content);
        assert_eq!(report.status, "PASS", "report: {report:?}");
        assert!(report.reasons.is_empty());
    }

    #[test]
    fn invalid_utf8_flag_reports_both_utf8_and_content_findings() {
        let generic_report = lint_markdown_with_flags(
            "bad-generic.md".to_owned(),
            "You are a helpful assistant.",
            true,
        );
        assert_eq!(generic_report.status, "FAIL");
        assert!(generic_report.needs_input);
        assert!(generic_report
            .reasons
            .contains(&INVALID_UTF8_REASON.to_owned()));

        let lint_report = LintReport {
            passed: false,
            total_files: 1,
            passed_files: 0,
            failed_files: 1,
            truncated: false,
            files: vec![generic_report],
        };
        let text = format_text_report(&lint_report);
        assert!(text.contains(NEEDS_INPUT_PROMPT), "text: {text}");
        assert!(text.contains(INVALID_UTF8_REASON), "text: {text}");
    }

    #[test]
    fn format_text_and_json_escape_externally_constructed_control_chars() {
        let report = LintReport {
            passed: false,
            total_files: 1,
            passed_files: 0,
            failed_files: 1,
            truncated: false,
            files: vec![FileReport {
                path: "p\x1b[31m\n.md".to_owned(),
                status: "FAIL",
                has_done_when: false,
                needs_input: false,
                message: "m\u{200B}sg".to_owned(),
                criteria_count: 0,
                checkable_count: 0,
                vague_count: 0,
                vague_terms: Vec::new(),
                reasons: vec!["r\x1b\n".to_owned()],
            }],
        };

        let text = format_text_report(&report);
        assert!(text.contains("p<U+001B>[31m<U+000A>.md"), "text: {text}");
        assert!(text.contains("r<U+001B><U+000A>"), "text: {text}");
        assert!(!text.contains('\x1b'));

        let json = encode_report_json_with_limit(&report, 4096).expect("JSON should serialize");
        assert!(json.contains("p<U+001B>[31m<U+000A>.md"), "json: {json}");
        assert!(json.contains("m<U+200B>sg"), "json: {json}");
        assert!(json.contains("r<U+001B><U+000A>"), "json: {json}");
        assert!(!json.contains('\u{200B}'));
    }
}
