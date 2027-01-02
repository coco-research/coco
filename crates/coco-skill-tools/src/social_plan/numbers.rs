//! Exact number extraction, English number-word folding, and signed values (P1, P2, P6).
#![forbid(unsafe_code)]

use std::collections::BTreeSet;

pub use super::numeric_value::NumericValue;
use super::numeric_value::{classify_word_number, WordNumber};
use super::parse::is_fact_id;
pub use super::unicode_norm::{
    find_mixed_script_words, is_invisible, is_non_ascii_numeric, normalize_phrase_text,
    strip_invisible_and_markdown, MixedScriptWord, Script,
};

const MAX_SCALED_INT_DIGITS: usize = 1_000;

/// Single numeric claim extracted from ASCII digits or English number words.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct NumericClaim {
    pub value: NumericValue,
    pub raw: String,
    pub from_word: bool,
}

/// Non-ASCII Unicode numeric character rejected under P1.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct NonAsciiNumeric {
    pub ch: char,
    pub code_point: u32,
}

/// Result of scanning text for P1 non-ASCII numerics, P2 word numbers, and P6 signed values.
#[derive(Clone, Debug, Default, Eq, PartialEq)]
pub struct NumberScan {
    pub values: Vec<NumericClaim>,
    pub non_ascii_numerics: Vec<NonAsciiNumeric>,
    pub overflow_phrases: Vec<String>,
}

/// Scan text for P1 non-ASCII numerics, P2 English number words, and P6 signed numbers.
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

    let masked = mask_inline_citations(text);
    let cleaned = strip_invisible_and_markdown(&masked);
    let tokens = tokenize(&cleaned);
    fold_tokens(&tokens, &mut scan);
    scan
}

fn mask_inline_citations(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    let mut rest = text;
    while let Some((before, after_open)) = rest.split_once('[') {
        out.push_str(before);
        let Some(delim_pos) = after_open.find(['[', ']']) else {
            out.push('[');
            out.push_str(after_open);
            return out;
        };
        if after_open.as_bytes()[delim_pos] == b'[' {
            out.push('[');
            out.push_str(&after_open[..delim_pos]);
            rest = &after_open[delim_pos..];
            continue;
        }
        let inner = &after_open[..delim_pos];
        let mut tokens = inner
            .split(|ch: char| matches!(ch, ',' | ';') || ch.is_ascii_whitespace())
            .filter(|token| !token.is_empty());
        if tokens.next().is_some_and(is_fact_id) && tokens.all(is_fact_id) {
            out.push(' ');
        } else {
            out.push('[');
            out.push_str(inner);
            out.push(']');
        }
        rest = &after_open[delim_pos + 1..];
    }
    out.push_str(rest);
    out
}

enum TokenKind {
    Word { lower: String, negative: bool },
    Number(NumericValue),
    And,
    Separator,
}

struct Token {
    kind: TokenKind,
    raw: String,
}

