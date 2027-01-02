//! Exact decimal numeric values, ordering, scaling, and English number-word classification.
#![forbid(unsafe_code)]

use std::cmp::Ordering;
use std::fmt;

const UNIT_WORDS: &str =
    "two three four five six seven eight nine ten eleven twelve thirteen fourteen fifteen sixteen seventeen eighteen nineteen";
const TEN_WORDS: &str = "twenty thirty forty fifty sixty seventy eighty ninety";

/// Exact base-10 signed numeric value with true numeric ordering and zero float rounding.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct NumericValue {
    negative: bool,
    int_part: String,
    frac_part: String,
}

impl NumericValue {
    /// Build a normalized value from ASCII integer and fractional digit strings.
    pub fn from_parts(negative: bool, raw_int: &str, raw_frac: &str) -> Result<Self, String> {
        let valid_int = raw_int.bytes().all(|b| b.is_ascii_digit());
        let valid_frac = raw_frac.bytes().all(|b| b.is_ascii_digit());
        if (raw_int.is_empty() && raw_frac.is_empty()) || !valid_int || !valid_frac {
            return Err("numeric value parts must contain ASCII digits only".to_owned());
        }
        Ok(Self::from_ascii_parts(negative, raw_int, raw_frac))
    }

    fn from_ascii_parts(negative: bool, raw_int: &str, raw_frac: &str) -> Self {
        let int_trimmed = raw_int.trim_start_matches('0');
        let int_part = if int_trimmed.is_empty() {
            "0".to_owned()
        } else {
            int_trimmed.to_owned()
        };
        let frac_part = raw_frac.trim_end_matches('0').to_owned();
        let is_zero = int_part == "0" && frac_part.is_empty();
        Self {
            negative: negative && !is_zero,
            int_part,
            frac_part,
        }
    }

    /// Build a normalized integer value from an unsigned integer and sign flag.
    pub fn from_u128(value: u128, negative: bool) -> Self {
        Self::from_ascii_parts(negative, &value.to_string(), "")
    }

    /// Return the normalized count of integer digits (minimum `1` for `"0"`).
    pub fn int_digit_len(&self) -> usize {
        self.int_part.len()
    }

    /// Return `true` when this value is strictly less than zero.
    pub fn is_negative(&self) -> bool {
        self.negative
    }

    /// Return the additive inverse of this value (`0` stays non-negative).
    pub fn negated(&self) -> Self {
        let is_zero = self.int_part == "0" && self.frac_part.is_empty();
        Self {
            negative: !self.negative && !is_zero,
            int_part: self.int_part.clone(),
            frac_part: self.frac_part.clone(),
        }
    }

    /// Multiply this exact decimal value by `10^zeros` without floating-point conversion.
    pub fn scale_by_zeros(&self, zeros: usize) -> Self {
        let mut combined =
            String::with_capacity(self.int_part.len() + self.frac_part.len() + zeros);
        combined.push_str(&self.int_part);
        combined.push_str(&self.frac_part);
        if zeros >= self.frac_part.len() {
            combined.extend(std::iter::repeat_n('0', zeros - self.frac_part.len()));
            Self::from_ascii_parts(self.negative, &combined, "")
        } else {
            let split = self.int_part.len() + zeros;
            Self::from_ascii_parts(self.negative, &combined[..split], &combined[split..])
        }
    }

    /// Multiply this exact decimal value by a small non-negative integer without float math.
    pub fn mul_by_u64(&self, factor: u64) -> Self {
        let frac_len = self.frac_part.len();
        let mut digits = Vec::with_capacity(self.int_part.len() + frac_len + 20);
        let mut carry = 0u128;
        for byte in self.int_part.bytes().chain(self.frac_part.bytes()).rev() {
            let prod = u128::from(byte - b'0') * u128::from(factor) + carry;
            digits.push(b'0' + (prod % 10) as u8);
            carry = prod / 10;
        }
        while carry > 0 {
            digits.push(b'0' + (carry % 10) as u8);
            carry /= 10;
        }
        digits.resize(digits.len().max(frac_len + 1), b'0');
        digits.reverse();
        let split = digits.len() - frac_len;
        let text = String::from_utf8(digits).unwrap_or_default();
        Self::from_ascii_parts(self.negative, &text[..split], &text[split..])
    }
}

impl Ord for NumericValue {
    fn cmp(&self, other: &Self) -> Ordering {
        match (self.negative, other.negative) {
            (true, false) => Ordering::Less,
            (false, true) => Ordering::Greater,
            (neg, _) => {
                let mag = self
                    .int_part
                    .len()
                    .cmp(&other.int_part.len())
                    .then_with(|| self.int_part.cmp(&other.int_part))
                    .then_with(|| self.frac_part.cmp(&other.frac_part));
                if neg {
                    mag.reverse()
                } else {
                    mag
                }
            }
        }
    }
}

