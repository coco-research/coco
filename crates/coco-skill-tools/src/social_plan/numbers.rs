//! Exact number extraction, English number-word folding, signed values, and N1/N2 scans (P1, P2, P6).
#![forbid(unsafe_code)]

use std::collections::BTreeSet;

use super::numbers_lex::{
    mask_inline_citations, tokenize, Token, TokenKind, MAX_SCALED_INT_DIGITS,
};
pub use super::numeric_value::NumericValue;
use super::numeric_value::{classify_spaced_scale, classify_word_number, WordNumber};
pub use super::unicode_norm::{
    find_lookalike_number_words, find_mixed_script_words, find_styled_letter_words, is_invisible,
    is_non_ascii_numeric, is_styled_letter, normalize_phrase_text, strip_invisible_and_markdown,
    LookalikeNumberWord, MixedScriptWord, Script,
};

/// Single numeric claim extracted from ASCII digits or English number words.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct NumericClaim {
    pub value: NumericValue,
    pub raw: String,
    pub from_word: bool,
    pub unit: Option<String>,
    pub unit_raw: Option<String>,
}

/// Non-ASCII Unicode numeric character rejected under P1.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct NonAsciiNumeric {
    pub ch: char,
    pub code_point: u32,
}

/// Result of scanning text for P1 non-ASCII numerics, P2 word numbers, P6 signed values, and N2/N6 obfuscation.
#[derive(Clone, Debug, Default, Eq, PartialEq)]
pub struct NumberScan {
    pub values: Vec<NumericClaim>,
    pub non_ascii_numerics: Vec<NonAsciiNumeric>,
    pub overflow_phrases: Vec<String>,
    pub ambiguous_dot_thousands: Vec<String>,
    pub styled_words: Vec<String>,
    pub lookalike_numbers: Vec<LookalikeNumberWord>,
}

/// Scan text for P1 non-ASCII numerics, P2 English number words, P6 signed numbers, and N2 styled/lookalike forms.
pub fn scan_numbers(text: &str) -> NumberScan {
    let mut scan = NumberScan::default();
    let mut seen_non_ascii = BTreeSet::new();
    for ch in text.chars() {
        if is_non_ascii_numeric(ch) && seen_non_ascii.insert(ch as u32) {
            scan.non_ascii_numerics.push(NonAsciiNumeric {
                ch,
                code_point: ch as u32,
            });
        }
    }
    scan.styled_words = find_styled_letter_words(text);
    scan.lookalike_numbers = find_lookalike_number_words(text);

    let masked = mask_inline_citations(text);
    let cleaned = strip_invisible_and_markdown(&masked);
    let tokens = expand_glued_word_tokens(tokenize(&cleaned));
    fold_tokens(&tokens, &mut scan);
    scan
}

const GLUED_NUMBER_WORDS: &str = "\
one two three four five six seven eight nine ten eleven twelve thirteen fourteen fifteen \
sixteen seventeen eighteen nineteen twenty thirty forty fifty sixty seventy eighty ninety \
hundred thousand million billion trillion lakh lakhs crore crores dozen half";

const UNIT_STOPWORDS: &str = "\
in on at by for of to from with and or across per the an is was are were as than that this out \
into over under after before during while when where who which up down off more less most all \
both each every some any no not but yet so if then also still just only even now today \
yesterday here there faster slower better worse higher lower bigger smaller cheaper longer \
shorter times fold uses used";

fn push_claim(
    scan: &mut NumberScan,
    value: NumericValue,
    raw: String,
    from_word: bool,
    next_tok: Option<&Token>,
) {
    let (unit, unit_raw) = match extract_unit(&raw, next_tok) {
        Some((norm, orig)) => (Some(norm), Some(orig)),
        None => (None, None),
    };
    scan.values.push(NumericClaim {
        value,
        raw,
        from_word,
        unit,
        unit_raw,
    });
}

fn extract_unit(raw: &str, next: Option<&Token>) -> Option<(String, String)> {
    let mut trimmed = raw.trim_start();
    let lower_prefix = trimmed.to_ascii_lowercase();
    if lower_prefix.starts_with("minus ") {
        trimmed = &trimmed[6..];
    } else if lower_prefix.starts_with("negative ") {
        trimmed = &trimmed[9..];
    }
    trimmed = trimmed.trim_start_matches(['-', '\u{2212}', '\u{FF0D}']);
    if let Some(first) = trimmed.chars().next() {
        match first {
            '$' => return Some(("dollar".to_owned(), "$".to_owned())),
            '\u{20AC}' => return Some(("euro".to_owned(), "\u{20AC}".to_owned())),
            '\u{00A3}' => return Some(("pound".to_owned(), "\u{00A3}".to_owned())),
            _ => {}
        }
    }
    match next {
        Some(Token {
            kind: TokenKind::Percent,
            ..
        }) => Some(("percent".to_owned(), "%".to_owned())),
        Some(Token {
            kind:
                TokenKind::Word {
                    lower,
                    negative: false,
                },
            raw: wraw,
        }) => normalize_unit(lower, wraw).map(|norm| (norm, wraw.clone())),
        _ => None,
    }
}

