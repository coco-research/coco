//! Bounded input reader, shared Markdown helpers, and parsers for facts and platform limits.
#![forbid(unsafe_code)]

use std::collections::{BTreeMap, BTreeSet};
use std::fmt;
use std::fs::{self, OpenOptions};
use std::io::Read;
use std::path::Path;

/// Maximum allowed input file size in bytes (2 MiB).
pub const MAX_INPUT_FILE_BYTES: usize = 2 * 1024 * 1024;

const REJECTED_MARKERS: &[&str] = &[
    "unverified",
    "draft",
    "estimate",
    "estimated",
    "estimates",
    "todo",
    "unconfirmed",
    "tbd",
    "tbc",
    "placeholder",
];
const REJECTED_PHRASES: &[&str] = &["not verified", "not confirmed", "not yet verified", "to do"];

#[cfg(unix)]
const UNIX_OPEN_FLAGS: Option<i32> = if cfg!(any(
    target_os = "macos",
    target_os = "ios",
    target_os = "freebsd",
    target_os = "openbsd",
    target_os = "netbsd"
)) {
    Some(0x0100 | 0x0004) // O_NOFOLLOW | O_NONBLOCK
} else if cfg!(all(
    target_os = "linux",
    any(
        target_arch = "x86_64",
        target_arch = "x86",
        target_arch = "riscv64"
    )
)) {
    Some(0x20000 | 0x0800) // O_NOFOLLOW | O_NONBLOCK
} else if cfg!(all(
    target_os = "linux",
    any(target_arch = "aarch64", target_arch = "arm")
)) {
    Some(0x8000 | 0x0800) // O_NOFOLLOW | O_NONBLOCK
} else {
    None
};

#[cfg(windows)]
const FILE_FLAG_OPEN_REPARSE_POINT: u32 = 0x0020_0000;
#[cfg(windows)]
const FILE_ATTRIBUTE_REPARSE_POINT: u32 = 0x0400;

/// CommonMark fenced code block state tracking delimiter byte and opening length.
#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub(crate) struct FenceState {
    open: Option<(u8, usize)>,
}

impl FenceState {
    /// Return `true` when currently inside an open fenced code block.
    pub(crate) fn is_open(&self) -> bool {
        self.open.is_some()
    }

    /// Inspect an untrimmed line (<= 3 leading spaces); return `true` on fence open/close.
    pub(crate) fn step(&mut self, raw_line: &str) -> bool {
        let indent = raw_line.bytes().take_while(|&b| b == b' ').count();
        if indent > 3 {
            return false;
        }
        let line = &raw_line[indent..];
        let Some(&marker) = line.as_bytes().first().filter(|&&b| b == b'`' || b == b'~') else {
            return false;
        };
        let len = line.bytes().take_while(|&b| b == marker).count();
        if len < 3 {
            return false;
        }
        let rest = &line[len..];
        match self.open {
            None if !(marker == b'`' && rest.contains('`')) => {
                self.open = Some((marker, len));
                true
            }
            Some((open_marker, open_len))
                if marker == open_marker
                    && len >= open_len
                    && rest.bytes().all(|b| matches!(b, b' ' | b'\t')) =>
            {
                self.open = None;
                true
            }
            _ => false,
        }
    }
}

/// Calendar date (`YYYY-MM-DD`) validated against real Gregorian month lengths.
#[derive(Clone, Copy, Debug, Eq, Ord, PartialEq, PartialOrd)]
pub struct CalendarDate {
    pub year: u32,
    pub month: u8,
    pub day: u8,
}

impl CalendarDate {
    /// Parse an ISO `YYYY-MM-DD` calendar date, rejecting impossible dates.
    pub fn parse_iso(value: &str) -> Option<Self> {
        let bytes = value.as_bytes();
        if bytes.len() != 10 || bytes[4] != b'-' || bytes[7] != b'-' {
            return None;
        }
        let date = Self {
            year: parse_ascii_u32(&value[0..4])?,
            month: parse_ascii_u32(&value[5..7])?.try_into().ok()?,
            day: parse_ascii_u32(&value[8..10])?.try_into().ok()?,
        };
        date.is_valid().then_some(date)
    }

    /// Return `true` when this date is a valid Gregorian calendar day (`1970..=9999`).
    pub fn is_valid(self) -> bool {
        (1970..=9999).contains(&self.year)
            && (1..=12).contains(&self.month)
            && (1..=days_in_month(self.year, self.month)).contains(&self.day)
    }

    /// Return the exact date 12 calendar months earlier (clamping Feb 29 to Feb 28).
    pub fn twelve_months_prior(self) -> Self {
        let year = self.year.saturating_sub(1);
        let day = self.day.min(days_in_month(year, self.month));
        Self {
            year,
            month: self.month,
            day,
        }
    }
}

impl fmt::Display for CalendarDate {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{:04}-{:02}-{:02}", self.year, self.month, self.day)
    }
}

/// Single fact entry extracted from a fact sheet Markdown file.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct FactEntry {
    pub id: String,
    pub text: String,
    pub source: Option<String>,
    pub line: usize,
    pub rejected_marker: Option<String>,
}

/// Parsed fact sheet with valid facts isolated from rejected entries.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct FactSheet {
    pub facts: BTreeMap<String, FactEntry>,
    pub rejected: Vec<FactEntry>,
}

/// Verified character limit entry for a single social platform.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct PlatformLimit {
    pub platform: String,
    pub char_limit: usize,
    pub source_url: String,
    pub verified_date: CalendarDate,
    pub line: usize,
}

/// Warning emitted when a platform limit verification date is older than 12 months.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct StaleLimitWarning {
    pub platform: String,
    pub verified_date: CalendarDate,
    pub cutoff_date: CalendarDate,
    pub line: usize,
    pub message: String,
}

/// Parsed platform limits and any stale-date warnings.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct PlatformLimits {
    pub limits: BTreeMap<String, PlatformLimit>,
    pub stale_warnings: Vec<StaleLimitWarning>,
}

