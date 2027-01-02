//! Pure Markdown marker, comment, heading, list, and fact-ID helpers for fact sheets.
#![forbid(unsafe_code)]

use super::parse::{is_invisible, parse_ascii_u32, strip_wrappers};

const REJECTED_MARKERS: &[&str] = &[
    "unverified",
    "draft",
    "drafts",
    "estimate",
    "estimated",
    "estimates",
    "estimation",
    "todo",
    "unconfirmed",
    "tbd",
    "tbc",
    "placeholder",
];
const REJECTED_PHRASES: &[&str] = &[
    "not verified",
    "not confirmed",
    "not yet verified",
    "not yet confirmed",
    "not approved",
    "to do",
];

/// Open multiline HTML comment state tracked across lines.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct OpenComment {
    /// 1-indexed line number where the opening `<!--` appeared.
    pub start_line: usize,
    /// Index of the owning live fact entry, or `None` for standalone comments.
    pub owner: Option<usize>,
    /// Accumulated comment text (empty when unowned to avoid wasted allocation).
    pub text: String,
}

/// Result of stripping HTML comments from a single raw Markdown line.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct CommentParts {
    /// Line text remaining outside all HTML comments.
    pub cleaned: String,
    /// Text belonging to a comment opened on an earlier line.
    pub continued: String,
    /// Whether the earlier open comment closed on this line.
    pub closed_continued: bool,
    /// Inner text of each comment both opened and closed on this line.
    pub closed_inline: Vec<String>,
    /// Trailing text of a comment opened on this line and left unclosed.
    pub opened_tail: Option<String>,
}

/// Strip HTML comments from one raw line, reporting continued, inline, and opened text.
pub fn strip_comment_from_line(raw_line: &str, mut in_comment: bool) -> CommentParts {
    let mut cleaned = String::with_capacity(raw_line.len());
    let mut continued = String::new();
    let mut closed_continued = false;
    let mut closed_inline = Vec::new();
    let mut opened_tail = None;
    let mut rest = raw_line;
    loop {
        if in_comment {
            let Some((inner, after)) = rest.split_once("-->") else {
                append_segment(&mut continued, rest);
                break;
            };
            append_segment(&mut continued, inner);
            closed_continued = true;
            in_comment = false;
            rest = after;
        } else if let Some((before, after)) = rest.split_once("<!--") {
            cleaned.push_str(before);
            if let Some(tail) = after.strip_prefix('>').or_else(|| after.strip_prefix("->")) {
                closed_inline.push(String::new());
                rest = tail;
            } else if let Some((inner, tail)) = after.split_once("-->") {
                closed_inline.push(inner.to_owned());
                rest = tail;
            } else {
                opened_tail = Some(after.to_owned());
                break;
            }
        } else {
            cleaned.push_str(rest);
            break;
        }
    }
    CommentParts {
        cleaned,
        continued,
        closed_continued,
        closed_inline,
        opened_tail,
    }
}

/// Append a non-empty text segment separated by a single ASCII space.
pub fn append_segment(buf: &mut String, segment: &str) {
    if segment.is_empty() {
        return;
    }
    if !buf.is_empty() {
        buf.push(' ');
    }
    buf.push_str(segment);
}

/// Strip up to three leading ASCII spaces; return `None` for 4+ spaces (indented code).
pub fn strip_up_to_three_spaces(raw_line: &str) -> Option<&str> {
    let indent = raw_line.bytes().take_while(|&b| b == b' ').count();
    (indent <= 3).then(|| &raw_line[indent..])
}

/// Return Setext heading level (`1` for `===`, `2` for `---`) for valid underline lines.
pub fn parse_setext_underline(raw_line: &str) -> Option<usize> {
    let trimmed = strip_up_to_three_spaces(raw_line)?.trim_end_matches([' ', '\t']);
    let first = *trimmed.as_bytes().first()?;
    if first != b'=' && first != b'-' {
        return None;
    }
    trimmed
        .bytes()
        .all(|b| b == first)
        .then_some(if first == b'=' { 1 } else { 2 })
}

/// Return `true` when `raw_line` is a CommonMark thematic break (`***`, `---`, `___`).
pub fn is_thematic_break(raw_line: &str) -> bool {
    let Some(rest) = strip_up_to_three_spaces(raw_line) else {
        return false;
    };
    let Some(&marker) = rest
        .as_bytes()
        .first()
        .filter(|&&b| matches!(b, b'-' | b'*' | b'_'))
    else {
        return false;
    };
    rest.bytes()
        .all(|b| b == marker || matches!(b, b' ' | b'\t'))
        && rest.bytes().filter(|&b| b == marker).count() >= 3
}

