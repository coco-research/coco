//! Bounded input reader, shared Markdown helpers, and parsers for facts and platform limits.
#![forbid(unsafe_code)]

use std::collections::{BTreeMap, BTreeSet};
use std::fmt;
use std::fs::{self, OpenOptions};
use std::io::Read;
use std::path::Path;

/// Maximum allowed input file size in bytes (2 MiB).
pub const MAX_INPUT_FILE_BYTES: usize = 2 * 1024 * 1024;

const REJECTED_MARKERS: &[&str] = &["unverified", "draft", "estimate", "todo"];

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
        .map_err(|err| io_err("open", &err))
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

/// Parse fact entries and isolate any marked `unverified`, `draft`, `estimate`, or `todo`.
pub fn parse_fact_sheet(contents: &str) -> Result<FactSheet, String> {
    let mut entries: Vec<FactEntry> = Vec::new();
    let mut seen_ids = BTreeSet::new();
    let mut fence = FenceState::default();
    let mut bullet_idx: Option<usize> = None;

    for (idx, raw_line) in contents.lines().enumerate() {
        let line_no = idx + 1;
        let trimmed = raw_line.trim();
        if fence.step(raw_line) || fence.is_open() {
            bullet_idx = None;
            continue;
        }
        if trimmed.is_empty() {
            continue;
        }
        if let Some((id, text, source, is_bullet)) = extract_fact(trimmed) {
            if !seen_ids.insert(id.clone()) {
                return Err(format!(
                    "duplicate fact ID \"{}\" on line {line_no}",
                    escape_display_text(&id)
                ));
            }
            entries.push(FactEntry {
                id,
                text,
                source,
                line: line_no,
                rejected_marker: None,
            });
            bullet_idx = is_bullet.then_some(entries.len() - 1);
        } else if (raw_line.starts_with("  ") || raw_line.starts_with('\t'))
            && !trimmed.starts_with('#')
            && !trimmed.starts_with('|')
        {
            if let Some(entry_idx) = bullet_idx {
                let text = &mut entries[entry_idx].text;
                if !text.is_empty() {
                    text.push(' ');
                }
                text.push_str(trimmed);
            }
        } else {
            bullet_idx = None;
        }
    }

    if entries.is_empty() {
        return Err("no fact definitions found (expected IDs like F1 or FACT-1)".to_owned());
    }

    let mut facts = BTreeMap::new();
    let mut rejected = Vec::new();
    for mut entry in entries {
        let marker = find_rejected_marker(&entry.text)
            .or_else(|| entry.source.as_deref().and_then(find_rejected_marker));
        if let Some(found) = marker {
            entry.rejected_marker = Some(found.to_owned());
            rejected.push(entry);
        } else {
            facts.insert(entry.id.clone(), entry);
        }
    }
    Ok(FactSheet { facts, rejected })
}

fn extract_fact(trimmed: &str) -> Option<(String, String, Option<String>, bool)> {
    if trimmed.starts_with('|') {
        let cells = split_table_row(trimmed);
        if cells.len() < 2 || is_separator_row(&cells) {
            return None;
        }
        let id = strip_wrappers(&cells[0], true);
        if !is_fact_id(id) {
            return None;
        }
        let rest: Vec<String> = cells[2..]
            .iter()
            .filter(|c| !c.is_empty())
            .cloned()
            .collect();
        let source = (!rest.is_empty()).then(|| rest.join(" | "));
        return Some((id.to_owned(), cells[1].clone(), source, false));
    }

    let (rest, is_bullet) = ["- ", "* ", "+ "]
        .into_iter()
        .find_map(|prefix| trimmed.strip_prefix(prefix))
        .map_or((trimmed, false), |tail| (tail.trim_start(), true));
    let (id, text) = parse_fact_prefix(rest)?;
    Some((id.to_owned(), text.to_owned(), None, is_bullet))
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
    cleaned
        .split(|ch: char| !ch.is_alphanumeric())
        .find_map(|word| {
            REJECTED_MARKERS
                .iter()
                .copied()
                .find(|&marker| marker == word)
        })
}

/// Parse verified platform limits, refusing future dates and warning on stale ones.
pub fn parse_platform_limits(
    contents: &str,
    today: CalendarDate,
) -> Result<PlatformLimits, String> {
    if !today.is_valid() {
        return Err(format!("invalid reference date: {today}"));
    }
    let cutoff = today.twelve_months_prior();
    let mut parsed = PlatformLimits {
        limits: BTreeMap::new(),
        stale_warnings: Vec::new(),
    };
    let mut fence = FenceState::default();
    let mut columns: Option<[usize; 4]> = None;

    for (idx, raw_line) in contents.lines().enumerate() {
        let line_no = idx + 1;
        let trimmed = raw_line.trim();
        if fence.step(raw_line) || fence.is_open() || !trimmed.starts_with('|') {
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
        .strip_prefix('F')
        .is_some_and(|digits| parse_ascii_u32(digits).is_some())
        || token.split_once('-').is_some_and(|(prefix, digits)| {
            !prefix.is_empty()
                && prefix.bytes().all(|b| b.is_ascii_uppercase())
                && parse_ascii_u32(digits).is_some()
        })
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
}