/// Read a regular, non-symlink UTF-8 file up to [`MAX_INPUT_FILE_BYTES`].
pub fn read_bounded_utf8_file(path: &Path, label: &str) -> Result<String, String> {
    let display = escape_display_text(&path.to_string_lossy());
    let io_err = |op: &str, err: &dyn fmt::Display| {
        format!(
            "failed to {op} {label} ({display}): {}",
            escape_display_text(&err.to_string())
        )
    };
    let too_big = || format!("{label} exceeds max size ({MAX_INPUT_FILE_BYTES} bytes): {display}");

    let file = open_regular_nofollow(path, label, &display, &io_err)?;
    let meta = file.metadata().map_err(|err| io_err("inspect", &err))?;
    #[cfg(windows)]
    {
        use std::os::windows::fs::MetadataExt;
        if (meta.file_attributes() & FILE_ATTRIBUTE_REPARSE_POINT) != 0 {
            return Err(format!("{label} must not be a symlink: {display}"));
        }
    }
    if !meta.file_type().is_file() {
        return Err(format!("{label} must be a regular file: {display}"));
    }
    if meta.len() > MAX_INPUT_FILE_BYTES as u64 {
        return Err(too_big());
    }

    let mut bytes = Vec::new();
    let cap = (MAX_INPUT_FILE_BYTES as u64).saturating_add(1);
    file.take(cap)
        .read_to_end(&mut bytes)
        .map_err(|err| io_err("read", &err))?;
    if bytes.len() > MAX_INPUT_FILE_BYTES {
        return Err(too_big());
    }

    String::from_utf8(bytes)
        .map_err(|err| format!("{label} must be valid UTF-8 ({display}): {err}"))
}

#[cfg(unix)]
fn open_regular_nofollow(
    path: &Path,
    label: &str,
    display: &str,
    io_err: &dyn Fn(&str, &dyn fmt::Display) -> String,
) -> Result<fs::File, String> {
    use std::os::unix::fs::OpenOptionsExt;
    let Some(flags) = UNIX_OPEN_FLAGS else {
        return Err("unsupported Unix platform for O_NOFOLLOW/O_NONBLOCK open".to_owned());
    };
    OpenOptions::new()
        .read(true)
        .custom_flags(flags)
        .open(path)
        .map_err(|err| {
            if fs::symlink_metadata(path).is_ok_and(|meta| meta.file_type().is_symlink()) {
                format!("{label} must not be a symlink: {display}")
            } else {
                io_err("open", &err)
            }
        })
}

#[cfg(windows)]
fn open_regular_nofollow(
    path: &Path,
    label: &str,
    display: &str,
    io_err: &dyn Fn(&str, &dyn fmt::Display) -> String,
) -> Result<fs::File, String> {
    use std::os::windows::fs::OpenOptionsExt;
    OpenOptions::new()
        .read(true)
        .custom_flags(FILE_FLAG_OPEN_REPARSE_POINT)
        .open(path)
        .map_err(|err| {
            if fs::symlink_metadata(path).is_ok_and(|meta| meta.file_type().is_symlink()) {
                format!("{label} must not be a symlink: {display}")
            } else {
                io_err("open", &err)
            }
        })
}

#[cfg(not(any(unix, windows)))]
fn open_regular_nofollow(
    path: &Path,
    label: &str,
    display: &str,
    io_err: &dyn Fn(&str, &dyn fmt::Display) -> String,
) -> Result<fs::File, String> {
    if fs::symlink_metadata(path)
        .map_err(|err| io_err("inspect", &err))?
        .file_type()
        .is_symlink()
    {
        return Err(format!("{label} must not be a symlink: {display}"));
    }
    OpenOptions::new()
        .read(true)
        .open(path)
        .map_err(|err| io_err("open", &err))
}

#[derive(Clone, Copy, Eq, PartialEq)]
enum TableState {
    None,
    HeaderSeen,
    Body,
}

/// Strip an optional UTF-8 BOM and reject lone `\r` line endings.
pub(crate) fn preprocess_markdown_input(contents: &str) -> Result<&str, String> {
    let stripped = contents.strip_prefix('\u{FEFF}').unwrap_or(contents);
    let bytes = stripped.as_bytes();
    for (idx, &b) in bytes.iter().enumerate() {
        if b == b'\r' && bytes.get(idx + 1) != Some(&b'\n') {
            return Err("unsupported lone carriage return (CR) line ending".to_owned());
        }
    }
    Ok(stripped)
}