fn normalize_unit(lower: &str, raw: &str) -> Option<String> {
    if matches!(
        raw,
        "KB" | "Kb"
            | "KiB"
            | "Kib"
            | "MB"
            | "Mb"
            | "MiB"
            | "Mib"
            | "GB"
            | "Gb"
            | "GiB"
            | "Gib"
            | "TB"
            | "Tb"
            | "TiB"
            | "Tib"
    ) {
        return Some(raw.to_owned());
    }
    let mapped = match lower {
        "%" | "percent" | "pct" => Some("percent"),
        "s" | "sec" | "secs" | "second" | "seconds" => Some("second"),
        "ms" | "msec" | "millisecond" | "milliseconds" => Some("millisecond"),
        "min" | "mins" | "minute" | "minutes" => Some("minute"),
        "hr" | "hrs" | "hour" | "hours" => Some("hour"),
        "$" | "usd" | "dollar" | "dollars" => Some("dollar"),
        "eur" | "euro" | "euros" => Some("euro"),
        "gbp" | "pound" | "pounds" => Some("pound"),
        "b" | "byte" | "bytes" => Some("byte"),
        "kb" | "kib" | "mb" | "mib" | "gb" | "gib" | "tb" | "tib" => Some(lower),
        "m" | "meter" | "meters" | "metre" | "metres" => Some("metre"),
        "bps" | "bp" => Some("bps"),
        _ => None,
    };
    if let Some(unit) = mapped {
        return Some(unit.to_owned());
    }
    if lower.len() < 2
        || !lower.is_ascii()
        || !lower.bytes().all(|b| b.is_ascii_lowercase())
        || classify_word_number(lower).is_some()
        || classify_spaced_scale(lower).is_some()
        || UNIT_STOPWORDS.split(' ').any(|w| w == lower)
    {
        return None;
    }
    if lower.len() > 3 && lower.ends_with('s') && !lower.ends_with("ss") {
        Some(lower[..lower.len() - 1].to_owned())
    } else {
        Some(lower.to_owned())
    }
}

fn word_scale_after_number(word: &str) -> Option<WordNumber> {
    classify_word_number(word).or_else(|| classify_spaced_scale(word).map(WordNumber::Major))
}

fn has_dot_thousands(raw: &str) -> bool {
    let trimmed =
        raw.trim_start_matches(['-', '\u{2212}', '\u{FF0D}', '$', '\u{20AC}', '\u{00A3}']);
    let Some((int_part, rest)) = trimmed.split_once('.') else {
        return false;
    };
    if !(1..=3).contains(&int_part.len())
        || int_part.starts_with('0')
        || !int_part.bytes().all(|b| b.is_ascii_digit())
    {
        return false;
    }
    let mut groups = 0usize;
    let mut first_all_zero = false;
    let mut tail = rest;
    loop {
        let digit_len = tail.bytes().take_while(u8::is_ascii_digit).count();
        if digit_len != 3 {
            break;
        }
        if groups == 0 && &tail[..3] == "000" {
            first_all_zero = true;
        }
        groups += 1;
        match tail[3..].strip_prefix('.') {
            Some(next) => tail = next,
            None => break,
        }
    }
    groups >= 2 || (groups == 1 && first_all_zero)
}

