//! Bounded input reader, shared Markdown helpers, and parser for platform limits.
#![forbid(unsafe_code)]

pub use super::fact_markers::is_fact_id;
pub use super::facts::{parse_fact_sheet, FactEntry, FactSheet};

use std::collections::BTreeMap;
use std::fmt;
use std::fs::{self, OpenOptions};
use std::io::Read;
use std::path::Path;

/// Maximum allowed input file size in bytes (2 MiB).
pub const MAX_INPUT_FILE_BYTES: usize = 2 * 1024 * 1024;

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
    _path: &Path,
    _label: &str,
    _display: &str,
    _io_err: &dyn Fn(&str, &dyn fmt::Display) -> String,
) -> Result<fs::File, String> {
    Err("unsupported platform for atomic no-follow open".to_owned())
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
        let toggled = fence.step(raw_line);
        if toggled {
            fence_start_line = if fence.is_open() { Some(line_no) } else { None };
            columns = None;
            continue;
        }
        let row = raw_line.trim_start_matches(' ');
        if fence.is_open()
            || raw_line.starts_with('\t')
            || raw_line.len() - row.len() > 3
            || !row.starts_with('|')
        {
            columns = None;
            continue;
        }
        let cells = split_table_row(row.trim_end());
        if is_separator_row(&cells) {
            continue;
        }
        if let Some(detected) = detect_limit_header(&cells, line_no)? {
            columns = Some(detected);
            continue;
        }
        let Some(cols) = columns.or_else(|| (cells.len() >= 4).then_some([0, 1, 2, 3])) else {
            continue;
        };
        columns = Some(cols);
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

fn detect_limit_header(cells: &[String], line: usize) -> Result<Option<[usize; 4]>, String> {
    let (mut platform, mut char_limit, mut verified_date, mut source_url) =
        (None, None, None, None);
    let mut dup: Option<&str> = None;
    let mut set = |slot: &mut Option<usize>, name: &'static str, idx: usize| {
        if slot.replace(idx).is_some() && dup.is_none() {
            dup = Some(name);
        }
    };
    for (idx, cell) in cells.iter().enumerate() {
        match strip_wrappers(cell, false)
            .to_ascii_lowercase()
            .replace([' ', '-'], "_")
            .as_str()
        {
            "platform" => set(&mut platform, "platform", idx),
            "max_chars" | "char_limit" => set(&mut char_limit, "char_limit", idx),
            "verified_date" => set(&mut verified_date, "verified_date", idx),
            "source_url" => set(&mut source_url, "source_url", idx),
            _ => {}
        }
    }
    match (platform, char_limit, verified_date, source_url) {
        (Some(p), Some(c), Some(d), Some(u)) => {
            if let Some(name) = dup {
                return Err(format!(
                    "duplicate platform-limits header column \"{name}\" on line {line}"
                ));
            }
            Ok(Some([p, c, d, u]))
        }
        _ => Ok(None),
    }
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

pub(crate) fn split_table_row(trimmed: &str) -> Vec<String> {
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

pub(crate) fn is_separator_row(cells: &[String]) -> bool {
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

pub(crate) fn parse_ascii_u32(text: &str) -> Option<u32> {
    (!text.is_empty() && text.bytes().all(|b| b.is_ascii_digit()))
        .then(|| text.parse().ok())
        .flatten()
}

fn days_in_month(year: u32, month: u8) -> u8 {
    let leap = (year.is_multiple_of(4) && !year.is_multiple_of(100)) || year.is_multiple_of(400);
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

pub(crate) fn is_invisible(ch: char) -> bool {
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
#[path = "parse_tests.rs"]
mod tests;