/// Parse fact entries and isolate unverified/draft/estimate/todo/etc. entries.
pub fn parse_fact_sheet(contents: &str) -> Result<FactSheet, String> {
    let contents = preprocess_markdown_input(contents)?;
    let mut entries: Vec<FactEntry> = Vec::new();
    let mut seen_ids = BTreeSet::new();
    let mut fence = FenceState::default();
    let mut fence_start_line: Option<usize> = None;
    let mut comment_start_line: Option<usize> = None;
    let mut active_fact: Option<(usize, usize)> = None;
    let mut saw_blank = false;
    let mut rejected_heading: Option<(usize, String)> = None;
    let mut table_state = TableState::None;
    let mut table_rejected: Option<String> = None;

    for (idx, raw_line) in contents.lines().enumerate() {
        let line_no = idx + 1;
        if fence.is_open() {
            if fence.step(raw_line) {
                fence_start_line = None;
            }
            continue;
        }
        let was_in_comment = comment_start_line.is_some();
        let cleaned_line = strip_comment_from_line(raw_line, line_no, &mut comment_start_line);
        if (was_in_comment || comment_start_line.is_some() || !raw_line.trim().is_empty())
            && cleaned_line.trim().is_empty()
        {
            continue;
        }
        if fence.step(&cleaned_line) {
            fence_start_line = Some(line_no);
            table_state = TableState::None;
            table_rejected = None;
            continue;
        }
        let trimmed = cleaned_line.trim();
        if trimmed.is_empty() {
            saw_blank = true;
            table_state = TableState::None;
            table_rejected = None;
            continue;
        }
        if let Some((level, title)) = parse_heading_line(trimmed) {
            active_fact = None;
            saw_blank = false;
            table_state = TableState::None;
            table_rejected = None;
            if rejected_heading
                .as_ref()
                .is_some_and(|(lvl, _)| level <= *lvl)
            {
                rejected_heading = None;
            }
            if rejected_heading.is_none() {
                if let Some(marker) = find_rejected_marker(title) {
                    rejected_heading =
                        Some((level, format!("heading on line {line_no} ({marker})")));
                }
            }
            continue;
        }
        if trimmed.starts_with('|') {
            active_fact = None;
            saw_blank = false;
            let cells = split_table_row(trimmed);
            if is_separator_row(&cells) {
                if table_state == TableState::HeaderSeen {
                    table_state = TableState::Body;
                }
            } else if cells.len() >= 2 {
                let id = strip_wrappers(&cells[0], true);
                if is_fact_id(id) {
                    if !seen_ids.insert(id.to_owned()) {
                        return Err(format!("duplicate fact ID \"{id}\" on line {line_no}"));
                    }
                    let rest: Vec<String> = cells[2..]
                        .iter()
                        .filter(|c| !c.is_empty())
                        .cloned()
                        .collect();
                    let reason = rejected_heading
                        .as_ref()
                        .map(|(_, r)| r.clone())
                        .or_else(|| table_rejected.clone());
                    entries.push(FactEntry {
                        id: id.to_owned(),
                        text: cells[1].clone(),
                        source: (!rest.is_empty()).then(|| rest.join(" | ")),
                        line: line_no,
                        rejected_marker: reason,
                    });
                    table_state = TableState::Body;
                } else if table_state != TableState::Body {
                    table_state = TableState::HeaderSeen;
                    if table_rejected.is_none() {
                        if let Some(marker) = cells.iter().find_map(|c| find_rejected_marker(c)) {
                            table_rejected =
                                Some(format!("table header on line {line_no} ({marker})"));
                        }
                    }
                }
            }
            continue;
        }
        table_state = TableState::None;
        table_rejected = None;
        if let Some((id, text, def_indent)) = extract_line_fact(&cleaned_line) {
            if !seen_ids.insert(id.clone()) {
                return Err(format!("duplicate fact ID \"{id}\" on line {line_no}"));
            }
            entries.push(FactEntry {
                id,
                text,
                source: None,
                line: line_no,
                rejected_marker: rejected_heading.as_ref().map(|(_, r)| r.clone()),
            });
            active_fact = Some((entries.len() - 1, def_indent));
            saw_blank = false;
        } else if let Some((entry_idx, active_indent)) = active_fact {
            let indented = cleaned_line.starts_with(' ') || cleaned_line.starts_with('\t');
            let sibling_list =
                list_item_indent(&cleaned_line).is_some_and(|lvl| lvl <= active_indent);
            if (saw_blank && !indented) || sibling_list {
                active_fact = None;
                saw_blank = false;
            } else {
                let text = &mut entries[entry_idx].text;
                if !text.is_empty() {
                    text.push(' ');
                }
                text.push_str(trimmed);
                saw_blank = false;
            }
        }
    }

    if let Some(line) = fence_start_line {
        return Err(format!("unclosed code fence starting on line {line}"));
    }
    if let Some(line) = comment_start_line {
        return Err(format!("unclosed HTML comment starting on line {line}"));
    }
    if entries.is_empty() {
        return Err("no fact definitions found (expected IDs like F1 or FACT-1)".to_owned());
    }
    let mut facts = BTreeMap::new();
    let mut rejected = Vec::new();
    for mut entry in entries {
        if entry.rejected_marker.is_none() {
            let marker = find_rejected_marker(&entry.text)
                .or_else(|| entry.source.as_deref().and_then(find_rejected_marker));
            entry.rejected_marker = marker.map(str::to_owned);
        }
        if entry.rejected_marker.is_some() {
            rejected.push(entry);
        } else {
            facts.insert(entry.id.clone(), entry);
        }
    }
    Ok(FactSheet { facts, rejected })
}

fn strip_comment_from_line(
    raw_line: &str,
    line_no: usize,
    comment_start_line: &mut Option<usize>,
) -> String {
    let mut out = String::with_capacity(raw_line.len());
    let mut rest = raw_line;
    loop {
        if comment_start_line.is_some() {
            let Some((_, after)) = rest.split_once("-->") else {
                break;
            };
            *comment_start_line = None;
            rest = after;
        } else if let Some((before, after)) = rest.split_once("<!--") {
            out.push_str(before);
            if let Some((_, tail)) = after.split_once("-->") {
                rest = tail;
            } else {
                *comment_start_line = Some(line_no);
                break;
            }
        } else {
            out.push_str(rest);
            break;
        }
    }
    out
}

fn leading_indent(line: &str) -> (usize, usize) {
    let mut cols = 0usize;
    let mut bytes = 0usize;
    for b in line.bytes() {
        match b {
            b' ' => {
                cols += 1;
                bytes += 1;
            }
            b'\t' => {
                cols += 4 - (cols % 4);
                bytes += 1;
            }
            _ => break,
        }
    }
    (cols, bytes)
}

fn list_item_indent(line: &str) -> Option<usize> {
    let (cols, bytes) = leading_indent(line);
    let rest = &line[bytes..];
    let is_unordered = rest
        .strip_prefix(['-', '*', '+'])
        .is_some_and(|tail| tail.starts_with([' ', '\t']));
    let digit_len = rest.bytes().take_while(|b| b.is_ascii_digit()).count();
    let is_ordered = (1..=9).contains(&digit_len)
        && rest[digit_len..]
            .strip_prefix(['.', ')'])
            .is_some_and(|tail| tail.starts_with([' ', '\t']));
    (is_unordered || is_ordered).then_some(cols)
}

fn parse_heading_line(trimmed: &str) -> Option<(usize, &str)> {
    let level = trimmed.bytes().take_while(|&b| b == b'#').count();
    if !(1..=6).contains(&level) {
        return None;
    }
    let title = &trimmed[level..];
    (title.is_empty() || title.starts_with([' ', '\t'])).then(|| (level, title.trim()))
}

