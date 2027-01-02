//! Title prefix stripping (P7), unified grounded claim-word scans (P4, P2b), and growth-claim checks (P5).
#![forbid(unsafe_code)]

use std::collections::BTreeSet;

use super::unicode_norm::{normalize_phrase_text, strip_invisible_and_markdown};

/// Single words requiring fact grounding: P4 superlatives plus P2b imprecise quantities.
const GROUNDED_SINGLE_WORDS: &[&str] = &[
    "fastest",
    "best",
    "first",
    "only",
    "leading",
    "every",
    "all",
    "hundreds",
    "thousands",
    "millions",
    "billions",
    "trillions",
    "dozens",
    "twice",
    "thrice",
    "third",
    "thirds",
    "quarter",
    "quarters",
    "zero",
];

const GROWTH_EXACT_TARGETS: &[&str] = &[
    "reach",
    "reaches",
    "reaching",
    "reached",
    "growth",
    "grow",
    "grows",
    "growing",
    "engagement",
    "engagements",
    "traffic",
];

const GROWTH_PREFIX_TARGETS: &[&str] = &["follower", "view", "impression", "click", "subscriber"];

/// Soft claims and superlatives surfaced as human-review notes rather than hard violations (N8).
const SOFT_REVIEW_PHRASES: &[&str] = &[
    "quickest",
    "nobody is faster",
    "no other tool",
    "everyone",
    "never crashes",
];

/// Quantitative prefixes accepted before unhyphenated `fold` (`tenfold`, `hundredfold`, `10fold`).
const FOLD_WORD_PREFIXES: &[&str] = &[
    "one",
    "two",
    "three",
    "four",
    "five",
    "six",
    "seven",
    "eight",
    "nine",
    "ten",
    "eleven",
    "twelve",
    "thirteen",
    "fourteen",
    "fifteen",
    "sixteen",
    "seventeen",
    "eighteen",
    "nineteen",
    "twenty",
    "thirty",
    "forty",
    "fifty",
    "sixty",
    "seventy",
    "eighty",
    "ninety",
    "hundred",
    "thousand",
    "million",
    "billion",
    "trillion",
    "dozen",
    "multi",
    "many",
    "mani",
    "several",
    "double",
    "triple",
    "half",
    "quarter",
];

/// Strip structural heading labels (`Post 1:`, `Thread Part 1/2:`, `Part 2:`) from a title (P7).
///
/// Requires whitespace or `:` after the keyword (so `Part-time work` and `Post-launch checklist`
/// stay intact), and a valid boundary after any ordinal or fraction (rejecting `Post 99% faster`,
/// `Post 1/2x`, and `Post 10-20% growth`). Only consumes ASCII `-` when it is not the sign of a
/// following ASCII number (for example `Post 1 -14 seconds` keeps `-14 seconds`).
pub fn strip_structural_title_prefix(title: &str) -> &str {
    let trimmed = title.trim_start();
    let Some(keyword_len) = ["thread part", "part", "thread", "post"]
        .into_iter()
        .find_map(|kw| {
            let prefix = trimmed.get(..kw.len())?;
            if !prefix.eq_ignore_ascii_case(kw) {
                return None;
            }
            let valid_boundary = trimmed[kw.len()..]
                .chars()
                .next()
                .is_none_or(|ch| ch.is_whitespace() || ch == ':');
            valid_boundary.then_some(kw.len())
        })
    else {
        return title;
    };

    let mut rest = trimmed[keyword_len..].trim_start();
    let digit_count = rest.bytes().take_while(u8::is_ascii_digit).count();
    let saw_number = digit_count > 0;
    if saw_number {
        rest = &rest[digit_count..];
        if let Some(after_slash) = rest.strip_prefix('/') {
            let denom = after_slash.bytes().take_while(u8::is_ascii_digit).count();
            if denom > 0 {
                rest = &after_slash[denom..];
            }
        }
        let has_boundary = rest.is_empty()
            || rest.starts_with(char::is_whitespace)
            || rest.starts_with(':')
            || rest
                .strip_prefix('-')
                .is_some_and(|after| !starts_with_negative_number(after));
        if !has_boundary {
            return title;
        }
    }

    rest = rest.trim_start();
    if rest.is_empty() {
        ""
    } else if let Some(after_colon) = rest.strip_prefix(':') {
        after_colon.trim()
    } else if let Some(after_dash) = rest
        .strip_prefix('-')
        .filter(|after| !starts_with_negative_number(after))
    {
        after_dash.trim()
    } else if saw_number {
        rest
    } else {
        title
    }
}