fn tokenize(cleaned: &str) -> Vec<Token> {
    let chars: Vec<char> = cleaned.chars().collect();
    let mut tokens = Vec::new();
    let mut idx = 0usize;

    while idx < chars.len() {
        let ch = chars[idx];
        let prev_is_alnum = idx > 0 && chars[idx - 1].is_alphanumeric();
        let next = chars.get(idx + 1).copied();
        let has_minus = matches!(ch, '\u{2212}' | '\u{FF0D}') || (ch == '-' && !prev_is_alnum);
        let dot_digit = ch == '.' && next.is_some_and(|c| c.is_ascii_digit()) && !prev_is_alnum;

        if has_minus {
            let signed_num = next.is_some_and(|c| {
                c.is_ascii_digit()
                    || (c == '.' && chars.get(idx + 2).is_some_and(|d| d.is_ascii_digit()))
            });
            if signed_num {
                let (value, raw, end) = read_ascii_number(&chars, idx + 1, true, ch);
                tokens.push(Token {
                    kind: TokenKind::Number(value),
                    raw,
                });
                idx = end;
                continue;
            }
            if next.is_some_and(char::is_alphabetic) {
                push_separator(&mut tokens);
                let (lower, raw, end) = read_word(&chars, idx + 1, Some(ch));
                tokens.push(Token {
                    kind: TokenKind::Word {
                        lower,
                        negative: true,
                    },
                    raw,
                });
                idx = end;
                continue;
            }
        }

        if ch.is_ascii_digit() || dot_digit {
            let (value, raw, end) = read_ascii_number(&chars, idx, false, '\0');
            tokens.push(Token {
                kind: TokenKind::Number(value),
                raw,
            });
            idx = end;
            continue;
        }

        if ch.is_alphabetic() {
            let (lower, raw, end) = read_word(&chars, idx, None);
            let kind = if lower == "and" {
                TokenKind::And
            } else {
                TokenKind::Word {
                    lower,
                    negative: false,
                }
            };
            tokens.push(Token { kind, raw });
            idx = end;
            continue;
        }

        let is_word_hyphen = ch == '-' && prev_is_alnum && next.is_some_and(char::is_alphabetic);
        if !ch.is_whitespace() && !is_word_hyphen {
            push_separator(&mut tokens);
        }
        idx += 1;
    }

    tokens
}

fn push_separator(tokens: &mut Vec<Token>) {
    if !matches!(
        tokens.last().map(|tok| &tok.kind),
        Some(TokenKind::Separator)
    ) {
        tokens.push(Token {
            kind: TokenKind::Separator,
            raw: String::new(),
        });
    }
}

fn read_word(chars: &[char], start: usize, sign: Option<char>) -> (String, String, usize) {
    let mut raw = String::new();
    let mut lower = String::new();
    raw.extend(sign);
    let mut idx = start;
    while idx < chars.len() && chars[idx].is_alphabetic() {
        raw.push(chars[idx]);
        lower.extend(chars[idx].to_lowercase());
        idx += 1;
    }
    (lower, raw, idx)
}

fn read_ascii_number(
    chars: &[char],
    start: usize,
    negative: bool,
    sign: char,
) -> (NumericValue, String, usize) {
    let mut raw = String::new();
    let mut int_part = String::new();
    let mut frac_part = String::new();
    if negative {
        raw.push(sign);
    }

    let mut idx = consume_digits(chars, start, &mut int_part, &mut raw);
    if (1..=3).contains(&int_part.len()) && !int_part.starts_with('0') {
        while idx + 3 < chars.len()
            && chars[idx] == ','
            && chars[idx + 1..=idx + 3].iter().all(char::is_ascii_digit)
            && !chars.get(idx + 4).is_some_and(char::is_ascii_digit)
        {
            raw.push(',');
            idx = consume_digits(chars, idx + 1, &mut int_part, &mut raw);
        }
    }

    if chars.get(idx) == Some(&'.') && chars.get(idx + 1).is_some_and(char::is_ascii_digit) {
        raw.push('.');
        idx = consume_digits(chars, idx + 1, &mut frac_part, &mut raw);
    }

    let value = NumericValue::from_parts(negative, &int_part, &frac_part)
        .expect("consume_digits collects ASCII digits only");
    (value, raw, idx)
}