fn extract_line_fact(raw_line: &str) -> Option<(String, String, usize)> {
    let (cols, bytes) = leading_indent(raw_line);
    let trimmed = raw_line[bytes..].trim();
    let rest = trimmed
        .strip_prefix(['-', '*', '+'])
        .filter(|tail| tail.starts_with([' ', '\t']))
        .map_or(trimmed, str::trim_start);
    let (id, text) = parse_fact_prefix(rest)?;
    Some((id.to_owned(), text.to_owned(), cols))
}

fn parse_fact_prefix(line: &str) -> Option<(&str, &str)> {
    let working = line.strip_prefix("**").unwrap_or(line);
    if let Some((raw_id, after)) = working.strip_prefix('[').and_then(|s| s.split_once(']')) {
        let id = raw_id.trim();
        if is_fact_id(id) {
            let tail = after
                .strip_prefix(":**")
                .or_else(|| after.strip_prefix("**"))
                .unwrap_or(after)
                .trim_start();
            let text = tail
                .strip_prefix(':')
                .or_else(|| tail.strip_prefix("- "))
                .map_or(tail, str::trim);
            return Some((id, text));
        }
    }
    let (raw_id, rest) = line.split_once(':')?;
    let (raw_id, rest) = match (raw_id.strip_prefix("**"), rest.strip_prefix("**")) {
        (Some(id), Some(text)) if is_fact_id(id.trim()) => (id, text),
        _ => (raw_id, rest),
    };
    let id = strip_wrappers(raw_id, false);
    is_fact_id(id).then_some((id, rest.trim()))
}

fn find_rejected_marker(text: &str) -> Option<&'static str> {
    let mut cleaned = String::with_capacity(text.len());
    for ch in text.chars() {
        if !is_invisible(ch) && !matches!(ch, '*' | '_' | '`' | '~') {
            cleaned.extend(ch.to_lowercase());
        }
    }
    let mut parts = Vec::new();
    let mut combined = String::new();
    for token in cleaned.split(|c: char| !c.is_alphanumeric() && c != '-') {
        parts.clear();
        parts.extend(token.split('-').filter(|p| !p.is_empty()));
        for start in 0..parts.len() {
            combined.clear();
            let max_end = parts.len().min(start + 12);
            for part in &parts[start..max_end] {
                combined.push_str(part);
                if let Some(m) = REJECTED_MARKERS
                    .iter()
                    .copied()
                    .find(|&m| m == combined.as_str())
                {
                    return Some(m);
                }
            }
        }
    }
    let spaced = cleaned
        .split(|c: char| !c.is_alphanumeric())
        .filter(|w| !w.is_empty())
        .collect::<Vec<_>>()
        .join(" ");
    let padded = format!(" {spaced} ");
    REJECTED_PHRASES
        .iter()
        .copied()
        .find(|p| padded.contains(&format!(" {p} ")))
}

/// Parse verified platform limits, refusing future dates and warning on stale ones.
pub fn parse_platform_limits(
    contents: &str,
    today: CalendarDate,
) -> Result<PlatformLimits, String> {
    if !today.is_valid() {
        return Err(format!("invalid reference date: {today}"));
    }
    let contents = preprocess_markdown_input(contents)?;
    let cutoff = today.twelve_months_prior();
    let mut parsed = PlatformLimits {
        limits: BTreeMap::new(),
        stale_warnings: Vec::new(),
    };
    let mut fence = FenceState::default();
    let mut fence_start_line: Option<usize> = None;
    let mut columns: Option<[usize; 4]> = None;

    for (idx, raw_line) in contents.lines().enumerate() {
        let line_no = idx + 1;
        let trimmed = raw_line.trim();
        let toggled = fence.step(raw_line);
        if toggled {
            fence_start_line = if fence.is_open() { Some(line_no) } else { None };
            columns = None;
            continue;
        }
        if fence.is_open() || !trimmed.starts_with('|') {
            columns = None;
            continue;
        }
        let cells = split_table_row(trimmed);
        if is_separator_row(&cells) {
            continue;
        }
        if let Some(detected) = detect_limit_header(&cells) {
            columns = Some(detected);
            continue;
        }
        let Some(cols) = columns.or_else(|| (cells.len() >= 4).then_some([0, 1, 2, 3])) else {
            continue;
        };
        let limit = parse_limit_row(&cells, cols, line_no, today)?;
        if parsed.limits.contains_key(&limit.platform) {
            return Err(format!(
                "duplicate platform \"{}\" on line {line_no}",
                escape_display_text(&limit.platform)
            ));
        }
        if limit.verified_date < cutoff {
            parsed.stale_warnings.push(StaleLimitWarning {
                platform: limit.platform.clone(),
                verified_date: limit.verified_date,
                cutoff_date: cutoff,
                line: line_no,
                message: format!(
                    "platform \"{}\" verified_date {} is older than 12 months (cutoff {cutoff})",
                    limit.platform, limit.verified_date
                ),
            });
        }
        parsed.limits.insert(limit.platform.clone(), limit);
    }

    if let Some(line) = fence_start_line {
        return Err(format!("unclosed code fence starting on line {line}"));
    }
    if parsed.limits.is_empty() {
        return Err("no verified platform limits found".to_owned());
    }
    Ok(parsed)
}

fn detect_limit_header(cells: &[String]) -> Option<[usize; 4]> {
    let (mut platform, mut char_limit, mut verified_date, mut source_url) =
        (None, None, None, None);
    for (idx, cell) in cells.iter().enumerate() {
        match strip_wrappers(cell, false)
            .to_ascii_lowercase()
            .replace([' ', '-'], "_")
            .as_str()
        {
            "platform" => platform = Some(idx),
            "max_chars" | "char_limit" => char_limit = Some(idx),
            "verified_date" => verified_date = Some(idx),
            "source_url" => source_url = Some(idx),
            _ => {}
        }
    }
    Some([platform?, char_limit?, verified_date?, source_url?])
}

