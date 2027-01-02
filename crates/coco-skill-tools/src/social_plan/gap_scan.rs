//! Linear-time scanner for `[NEEDS SOURCE...]` gap markers outside fenced code blocks.
#![forbid(unsafe_code)]

use super::parse::FenceState;

const NEEDS_BYTES: &[u8] = b"needs";
const SOURCE_BYTES: &[u8] = b"source";
const FULLWIDTH_COLON: &str = "\u{FF1A}";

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
/// Matches `[` followed by `needs` and `source` (ASCII case-insensitive) with any
/// combination of blanks, line breaks, or Markdown formatting characters (`*`, `_`, `` ` ``, `~`).
/// Without a closing `]`, the gap runs to the end of the line (or EOF).
pub fn extract_needs_source_gaps(text: &str) -> Vec<String> {
    let mut gaps = Vec::new();
    let bytes = text.as_bytes();
    let len = bytes.len();
    let mut pos = 0usize;

    while pos < len {
        if bytes[pos] != b'[' {
            pos += 1;
            continue;
        }
        let s1 = skip_gap_filler(bytes, pos + 1, true);
        if !matches_ascii_ci(bytes, s1, NEEDS_BYTES) {
            pos = s1.max(pos + 1);
            continue;
        }
        let s2 = skip_gap_filler(bytes, s1 + NEEDS_BYTES.len(), true);
        if s2 == s1 + NEEDS_BYTES.len() || !matches_ascii_ci(bytes, s2, SOURCE_BYTES) {
            pos = s2.max(s1 + NEEDS_BYTES.len());
            continue;
        }
        let after_source = s2 + SOURCE_BYTES.len();
        if after_source < len && bytes[after_source].is_ascii_alphanumeric() {
            pos = after_source;
            continue;
        }

        let mut opened = [0usize; 4];
        add_fmt_counts(&mut opened, &bytes[pos + 1..s1]);
        add_fmt_counts(&mut opened, &bytes[s1 + NEEDS_BYTES.len()..s2]);
        let before_colon = skip_blanks(
            bytes,
            consume_matching_fmt(bytes, after_source, &mut opened),
        );
        let after_colon = if bytes.get(before_colon) == Some(&b':') {
            consume_matching_fmt(bytes, before_colon + 1, &mut opened)
        } else if text[before_colon..].starts_with(FULLWIDTH_COLON) {
            consume_matching_fmt(bytes, before_colon + FULLWIDTH_COLON.len(), &mut opened)
        } else {
            before_colon
        };
        let desc_start = skip_blanks(bytes, after_colon);
        let desc_end = find_close_or_eol(bytes, desc_start);
        gaps.push(text[desc_start..desc_end].trim().to_owned());
        pos = if desc_end < len {
            desc_end + 1
        } else {
            desc_end
        };
    }
    gaps
}

fn matches_ascii_ci(bytes: &[u8], start: usize, needle: &[u8]) -> bool {
    bytes
        .get(start..start + needle.len())
        .is_some_and(|slice| slice.eq_ignore_ascii_case(needle))
}

fn skip_gap_filler(bytes: &[u8], mut idx: usize, allow_newlines: bool) -> usize {
    while idx < bytes.len() {
        let b = bytes[idx];
        let is_blank = matches!(b, b' ' | b'\t') || (allow_newlines && matches!(b, b'\n' | b'\r'));
        let is_format = matches!(b, b'*' | b'_' | b'`' | b'~');
        if is_blank || is_format {
            idx += 1;
        } else {
            break;
        }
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

fn skip_blanks(bytes: &[u8], mut idx: usize) -> usize {
    while idx < bytes.len() && matches!(bytes[idx], b' ' | b'\t') {
        idx += 1;
    }
    idx
}

fn find_close_or_eol(bytes: &[u8], start: usize) -> usize {
    let mut idx = start;
    while idx < bytes.len() && !matches!(bytes[idx], b']' | b'\n') {
        idx += 1;
    }
    idx
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::time::Instant;

    #[test]
    fn matches_flexible_spacing_case_stars_newlines_and_unclosed_eol() {
        let text = "\
Unclosed [NEEDS SOURCE: where from?
Plain [NEEDS SOURCE].
Double [NEEDS  SOURCE: two] [needs source : lower] [**NEEDS SOURCE:** bold]
Preserve [NEEDS SOURCE: ~50% increase] [NEEDS SOURCE: _report_] [**NEEDS SOURCE:** **keep**]
MidFmt [NEEDS **SOURCE**: audit]
ConsumedOnce [**NEEDS SOURCE**:**keep**]
Fullwidth [needs\tsource\u{FF1A} fw]
Wrapped [NEEDS
SOURCE: across-line]
Starred [NEEDS*SOURCE: star]
Not a gap [NEEDS SOURCES: plural]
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
            ]
        );
    }

    #[test]
    fn isolates_unfenced_regions_and_runs_linearly_on_80kb_inputs() {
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
            "[NEEDS SOURCE: ".repeat(80_000 / 15),
            "[a".repeat(80_000 / 2),
        ] {
            let start = Instant::now();
            let _ = extract_needs_source_gaps(&pathological);
            assert!(
                start.elapsed().as_millis() < 50,
                "gap scan took {:?}",
                start.elapsed()
            );
        }
    }
}