fn split_glued_number_words(word: &str) -> Option<Vec<&'static str>> {
    let len = word.len();
    if !(6..=256).contains(&len) || !word.bytes().all(|b| b.is_ascii_lowercase()) {
        return None;
    }
    let mut dp: Vec<Option<(usize, &'static str)>> = vec![None; len + 1];
    dp[0] = Some((0, ""));
    for end in 1..=len {
        let mut best: Option<(usize, &'static str)> = None;
        for cand in GLUED_NUMBER_WORDS.split(' ') {
            if cand.len() <= end && word[end - cand.len()..end] == *cand {
                if let Some((count, _)) = dp[end - cand.len()] {
                    let next = (count + 1, cand);
                    if best.is_none_or(|cur| next.0 < cur.0) {
                        best = Some(next);
                    }
                }
            }
        }
        dp[end] = best;
    }
    let (count, _) = dp[len]?;
    if count < 2 {
        return None;
    }
    let mut parts = Vec::with_capacity(count);
    let mut pos = len;
    while pos > 0 {
        let (_, part) = dp[pos]?;
        parts.push(part);
        pos -= part.len();
    }
    parts.reverse();
    Some(parts)
}

fn expand_glued_word_tokens(tokens: Vec<Token>) -> Vec<Token> {
    let mut out = Vec::with_capacity(tokens.len());
    for token in tokens {
        if let TokenKind::Word {
            ref lower,
            negative,
        } = token.kind
        {
            if classify_word_number(lower).is_none() {
                if let Some(parts) = split_glued_number_words(lower) {
                    for (i, part) in parts.into_iter().enumerate() {
                        out.push(Token {
                            kind: TokenKind::Word {
                                lower: part.to_owned(),
                                negative: negative && i == 0,
                            },
                            raw: part.to_owned(),
                        });
                    }
                    continue;
                }
            }
        }
        out.push(token);
    }
    out
}

#[derive(Default)]
struct PhraseAcc {
    active: bool,
    pending_one: bool,
    total: u128,
    current: u128,
    last_major: u128,
    has_hundred: bool,
    has_ten: bool,
    has_unit: bool,
    negative: bool,
    overflowed: bool,
    raw: String,
}

impl PhraseAcc {
    fn touch(&mut self, negative: bool, raw: &str) {
        if !self.active {
            *self = Self {
                active: true,
                last_major: u128::MAX,
                negative,
                raw: raw.to_owned(),
                ..Self::default()
            };
        } else {
            if !self.raw.is_empty() {
                self.raw.push(' ');
            }
            self.raw.push_str(raw);
        }
    }

    fn add_small(&mut self, value: u128, is_ten: bool, negative: bool, raw: &str) {
        self.touch(negative, raw);
        match self.current.checked_add(value) {
            Some(sum) => self.current = sum,
            None => self.overflowed = true,
        }
        if is_ten {
            self.has_ten = true;
        } else {
            self.has_unit = true;
        }
    }

    fn flush(&mut self, scan: &mut NumberScan, next_tok: Option<&Token>) {
        if !self.active {
            return;
        }
        let raw = std::mem::take(&mut self.raw);
        if self.overflowed {
            scan.overflow_phrases.push(raw);
        } else if !self.pending_one || self.negative {
            let current = if self.pending_one { 1 } else { self.current };
            match self.total.checked_add(current) {
                Some(sum) => push_claim(
                    scan,
                    NumericValue::from_u128(sum, self.negative),
                    raw,
                    true,
                    next_tok,
                ),
                None => scan.overflow_phrases.push(raw),
            }
        }
        *self = Self::default();
    }

    fn emit_standalone(
        &mut self,
        value: NumericValue,
        raw: &str,
        scan: &mut NumberScan,
        next_tok: Option<&Token>,
    ) {
        self.flush(scan, None);
        push_claim(scan, value, raw.to_owned(), true, next_tok);
    }

    fn apply_major(&mut self, scale: u128, negative: bool, raw: &str, scan: &mut NumberScan) {
        if self.active && self.current > 0 && scale >= self.last_major {
            self.flush(scan, None);
        }
        let was_active = self.active;
        self.touch(negative, raw);
        if !was_active {
            self.total = scale;
        } else {
            if self.pending_one {
                self.pending_one = false;
                self.current = 1;
            }
            let updated = if self.current == 0 && scale >= self.last_major {
                self.total.checked_mul(scale)
            } else {
                self.current
                    .max(1)
                    .checked_mul(scale)
                    .and_then(|scaled| self.total.checked_add(scaled))
            };
            match updated {
                Some(total) => self.total = total,
                None => self.overflowed = true,
            }
        }
        self.current = 0;
        self.last_major = scale;
        self.has_hundred = false;
        self.has_ten = false;
        self.has_unit = false;
    }
}

fn fold_tokens(tokens: &[Token], scan: &mut NumberScan) {
    let mut acc = PhraseAcc::default();
    let mut idx = 0usize;

    while idx < tokens.len() {
        let token = &tokens[idx];
        match &token.kind {
            TokenKind::Separator => acc.flush(scan, None),
            TokenKind::Percent => acc.flush(scan, Some(token)),
            TokenKind::Overflow => {
                acc.flush(scan, None);
                scan.overflow_phrases.push(token.raw.clone());
            }
            TokenKind::And => {
                if let Some(next_idx) = try_fold_mixed_half(&mut acc, tokens, idx, scan) {
                    idx = next_idx;
                    continue;
                }
                if can_bridge_and(&acc, tokens, idx + 1) {
                    acc.touch(false, &token.raw);
                } else {
                    acc.flush(scan, Some(token));
                }
            }
            TokenKind::Number { value, glued_scale } => {
                acc.flush(scan, None);
                if has_dot_thousands(&token.raw) {
                    scan.ambiguous_dot_thousands.push(token.raw.clone());
                    idx += 1;
                    continue;
                }
                idx =
                    fold_number_token(value, *glued_scale, &token.raw, tokens, idx, &mut acc, scan);
                continue;
            }
            TokenKind::Word { lower, negative } => {
                if !*negative && matches!(lower.as_str(), "minus" | "negative") {
                    acc.flush(scan, None);
                    match tokens.get(idx + 1) {
                        Some(Token {
                            kind: TokenKind::Number { value, glued_scale },
                            raw: next_raw,
                        }) if !value.is_negative() => {
                            if has_dot_thousands(next_raw) {
                                scan.ambiguous_dot_thousands.push(next_raw.clone());
                                idx += 2;
                                continue;
                            }
                            let neg = value.negated();
                            let combined = format!("{} {next_raw}", token.raw);
                            idx = fold_number_token(
                                &neg,
                                *glued_scale,
                                &combined,
                                tokens,
                                idx + 1,
                                &mut acc,
                                scan,
                            );
                            continue;
                        }
                        Some(Token {
                            kind: TokenKind::Overflow,
                            raw: next_raw,
                        }) => {
                            scan.overflow_phrases
                                .push(format!("{} {next_raw}", token.raw));
                            idx += 2;
                            continue;
                        }
                        Some(Token {
                            kind:
                                TokenKind::Word {
                                    lower: next_lower,
                                    negative: false,
                                },
                            raw: next_raw,
                        }) if classify_word_number(next_lower).is_some() => {
                            let combined = format!("{} {next_raw}", token.raw);
                            idx = fold_word(
                                tokens,
                                idx + 1,
                                next_lower,
                                true,
                                &combined,
                                &mut acc,
                                scan,
                            );
                            continue;
                        }
                        _ => {
                            idx += 1;
                            continue;
                        }
                    }
                }
                idx = fold_word(tokens, idx, lower, *negative, &token.raw, &mut acc, scan);
                continue;
            }
        }
        idx += 1;
    }

    acc.flush(scan, None);
}

fn fold_number_token(
    value: &NumericValue,
    glued_scale: Option<u128>,
    raw: &str,
    tokens: &[Token],
    idx: usize,
    acc: &mut PhraseAcc,
    scan: &mut NumberScan,
) -> usize {
    if glued_scale.is_some() {
        push_claim(
            scan,
            value.clone(),
            raw.to_owned(),
            false,
            tokens.get(idx + 1),
        );
        return idx + 1;
    }
    if matches!(
        unsigned_word(tokens.get(idx + 1)).and_then(|(w, _)| word_scale_after_number(w)),
        Some(WordNumber::Hundred | WordNumber::Major(_))
    ) {
        let rendered = value.to_string();
        if !rendered.contains('.') {
            let negative = value.is_negative();
            if let Ok(n) = rendered.trim_start_matches('-').parse::<u128>() {
                if (1..1_000).contains(&n) {
                    acc.touch(negative, raw);
                    acc.current = n;
                    acc.has_unit = true;
                    return idx + 1;
                }
            }
        }
    }
    fold_ascii_with_scales(value, raw, tokens, idx, scan)
}

fn fold_ascii_with_scales(
    value: &NumericValue,
    raw: &str,
    tokens: &[Token],
    idx: usize,
    scan: &mut NumberScan,
) -> usize {
    let mut current = value.clone();
    let mut claim_raw = raw.to_owned();
    let (mut last_scale, mut next_idx) = (0u128, idx + 1);
    let (mut used_scale, mut overflowed) = (false, false);

    while let Some((lower, scale_raw)) = unsigned_word(tokens.get(next_idx)) {
        let (scale, zeros, is_dozen) = match word_scale_after_number(lower) {
            Some(WordNumber::Dozen) if last_scale == 0 => (12, 2, true),
            Some(WordNumber::Hundred) if last_scale < 100 => (100, 2, false),
            Some(WordNumber::Major(s)) if last_scale < s => (s, s.ilog10() as usize, false),
            _ => break,
        };
        if is_dozen {
            if current.int_digit_len() >= MAX_SCALED_INT_DIGITS {
                overflowed = true;
            } else {
                let scaled = current.mul_by_u64(12);
                if scaled.int_digit_len() > MAX_SCALED_INT_DIGITS {
                    overflowed = true;
                } else {
                    current = scaled;
                }
            }
        } else if current.int_digit_len() + zeros > MAX_SCALED_INT_DIGITS {
            overflowed = true;
        } else {
            current = current.scale_by_zeros(zeros);
        }
        claim_raw = format!("{claim_raw} {scale_raw}");
        last_scale = scale;
        used_scale = true;
        next_idx += 1;
    }
    if !used_scale
        && !overflowed
        && matches!(tokens.get(next_idx).map(|t| &t.kind), Some(TokenKind::And))
    {
        let rendered = current.to_string();
        if !rendered.contains('.') {
            let mut half_pos = next_idx + 1;
            if unsigned_word(tokens.get(half_pos)).is_some_and(|(w, _)| matches!(w, "a" | "an")) {
                half_pos += 1;
            }
            if unsigned_word(tokens.get(half_pos))
                .is_some_and(|(w, _)| matches!(classify_word_number(w), Some(WordNumber::Half)))
            {
                for tok in &tokens[next_idx..=half_pos] {
                    claim_raw.push(' ');
                    claim_raw.push_str(&tok.raw);
                }
                let lower_raw = raw.to_ascii_lowercase();
                let negative = value.is_negative()
                    || raw.starts_with(['-', '\u{2212}', '\u{FF0D}'])
                    || lower_raw.starts_with("minus ")
                    || lower_raw.starts_with("negative ");
                let digits = rendered.trim_start_matches('-');
                let half_val = NumericValue::from_parts(negative, digits, "5")
                    .expect("integer digits and .5 are ASCII");
                used_scale = true;
                match resolve_half_scale(tokens, half_pos + 1) {
                    Some((scale, scale_raw, end)) => {
                        claim_raw.push(' ');
                        claim_raw.push_str(&scale_raw);
                        if scale == 12 {
                            if half_val.int_digit_len() >= MAX_SCALED_INT_DIGITS {
                                overflowed = true;
                            } else {
                                let scaled = half_val.mul_by_u64(12);
                                if scaled.int_digit_len() > MAX_SCALED_INT_DIGITS {
                                    overflowed = true;
                                } else {
                                    current = scaled;
                                }
                            }
                        } else {
                            let zeros = scale.ilog10() as usize;
                            if half_val.int_digit_len() + zeros > MAX_SCALED_INT_DIGITS {
                                overflowed = true;
                            } else {
                                current = half_val.scale_by_zeros(zeros);
                            }
                        }
                        next_idx = end;
                    }
                    None => {
                        current = half_val;
                        next_idx = half_pos + 1;
                    }
                }
            }
        }
    }
    if overflowed {
        scan.overflow_phrases.push(claim_raw);
    } else {
        push_claim(scan, current, claim_raw, used_scale, tokens.get(next_idx));
    }
    next_idx
}

fn try_fold_mixed_half(
    acc: &mut PhraseAcc,
    tokens: &[Token],
    and_idx: usize,
    scan: &mut NumberScan,
) -> Option<usize> {
    if !acc.active {
        return None;
    }
    let mut pos = and_idx + 1;
    if unsigned_word(tokens.get(pos)).is_some_and(|(w, _)| matches!(w, "a" | "an")) {
        pos += 1;
    }
    let (half_word, _) = unsigned_word(tokens.get(pos))?;
    if !matches!(classify_word_number(half_word), Some(WordNumber::Half)) {
        return None;
    }
    let completed_major = acc.total > 0 && acc.current == 0 && !acc.pending_one;
    let half_scale = resolve_half_scale(tokens, pos + 1);
    if completed_major && half_scale.is_some() {
        return None;
    }
    let mut raw = std::mem::take(&mut acc.raw);
    for token in &tokens[and_idx..=pos] {
        raw.push(' ');
        raw.push_str(&token.raw);
    }
    let (negative, overflowed) = (acc.negative, acc.overflowed);
    let whole = if acc.pending_one {
        Some(1u128)
    } else {
        acc.total.checked_add(acc.current)
    };
    let (value, next_idx) = match half_scale {
        Some((scale, scale_raw, end)) => {
            raw = format!("{raw} {scale_raw}");
            let sum = if acc.total > 0
                && acc.last_major > scale
                && (acc.current > 0 || acc.pending_one)
            {
                let coeff = if acc.pending_one { 1u128 } else { acc.current };
                coeff
                    .checked_mul(scale)
                    .and_then(|scaled| scaled.checked_add(scale / 2))
                    .and_then(|part| acc.total.checked_add(part))
            } else {
                whole.and_then(|w| w.checked_mul(scale)?.checked_add(scale / 2))
            };
            (sum.map(|v| NumericValue::from_u128(v, negative)), end)
        }
        None if completed_major && acc.last_major >= 1_000 => (
            acc.total
                .checked_add(acc.last_major / 2)
                .map(|v| NumericValue::from_u128(v, negative)),
            pos + 1,
        ),
        None => (
            whole.and_then(|w| NumericValue::from_parts(negative, &w.to_string(), "5").ok()),
            pos + 1,
        ),
    };
    *acc = PhraseAcc::default();
    match (overflowed, value) {
        (false, Some(v)) => push_claim(scan, v, raw, true, tokens.get(next_idx)),
        _ => scan.overflow_phrases.push(raw),
    }
    Some(next_idx)
}

fn fold_word(
    tokens: &[Token],
    idx: usize,
    lower: &str,
    negative: bool,
    raw: &str,
    acc: &mut PhraseAcc,
    scan: &mut NumberScan,
) -> usize {
    let Some(kind) = classify_word_number(lower) else {
        if !negative && acc.active && !acc.overflowed {
            if let Some(scale) = classify_spaced_scale(lower) {
                acc.apply_major(scale, false, raw, scan);
                return idx + 1;
            }
        }
        acc.flush(scan, tokens.get(idx));
        return idx + 1;
    };
    let next_hundred = matches!(word_kind(tokens.get(idx + 1)), Some(WordNumber::Hundred));
    match kind {
        WordNumber::One => {
            let blocked = acc.pending_one || acc.has_unit || (acc.has_hundred && next_hundred);
            if acc.active && !blocked {
                acc.add_small(1, false, negative, raw);
            } else {
                acc.flush(scan, None);
                acc.touch(negative, raw);
                acc.pending_one = true;
            }
        }
        WordNumber::Unit(val) => {
            let blocked = acc.pending_one
                || acc.has_unit
                || (acc.has_ten && val >= 10)
                || (acc.has_hundred && next_hundred);
            if acc.active && blocked {
                acc.flush(scan, None);
            }
            acc.add_small(val, false, negative, raw);
        }
        WordNumber::Ten(val) => {
            if acc.active && (acc.pending_one || acc.has_ten || acc.has_unit) {
                acc.flush(scan, None);
            }
            acc.add_small(val, true, negative, raw);
        }
        WordNumber::Hundred => {
            if acc.active && acc.has_hundred {
                acc.flush(scan, None);
            }
            let factor = if !acc.active || acc.pending_one {
                1
            } else {
                acc.current.max(1)
            };
            acc.touch(negative, raw);
            acc.pending_one = false;
            match factor.checked_mul(100) {
                Some(prod) => acc.current = prod,
                None => acc.overflowed = true,
            }
            acc.has_hundred = true;
            acc.has_ten = false;
            acc.has_unit = false;
        }
        WordNumber::Major(scale) => acc.apply_major(scale, negative, raw, scan),
        WordNumber::Dozen
            if acc.active
                && !acc.overflowed
                && (acc.pending_one || acc.current > 0 || acc.total > 0) =>
        {
            let base = if acc.pending_one {
                Some(1u128)
            } else {
                acc.total.checked_add(acc.current)
            };
            match base.and_then(|v| v.checked_mul(12)) {
                Some(prod) => {
                    acc.total = prod;
                    acc.current = 0;
                    acc.pending_one = false;
                }
                None => acc.overflowed = true,
            }
            acc.touch(negative, raw);
            acc.flush(scan, tokens.get(idx + 1));
        }
        WordNumber::Dozen => acc.emit_standalone(
            NumericValue::from_u128(12, negative),
            raw,
            scan,
            tokens.get(idx + 1),
        ),
        WordNumber::Half => {
            let (value, claim_raw, next_idx) = match resolve_half_scale(tokens, idx + 1) {
                Some((scale, scale_raw, end)) => (
                    NumericValue::from_u128(scale / 2, negative),
                    format!("{raw} {scale_raw}"),
                    end,
                ),
                None => (
                    NumericValue::from_parts(negative, "0", "5").expect("0.5 is ASCII"),
                    raw.to_owned(),
                    idx + 1,
                ),
            };
            acc.emit_standalone(value, &claim_raw, scan, tokens.get(next_idx));
            return next_idx;
        }
        WordNumber::Double => acc.emit_standalone(
            NumericValue::from_u128(2, negative),
            raw,
            scan,
            tokens.get(idx + 1),
        ),
        WordNumber::Triple => acc.emit_standalone(
            NumericValue::from_u128(3, negative),
            raw,
            scan,
            tokens.get(idx + 1),
        ),
    }
    idx + 1
}

fn unsigned_word(token: Option<&Token>) -> Option<(&str, &str)> {
    let tok = token?;
    match &tok.kind {
        TokenKind::Word {
            lower,
            negative: false,
        } => Some((lower.as_str(), tok.raw.as_str())),
        _ => None,
    }
}

fn word_kind(token: Option<&Token>) -> Option<WordNumber> {
    match &token?.kind {
        TokenKind::Word { lower, .. } => classify_word_number(lower),
        _ => None,
    }
}

fn resolve_half_scale(tokens: &[Token], start: usize) -> Option<(u128, String, usize)> {
    let mut pos = start;
    let article = unsigned_word(tokens.get(pos))
        .filter(|(word, _)| matches!(*word, "a" | "an"))
        .map(|(_, art)| art);
    if article.is_some() {
        pos += 1;
    }
    let (word, scale_raw) = unsigned_word(tokens.get(pos))?;
    let scale = match classify_word_number(word) {
        Some(WordNumber::Dozen) => 12,
        Some(WordNumber::Hundred) => 100,
        Some(WordNumber::Major(value)) => value,
        _ => return None,
    };
    let label = article.map_or_else(|| scale_raw.to_owned(), |art| format!("{art} {scale_raw}"));
    Some((scale, label, pos + 1))
}

fn can_bridge_and(acc: &PhraseAcc, tokens: &[Token], start: usize) -> bool {
    if !acc.active || acc.pending_one || acc.has_ten || acc.has_unit {
        return false;
    }
    let after_hundred = acc.has_hundred && acc.current >= 100 && acc.current.is_multiple_of(100);
    let after_major = acc.current == 0 && acc.total > 0;
    if !after_hundred && !after_major {
        return false;
    }
    let Some(end) = scan_small_coefficient_end(tokens, start, !after_hundred) else {
        return false;
    };
    let mut after_coeff = end;
    if matches!(
        tokens.get(after_coeff).map(|t| &t.kind),
        Some(TokenKind::And)
    ) {
        let mut half_pos = after_coeff + 1;
        if unsigned_word(tokens.get(half_pos)).is_some_and(|(w, _)| matches!(w, "a" | "an")) {
            half_pos += 1;
        }
        if unsigned_word(tokens.get(half_pos))
            .is_some_and(|(w, _)| matches!(classify_word_number(w), Some(WordNumber::Half)))
        {
            after_coeff = half_pos + 1;
        }
    }
    let starts_new_group = if after_coeff > end {
        match resolve_half_scale(tokens, after_coeff) {
            Some((100, _, _)) => after_hundred,
            Some((scale, _, _)) if scale >= 1_000 => scale >= acc.last_major,
            _ => false,
        }
    } else {
        match word_kind(tokens.get(end)) {
            Some(WordNumber::Hundred) => after_hundred,
            Some(WordNumber::Major(scale)) => scale >= acc.last_major,
            _ => false,
        }
    };
    !starts_new_group
}

fn scan_small_coefficient_end(
    tokens: &[Token],
    start: usize,
    allow_hundred: bool,
) -> Option<usize> {
    let mut pos = start;
    let (mut seen_hundred, mut seen_ten, mut seen_unit) = (false, false, false);
    while pos < tokens.len() {
        if seen_hundred
            && !seen_ten
            && !seen_unit
            && matches!(tokens.get(pos).map(|t| &t.kind), Some(TokenKind::And))
            && matches!(
                word_kind(tokens.get(pos + 1)),
                Some(WordNumber::One | WordNumber::Unit(_) | WordNumber::Ten(_))
            )
        {
            pos += 1;
            continue;
        }
        let Some(kind) = word_kind(tokens.get(pos)) else {
            break;
        };
        match kind {
            WordNumber::One | WordNumber::Unit(_) => {
                let too_large = matches!(kind, WordNumber::Unit(val) if seen_ten && val >= 10);
                if seen_unit || too_large {
                    break;
                }
                let next_is_h = matches!(word_kind(tokens.get(pos + 1)), Some(WordNumber::Hundred));
                if allow_hundred && !seen_hundred && !seen_ten && next_is_h {
                    seen_hundred = true;
                    pos += 2;
                } else {
                    seen_unit = true;
                    pos += 1;
                }
            }
            WordNumber::Ten(_) if !seen_ten && !seen_unit => {
                seen_ten = true;
                pos += 1;
            }
            WordNumber::Hundred if allow_hundred && !seen_hundred && !seen_ten && !seen_unit => {
                seen_hundred = true;
                pos += 1;
            }
            _ => break,
        }
    }
    (pos > start).then_some(pos)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn values_as_strings(text: &str) -> Vec<String> {
        scan_numbers(text)
            .values
            .into_iter()
            .map(|claim| claim.value.to_string())
            .collect()
    }

    #[test]
    fn p1_refuses_non_ascii_numerics_and_ideographs() {
        let sample =
            "\u{FF10}\u{0661}\u{2460}\u{00BD}\u{00B2}\u{2161}\u{4E09}\u{4E96}\u{58F1}\u{3007}";
        let found: Vec<u32> = scan_numbers(sample)
            .non_ascii_numerics
            .into_iter()
            .map(|item| item.code_point)
            .collect();
        assert_eq!(
            found,
            [0xFF10, 0x0661, 0x2460, 0x00BD, 0x00B2, 0x2161, 0x4E09, 0x4E96, 0x58F1, 0x3007]
        );
        assert_eq!(
            scan_numbers(&"\u{2460}".repeat(5_000))
                .non_ascii_numerics
                .len(),
            1
        );
    }

    #[test]
    fn p2_parses_words_compounds_mixed_half_and_digit_scales() {
        let cases: &[(&str, &[&str])] = &[
            ("one day, one user, number one", &[]),
            ("two three four five nine ten", &["2", "3", "4", "5", "9", "10"]),
            (
                "eleven twelve thirteen fourteen fifteen sixteen seventeen eighteen nineteen twenty",
                &["11", "12", "13", "14", "15", "16", "17", "18", "19", "20"],
            ),
            ("thirty forty fifty sixty seventy eighty ninety", &["30", "40", "50", "60", "70", "80", "90"]),
            ("ten thousand teams", &["10000"]),
            ("twenty-five customers", &["25"]),
            ("twenty-one", &["21"]),
            ("two dozen donuts", &["24"]),
            ("one dozen", &["12"]),
            ("dozen", &["12"]),
            ("three hundred fifty", &["350"]),
            ("one hundred and twenty-five", &["125"]),
            ("one hundred and five thousand", &["105000"]),
            ("two thousand and twenty-five", &["2025"]),
            ("between two thousand and twenty-five thousand", &["2000", "25000"]),
            ("two million and three hundred fifty thousand", &["2350000"]),
            ("two million three hundred thousand forty two", &["2300042"]),
            ("four billion", &["4000000000"]),
            ("cut in half, double speed, triple output", &["0.5", "2", "3"]),
            ("half a million users", &["500000"]),
            ("half million users", &["500000"]),
            ("half a thousand", &["500"]),
            ("half a hundred", &["50"]),
            ("half a dozen", &["6"]),
            ("half a second", &["0.5"]),
            ("-half a million", &["-500000"]),
            ("one and a half million", &["1500000"]),
            ("two and a half thousand", &["2500"]),
            ("one and a half dozen", &["18"]),
            ("three and a half", &["3.5"]),
            ("-one and a half million", &["-1500000"]),
            ("2 dozen", &["24"]),
            ("2.5 dozen", &["30"]),
            ("2 hundred thousand", &["200000"]),
            ("2.5 million users", &["2500000"]),
            ("10 thousand teams", &["10000"]),
            ("tw\u{200B}enty-fi*ve* f\u{1D173}ive tw\u{180B}enty", &["25", "5", "20"]),
            ("between two and five", &["2", "5"]),
            ("twenty twenty", &["20", "20"]),
            ("twenty twelve", &["20", "12"]),
            ("ninety nineteen", &["90", "19"]),
            ("three hundred two hundred", &["300", "200"]),
            ("three hundred one hundred", &["300", "100"]),
            ("three hundred and two hundred", &["300", "200"]),
            ("two thousand and five thousand", &["2000", "5000"]),
            (
                "between two thousand and one hundred and five thousand",
                &["2000", "105000"],
            ),
            ("two million three and a half thousand", &["2003500"]),
            (
                "between two thousand and three and a half thousand",
                &["2000", "3500"],
            ),
            ("2 and a half million", &["2500000"]),
            ("-2 and a half million", &["-2500000"]),
            ("2 and a half dozen", &["30"]),
            ("one hundred dozen", &["1200"]),
            ("twenty \u{2212}one", &["20", "-1"]),
            ("between two thousand and half a million", &["2000", "500000"]),
            ("one million and a half", &["1500000"]),
            ("-one million and a half", &["-1500000"]),
            ("2 hundred and five thousand", &["205000"]),
        ];
        for (input, expected) in cases {
            assert_eq!(values_as_strings(input), *expected, "input: {input}");
        }
        let exact_1000_dozen = format!("1{} dozen", "0".repeat(998));
        let dozen_scan = scan_numbers(&exact_1000_dozen);
        assert!(dozen_scan.overflow_phrases.is_empty());
        assert_eq!(dozen_scan.values[0].value.to_string().len(), 1_000);
        let over_1000_dozen = format!("9{} dozen", "0".repeat(998));
        assert!(!scan_numbers(&over_1000_dozen).overflow_phrases.is_empty());
    }

    #[test]
    fn p6_preserves_minus_sign_and_masks_only_clean_citations() {
        let cases: &[(&str, &[&str])] = &[
            ("-14", &["-14"]),
            ("\u{2212}14", &["-14"]),
            ("\u{FF0D}14", &["-14"]),
            ("dropped -14 points (\u{2212}14%)", &["-14", "-14"]),
            ("twenty \u{2212}five", &["20", "-5"]),
            ("10-14", &["10", "14"]),
            ("COVID-19", &["19"]),
            ("-0", &["0"]),
            ("1,000 and 14.00 and 0.50", &["1000", "14", "0.5"]),
            ("See [F1, FACT-4] for 14s.", &["14"]),
            ("Bad [F\u{200B}1] is not masked.", &["1"]),
        ];
        for (input, expected) in cases {
            assert_eq!(values_as_strings(input), *expected, "input: {input}");
        }
        assert_ne!(values_as_strings("-14"), values_as_strings("14"));
    }

    #[test]
    fn attacker_huge_inputs_and_billion_chains_stay_linear_and_never_panic() {
        assert!(!scan_numbers(&"billion ".repeat(20))
            .overflow_phrases
            .is_empty());
        assert!(!scan_numbers(&format!("{} billion", "9".repeat(1_000)))
            .overflow_phrases
            .is_empty());
        let scan = scan_numbers(&format!("{}[F1] 14s", "[".repeat(50_000)));
        assert_eq!(scan.values.len(), 1);
        assert_eq!(scan.values[0].value.to_string(), "14");
    }

    #[test]
    fn n1_and_n2_glued_scales_trillion_minus_negative_and_obfuscated_forms() {
        let cases: &[(&str, &[&str])] = &[
            ("10k users", &["10000"]),
            ("$5m", &["5000000"]),
            ("-$5m", &["-5000000"]),
            (
                "$5mn and 2.5bn and 3B and 4tn and 2T",
                &[
                    "5000000",
                    "2500000000",
                    "3000000000",
                    "4000000000000",
                    "2000000000000",
                ],
            ),
            ("two trillion", &["2000000000000"]),
            ("two trillion and five hundred billion", &["2500000000000"]),
            ("half a trillion", &["500000000000"]),
            ("minus five", &["-5"]),
            ("negative five", &["-5"]),
            ("minus 10k", &["-10000"]),
            ("negative two trillion", &["-2000000000000"]),
            ("minus one", &["-1"]),
            ("minus 0 and a half", &["-0.5"]),
            ("twenty minus five", &["20", "-5"]),
            ("negative feedback", &[]),
            ("10 m", &["10"]),
            ("14s", &["14"]),
            ("3x", &["3"]),
            ("5G", &["5"]),
            ("4K video", &["4000"]),
            ("B2B", &["2"]),
        ];
        for (input, expected) in cases {
            assert_eq!(values_as_strings(input), *expected, "input: {input}");
        }

        let bold_fifty = scan_numbers("\u{1D41F}\u{1D422}\u{1D41F}\u{1D42D}\u{1D432} percent");
        assert_eq!(bold_fifty.styled_words.len(), 1);
        let fullwidth_fifty = scan_numbers("\u{FF46}\u{FF49}\u{FF46}\u{FF54}\u{FF59} percent");
        assert_eq!(fullwidth_fifty.styled_words.len(), 1);
        let circled_fifty = scan_numbers("\u{24D5}\u{24D8}\u{24D5}\u{24E3}\u{24E8} percent");
        assert_eq!(circled_fifty.styled_words.len(), 1);
        let cyr_six = scan_numbers("\u{0455}\u{0456}\u{0445} teams");
        assert_eq!(cyr_six.lookalike_numbers.len(), 1);
        assert_eq!(cyr_six.lookalike_numbers[0].folded, "six");

        for honest in [
            "Мы запустили новую версию вчера к вечеру и собрали отзывы.",
            "Κυκλοφορήσαμε τη νέα έκδοση χθες και συλλέξαμε σχόλια.",
        ] {
            let s = scan_numbers(honest);
            assert!(s.styled_words.is_empty(), "styled: {honest}");
            assert!(s.lookalike_numbers.is_empty(), "lookalike: {honest}");
        }
    }

    #[test]
    fn n3_n4_n6_n7_spaced_scales_glued_words_dot_thousands_and_units() {
        let cases: &[(&str, &[&str])] = &[
            ("minus $5m", &["-5000000"]),
            ("negative $5m", &["-5000000"]),
            ("Profit: $5,000,000 in 2026.", &["5000000", "2026"]),
            ("10 k teams", &["10000"]),
            ("10 K teams", &["10000"]),
            ("ten k teams", &["10000"]),
            ("10 bn teams", &["10000000000"]),
            ("10 mn teams", &["10000000"]),
            ("10 tn teams", &["10000000000000"]),
            ("10kk teams", &["10000000"]),
            ("10 m", &["10"]),
            ("k-means and vitamin K", &[]),
            ("10 lakh teams", &["1000000"]),
            ("10 crore teams", &["100000000"]),
            ("tenlakhs", &["1000000"]),
            ("twocrores", &["20000000"]),
            ("1.234", &["1.234"]),
            ("fivehundred teams", &["500"]),
            ("twothousand users", &["2000"]),
            ("twentyfive tests", &["25"]),
            ("twentyfive k teams", &["25000"]),
            ("minus twentyfive k teams", &["-25000"]),
            ("fivehundred thousand", &["500000"]),
            ("minus fivehundred", &["-500"]),
            ("someone everyone money stone", &[]),
        ];
        for (input, expected) in cases {
            assert_eq!(values_as_strings(input), *expected, "input: {input}");
        }
        let dot_ten = scan_numbers("10.000 teams");
        assert_eq!(dot_ten.ambiguous_dot_thousands, vec!["10.000"]);
        assert!(dot_ten.values.is_empty());
        let dot_million = scan_numbers("1.000.000 teams");
        assert_eq!(dot_million.ambiguous_dot_thousands, vec!["1.000.000"]);
        assert!(dot_million.values.is_empty());
        let dot_mixed = scan_numbers("1.234.000 teams");
        assert_eq!(dot_mixed.ambiguous_dot_thousands, vec!["1.234.000"]);
        assert!(dot_mixed.values.is_empty());
        assert!(scan_numbers("1.234 teams")
            .ambiguous_dot_thousands
            .is_empty());
        let dot_neg = scan_numbers("minus 10.000 teams");
        assert_eq!(dot_neg.ambiguous_dot_thousands, vec!["10.000"]);
        assert!(dot_neg.values.is_empty());
        assert!(scan_numbers("14.00 and 0.50 and 0.000")
            .ambiguous_dot_thousands
            .is_empty());

        let mins = scan_numbers("Builds take 14 minutes.");
        assert_eq!(mins.values[0].unit.as_deref(), Some("minute"));
        assert_eq!(mins.values[0].unit_raw.as_deref(), Some("minutes"));
        assert_eq!(
            scan_numbers("5%").values[0].unit.as_deref(),
            Some("percent")
        );
        assert_eq!(
            scan_numbers("$5m").values[0].unit.as_deref(),
            Some("dollar")
        );
        assert_eq!(
            scan_numbers("5 million dollars").values[0].unit.as_deref(),
            Some("dollar")
        );
        assert_eq!(
            scan_numbers("10 GiB").values[0].unit.as_deref(),
            Some("GiB")
        );
        assert_eq!(scan_numbers("10 GB").values[0].unit.as_deref(), Some("GB"));
        assert_eq!(scan_numbers("10 Gb").values[0].unit.as_deref(), Some("Gb"));
        assert_eq!(scan_numbers("10 gb").values[0].unit.as_deref(), Some("gb"));
        assert_eq!(
            scan_numbers("10 m").values[0].unit.as_deref(),
            Some("metre")
        );
        assert_eq!(
            scan_numbers("10 meters").values[0].unit.as_deref(),
            Some("metre")
        );
    }
}