fn parse_limit_row(
    cells: &[String],
    cols: [usize; 4],
    line: usize,
    today: CalendarDate,
) -> Result<PlatformLimit, String> {
    let needed = cols.into_iter().max().unwrap_or(0) + 1;
    if cells.len() < needed {
        return Err(format!("line {line}: {} cols, need {needed}", cells.len()));
    }
    let cell = |idx: usize| strip_wrappers(&cells[cols[idx]], false);
    let platform = cell(0).to_ascii_lowercase();
    if platform.is_empty() || platform.chars().any(is_bad_token_char) {
        return Err(format!(
            "line {line}: invalid platform \"{}\"",
            escape_display_text(&cells[cols[0]])
        ));
    }
    let bad = |msg: &str| Err(format!("platform \"{platform}\" line {line}: {msg}"));
    let Some(char_limit) = parse_char_limit(cell(1)) else {
        return bad(&format!(
            "invalid char_limit \"{}\"",
            escape_display_text(cell(1))
        ));
    };
    let Some(verified_date) = CalendarDate::parse_iso(cell(2)) else {
        return bad(&format!(
            "invalid verified_date \"{}\"",
            escape_display_text(cell(2))
        ));
    };
    if verified_date > today {
        return bad(&format!(
            "verified_date {verified_date} is in the future (today {today})"
        ));
    }
    let url_cell = cell(3);
    let source_url = url_cell
        .strip_prefix('[')
        .and_then(|rest| rest.split_once("]("))
        .and_then(|(_, url)| url.strip_suffix(')'))
        .map_or(url_cell, str::trim);
    if !is_valid_https_url(source_url) {
        return bad("invalid https:// source_url");
    }
    Ok(PlatformLimit {
        platform,
        char_limit,
        source_url: source_url.to_owned(),
        verified_date,
        line,
    })
}

fn parse_char_limit(raw: &str) -> Option<usize> {
    let parts: Vec<&str> = raw.split(',').collect();
    let is_digits = |s: &str| !s.is_empty() && s.bytes().all(|b| b.is_ascii_digit());
    let valid = if parts.len() == 1 {
        is_digits(raw)
    } else {
        (1..=3).contains(&parts[0].len())
            && !parts[0].starts_with('0')
            && is_digits(parts[0])
            && parts[1..].iter().all(|g| g.len() == 3 && is_digits(g))
    };
    valid
        .then(|| parts.concat().parse::<usize>().ok())
        .flatten()
        .filter(|&value| value > 0)
}

fn is_valid_https_url(url: &str) -> bool {
    let Some(rest) = url.strip_prefix("https://") else {
        return false;
    };
    let authority = &rest[..rest.find(['/', '?', '#']).unwrap_or(rest.len())];
    if rest.is_empty() || rest.chars().any(is_bad_token_char) || authority.contains(['@', '\\']) {
        return false;
    }
    let host = match authority.split_once(':') {
        Some((hostname, port)) => {
            if port.starts_with('0') || parse_ascii_u32(port).is_none_or(|p| p > 65_535) {
                return false;
            }
            hostname
        }
        None => authority,
    };
    host.contains('.')
        && host.split('.').all(|label| {
            !label.is_empty()
                && !label.starts_with('-')
                && !label.ends_with('-')
                && label
                    .bytes()
                    .all(|b| b.is_ascii_alphanumeric() || b == b'-')
        })
}

fn split_table_row(trimmed: &str) -> Vec<String> {
    let mut cells = Vec::new();
    let mut current = String::new();
    let mut escaped = false;
    for ch in trimmed.chars() {
        if escaped {
            if ch != '|' {
                current.push('\\');
            }
            current.push(ch);
            escaped = false;
        } else if ch == '\\' {
            escaped = true;
        } else if ch == '|' {
            cells.push(current.trim().to_owned());
            current.clear();
        } else {
            current.push(ch);
        }
    }
    if escaped {
        current.push('\\');
    }
    cells.push(current.trim().to_owned());
    if trimmed.starts_with('|') && !cells.is_empty() {
        cells.remove(0);
    }
    let trailing_pipe = trimmed
        .strip_suffix('|')
        .is_some_and(|before| before.bytes().rev().take_while(|&b| b == b'\\').count() % 2 == 0);
    if trailing_pipe && !cells.is_empty() {
        cells.pop();
    }
    cells
}

fn is_separator_row(cells: &[String]) -> bool {
    !cells.is_empty()
        && cells.iter().all(|cell| {
            let trimmed = cell.trim();
            trimmed.contains('-')
                && trimmed
                    .chars()
                    .all(|ch| matches!(ch, '-' | ':') || ch.is_ascii_whitespace())
        })
}

/// Strip matching Markdown inline wrappers (and optionally outer brackets).
pub(crate) fn strip_wrappers(text: &str, strip_brackets: bool) -> &str {
    let mut cur = text.trim();
    loop {
        let pairs = [
            ("**", "**"),
            ("__", "__"),
            ("~~", "~~"),
            ("`", "`"),
            ("*", "*"),
            ("_", "_"),
            ("~", "~"),
        ];
        let found = pairs
            .into_iter()
            .chain(strip_brackets.then_some(("[", "]")))
            .find_map(|(open, close)| cur.strip_prefix(open)?.strip_suffix(close));
        match found {
            Some(inner) => cur = inner.trim(),
            None => return cur,
        }
    }
}

pub(crate) fn is_fact_id(token: &str) -> bool {
    token
        .strip_prefix("FACT-")
        .or_else(|| token.strip_prefix('F'))
        .is_some_and(|digits| parse_ascii_u32(digits).is_some())
}

fn parse_ascii_u32(text: &str) -> Option<u32> {
    (!text.is_empty() && text.bytes().all(|b| b.is_ascii_digit()))
        .then(|| text.parse().ok())
        .flatten()
}

fn days_in_month(year: u32, month: u8) -> u8 {
    let leap = (year % 4 == 0 && year % 100 != 0) || (year % 400 == 0);
    match month {
        1 | 3 | 5 | 7 | 8 | 10 | 12 => 31,
        4 | 6 | 9 | 11 => 30,
        2 if leap => 29,
        2 => 28,
        _ => 0,
    }
}

fn is_bad_token_char(ch: char) -> bool {
    ch.is_whitespace() || ch.is_control() || is_invisible(ch)
}

