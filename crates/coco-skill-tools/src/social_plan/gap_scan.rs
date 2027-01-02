//! Linear-time scanner for `[NEEDS SOURCE...]` gap markers outside fenced code blocks.
//!
//! Recognizes both ASCII `[`/`]` and full-width `\u{FF3B}`/`\u{FF3D}` brackets as gap delimiters
//! so writers cannot evade detection with full-width punctuation. Escaped `\[NEEDS SOURCE: ...\]`
//! markers are still counted as gaps (fail-closed), with a single trailing escaping backslash
//! before the closing bracket stripped from the extracted gap text.
#![forbid(unsafe_code)]

use super::parse::FenceState;

const NEEDS_BYTES: &[u8] = b"needs";
const SOURCE_BYTES: &[u8] = b"source";
const FULLWIDTH_COLON: char = '\u{FF1A}';
const FULLWIDTH_OPEN: char = '\u{FF3B}';
const FULLWIDTH_CLOSE: char = '\u{FF3D}';

/// Split `body` into contiguous unfenced text regions so tokens never span a code block.
pub fn unfenced_regions(body: &str) -> Vec<String> {
    let mut regions = Vec::new();
    let mut current = String::new();
    let mut fence = FenceState::default();
    for line in body.lines() {
        let is_edge = fence.step(line);
        if is_edge || fence.is_open() {
            if !current.is_empty() {
                regions.push(std::mem::take(&mut current));
            }
            continue;
        }
        current.push_str(line);
        current.push('\n');
    }
    if !current.is_empty() {
        regions.push(current);
    }
    regions
}

/// Extract `[NEEDS SOURCE...]` gap descriptions in strictly linear time.
///
/// Matches `[` (or `\u{FF3B}`) followed by `needs` and `source` (ASCII case-insensitive),
/// accepting any non-alphanumeric, non-bracket separator characters between `[`, `needs`,
/// and `source` (including Unicode blanks, zero-width spaces, hyphens, line breaks, and
/// blockquote `>` prefixes). Without a closing `]` (or `\u{FF3D}`), the gap runs to EOL/EOF.
pub fn extract_needs_source_gaps(text: &str) -> Vec<String> {
    let mut gaps = Vec::new();
    let bytes = text.as_bytes();
    let len = bytes.len();
    let mut pos = 0usize;

    while pos < len {
        let Some(open_ch) = text[pos..].chars().next() else {
            break;
        };
        if !is_open_bracket(open_ch) {
            pos += open_ch.len_utf8();
            continue;
        }
        let after_open = pos + open_ch.len_utf8();
        let s1 = skip_gap_separator(text, after_open);
        if !matches_ascii_ci(bytes, s1, NEEDS_BYTES) {
            pos = s1.max(after_open);
            continue;
        }
        let after_needs = s1 + NEEDS_BYTES.len();
        let s2 = skip_gap_separator(text, after_needs);
        if s2 == after_needs || !matches_ascii_ci(bytes, s2, SOURCE_BYTES) {
            pos = s2.max(after_needs);
            continue;
        }
        let after_source = s2 + SOURCE_BYTES.len();
        if text[after_source..]
            .chars()
            .next()
            .is_some_and(|ch| ch.is_alphabetic() || ch.is_numeric())
        {
            pos = after_source;
            continue;
        }

        let mut opened = [0usize; 4];
        add_fmt_counts(&mut opened, &bytes[after_open..s1]);
        add_fmt_counts(&mut opened, &bytes[after_needs..s2]);
        let before_colon =
            skip_horiz_space(text, consume_matching_fmt(bytes, after_source, &mut opened));
        let after_colon = match text[before_colon..].chars().next() {
            Some(ch @ (':' | FULLWIDTH_COLON)) => {
                consume_matching_fmt(bytes, before_colon + ch.len_utf8(), &mut opened)
            }
            _ => before_colon,
        };
        let desc_start = skip_horiz_space(text, after_colon);
        let (desc_end, close_len) = find_close_or_eol(text, desc_start);
        let mut raw_desc = &text[desc_start..desc_end];
        if close_len > 0 && has_odd_trailing_backslashes(raw_desc) {
            raw_desc = &raw_desc[..raw_desc.len() - 1];
        }
        gaps.push(raw_desc.trim().to_owned());
        pos = if close_len > 0 {
            desc_end + close_len
        } else if desc_end < len {
            desc_end + 1
        } else {
            desc_end
        };
    }
    gaps
}

fn is_open_bracket(ch: char) -> bool {
    matches!(ch, '[' | FULLWIDTH_OPEN)
}

fn is_close_bracket(ch: char) -> bool {
    matches!(ch, ']' | FULLWIDTH_CLOSE)
}

fn is_bracket(ch: char) -> bool {
    is_open_bracket(ch) || is_close_bracket(ch)
}

fn matches_ascii_ci(bytes: &[u8], start: usize, needle: &[u8]) -> bool {
    bytes
        .get(start..start + needle.len())
        .is_some_and(|slice| slice.eq_ignore_ascii_case(needle))
}