/// Compute leading indentation as `(columns, byte_len)` with 4-column tab stops.
pub fn leading_indent(line: &str) -> (usize, usize) {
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

/// Return the column indentation if `line` begins a Markdown unordered or ordered list item.
pub fn list_item_indent(line: &str) -> Option<usize> {
    let (cols, bytes) = leading_indent(line);
    let rest = &line[bytes..];
    let is_unordered = rest
        .strip_prefix(['-', '*', '+'])
        .is_some_and(|tail| tail.is_empty() || tail.starts_with([' ', '\t']))
        && !is_thematic_break(rest);
    let digit_len = rest.bytes().take_while(|b| b.is_ascii_digit()).count();
    let is_ordered = (1..=9).contains(&digit_len)
        && rest[digit_len..]
            .strip_prefix(['.', ')'])
            .is_some_and(|tail| tail.is_empty() || tail.starts_with([' ', '\t']));
    (is_unordered || is_ordered).then_some(cols)
}

/// Parse an ATX heading (`#`..`######`) with at most 3 leading ASCII spaces.
pub fn parse_heading_line(raw_line: &str) -> Option<(usize, &str)> {
    let trimmed = strip_up_to_three_spaces(raw_line)?.trim_end_matches([' ', '\t']);
    let level = trimmed.bytes().take_while(|&b| b == b'#').count();
    if !(1..=6).contains(&level) {
        return None;
    }
    let title = &trimmed[level..];
    if !title.is_empty() && !title.starts_with([' ', '\t']) {
        return None;
    }
    let prefix = title.trim_end_matches('#');
    let title = if prefix.ends_with([' ', '\t']) {
        prefix
    } else {
        title
    };
    Some((level, title.trim_matches([' ', '\t'])))
}

/// Extract `(id, text, column_indent)` from a standalone or bulleted fact line.
pub fn extract_line_fact(raw_line: &str) -> Option<(String, String, usize)> {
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
            if after.starts_with(['(', '[']) {
                return None;
            }
            let tail = if line.starts_with("**") {
                after
                    .strip_prefix(":**")
                    .or_else(|| after.strip_prefix("**"))
                    .unwrap_or(after)
            } else {
                after
            }
            .trim_start();
            let text = tail
                .strip_prefix(':')
                .or_else(|| tail.strip_prefix("- "))
                .map_or(tail, str::trim);
            if !line.starts_with("**") && after.starts_with(':') && is_markdown_link_dest(text) {
                return None;
            }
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

fn is_markdown_link_dest(text: &str) -> bool {
    let trimmed = text.trim();
    if trimmed.is_empty() {
        return false;
    }
    let (dest, rest) = if let Some(after_lt) = trimmed.strip_prefix('<') {
        let Some((inner, tail)) = after_lt.split_once('>') else {
            return false;
        };
        if inner.is_empty() || inner.contains('<') {
            return false;
        }
        (inner, tail.trim())
    } else {
        let mut parts = trimmed.splitn(2, char::is_whitespace);
        let first = parts.next().unwrap_or("");
        let tail = parts.next().map_or("", str::trim);
        let path = first.split(['?', '#']).next().unwrap_or(first);
        let looks_like_file = path.rsplit_once('.').is_some_and(|(stem, ext)| {
            !stem.is_empty()
                && ext.as_bytes().first().is_some_and(u8::is_ascii_alphabetic)
                && ext.bytes().all(|b| b.is_ascii_alphanumeric())
        });
        let has_uri_scheme = first.split_once(':').is_some_and(|(scheme, after)| {
            !scheme.is_empty()
                && !after.is_empty()
                && scheme.as_bytes()[0].is_ascii_alphabetic()
                && scheme
                    .bytes()
                    .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'+' | b'-' | b'.'))
        });
        let looks_like_uri = has_uri_scheme
            || first.contains('/')
            || first.starts_with('#')
            || looks_like_file
            || is_markdown_link_title(tail);
        if !looks_like_uri {
            return false;
        }
        (first, tail)
    };
    !dest.is_empty() && (rest.is_empty() || is_markdown_link_title(rest))
}