fn starts_with_negative_number(after_dash: &str) -> bool {
    let mut bytes = after_dash.bytes();
    match (bytes.next(), bytes.next()) {
        (Some(first), _) if first.is_ascii_digit() => true,
        (Some(b'.'), Some(second)) if second.is_ascii_digit() => true,
        _ => false,
    }
}

/// Return deduplicated P4 superlatives and P2b imprecise quantities in encounter order.
///
/// Normalizes `one%`, `one %`, and `one percent` to `"one percent"`, and collapses `<alnum+>-fold`
/// forms such as `"ten-fold"` to `"tenfold"`. Preserves `"one day"` and standalone `"fold"` free.
pub fn find_grounded_claim_words(text: &str) -> Vec<String> {
    let cleaned = strip_invisible_and_markdown(text).to_lowercase();
    let mut seen = BTreeSet::new();
    let mut found = Vec::new();
    let mut prev = String::new();
    let mut run = String::new();

    for ch in cleaned.chars() {
        if ch.is_alphanumeric() || ch == '-' {
            run.push(ch);
            continue;
        }
        flush_claim_run(&mut run, &mut prev, &mut seen, &mut found);
        if ch == '%' {
            check_claim_token("%", &prev, false, &mut seen, &mut found);
            prev.clear();
            prev.push('%');
        } else if !ch.is_whitespace() {
            prev.clear();
        }
    }
    flush_claim_run(&mut run, &mut prev, &mut seen, &mut found);
    found
}

fn flush_claim_run(
    run: &mut String,
    prev: &mut String,
    seen: &mut BTreeSet<String>,
    found: &mut Vec<String>,
) {
    if run.is_empty() {
        return;
    }
    let mut parts = run.split('-').filter(|part| !part.is_empty()).peekable();
    while let Some(token) = parts.next() {
        if parts.next_if_eq(&"fold").is_some() {
            let merged = format!("{token}fold");
            check_claim_token(&merged, prev, true, seen, found);
            *prev = merged;
        } else {
            check_claim_token(token, prev, false, seen, found);
            prev.clear();
            prev.push_str(token);
        }
    }
    run.clear();
}

fn check_claim_token(
    token: &str,
    prev: &str,
    from_hyphen_fold: bool,
    seen: &mut BTreeSet<String>,
    found: &mut Vec<String>,
) {
    if prev == "number" && token == "one" {
        push_unique(seen, found, "number one");
    } else if prev == "one" && matches!(token, "percent" | "%") {
        push_unique(seen, found, "one percent");
    } else if prev == "one" && token == "point" {
        push_unique(seen, found, "one point");
    }
    if GROUNDED_SINGLE_WORDS.contains(&token) || is_fold_claim(token, from_hyphen_fold) {
        push_unique(seen, found, token);
    }
}

fn is_fold_claim(token: &str, from_hyphen_fold: bool) -> bool {
    let Some(prefix) = token.strip_suffix("fold") else {
        return false;
    };
    if prefix.is_empty() {
        return false;
    }
    if from_hyphen_fold {
        return true;
    }
    prefix.bytes().all(|b| b.is_ascii_digit()) || FOLD_WORD_PREFIXES.contains(&prefix)
}

/// Return deduplicated P5 growth-promise phrases or stem-pair hits appearing in `text`.
pub fn find_growth_claims(text: &str) -> Vec<String> {
    let normalized = normalize_phrase_text(text);
    let words = normalized
        .split(|ch: char| !ch.is_alphanumeric())
        .filter(|word| !word.is_empty());
    let collapsed = collapse_single_letter_hyphens(&strip_invisible_and_markdown(text));

    let mut hits = Vec::new();
    let mut seen = BTreeSet::new();
    let mut has_overnight = false;
    let mut has_success = false;
    let mut has_grow = false;
    let mut has_guarantee = false;
    let mut target_seen = BTreeSet::new();
    let mut targets = Vec::new();

    for word in words.chain(collapsed.iter().map(String::as_str)) {
        if matches!(word, "viral" | "virality" | "goviral") {
            push_unique(&mut seen, &mut hits, word);
        }
        has_overnight |= word == "overnight";
        has_success |= word == "success";
        has_grow |= matches!(word, "grow" | "grows" | "growing" | "grew" | "growth");
        has_guarantee |= word.starts_with("guarantee");
        if is_growth_target(word) && target_seen.insert(word) {
            targets.push(word);
        }
    }

    if has_overnight && has_success {
        push_unique(&mut seen, &mut hits, "overnight success");
    }
    if has_overnight && has_grow {
        push_unique(&mut seen, &mut hits, "overnight growth");
    }
    if has_guarantee {
        for target in targets {
            let label = format!("guarantee* + {target}");
            push_unique(&mut seen, &mut hits, &label);
        }
    }
    hits
}