fn consume_digits(chars: &[char], start: usize, digits: &mut String, raw: &mut String) -> usize {
    let mut idx = start;
    while idx < chars.len() && chars[idx].is_ascii_digit() {
        digits.push(chars[idx]);
        raw.push(chars[idx]);
        idx += 1;
    }
    idx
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

    fn flush(&mut self, scan: &mut NumberScan) {
        if !self.active {
            return;
        }
        let raw = std::mem::take(&mut self.raw);
        if self.overflowed {
            scan.overflow_phrases.push(raw);
        } else if !self.pending_one || self.negative {
            let current = if self.pending_one { 1 } else { self.current };
            match self.total.checked_add(current) {
                Some(sum) => scan.values.push(NumericClaim {
                    value: NumericValue::from_u128(sum, self.negative),
                    raw,
                    from_word: true,
                }),
                None => scan.overflow_phrases.push(raw),
            }
        }
        *self = Self::default();
    }

    fn emit_standalone(&mut self, value: NumericValue, raw: &str, scan: &mut NumberScan) {
        self.flush(scan);
        scan.values.push(NumericClaim {
            value,
            raw: raw.to_owned(),
            from_word: true,
        });
    }

    fn apply_major(&mut self, scale: u128, negative: bool, raw: &str, scan: &mut NumberScan) {
        if self.active && self.current > 0 && scale >= self.last_major {
            self.flush(scan);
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
            TokenKind::Separator => acc.flush(scan),
            TokenKind::And => {
                if let Some(next_idx) = try_fold_mixed_half(&mut acc, tokens, idx, scan) {
                    idx = next_idx;
                    continue;
                }
                if can_bridge_and(&acc, tokens, idx + 1) {
                    acc.touch(false, &token.raw);
                } else {
                    acc.flush(scan);
                }
            }
            TokenKind::Number(value) => {
                acc.flush(scan);
                if matches!(
                    unsigned_word(tokens.get(idx + 1)).and_then(|(w, _)| classify_word_number(w)),
                    Some(WordNumber::Hundred | WordNumber::Major(_))
                ) {
                    let rendered = value.to_string();
                    if !rendered.contains('.') {
                        let negative = rendered.starts_with('-');
                        if let Ok(n) = rendered.trim_start_matches('-').parse::<u128>() {
                            if (1..1_000).contains(&n) {
                                acc.touch(negative, &token.raw);
                                acc.current = n;
                                acc.has_unit = true;
                                idx += 1;
                                continue;
                            }
                        }
                    }
                }
                idx = fold_ascii_with_scales(value, &token.raw, tokens, idx, scan);
                continue;
            }
            TokenKind::Word { lower, negative } => {
                idx = fold_word(tokens, idx, lower, *negative, &token.raw, &mut acc, scan);
                continue;
            }
        }
        idx += 1;
    }

    acc.flush(scan);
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
        let (scale, zeros, is_dozen) = match classify_word_number(lower) {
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
                let negative =
                    rendered.starts_with('-') || raw.starts_with(['-', '\u{2212}', '\u{FF0D}']);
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
        scan.values.push(NumericClaim {
            value: current,
            raw: claim_raw,
            from_word: used_scale,
        });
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
        (false, Some(v)) => scan.values.push(NumericClaim {
            value: v,
            raw,
            from_word: true,
        }),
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
        acc.flush(scan);
        return idx + 1;
    };
    let next_hundred = matches!(word_kind(tokens.get(idx + 1)), Some(WordNumber::Hundred));
    match kind {
        WordNumber::One => {
            let blocked = acc.pending_one || acc.has_unit || (acc.has_hundred && next_hundred);
            if acc.active && !blocked {
                acc.add_small(1, false, negative, raw);
            } else {
                acc.flush(scan);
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
                acc.flush(scan);
            }
            acc.add_small(val, false, negative, raw);
        }
        WordNumber::Ten(val) => {
            if acc.active && (acc.pending_one || acc.has_ten || acc.has_unit) {
                acc.flush(scan);
            }
            acc.add_small(val, true, negative, raw);
        }
        WordNumber::Hundred => {
            if acc.active && acc.has_hundred {
                acc.flush(scan);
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
            acc.flush(scan);
        }
        WordNumber::Dozen => acc.emit_standalone(NumericValue::from_u128(12, negative), raw, scan),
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
            acc.emit_standalone(value, &claim_raw, scan);
            return next_idx;
        }
        WordNumber::Double => acc.emit_standalone(NumericValue::from_u128(2, negative), raw, scan),
        WordNumber::Triple => acc.emit_standalone(NumericValue::from_u128(3, negative), raw, scan),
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
}