fn is_markdown_link_title(rest: &str) -> bool {
    let bytes = rest.as_bytes();
    if bytes.len() < 2 {
        return false;
    }
    let (open, close, forbid_open) = match (bytes[0], bytes[bytes.len() - 1]) {
        (b'"', b'"') => (b'"', b'"', false),
        (b'\'', b'\'') => (b'\'', b'\'', false),
        (b'(', b')') => (b'(', b')', true),
        _ => return false,
    };
    let mut escaped = false;
    for &b in &bytes[1..bytes.len() - 1] {
        if escaped {
            escaped = false;
            continue;
        }
        if b == b'\\' {
            escaped = true;
            continue;
        }
        if b == close || (forbid_open && b == open) {
            return false;
        }
    }
    !escaped
}

/// Return `true` only for strict `F<digits>` or `FACT-<digits>` identifiers.
pub fn is_fact_id(token: &str) -> bool {
    token
        .strip_prefix("FACT-")
        .or_else(|| token.strip_prefix('F'))
        .is_some_and(|digits| parse_ascii_u32(digits).is_some())
}

/// Find the earliest unverified/draft/estimate/todo marker or phrase in `text`.
pub fn find_rejected_marker(text: &str) -> Option<&'static str> {
    let mut cleaned = String::with_capacity(text.len());
    for ch in text.chars() {
        if is_invisible(ch) || matches!(ch, '*' | '`' | '~') {
            cleaned.push('\x1f');
        } else {
            cleaned.extend(ch.to_lowercase());
        }
    }
    let mut best: Option<(usize, &'static str)> = None;
    let mut update_best = |pos: usize, marker: &'static str| {
        if best.is_none_or(|(best_pos, _)| pos < best_pos) {
            best = Some((pos, marker));
        }
    };

    let mut words: Vec<(usize, &str)> = Vec::new();
    let mut tok_start: Option<usize> = None;
    for (idx, ch) in cleaned.char_indices() {
        if ch.is_alphanumeric() {
            tok_start.get_or_insert(idx);
        } else if let Some(start) = tok_start.take() {
            words.push((start, &cleaned[start..idx]));
        }
    }
    if let Some(start) = tok_start {
        words.push((start, &cleaned[start..]));
    }

    let mut combined = String::new();
    for start in 0..words.len() {
        combined.clear();
        let max_end = words.len().min(start + 16);
        for end in start..max_end {
            if end > start {
                let prev = words[end - 1];
                let curr = words[end];
                let gap = &cleaned[prev.0 + prev.1.len()..curr.0];
                if !is_joinable_gap(gap, prev.1, curr.1) {
                    break;
                }
            }
            combined.push_str(words[end].1);
            if let Some(m) = REJECTED_MARKERS
                .iter()
                .copied()
                .find(|&m| m == combined.as_str())
            {
                update_best(words[start].0, m);
            }
        }
    }

    for &phrase in REJECTED_PHRASES {
        let phrase_words: Vec<&str> = phrase.split(' ').collect();
        for start in 0..words.len() {
            if match_phrase_at(&words, &cleaned, start, &phrase_words) {
                update_best(words[start].0, phrase);
                break;
            }
        }
    }
    best.map(|(_, marker)| marker)
}

fn match_phrase_at(
    words: &[(usize, &str)],
    cleaned: &str,
    mut idx: usize,
    phrase_words: &[&str],
) -> bool {
    let start = idx;
    for &target in phrase_words {
        if idx >= words.len() {
            return false;
        }
        if idx > start {
            let (pos, word) = words[idx - 1];
            if cleaned[pos + word.len()..words[idx].0].contains(['.', '!', '?']) {
                return false;
            }
        }
        let mut rem = target;
        let mut next_idx = None;
        let max_end = words.len().min(idx + target.len());
        for end in idx..max_end {
            if end > idx {
                let prev = words[end - 1];
                let curr = words[end];
                let gap = &cleaned[prev.0 + prev.1.len()..curr.0];
                if !is_joinable_gap(gap, prev.1, curr.1) {
                    break;
                }
            }
            let Some(after) = rem.strip_prefix(words[end].1) else {
                break;
            };
            rem = after;
            if rem.is_empty() {
                next_idx = Some(end + 1);
                break;
            }
        }
        let Some(after) = next_idx else {
            return false;
        };
        idx = after;
    }
    true
}