impl PartialOrd for NumericValue {
    fn partial_cmp(&self, other: &Self) -> Option<Ordering> {
        Some(self.cmp(other))
    }
}

impl fmt::Display for NumericValue {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        if self.negative {
            f.write_str("-")?;
        }
        f.write_str(&self.int_part)?;
        if !self.frac_part.is_empty() {
            f.write_str(".")?;
            f.write_str(&self.frac_part)?;
        }
        Ok(())
    }
}

/// Classification of supported English number words and scale multipliers.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum WordNumber {
    One,
    Unit(u128),
    Ten(u128),
    Hundred,
    Major(u128),
    Dozen,
    Half,
    Double,
    Triple,
}

/// Classify a lowercase English word as a supported number word or multiplier.
pub fn classify_word_number(word: &str) -> Option<WordNumber> {
    if let Some(pos) = UNIT_WORDS.split(' ').position(|item| item == word) {
        return Some(WordNumber::Unit((pos + 2) as u128));
    }
    if let Some(pos) = TEN_WORDS.split(' ').position(|item| item == word) {
        return Some(WordNumber::Ten(((pos + 2) * 10) as u128));
    }
    Some(match word {
        "one" => WordNumber::One,
        "hundred" => WordNumber::Hundred,
        "thousand" => WordNumber::Major(1_000),
        "million" => WordNumber::Major(1_000_000),
        "billion" => WordNumber::Major(1_000_000_000),
        "trillion" => WordNumber::Major(1_000_000_000_000),
        "lakh" | "lakhs" => WordNumber::Major(100_000),
        "crore" | "crores" => WordNumber::Major(10_000_000),
        "dozen" => WordNumber::Dozen,
        "half" => WordNumber::Half,
        "double" => WordNumber::Double,
        "triple" => WordNumber::Triple,
        _ => return None,
    })
}

/// Return the base-10 zero count for an allowed glued scale suffix.
pub fn glued_scale_zeros(suffix: &str) -> Option<usize> {
    match suffix {
        "k" | "K" => Some(3),
        "kk" | "KK" | "m" | "M" | "mn" | "MN" | "Mn" => Some(6),
        "b" | "B" | "bn" | "BN" | "Bn" => Some(9),
        "T" | "tn" | "TN" | "Tn" => Some(12),
        _ => None,
    }
}