fn skip_gap_separator(text: &str, mut idx: usize) -> usize {
    for ch in text[idx..].chars() {
        if ch.is_alphabetic() || ch.is_numeric() || is_bracket(ch) {
            break;
        }
        idx += ch.len_utf8();
    }
    idx
}

fn fmt_slot(b: u8) -> Option<usize> {
    match b {
        b'*' => Some(0),
        b'_' => Some(1),
        b'`' => Some(2),
        b'~' => Some(3),
        _ => None,
    }
}

fn add_fmt_counts(counts: &mut [usize; 4], slice: &[u8]) {
    for &b in slice {
        if let Some(slot) = fmt_slot(b) {
            counts[slot] += 1;
        }
    }
}

fn consume_matching_fmt(bytes: &[u8], mut idx: usize, counts: &mut [usize; 4]) -> usize {
    while idx < bytes.len() {
        let Some(slot) = fmt_slot(bytes[idx]).filter(|&s| counts[s] > 0) else {
            break;
        };
        counts[slot] -= 1;
        idx += 1;
    }
    idx
}

fn skip_horiz_space(text: &str, mut idx: usize) -> usize {
    for ch in text[idx..].chars() {
        if ch.is_whitespace() && !matches!(ch, '\n' | '\r') {
            idx += ch.len_utf8();
        } else {
            break;
        }
    }
    idx
}

fn find_close_or_eol(text: &str, start: usize) -> (usize, usize) {
    let mut idx = start;
    for ch in text[start..].chars() {
        if is_close_bracket(ch) {
            return (idx, ch.len_utf8());
        }
        if ch == '\n' {
            return (idx, 0);
        }
        idx += ch.len_utf8();
    }
    (idx, 0)
}

fn has_odd_trailing_backslashes(value: &str) -> bool {
    value.bytes().rev().take_while(|&b| b == b'\\').count() % 2 == 1
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::time::{Duration, Instant};

    #[test]
    fn matches_flexible_spacing_unicode_separators_quotes_fullwidth_and_escapes() {
        let text = "\
Unclosed [NEEDS SOURCE: where from?
Plain [NEEDS SOURCE].
Double [NEEDS  SOURCE: two] [needs source : lower] [**NEEDS SOURCE:** bold]
Preserve [NEEDS SOURCE: ~50% increase] [NEEDS SOURCE: _report_] [**NEEDS SOURCE:** **keep**]
MidFmt [NEEDS **SOURCE**: audit]
ConsumedOnce [**NEEDS SOURCE**:**keep**]
FullwidthColon [needs\tsource\u{FF1A} fw]
Wrapped [NEEDS
SOURCE: across-line]
Starred [NEEDS*SOURCE: star]
Nbsp [NEEDS\u{00A0}SOURCE: nbsp] [NEEDS\u{202F}SOURCE: nnbsp]
Zwsp [NEEDS\u{200B} SOURCE: zwsp]
Hyphens [NEEDS-SOURCE: ascii-hyphen] [NEEDS\u{2011}SOURCE: nb-hyphen]
> [NEEDS
> SOURCE: quoted-wrap]
FullwidthBrackets \u{FF3B}NEEDS SOURCE: fw-brackets\u{FF3D}
Escaped \\[NEEDS SOURCE: escaped\\]
Not a gap [NEEDS SOURCES: plural] [NEEDS A SOURCE: extra-word] [NEEDSSOURCE: glued]
";
        assert_eq!(
            extract_needs_source_gaps(text),
            vec![
                "where from?",
                "",
                "two",
                "lower",
                "bold",
                "~50% increase",
                "_report_",
                "**keep**",
                "audit",
                "**keep**",
                "fw",
                "across-line",
                "star",
                "nbsp",
                "nnbsp",
                "zwsp",
                "ascii-hyphen",
                "nb-hyphen",
                "quoted-wrap",
                "fw-brackets",
                "escaped",
            ]
        );
    }

    #[test]
    fn isolates_unfenced_regions_and_runs_linearly_on_2mb_inputs() {
        let body = "```md\n[NEEDS SOURCE: hidden]\n```\nVisible [NEEDS SOURCE: shown]";
        let found: Vec<String> = unfenced_regions(body)
            .into_iter()
            .flat_map(|region| extract_needs_source_gaps(&region))
            .collect();
        assert_eq!(found, vec!["shown"]);

        let split_gap = "[NEEDS\n```\nexample\n```\nSOURCE: no]";
        let split_found: Vec<String> = unfenced_regions(split_gap)
            .into_iter()
            .flat_map(|region| extract_needs_source_gaps(&region))
            .collect();
        assert!(split_found.is_empty());

        let split_cite = "[F1\n```\nexample\n```\n]";
        assert_eq!(unfenced_regions(split_cite), vec!["[F1\n", "]\n"]);

        for pathological in [
            "[NEEDS SOURCE: ".repeat(2_000_000 / 15),
            "[a".repeat(2_000_000 / 2),
        ] {
            let start = Instant::now();
            let _ = extract_needs_source_gaps(&pathological);
            assert!(
                start.elapsed() < Duration::from_secs(5),
                "gap scan took {:?}",
                start.elapsed()
            );
        }
    }
}