fn is_joinable_gap(gap: &str, prev_word: &str, next_word: &str) -> bool {
    if gap.is_empty() {
        return false;
    }
    if gap.chars().all(|ch| {
        matches!(
            ch,
            '-' | '_' | '\x1f' | '\u{2010}' | '\u{2011}' | '\u{2012}' | '\u{2013}'
        )
    }) {
        return true;
    }
    let single_letter_pair = prev_word.chars().count() == 1
        && next_word.chars().count() == 1
        && prev_word.chars().all(char::is_alphabetic)
        && next_word.chars().all(char::is_alphabetic);
    single_letter_pair
        && gap.chars().filter(|&ch| ch == '.').count() == 1
        && gap.chars().all(|ch| matches!(ch, '.' | '\x1f'))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn headings_require_at_most_three_leading_spaces() {
        assert_eq!(parse_heading_line("# Approved"), Some((1, "Approved")));
        assert_eq!(parse_heading_line("## Approved ##"), Some((2, "Approved")));
        assert_eq!(parse_heading_line("## C#"), Some((2, "C#")));
        assert_eq!(parse_heading_line("#\u{00A0}"), None);
        assert_eq!(
            parse_heading_line("## Approved ##\u{00A0}"),
            Some((2, "Approved ##\u{00A0}"))
        );
        assert_eq!(parse_heading_line("   ##"), Some((2, "")));
        assert_eq!(parse_heading_line("    # Approved"), None);
        assert_eq!(parse_heading_line("\t# Approved"), None);
        assert_eq!(parse_heading_line("#NoSpace"), None);
    }

    #[test]
    fn setext_and_thematic_break_follow_commonmark_indent_rules() {
        assert_eq!(parse_setext_underline("==="), Some(1));
        assert_eq!(parse_setext_underline("   ---   "), Some(2));
        assert_eq!(parse_setext_underline("    ---"), None);
        assert_eq!(parse_setext_underline("- - -"), None);

        assert!(is_thematic_break("***"));
        assert!(is_thematic_break("   - - -"));
        assert!(is_thematic_break("___"));
        assert!(!is_thematic_break("    ***"));
        assert!(!is_thematic_break("--"));
    }

    #[test]
    fn comments_split_continued_inline_and_opened_parts_and_handle_large_lines() {
        let opened = strip_comment_from_line("F1: ok <!-- not", false);
        assert_eq!(opened.cleaned, "F1: ok ");
        assert_eq!(opened.opened_tail.as_deref(), Some(" not"));

        let closed = strip_comment_from_line("verified --> <!-- draft -->", true);
        assert!(closed.closed_continued);
        assert_eq!(closed.continued, "verified ");
        assert_eq!(closed.closed_inline, vec![" draft "]);
        assert_eq!(closed.opened_tail, None);

        let huge = format!(
            "<!-- {} not\0\x1byet \u{200B}confirmed -->ok",
            "a".repeat(200_000)
        );
        let huge_parts = strip_comment_from_line(&huge, false);
        assert_eq!(huge_parts.cleaned, "ok");
        assert_eq!(
            find_rejected_marker(&huge_parts.closed_inline[0]),
            Some("not yet confirmed")
        );

        let short_open = strip_comment_from_line("<!--> ## Not approved", false);
        assert_eq!(short_open.cleaned, " ## Not approved");
        assert_eq!(short_open.opened_tail, None);
        let short_dash = strip_comment_from_line("<!--->\n", false);
        assert_eq!(short_dash.cleaned, "\n");
        assert_eq!(short_dash.opened_tail, None);
    }

    #[test]
    fn markers_and_fact_ids_handle_phrases_hidden_chars_and_strict_ids() {
        assert_eq!(
            find_rejected_marker("not yet confirmed"),
            Some("not yet confirmed")
        );
        assert_eq!(
            find_rejected_marker("not verified, draft"),
            Some("not verified")
        );
        assert_eq!(find_rejected_marker("draft, not verified"), Some("draft"));
        assert_eq!(
            find_rejected_marker("un\u{200B}verified"),
            Some("unverified")
        );
        assert_eq!(
            find_rejected_marker("un-ver\u{00AD}ified-claim"),
            Some("unverified")
        );
        assert_eq!(find_rejected_marker("not\0verified"), Some("not verified"));
        assert_eq!(find_rejected_marker("not_verified"), Some("not verified"));
        assert_eq!(find_rejected_marker("estimate*1.2"), Some("estimate"));
        assert_eq!(
            find_rejected_marker("not\u{200B}verified"),
            Some("not verified")
        );
        assert_eq!(
            find_rejected_marker("not ver\u{200B}ified"),
            Some("not verified")
        );
        assert_eq!(
            find_rejected_marker("not\u{200B}ver\u{200B}ified"),
            Some("not verified")
        );
        assert_eq!(find_rejected_marker("not ver__ified"), Some("not verified"));
        assert_eq!(
            find_rejected_marker("not con-firmed"),
            Some("not confirmed")
        );
        assert_eq!(
            find_rejected_marker("Sales grew but margins did not. Verified figures follow."),
            None
        );
        assert_eq!(
            find_rejected_marker(
                "not c\u{200B}o\u{200B}n\u{200B}f\u{200B}i\u{200B}r\u{200B}m\u{200B}e\u{200B}d"
            ),
            Some("not confirmed")
        );
        assert_eq!(
            find_rejected_marker("not_yet_confirmed"),
            Some("not yet confirmed")
        );
        assert_eq!(find_rejected_marker("draft_v2"), Some("draft"));
        assert_eq!(find_rejected_marker("drafts"), Some("drafts"));
        assert_eq!(find_rejected_marker("estimation"), Some("estimation"));
        assert_eq!(
            find_rejected_marker("un\u{2011}verified"),
            Some("unverified")
        );
        assert_eq!(
            find_rejected_marker("un\u{2010}verified"),
            Some("unverified")
        );
        assert_eq!(
            find_rejected_marker("not\u{2012}verified"),
            Some("not verified")
        );
        assert_eq!(
            find_rejected_marker("not\u{2013}verified"),
            Some("not verified")
        );
        assert_eq!(find_rejected_marker("T.B.D."), Some("tbd"));
        assert_eq!(find_rejected_marker("t.b.d."), Some("tbd"));
        assert_eq!(find_rejected_marker("t.b.d"), Some("tbd"));
        assert_eq!(find_rejected_marker("t..b.d"), None);
        assert_eq!(find_rejected_marker("_un__verified_"), Some("unverified"));
        assert_eq!(find_rejected_marker("drafted templates"), None);

        assert!(is_fact_id("F0"));
        assert!(is_fact_id("FACT-42"));
        assert!(!is_fact_id("GPT-4"));
        assert!(!is_fact_id("COVID-19"));
        assert!(!is_fact_id("SHA-256"));
    }

    #[test]
    fn list_indent_and_line_fact_extraction_cover_tabs_and_bold_colons() {
        assert_eq!(leading_indent("\t- item"), (4, 1));
        assert_eq!(list_item_indent("1) item"), Some(0));
        assert_eq!(list_item_indent("-"), Some(0));
        assert_eq!(list_item_indent("1."), Some(0));
        assert_eq!(list_item_indent("  - item"), Some(2));
        assert_eq!(list_item_indent("- - -"), None);
        assert_eq!(list_item_indent("* * *"), None);
        assert_eq!(list_item_indent("    * * *"), None);
        assert_eq!(extract_line_fact("[F1](https://example.com)"), None);
        assert_eq!(extract_line_fact("[F1][ref]"), None);
        assert_eq!(
            extract_line_fact("[F1]: <https://example.com> \"Source\""),
            None
        );
        assert_eq!(
            extract_line_fact("[F1]: <../sources/report.pdf> \"Source\""),
            None
        );
        assert_eq!(extract_line_fact("[F1]: ../sources/report.pdf"), None);
        assert_eq!(
            extract_line_fact("[F1]: sources/report.pdf \"Source\""),
            None
        );
        assert_eq!(extract_line_fact("[F1]: report.pdf \"Source\""), None);
        assert_eq!(extract_line_fact("[F1]: report.pdf"), None);
        assert_eq!(extract_line_fact("[F1]: report.mp4"), None);
        assert_eq!(extract_line_fact("[F1]: report.pdf?download=1"), None);
        assert_eq!(extract_line_fact("[F1]: tel:+12025550123"), None);
        assert_eq!(
            extract_line_fact("[F1]: 10 (US) vs 8 (UK)"),
            Some(("F1".to_owned(), "10 (US) vs 8 (UK)".to_owned(), 0))
        );
        assert_eq!(
            extract_line_fact("[F1]: 10/12 users approved"),
            Some(("F1".to_owned(), "10/12 users approved".to_owned(), 0))
        );
        assert_eq!(extract_line_fact("[F1]: https://example.com"), None);
        assert_eq!(
            extract_line_fact("[F1]: 10 teams shipped"),
            Some(("F1".to_owned(), "10 teams shipped".to_owned(), 0))
        );
        assert_eq!(
            extract_line_fact("[F1]:**10 teams**"),
            Some(("F1".to_owned(), "**10 teams**".to_owned(), 0))
        );
        assert_eq!(
            extract_line_fact("**F15:** bold colon."),
            Some(("F15".to_owned(), "bold colon.".to_owned(), 0))
        );
        assert_eq!(
            extract_line_fact("  - [FACT-4] 10 teams"),
            Some(("FACT-4".to_owned(), "10 teams".to_owned(), 2))
        );
    }
}