fn is_invisible(ch: char) -> bool {
    matches!(
        ch as u32,
        0x00AD | 0x034F | 0x061C | 0x180E | 0x200B..=0x200F | 0x202A..=0x202E
        | 0x2060..=0x2069 | 0x3164 | 0xFE00..=0xFE0F | 0xFEFF
        | 0xE0000..=0xE007F | 0xE0100..=0xE01EF
    )
}

/// Escape terminal control and invisible Unicode characters for safe error output.
pub fn escape_display_text(text: &str) -> String {
    let mut output = String::with_capacity(text.len());
    for ch in text.chars() {
        let code = ch as u32;
        if ch.is_control() || is_invisible(ch) {
            output.push_str(&format!("<U+{code:04X}>"));
        } else {
            output.push(ch);
        }
    }
    output
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::path::PathBuf;

    const TODAY: CalendarDate = CalendarDate {
        year: 2026,
        month: 5,
        day: 15,
    };

    struct TempDir(PathBuf);

    impl Drop for TempDir {
        fn drop(&mut self) {
            let _ = fs::remove_dir_all(&self.0);
        }
    }

    #[test]
    fn fence_state_requires_matching_delimiter_length_and_blank_tail() {
        let mut fence = FenceState::default();
        assert!(!fence.step("```inline```"));
        assert!(!fence.is_open());

        assert!(fence.step("````markdown"));
        assert!(fence.is_open());
        assert!(!fence.step("```"));
        assert!(!fence.step("~~~~"));
        assert!(!fence.step("````extra"));
        assert!(fence.is_open());
        assert!(fence.step("````   "));
        assert!(!fence.is_open());

        assert!(fence.step("   ```markdown"));
        assert!(fence.is_open());
        assert!(!fence.step("    ```"));
        assert!(!fence.step("\t```"));
        assert!(!fence.step("```\u{00A0}"));
        assert!(fence.is_open());
        assert!(fence.step("```"));
        assert!(!fence.is_open());

        let facts = parse_fact_sheet(
            "````markdown\n- [F90] inside\n```\n    ````\n- [F91] still inside\n````\n- [F1] 14s cold build.\n",
        )
        .expect("parses after matched fence");
        assert_eq!(facts.facts.len(), 1);
        assert!(facts.facts.contains_key("F1"));
    }

    #[test]
    fn parses_valid_fact_sheet_and_isolates_rejected_markers() {
        let sheet = parse_fact_sheet(
            "# Facts\n- [F1] 14s.\nF2: 30%.\n**F3**: 42 KB.\n| FACT-4 | A \\| B | ci-report |\n- [F5] UNVERIFIED: 99%.\n- [F6] **draft** 42.\n- [F7] _estimate_ 20%.\n- [F8] TODO 500.\n- [F9] UN\u{200B}VERIFIED 77.\n- [F10] **dr*a*ft** 88.\n- [F11] Valid drafted templates and underestimated risk.\n| FACT-12 | 3 tiers | UN\u{00AD}VERIFIED |\n- [F13] 10 teams\n  (estimate)\n- [F14] 10 teams\n\n  (estimate)\n**F15:** bold colon.\nF16: **bold body**\nF17:**tight bold**\n",
        )
        .expect("fact sheet parses");
        assert_eq!(sheet.facts.len(), 8);
        assert_eq!(sheet.facts["F15"].text, "bold colon.");
        assert_eq!(sheet.facts["F16"].text, "**bold body**");
        assert_eq!(sheet.facts["F17"].text, "**tight bold**");
        assert_eq!(sheet.facts["FACT-4"].text, "A | B");
        assert_eq!(sheet.facts["FACT-4"].source.as_deref(), Some("ci-report"));
        assert!(sheet.facts.contains_key("F11"));
        let got: Vec<_> = sheet
            .rejected
            .iter()
            .map(|e| (&*e.id, e.rejected_marker.as_deref().unwrap()))
            .collect();
        let want = vec![
            ("F5", "unverified"),
            ("F6", "draft"),
            ("F7", "estimate"),
            ("F8", "todo"),
            ("F9", "unverified"),
            ("F10", "draft"),
            ("FACT-12", "unverified"),
            ("F13", "estimate"),
            ("F14", "estimate"),
        ];
        assert_eq!(got, want);
        assert!(parse_fact_sheet("# empty\n").is_err());
        assert!(parse_fact_sheet("- [F1] a\n- [F1] b\n").is_err());
    }

    #[test]
    fn platform_limits_validate_grouping_authority_dates_and_staleness() {
        let hdr =
            "| platform | max_chars | verified_date | source_url |\n| --- | ---: | --- | --- |\n";
        let valid = "| source_url | platform | verified_date | max_chars |\n| --- | --- | --- | ---: |\n| [Docs](https://developer.x.com:443/en/docs) | X | 2026-01-15 | 280 |\n| https://docs.bsky.app/docs | Bluesky | 2025-05-15 | 3,000 |\n| https://learn.microsoft.com/en-us/linkedin | LinkedIn | 2025-05-14 | 1,000,000 |\n| https://help.instagram.com/threads | Threads | 2016-03-01 | 500 |\n";
        let parsed = parse_platform_limits(valid, TODAY).expect("valid table");
        assert_eq!(parsed.limits["x"].char_limit, 280);
        assert_eq!(parsed.limits["bluesky"].char_limit, 3000);
        assert_eq!(parsed.limits["linkedin"].char_limit, 1_000_000);
        let stale: Vec<_> = parsed.stale_warnings.iter().map(|w| &*w.platform).collect();
        assert_eq!(stale, vec!["linkedin", "threads"]);
        let leap = CalendarDate::parse_iso("2024-02-29").unwrap();
        assert_eq!(leap.twelve_months_prior().to_string(), "2023-02-28");

        let bad_row = |limit: &str, date: &str, url: &str| {
            let doc = format!("{hdr}| x | {limit} | {date} | {url} |\n");
            parse_platform_limits(&doc, TODAY).is_err()
        };
        for l in ["28,0", "2,,80", ",280", "280,", "1234,567", "0", "0,000"] {
            assert!(bad_row(l, "2026-01-15", "https://example.com/docs"), "{l}");
        }
        for u in [
            "http://example.com/docs",
            "https://example.com@/",
            "https://user:pass@example.com/docs",
            "https://example.com:invalid/docs",
            "https://example.com:0/docs",
            "https://example.com:65536/docs",
            "https://example.com:/docs",
            "https://example.com:443:80/docs",
            "https://example..com/docs",
            "https://-bad.com/docs",
            "https://localhost/docs",
            "https://example.com/docs\u{200B}",
        ] {
            assert!(bad_row("280", "2026-01-15", u), "{u}");
        }
        let cred_doc =
            format!("{hdr}| x | 280 | 2026-01-15 | https://user:pass@example.com/docs |\n");
        let cred_err = parse_platform_limits(&cred_doc, TODAY).unwrap_err();
        assert!(!cred_err.contains("pass"), "credential leaked: {cred_err}");
        for d in ["2099-05-01", "2026-02-30", "2025-02-29"] {
            assert!(bad_row("280", d, "https://example.com/docs"), "{d}");
        }
    }

    #[test]
    fn bounded_reader_rejects_bad_utf8_huge_missing_dir_and_symlink() {
        use std::sync::atomic::{AtomicUsize, Ordering};
        static SEQ: AtomicUsize = AtomicUsize::new(0);
        let dir = std::env::temp_dir().join(format!(
            "coco-s1a-attacker-{}-{}",
            std::process::id(),
            SEQ.fetch_add(1, Ordering::Relaxed)
        ));
        fs::create_dir(&dir).expect("create exclusive temp dir");
        let temp = TempDir(dir);
        assert_eq!(escape_display_text("\x1b"), "<U+001B>");
        let bad = temp.0.join("bad-\u{200B}.md");
        fs::write(&bad, [0xFF, 0x1B, 0x07, 0xFE]).expect("write bad utf8");
        let err = read_bounded_utf8_file(&bad, "--facts").unwrap_err();
        #[cfg(unix)]
        if UNIX_OPEN_FLAGS.is_none() {
            assert!(err.contains("unsupported Unix platform"));
            return;
        }
        assert!(err.to_lowercase().contains("utf-8") && err.contains("<U+200B>"));

        let huge = temp.0.join("huge.md");
        fs::write(&huge, vec![b'a'; MAX_INPUT_FILE_BYTES + 1]).expect("write huge");
        let mut cases = vec![
            (huge, "max size"),
            (temp.0.join("missing.md"), "open"),
            (temp.0.clone(), "regular file"),
        ];
        #[cfg(unix)]
        {
            let target = temp.0.join("ok.md");
            let link = temp.0.join("link.md");
            fs::write(&target, "hello\n").expect("write target");
            std::os::unix::fs::symlink(&target, &link).expect("symlink");
            cases.push((link, "symlink"));
            let fifo = temp.0.join("pipe.md");
            let status = std::process::Command::new("/usr/bin/mkfifo")
                .arg(&fifo)
                .status()
                .expect("run mkfifo");
            assert!(status.success(), "mkfifo failed");
            cases.push((fifo, "regular file"));
        }
        for (path, needle) in cases {
            let msg = read_bounded_utf8_file(&path, "--facts").unwrap_err();
            assert!(msg.contains(needle), "expected {needle:?} in {msg:?}");
        }
    }

    #[test]
    fn q1_continuation_lines_unindented_single_space_and_post_fence_reject_fact() {
        let doc = "F1: 10,000 users\nunverified, check later\n\nF2: 50 teams\n estimate pending\n\n- [F3] 14s cold build\n```\nnote inside item\n```\ntodo verify\n\nF4: 20 plugins\n\nUnrelated paragraph prose.\n";
        let sheet = parse_fact_sheet(doc).expect("parses");
        let rejected: Vec<&str> = sheet.rejected.iter().map(|e| e.id.as_str()).collect();
        assert_eq!(rejected, vec!["F1", "F2", "F3"]);
        assert!(sheet.facts.contains_key("F4"));
    }

    #[test]
    fn q2_marked_heading_and_table_header_reject_scoped_facts() {
        let doc = "## Unverified\n- [F1] 10 users.\n### Sub details\n- [F2] 20 users.\n## Verified\n- [F3] 30 users.\n| ID | Unverified claim | Source |\n| --- | --- | --- |\n| F4 | 40 users | deck |\n";
        let sheet = parse_fact_sheet(doc).expect("parses");
        assert_eq!(sheet.facts.keys().collect::<Vec<_>>(), vec!["F3"]);
        let rejected: Vec<&str> = sheet.rejected.iter().map(|e| e.id.as_str()).collect();
        assert_eq!(rejected, vec!["F1", "F2", "F4"]);
        assert!(sheet.rejected[0]
            .rejected_marker
            .as_deref()
            .is_some_and(|m| m.contains("line 1")));
    }

    #[test]
    fn q3_strips_html_comments_and_rejects_unclosed_comment() {
        let doc = "<!-- - [F99] hidden -->\n<!--\n- [F98] multiline\n-->\n```\n<!-- ok in code -->\n```\n- [F1] 14s.\n";
        let sheet = parse_fact_sheet(doc).expect("commented facts skipped");
        assert_eq!(sheet.facts.keys().collect::<Vec<_>>(), vec!["F1"]);
        assert!(parse_fact_sheet("<!-- unclosed\n- [F1] 14s.\n").is_err());
    }

    #[test]
    fn q4_expanded_markers_and_hyphen_forms_reject_facts() {
        let doc = "- [F1] estimated 10s\n- [F2] estimates 20s\n- [F3] unconfirmed 30s\n- [F4] TBD\n- [F5] tbc\n- [F6] placeholder metric\n- [F7] un-verified claim\n- [F8] to-do item\n- [F9] not-verified stat\n- [F10] not confirmed yet\n- [F11] not yet verified\n- [F12] to do check\n";
        let sheet = parse_fact_sheet(doc).expect("parses");
        assert!(sheet.facts.is_empty(), "leftover valid: {:?}", sheet.facts);
        assert_eq!(sheet.rejected.len(), 12);
    }

    #[test]
    fn q5_strict_fact_ids_reject_gpt_covid_and_sha_prefixes() {
        let doc = "GPT-4: 100 tokens.\nCOVID-19: 5 cases.\nSHA-256: 64 hex.\n- [F0] zero.\n- [FACT-4] valid.\n";
        let sheet = parse_fact_sheet(doc).expect("parses strict IDs");
        let ids: Vec<&str> = sheet.facts.keys().map(String::as_str).collect();
        assert_eq!(ids, vec!["F0", "FACT-4"]);
    }

    #[test]
    fn ocr_regressions_table_body_sibling_list_comment_fence_and_comment_continuation() {
        let tbl = "| ID | Claim | Source |\n| --- | --- | --- |\n| F1 | 10s | a |\n| GPT-4 | draft |\n| F2 | 20s | b |\n";
        let tbl_sheet = parse_fact_sheet(tbl).expect("table body parses");
        assert_eq!(tbl_sheet.facts.keys().collect::<Vec<_>>(), vec!["F1", "F2"]);
        assert!(tbl_sheet.rejected.is_empty());

        let sib = "- [F1] 10 users\n- Draft the announcement\n";
        let sib_sheet = parse_fact_sheet(sib).expect("sibling list parses");
        assert_eq!(sib_sheet.facts.keys().collect::<Vec<_>>(), vec!["F1"]);
        assert!(sib_sheet.rejected.is_empty());

        let fence_doc = "<!--\n-->```\n```\n<!--\nF1: hidden\n-->\nF2: visible\n";
        let fence_sheet = parse_fact_sheet(fence_doc).expect("comment-fence parses");
        assert_eq!(fence_sheet.facts.keys().collect::<Vec<_>>(), vec!["F2"]);
        assert!(fence_sheet.rejected.is_empty());

        let cont_doc = "F1: 10 users\n<!--\n\n-->\nunverified\n";
        let cont_sheet = parse_fact_sheet(cont_doc).expect("comment continuation parses");
        assert!(cont_sheet.facts.is_empty());
        assert_eq!(cont_sheet.rejected.len(), 1);
        assert_eq!(cont_sheet.rejected[0].id, "F1");

        let plain_sub = "F1: 10 users\n  - unverified\n";
        let plain_sub_sheet = parse_fact_sheet(plain_sub).expect("indented sub-bullet parses");
        assert!(plain_sub_sheet.facts.is_empty());
        assert_eq!(plain_sub_sheet.rejected[0].id, "F1");

        let tab_sib = "- [F1] 10 users\n-\tDraft the announcement\n1)\tdraft task\n";
        let tab_sib_sheet = parse_fact_sheet(tab_sib).expect("tab/paren sibling parses");
        assert_eq!(tab_sib_sheet.facts.keys().collect::<Vec<_>>(), vec!["F1"]);
        assert!(tab_sib_sheet.rejected.is_empty());

        let fence_tbl = "| ID | Claim | Source |\n| --- | --- | --- |\n| F1 | 10s | a |\n```\ncode\n```\n| ID | Unverified claim | Source |\n| --- | --- | --- |\n| F2 | 20s | b |\n";
        let fence_tbl_sheet = parse_fact_sheet(fence_tbl).expect("fence resets table state");
        assert_eq!(fence_tbl_sheet.facts.keys().collect::<Vec<_>>(), vec!["F1"]);
        assert_eq!(fence_tbl_sheet.rejected.len(), 1);
        assert_eq!(fence_tbl_sheet.rejected[0].id, "F2");

        let tab_nest = "  - [F1] 10 users\n\t- unverified\n";
        let tab_nest_sheet = parse_fact_sheet(tab_nest).expect("tab column indent parses");
        assert!(tab_nest_sheet.facts.is_empty());
        assert_eq!(tab_nest_sheet.rejected[0].id, "F1");

        let compound = "F1: un-verified-claim\nF2: undrafted clean fact\n";
        let compound_sheet = parse_fact_sheet(compound).expect("hyphen compound parses");
        assert_eq!(compound_sheet.facts.keys().collect::<Vec<_>>(), vec!["F2"]);
        assert_eq!(compound_sheet.rejected[0].id, "F1");

        let empty_hd = "## Draft\nF1: first\n##\nF2: second\n";
        let empty_hd_sheet = parse_fact_sheet(empty_hd).expect("empty ATX heading parses");
        assert_eq!(empty_hd_sheet.facts.keys().collect::<Vec<_>>(), vec!["F2"]);
        assert_eq!(empty_hd_sheet.rejected[0].id, "F1");

        let bom_facts = parse_fact_sheet("\u{feff}## Draft\nF1: hidden\n## Live\nF2: 14s\n")
            .expect("BOM stripped in facts");
        assert_eq!(bom_facts.facts.keys().collect::<Vec<_>>(), vec!["F2"]);
        assert_eq!(bom_facts.rejected[0].id, "F1");
        assert!(parse_fact_sheet("F1: 10\rF2: unverified\r").is_err());
        assert!(parse_fact_sheet("F1: 10\n```\nunclosed\nF2: 20\n").is_err());

        let today = CalendarDate::parse_iso("2027-01-02").expect("valid date");
        let bom_limits = parse_platform_limits(
            "\u{feff}| Platform | Max Chars | Verified Date | Source URL |\n| --- | --- | --- | --- |\n| x | 280 | 2026-12-01 | https://developer.x.com/limits |\n",
            today,
        )
        .expect("BOM stripped in limits");
        assert!(bom_limits.limits.contains_key("x"));
        assert!(parse_platform_limits(
            "| x | 280 | 2026-12-01 | https://developer.x.com/limits |\r| y | 300 | 2026-12-01 | https://example.com/y |\r",
            today,
        )
        .is_err());
        assert!(parse_platform_limits(
            "| x | 280 | 2026-12-01 | https://developer.x.com/limits |\n```\nunclosed\n",
            today,
        )
        .is_err());
    }
}