/// Return the scale multiplier for a spaced shorthand suffix immediately after a number (N4).
///
/// Excludes bare `"m"` so metre values such as `"10 m"` stay unscaled.
pub fn classify_spaced_scale(word: &str) -> Option<u128> {
    match word {
        "k" => Some(1_000),
        "kk" | "mn" => Some(1_000_000),
        "bn" => Some(1_000_000_000),
        "tn" => Some(1_000_000_000_000),
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn orders_numerically_and_normalizes_zeros() {
        let mut values: Vec<NumericValue> = [
            "10", "0.51", "-2", "0", "-0.00", "-10", "0.05", "2", "-0.5", "0.5", "00010.00",
        ]
        .into_iter()
        .map(|text| {
            let (neg, rest) = text.strip_prefix('-').map_or((false, text), |r| (true, r));
            let (int_part, frac_part) = rest.split_once('.').unwrap_or((rest, ""));
            NumericValue::from_parts(neg, int_part, frac_part).expect("valid")
        })
        .collect();
        values.sort();
        let ordered: Vec<_> = values.iter().map(ToString::to_string).collect();
        assert_eq!(
            ordered,
            ["-10", "-2", "-0.5", "0", "0", "0.05", "0.5", "0.51", "2", "10", "10"]
        );
        assert_eq!(NumericValue::from_u128(0, true).to_string(), "0");
    }

    #[test]
    fn rejects_bad_bytes_and_non_ascii_digits_and_handles_huge_digits() {
        for (raw_int, raw_frac) in [
            ("1", "\u{0662}"),
            ("\u{0661}", ""),
            ("", ""),
            ("1a", ""),
            ("-1", ""),
            ("1\0", ""),
            ("\u{FF11}", ""),
        ] {
            assert!(
                NumericValue::from_parts(false, raw_int, raw_frac).is_err(),
                "expected reject for ({raw_int:?}, {raw_frac:?})"
            );
        }

        let huge_int = "9".repeat(2_000);
        let huge = NumericValue::from_parts(false, &huge_int, "").expect("huge ascii");
        assert_eq!(huge.int_digit_len(), 2_000);
        assert_eq!(huge.scale_by_zeros(6).int_digit_len(), 2_006);
        let doubled = huge.mul_by_u64(2);
        assert_eq!(doubled.int_digit_len(), 2_001);
        assert!(doubled.to_string().starts_with('1') && doubled.to_string().ends_with('8'));

        let max_mul = NumericValue::from_u128(1, false).mul_by_u64(u64::MAX);
        assert_eq!(max_mul.to_string(), u64::MAX.to_string());
    }

    #[test]
    fn scales_and_multiplies_decimals_exactly() {
        let two_half = NumericValue::from_parts(false, "2", "5").expect("2.5");
        assert_eq!(two_half.scale_by_zeros(6).to_string(), "2500000");
        assert_eq!(two_half.mul_by_u64(12).to_string(), "30");

        let tiny = NumericValue::from_parts(false, "0", "005").expect("0.005");
        assert_eq!(tiny.scale_by_zeros(2).to_string(), "0.5");
        assert_eq!(tiny.mul_by_u64(12).to_string(), "0.06");

        let neg_zero = NumericValue::from_u128(0, true);
        assert_eq!(neg_zero.scale_by_zeros(3).to_string(), "0");
        assert_eq!(neg_zero.mul_by_u64(12).to_string(), "0");
    }

    #[test]
    fn classifies_english_number_words_and_rejects_non_numbers() {
        assert_eq!(classify_word_number("one"), Some(WordNumber::One));
        assert_eq!(classify_word_number("two"), Some(WordNumber::Unit(2)));
        assert_eq!(classify_word_number("nineteen"), Some(WordNumber::Unit(19)));
        assert_eq!(classify_word_number("twenty"), Some(WordNumber::Ten(20)));
        assert_eq!(classify_word_number("ninety"), Some(WordNumber::Ten(90)));
        assert_eq!(classify_word_number("hundred"), Some(WordNumber::Hundred));
        assert_eq!(
            classify_word_number("thousand"),
            Some(WordNumber::Major(1_000))
        );
        assert_eq!(
            classify_word_number("million"),
            Some(WordNumber::Major(1_000_000))
        );
        assert_eq!(
            classify_word_number("billion"),
            Some(WordNumber::Major(1_000_000_000))
        );
        assert_eq!(classify_word_number("dozen"), Some(WordNumber::Dozen));
        assert_eq!(classify_word_number("half"), Some(WordNumber::Half));
        assert_eq!(classify_word_number("double"), Some(WordNumber::Double));
        assert_eq!(classify_word_number("triple"), Some(WordNumber::Triple));
        assert_eq!(classify_word_number("forty-two"), None);
        assert_eq!(classify_word_number("second"), None);
        assert_eq!(
            classify_word_number("trillion"),
            Some(WordNumber::Major(1_000_000_000_000))
        );
        assert_eq!(
            classify_word_number("lakh"),
            Some(WordNumber::Major(100_000))
        );
        assert_eq!(
            classify_word_number("lakhs"),
            Some(WordNumber::Major(100_000))
        );
        assert_eq!(
            classify_word_number("crore"),
            Some(WordNumber::Major(10_000_000))
        );
        assert_eq!(
            classify_word_number("crores"),
            Some(WordNumber::Major(10_000_000))
        );
    }

    #[test]
    fn negates_and_reports_sign_and_glued_scale_zeros() {
        let pos = NumericValue::from_parts(false, "12", "5").expect("12.5");
        assert!(!pos.is_negative());
        let neg = pos.negated();
        assert!(neg.is_negative());
        assert_eq!(neg.to_string(), "-12.5");
        assert_eq!(neg.negated(), pos);
        let zero = NumericValue::from_parts(false, "0", "00").expect("0");
        assert!(!zero.is_negative());
        assert!(!zero.negated().is_negative());
        assert_eq!(zero.negated().to_string(), "0");

        for (suffix, zeros) in [
            ("k", 3),
            ("K", 3),
            ("kk", 6),
            ("KK", 6),
            ("m", 6),
            ("M", 6),
            ("mn", 6),
            ("MN", 6),
            ("Mn", 6),
            ("b", 9),
            ("B", 9),
            ("bn", 9),
            ("BN", 9),
            ("Bn", 9),
            ("T", 12),
            ("tn", 12),
            ("TN", 12),
            ("Tn", 12),
        ] {
            assert_eq!(glued_scale_zeros(suffix), Some(zeros), "suffix {suffix}");
        }
        assert_eq!(classify_spaced_scale("k"), Some(1_000));
        assert_eq!(classify_spaced_scale("kk"), Some(1_000_000));
        assert_eq!(classify_spaced_scale("mn"), Some(1_000_000));
        assert_eq!(classify_spaced_scale("bn"), Some(1_000_000_000));
        assert_eq!(classify_spaced_scale("tn"), Some(1_000_000_000_000));
        assert_eq!(classify_spaced_scale("m"), None);
        for rejected in ["s", "x", "G", "t", "ms", "km", "mb", "kB", "mN", ""] {
            assert_eq!(glued_scale_zeros(rejected), None, "rejected {rejected}");
        }
    }
}