/// Return deduplicated soft claims/superlatives that need human review rather than refusal (N8).
pub fn find_soft_review_phrases(text: &str) -> Vec<&'static str> {
    let normalized = normalize_phrase_text(text);
    let words: Vec<&str> = normalized
        .split(|ch: char| !ch.is_alphanumeric())
        .filter(|word| !word.is_empty())
        .collect();
    SOFT_REVIEW_PHRASES
        .iter()
        .copied()
        .filter(|phrase| {
            let needle: Vec<&str> = phrase.split(' ').collect();
            words
                .windows(needle.len())
                .any(|window| window == needle.as_slice())
        })
        .collect()
}

fn push_unique(seen: &mut BTreeSet<String>, out: &mut Vec<String>, item: &str) {
    if !seen.contains(item) {
        let owned = item.to_owned();
        seen.insert(owned.clone());
        out.push(owned);
    }
}

fn is_growth_target(word: &str) -> bool {
    GROWTH_EXACT_TARGETS.contains(&word)
        || GROWTH_PREFIX_TARGETS
            .iter()
            .any(|prefix| word.starts_with(prefix))
}

fn collapse_single_letter_hyphens(cleaned: &str) -> Vec<String> {
    let mut words = Vec::new();
    for chunk in cleaned.split(|ch: char| !ch.is_alphanumeric() && ch != '-') {
        if !chunk.contains('-') {
            continue;
        }
        let parts: Vec<&str> = chunk.split('-').filter(|part| !part.is_empty()).collect();
        let mut idx = 0usize;
        while idx < parts.len() {
            let is_single_letter = |part: &str| {
                let mut chars = part.chars();
                chars.next().is_some_and(char::is_alphabetic) && chars.next().is_none()
            };
            if is_single_letter(parts[idx]) {
                let start = idx;
                while idx < parts.len() && is_single_letter(parts[idx]) {
                    idx += 1;
                }
                if idx - start >= 2 {
                    let mut joined = String::new();
                    for part in &parts[start..idx] {
                        joined.extend(part.chars().flat_map(char::to_lowercase));
                    }
                    words.push(joined);
                }
            } else {
                idx += 1;
            }
        }
    }
    words
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::fmt::Write as _;
    use std::time::Instant;

    #[test]
    fn strip_structural_title_prefix_enforces_boundaries_and_signs() {
        let cases = [
            ("Post 99% faster", "Post 99% faster"),
            ("Post 10-20% growth", "Post 10-20% growth"),
            ("Part-time work", "Part-time work"),
            ("Post-launch checklist", "Post-launch checklist"),
            ("Post 1/2x", "Post 1/2x"),
            ("Post 1/a", "Post 1/a"),
            ("Post 1,000 users", "Post 1,000 users"),
            ("Post 1 -14 seconds", "-14 seconds"),
            ("Post 1 -.5 seconds", "-.5 seconds"),
            ("Post 1 - Launch", "Launch"),
            ("Post 1: -14 seconds", "-14 seconds"),
            ("Post 1 \u{2212}14 seconds", "\u{2212}14 seconds"),
            ("Post 1 \u{FF0D}14 seconds", "\u{FF0D}14 seconds"),
            ("Post -14 seconds", "Post -14 seconds"),
            ("Post-1: Launch", "Post-1: Launch"),
            ("Post 1: Learning C#", "Learning C#"),
            ("Post 1: 99% faster", "99% faster"),
            ("Thread Part 1/2: Nine seconds", "Nine seconds"),
            ("Thread Part 1/2", ""),
            ("Post \u{2460}: Launch", "Post \u{2460}: Launch"),
            ("Post: Launch", "Launch"),
            ("Post - Launch", "Launch"),
            ("Post 1\0bad", "Post 1\0bad"),
            ("", ""),
        ];
        for (input, want) in cases {
            assert_eq!(strip_structural_title_prefix(input), want, "{input:?}");
        }
    }

    #[test]
    fn grounded_claim_words_cover_all_p4_and_p2b_terms_and_non_hits() {
        let sample = concat!(
            "fastest best first only leading every all number one ",
            "hundreds thousands millions billions trillions dozens ",
            "twice thrice third thirds quarter quarters zero ",
            "tenfold ten-fold 10-fold TWO-FOLD hundredfold ",
            "one percent one% one % one point ",
            "one day one user one second fold the paper unfold blindfold scaffold ",
            "Choose one. Point the camera at it."
        );
        let want = [
            "fastest",
            "best",
            "first",
            "only",
            "leading",
            "every",
            "all",
            "number one",
            "hundreds",
            "thousands",
            "millions",
            "billions",
            "trillions",
            "dozens",
            "twice",
            "thrice",
            "third",
            "thirds",
            "quarter",
            "quarters",
            "zero",
            "tenfold",
            "10fold",
            "twofold",
            "hundredfold",
            "one percent",
            "one point",
        ];
        assert_eq!(find_grounded_claim_words(sample), want);

        assert_eq!(
            find_grounded_claim_words("o\u{200B}n\u{200B}e **%**"),
            vec!["one percent"]
        );
        assert_eq!(find_grounded_claim_words("one%"), vec!["one percent"]);
        assert_eq!(find_grounded_claim_words("one %"), vec!["one percent"]);
        assert_eq!(
            find_grounded_claim_words("t\u{200B}e\u{200B}n-**f\u{200B}old**"),
            vec!["tenfold"]
        );
        assert_eq!(find_grounded_claim_words("one-two-fold"), vec!["twofold"]);
        assert!(find_grounded_claim_words("one day, one user, one second").is_empty());
        assert!(find_grounded_claim_words("fold the paper").is_empty());
        assert!(find_grounded_claim_words("fold-out guide").is_empty());
        assert!(find_grounded_claim_words(
            "Choose one. Point the camera at it. Unfold blindfold scaffold."
        )
        .is_empty());
    }

    #[test]
    fn growth_claims_catch_obfuscations_and_allow_non_growth_guarantees() {
        for obfuscated in [
            "go-viral",
            "go **viral**",
            "go_viral",
            "go*viral*",
            "g\u{200B}o viral",
            "v-i-r-a-l",
            "g-o-v-i-r-a-l",
            "overnight success",
            "grow overnight",
            "we guarantee more followers",
            "guaranteed r-e-a-c-h",
        ] {
            assert!(
                !find_growth_claims(obfuscated).is_empty(),
                "expected growth claim for {obfuscated:?}"
            );
        }
        assert_eq!(find_growth_claims("v-i-r-a-l and viral"), vec!["viral"]);
        assert_eq!(find_growth_claims("g-o-v-i-r-a-l"), vec!["goviral"]);
        assert_eq!(
            find_growth_claims("guaranteed growth and followers"),
            vec!["guarantee* + growth", "guarantee* + followers"]
        );
        assert!(find_growth_claims("guaranteed uptime of 100 percent").is_empty());
        assert!(find_growth_claims("build overnight backups").is_empty());
    }

    #[test]
    fn bad_bytes_and_large_inputs_complete_cleanly_in_linear_time() {
        for bad in [
            "",
            "\0\x01\x07\x7f",
            "\u{200B}\u{FEFF}\u{E0061}",
            "caf\u{00E9}",
        ] {
            let _ = strip_structural_title_prefix(bad);
            assert!(find_grounded_claim_words(bad).is_empty(), "{bad:?}");
            assert!(find_growth_claims(bad).is_empty(), "{bad:?}");
        }

        let mut many_targets = String::from("guarantee ");
        for idx in 0..6_000 {
            let _ = write!(many_targets, "view{idx} ");
        }
        let repeated = "ten-fold one % viral overnight success view1 ".repeat(5_000);
        assert!(repeated.len() > 200_000);

        let start = Instant::now();
        let growth_hits = find_growth_claims(&many_targets);
        let repeated_growth = find_growth_claims(&repeated);
        let repeated_words = find_grounded_claim_words(&repeated);
        let elapsed = start.elapsed();

        assert_eq!(growth_hits.len(), 6_000);
        assert_eq!(growth_hits[0], "guarantee* + view0");
        assert_eq!(growth_hits[5_999], "guarantee* + view5999");
        assert_eq!(repeated_growth, vec!["viral", "overnight success"]);
        assert_eq!(repeated_words, vec!["tenfold", "one percent"]);
        assert!(
            elapsed.as_secs() < 5,
            "expected < 5s on large inputs, took {elapsed:?}"
        );
    }

    #[test]
    fn soft_review_phrases_match_normalized_word_boundaries() {
        assert_eq!(
            find_soft_review_phrases(
                "The **qu\u{200B}ickest** tool. Nobody-is-faster! No other tool. Everyone loves it; never crashes."
            ),
            SOFT_REVIEW_PHRASES
        );
        assert!(find_soft_review_phrases("Cold builds take 14 seconds.").is_empty());
        assert!(find_soft_review_phrases("Every team tested it.").is_empty());
    }
}
