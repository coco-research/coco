//! Citation masking and linear-time lexical tokenization for social-plan number scanning.
#![forbid(unsafe_code)]

use super::numeric_value::{glued_scale_zeros, NumericValue};
use super::parse::is_fact_id;

/// Maximum integer digit count permitted after applying a scale multiplier or glued suffix.
pub const MAX_SCALED_INT_DIGITS: usize = 1_000;

/// Kind of lexical token emitted by [`tokenize`].
#[derive(Clone, Debug, Eq, PartialEq)]
pub enum TokenKind {
    Word {
        lower: String,
        negative: bool,
    },
    Number {
        value: NumericValue,
        glued_scale: Option<u128>,
    },
    Overflow,
    And,
    Percent,
    Separator,
}

/// Token paired with the exact raw substring consumed from cleaned input
/// (empty for synthetic [`TokenKind::Separator`] boundaries).
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct Token {
    pub kind: TokenKind,
    pub raw: String,
}

/// Replace clean inline fact citations such as `[F1, FACT-4]` with a single space.
pub fn mask_inline_citations(text: &str) -> String {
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

/// Tokenize normalized text into words, numbers (with optional glued scales), `and`, and separators.
pub fn tokenize(cleaned: &str) -> Vec<Token> {
    let chars: Vec<char> = cleaned.chars().collect();
    let mut tokens = Vec::new();
    let mut idx = 0usize;

    while idx < chars.len() {
        let ch = chars[idx];
        let prev_is_alnum = idx > 0 && chars[idx - 1].is_alphanumeric();
        let before_is_alpha = idx > 0 && chars[idx - 1].is_alphabetic();
        let next = chars.get(idx + 1).copied();
        let has_minus = matches!(ch, '\u{2212}' | '\u{FF0D}') || (ch == '-' && !prev_is_alnum);
        let dot_digit = ch == '.' && next.is_some_and(|c| c.is_ascii_digit()) && !prev_is_alnum;

        if has_minus {
            let (currency, num_start) = match next {
                Some(sym) if is_currency(sym) => (Some(sym), idx + 2),
                _ => (None, idx + 1),
            };
            if starts_ascii_number(&chars, num_start) {
                let (kind, raw, end) =
                    read_ascii_number(&chars, num_start, Some(ch), currency, false);
                tokens.push(Token { kind, raw });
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

        if is_currency(ch) && starts_ascii_number(&chars, idx + 1) {
            let (kind, raw, end) = read_ascii_number(&chars, idx + 1, None, Some(ch), false);
            tokens.push(Token { kind, raw });
            idx = end;
            continue;
        }

        if ch.is_ascii_digit() || dot_digit {
            let (kind, raw, end) = read_ascii_number(&chars, idx, None, None, before_is_alpha);
            tokens.push(Token { kind, raw });
            idx = end;
            continue;
        }

        if ch == '%' {
            tokens.push(Token {
                kind: TokenKind::Percent,
                raw: "%".to_owned(),
            });
            idx += 1;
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

fn is_currency(ch: char) -> bool {
    matches!(ch, '$' | '\u{20AC}' | '\u{00A3}')
}

fn starts_ascii_number(chars: &[char], pos: usize) -> bool {
    chars.get(pos).is_some_and(|&c| {
        c.is_ascii_digit() || (c == '.' && chars.get(pos + 1).is_some_and(char::is_ascii_digit))
    })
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
    sign: Option<char>,
    currency: Option<char>,
    before_is_alpha: bool,
) -> (TokenKind, String, usize) {
    let mut raw = String::new();
    let mut int_part = String::new();
    let mut frac_part = String::new();
    let negative = sign.is_some();
    raw.extend(sign);
    raw.extend(currency);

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
        let valid_dot_head = (1..=3).contains(&int_part.len()) && !int_part.starts_with('0');
        let multi_dot_group = valid_dot_head
            && is_dot_three_digits(chars, idx)
            && is_dot_three_digits(chars, idx + 4);
        let single_zero_group = valid_dot_head && is_dot_zero_group(chars, idx);
        if multi_dot_group || single_zero_group {
            while is_dot_three_digits(chars, idx) {
                raw.push('.');
                idx = consume_digits(chars, idx + 1, &mut frac_part, &mut raw);
            }
        } else {
            raw.push('.');
            idx = consume_digits(chars, idx + 1, &mut frac_part, &mut raw);
        }
    }

    let mut value = NumericValue::from_parts(negative, &int_part, &frac_part)
        .expect("consume_digits collects ASCII digits only");
    let mut glued_scale = None;

    if !before_is_alpha {
        let mut suffix_end = idx;
        while suffix_end < chars.len() && chars[suffix_end].is_alphabetic() {
            suffix_end += 1;
        }
        if suffix_end > idx && !chars.get(suffix_end).is_some_and(|c| c.is_alphanumeric()) {
            let suffix: String = chars[idx..suffix_end].iter().collect();
            if let Some(zeros) = glued_scale_zeros(&suffix) {
                raw.push_str(&suffix);
                idx = suffix_end;
                if value.int_digit_len() + zeros > MAX_SCALED_INT_DIGITS {
                    return (TokenKind::Overflow, raw, idx);
                }
                value = value.scale_by_zeros(zeros);
                glued_scale = Some(10u128.pow(zeros as u32));
            }
        }
    }

    (TokenKind::Number { value, glued_scale }, raw, idx)
}

fn is_dot_three_digits(chars: &[char], dot_idx: usize) -> bool {
    chars.get(dot_idx) == Some(&'.')
        && chars
            .get(dot_idx + 1..dot_idx + 4)
            .is_some_and(|group| group.iter().all(char::is_ascii_digit))
        && !chars.get(dot_idx + 4).is_some_and(char::is_ascii_digit)
}

fn is_dot_zero_group(chars: &[char], dot_idx: usize) -> bool {
    chars.get(dot_idx) == Some(&'.')
        && chars.get(dot_idx + 1..dot_idx + 4) == Some(&['0', '0', '0'])
        && !chars.get(dot_idx + 4).is_some_and(char::is_ascii_digit)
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

#[cfg(test)]
mod tests {
    use super::*;

    fn number_tokens(input: &str) -> Vec<(String, String, Option<u128>)> {
        tokenize(input)
            .into_iter()
            .filter_map(|tok| match tok.kind {
                TokenKind::Number { value, glued_scale } => {
                    Some((tok.raw, value.to_string(), glued_scale))
                }
                TokenKind::Overflow => Some((tok.raw, "OVERFLOW".to_owned(), None)),
                _ => None,
            })
            .collect()
    }

    #[test]
    fn masks_only_clean_fact_citations_and_stays_linear() {
        assert_eq!(
            mask_inline_citations("See [F1, FACT-4] and [F1; FACT-2] and [not a fact]."),
            "See   and   and [not a fact]."
        );
        assert_eq!(
            mask_inline_citations("Bad [F\u{200B}1]."),
            "Bad [F\u{200B}1]."
        );
        let huge = format!("{}[F1] 14s", "[".repeat(100_000));
        let masked = mask_inline_citations(&huge);
        assert!(masked.ends_with("  14s"));
    }

    #[test]
    fn scales_allowed_glued_suffixes_and_handles_currency_minus_and_boundaries() {
        let single_cases: &[(&str, &str, &str, Option<u32>)] = &[
            ("10k users", "10k", "10000", Some(3)),
            ("$5m", "$5m", "5000000", Some(6)),
            ("-$5m", "-$5m", "-5000000", Some(6)),
            ("€2.5mn", "€2.5mn", "2500000", Some(6)),
            ("€.5m", "€.5m", "500000", Some(6)),
            ("£10k", "£10k", "10000", Some(3)),
            ("10kk", "10kk", "10000000", Some(6)),
            ("10.000", "10.000", "10", None),
            ("1.000.000", "1.000.000", "1", None),
            ("1.234.000", "1.234.000", "1.234", None),
            ("1.234.567", "1.234.567", "1.234567", None),
            ("1.234", "1.234", "1.234", None),
            ("x\u{2212}$5m", "\u{2212}$5m", "-5000000", Some(6)),
            ("-\u{20AC}2.5mn", "-\u{20AC}2.5mn", "-2500000", Some(6)),
            ("-\u{00A3}3bn", "-\u{00A3}3bn", "-3000000000", Some(9)),
            ("10 m", "10", "10", None),
            ("14s", "14", "14", None),
            ("3x", "3", "3", None),
            ("5G", "5", "5", None),
            ("4K video", "4K", "4000", Some(3)),
            ("B2B", "2", "2", None),
            ("10ms", "10", "10", None),
            ("2.5bn", "2.5bn", "2500000000", Some(9)),
            ("3tn", "3tn", "3000000000000", Some(12)),
            ("3T", "3T", "3000000000000", Some(12)),
            ("10t", "10", "10", None),
            ("-.5m", "-.5m", "-500000", Some(6)),
            ("-$.5k", "-$.5k", "-500", Some(3)),
            ("10,000k", "10,000k", "10000000", Some(3)),
            ("10k\u{0430}", "10", "10", None),
        ];
        for &(input, raw, val, zeros) in single_cases {
            let scale = zeros.map(|z| 10u128.pow(z));
            let want = vec![(raw.to_owned(), val.to_owned(), scale)];
            assert_eq!(number_tokens(input), want, "input: {input}");
        }
        let split = vec![
            ("10".to_owned(), "10".to_owned(), None),
            ("5".to_owned(), "5".to_owned(), None),
        ];
        assert_eq!(number_tokens("10k5"), split);
    }

    #[test]
    fn handles_bad_bytes_huge_inputs_overflow_and_word_hyphens() {
        let exact = number_tokens(&format!("{}k", "9".repeat(997)));
        assert_eq!(exact.len(), 1);
        assert_eq!(exact[0].2, Some(1_000));

        let over_raw = format!("{}k", "9".repeat(998));
        let over = tokenize(&over_raw);
        assert_eq!(
            over,
            vec![Token {
                kind: TokenKind::Overflow,
                raw: over_raw
            }]
        );

        assert!(tokenize("").is_empty());
        let bad = "a\0b\x07c \u{0661} \u{0430}5k \u{2212}five twenty-five and";
        let toks = tokenize(bad);
        assert!(toks.iter().any(|t| t.kind == TokenKind::And));
        let neg_five = |t: &Token| {
            t.kind
                == TokenKind::Word {
                    lower: "five".to_owned(),
                    negative: true,
                }
        };
        assert!(toks.iter().any(neg_five));
        assert!(number_tokens(bad).iter().all(|t| t.2.is_none()));

        let huge_line = "twenty-five and 10k ".repeat(6_000);
        assert_eq!(tokenize(&huge_line).len(), 24_000);
    }
}
