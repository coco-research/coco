//! Unicode invisibles, phrase normalization, mixed-script detection, and non-ASCII numerics.
#![forbid(unsafe_code)]

/// Broad Unicode script bucket used to detect mixed-script confusable words (P5).
#[derive(Clone, Copy, Debug, Eq, Ord, PartialEq, PartialOrd)]
pub enum Script {
    Latin,
    Cyrillic,
    Greek,
    Armenian,
    Hebrew,
    Arabic,
    Georgian,
    Cherokee,
    Coptic,
    Glagolitic,
    Thai,
    Lao,
    Devanagari,
    Bengali,
    Hangul,
    Hiragana,
    Katakana,
    Han,
    FullwidthLatin,
    MathStyled,
    Other,
}

/// Word that mixes letters from two or more Unicode alphabetic script buckets.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct MixedScriptWord {
    pub word: String,
    pub scripts: Vec<Script>,
}

/// Exact 99 Unicode code points with `Numeric_Value` outside categories `Nd`/`Nl`/`No`.
const EXTRA_UNICODE_NUMERICS: &[u32] = &[
    0x3405, 0x3483, 0x382A, 0x3B4D, 0x4E00, 0x4E03, 0x4E07, 0x4E09, 0x4E24, 0x4E5D, 0x4E8C, 0x4E94,
    0x4E96, 0x4EAC, 0x4EBF, 0x4EC0, 0x4EDF, 0x4EE8, 0x4F0D, 0x4F70, 0x4FE9, 0x5006, 0x5104, 0x5146,
    0x5169, 0x516B, 0x516D, 0x5341, 0x5343, 0x5344, 0x5345, 0x534C, 0x53C1, 0x53C2, 0x53C3, 0x53C4,
    0x56DB, 0x58F1, 0x58F9, 0x5E7A, 0x5EFE, 0x5EFF, 0x5F0C, 0x5F0D, 0x5F0E, 0x5F10, 0x62D0, 0x62FE,
    0x634C, 0x67D2, 0x6D1E, 0x6F06, 0x7396, 0x767E, 0x7695, 0x79ED, 0x8086, 0x842C, 0x8CAE, 0x8CB3,
    0x8D30, 0x920E, 0x94A9, 0x9621, 0x9646, 0x964C, 0x9678, 0x96F6, 0xF96B, 0xF973, 0xF978, 0xF9B2,
    0xF9D1, 0xF9D3, 0xF9FD, 0x12038, 0x12039, 0x12079, 0x12226, 0x1222B, 0x1230B, 0x1230D, 0x12399,
    0x20001, 0x20064, 0x200E2, 0x20121, 0x2092A, 0x20983, 0x2098C, 0x2099C, 0x20AEA, 0x20AFD,
    0x20B19, 0x22390, 0x22998, 0x23B1B, 0x2626D, 0x2F890,
];

/// Return `true` for all Unicode `Cf` (`Format`) and `Default_Ignorable_Code_Point` characters.
pub fn is_invisible(ch: char) -> bool {
    matches!(
        ch as u32,
        0x00AD
            | 0x034F
            | 0x0600..=0x0605
            | 0x061C
            | 0x06DD
            | 0x070F
            | 0x0890..=0x0891
            | 0x08E2
            | 0x115F..=0x1160
            | 0x17B4..=0x17B5
            | 0x180B..=0x180F
            | 0x200B..=0x200F
            | 0x202A..=0x202E
            | 0x2060..=0x206F
            | 0x3164
            | 0xFE00..=0xFE0F
            | 0xFEFF
            | 0xFFA0
            | 0xFFF0..=0xFFFB
            | 0x110BD
            | 0x110CD
            | 0x13430..=0x1343F
            | 0x1BCA0..=0x1BCA3
            | 0x1D173..=0x1D17A
            | 0xE0000..=0xE0FFF
    )
}

/// Return `true` for any non-ASCII Unicode numeric character (including numeric ideographs).
pub fn is_non_ascii_numeric(ch: char) -> bool {
    (ch.is_numeric() && !ch.is_ascii_digit())
        || EXTRA_UNICODE_NUMERICS.binary_search(&(ch as u32)).is_ok()
}

/// Strip invisible Unicode characters and Markdown inline emphasis delimiters (`*`, `_`, `` ` ``, `~`).
pub fn strip_invisible_and_markdown(text: &str) -> String {
    text.chars()
        .filter(|&ch| !is_invisible(ch) && !matches!(ch, '*' | '_' | '`' | '~'))
        .collect()
}

/// Normalize text for phrase matching by stripping invisibles/Markdown, replacing `-`, and lowercasing.
pub fn normalize_phrase_text(text: &str) -> String {
    let mut output = String::with_capacity(text.len());
    for ch in text.chars() {
        if is_invisible(ch) || matches!(ch, '*' | '_' | '`' | '~') {
            continue;
        }
        output.push(if ch == '-' { ' ' } else { ch });
    }
    output.to_lowercase()
}

/// Detect every word containing alphabetic letters from two or more Unicode scripts (P5).
pub fn find_mixed_script_words(text: &str) -> Vec<MixedScriptWord> {
    let cleaned = strip_invisible_and_markdown(text);
    let mut mixed = Vec::new();
    let mut current = String::new();
    let mut scripts = Vec::new();

    for ch in cleaned.chars() {
        if ch.is_alphanumeric() {
            current.push(ch);
            if ch.is_alphabetic() && !is_combining_mark(ch) {
                if let Some(script) = alphabetic_script(ch) {
                    if !scripts.contains(&script) {
                        scripts.push(script);
                    }
                }
            }
        } else if !current.is_empty() && is_combining_mark(ch) {
            current.push(ch);
        } else if !current.is_empty() {
            flush_script_word(&mut current, &mut scripts, &mut mixed);
        }
    }
    flush_script_word(&mut current, &mut scripts, &mut mixed);
    mixed
}

fn flush_script_word(
    current: &mut String,
    scripts: &mut Vec<Script>,
    mixed: &mut Vec<MixedScriptWord>,
) {
    if scripts.len() >= 2 {
        scripts.sort_unstable();
        mixed.push(MixedScriptWord {
            word: std::mem::take(current),
            scripts: std::mem::take(scripts),
        });
    } else {
        current.clear();
        scripts.clear();
    }
}

fn is_combining_mark(ch: char) -> bool {
    matches!(
        ch as u32,
        0x0300..=0x036F
            | 0x0483..=0x0489
            | 0x0591..=0x05BD
            | 0x05BF
            | 0x05C1..=0x05C2
            | 0x05C4..=0x05C5
            | 0x05C7
            | 0x0610..=0x061A
            | 0x064B..=0x065F
            | 0x0670
            | 0x06D6..=0x06DC
            | 0x06DF..=0x06E4
            | 0x06E7..=0x06E8
            | 0x06EA..=0x06ED
            | 0x0897..=0x089F
            | 0x08CA..=0x08E1
            | 0x08E3..=0x0903
            | 0x093A..=0x093C
            | 0x093E..=0x094F
            | 0x0951..=0x0957
            | 0x0962..=0x0963
            | 0x0981..=0x0983
            | 0x09BC
            | 0x09BE..=0x09C4
            | 0x09C7..=0x09C8
            | 0x09CB..=0x09CD
            | 0x09D7
            | 0x09E2..=0x09E3
            | 0x09FE
            | 0x0A01..=0x0A03
            | 0x0A3C
            | 0x0A3E..=0x0A42
            | 0x0A47..=0x0A48
            | 0x0A4B..=0x0A4D
            | 0x0A51
            | 0x0A70..=0x0A71
            | 0x0A75
            | 0x0A81..=0x0A83
            | 0x0ABC
            | 0x0ABE..=0x0AC5
            | 0x0AC7..=0x0AC9
            | 0x0ACB..=0x0ACD
            | 0x0AE2..=0x0AE3
            | 0x0AFA..=0x0AFF
            | 0x0B01..=0x0B03
            | 0x0B3C
            | 0x0B3E..=0x0B44
            | 0x0B47..=0x0B48
            | 0x0B4B..=0x0B4D
            | 0x0B55..=0x0B57
            | 0x0B62..=0x0B63
            | 0x0B82
            | 0x0BBE..=0x0BC2
            | 0x0BC6..=0x0BC8
            | 0x0BCA..=0x0BCD
            | 0x0BD7
            | 0x0C00..=0x0C04
            | 0x0C3C
            | 0x0C3E..=0x0C44
            | 0x0C46..=0x0C48
            | 0x0C4A..=0x0C4D
            | 0x0C55..=0x0C56
            | 0x0C62..=0x0C63
            | 0x0C81..=0x0C83
            | 0x0CBC
            | 0x0CBE..=0x0CC4
            | 0x0CC6..=0x0CC8
            | 0x0CCA..=0x0CCD
            | 0x0CD5..=0x0CD6
            | 0x0CE2..=0x0CE3
            | 0x0CF3
            | 0x0D00..=0x0D03
            | 0x0D3B..=0x0D3C
            | 0x0D3E..=0x0D44
            | 0x0D46..=0x0D48
            | 0x0D4A..=0x0D4D
            | 0x0D57
            | 0x0D62..=0x0D63
            | 0x0E31
            | 0x0E34..=0x0E3A
            | 0x0E47..=0x0E4E
            | 0x0EB1
            | 0x0EB4..=0x0EBC
            | 0x0EC8..=0x0ECE
            | 0x1AB0..=0x1ADD
            | 0x1AE0..=0x1AEB
            | 0x1DC0..=0x1DFF
            | 0x20D0..=0x20F0
            | 0x302A..=0x302F
            | 0x3099..=0x309A
            | 0xFE00..=0xFE0F
            | 0xFE20..=0xFE2F
    )
}

fn alphabetic_script(ch: char) -> Option<Script> {
    match ch as u32 {
        // Common and Inherited modifier/neutral letters are ignored for mixed-script detection.
        0x00B5
        | 0x02B9..=0x02DF
        | 0x02E5..=0x02FF
        | 0x0374
        | 0x0640
        | 0x2E2F
        | 0x3031..=0x3035
        | 0x3099..=0x309C
        | 0x30FC
        | 0xA717..=0xA71F
        | 0xA788
        | 0xFF70
        | 0xFF9E..=0xFF9F => None,
        0x0041..=0x007A
        | 0x00AA
        | 0x00BA
        | 0x00C0..=0x02B8
        | 0x02E0..=0x02E4
        | 0x1D00..=0x1DBF
        | 0x1E00..=0x1EFF
        | 0x2071
        | 0x207F
        | 0x2090..=0x209C
        | 0x212A..=0x212B
        | 0x2132
        | 0x214E
        | 0x2160..=0x2188
        | 0x2C60..=0x2C7F
        | 0xA720..=0xA7FF
        | 0xAB30..=0xAB6F
        | 0xFB00..=0xFB06
        | 0x10780..=0x107BF
        | 0x1DF00..=0x1DFFF => Some(Script::Latin),
        0x0400..=0x052F | 0x1C80..=0x1C8F | 0x2DE0..=0x2DFF | 0xA640..=0xA69F => {
            Some(Script::Cyrillic)
        }
        0x03E2..=0x03EF | 0x2C80..=0x2CFF => Some(Script::Coptic),
        0x0370..=0x03FF | 0x1F00..=0x1FFF | 0x2126 => Some(Script::Greek),
        0x0530..=0x058F => Some(Script::Armenian),
        0x0590..=0x05FF => Some(Script::Hebrew),
        0x0600..=0x06FF | 0x0750..=0x077F | 0x0870..=0x08FF | 0xFB50..=0xFDFF | 0xFE70..=0xFEFF => {
            Some(Script::Arabic)
        }
        0x10A0..=0x10FF | 0x1C90..=0x1CBF | 0x2D00..=0x2D2F => Some(Script::Georgian),
        0x13A0..=0x13FF | 0xAB70..=0xABBF => Some(Script::Cherokee),
        0x2C00..=0x2C5F => Some(Script::Glagolitic),
        0x0E00..=0x0E7F => Some(Script::Thai),
        0x0E80..=0x0EFF => Some(Script::Lao),
        0x0900..=0x097F => Some(Script::Devanagari),
        0x0980..=0x09FF => Some(Script::Bengali),
        0x1100..=0x11FF | 0x3130..=0x318F | 0xA960..=0xA97F | 0xAC00..=0xD7AF => {
            Some(Script::Hangul)
        }
        0x3040..=0x309F => Some(Script::Hiragana),
        0x30A0..=0x30FF | 0x31F0..=0x31FF | 0xFF66..=0xFF9F => Some(Script::Katakana),
        0x3005
        | 0x3007
        | 0x303B
        | 0x3400..=0x4DBF
        | 0x4E00..=0x9FFF
        | 0xF900..=0xFAFF
        | 0x20000..=0x2CEAF => Some(Script::Han),
        0xFF21..=0xFF3A | 0xFF41..=0xFF5A => Some(Script::FullwidthLatin),
        0x1D400..=0x1D7FF => Some(Script::MathStyled),
        _ => Some(Script::Other),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn extra_unicode_numerics_table_is_sorted_and_complete() {
        assert_eq!(EXTRA_UNICODE_NUMERICS.len(), 99);
        assert!(EXTRA_UNICODE_NUMERICS
            .windows(2)
            .all(|pair| pair[0] < pair[1]));
        for ch in [
            '\u{4E96}', '\u{58F1}', '\u{4E09}', '\u{3007}', '\u{FF10}', '\u{2460}', '\u{00BD}',
        ] {
            assert!(
                is_non_ascii_numeric(ch),
                "expected numeric U+{:04X}",
                ch as u32
            );
        }
        for ascii in '0'..='9' {
            assert!(!is_non_ascii_numeric(ascii));
        }
        assert!(!is_non_ascii_numeric('a'));
    }

    #[test]
    fn strips_full_cf_and_default_ignorable_invisibles() {
        assert_eq!(strip_invisible_and_markdown("f\u{1D173}ive"), "five");
        assert_eq!(
            strip_invisible_and_markdown(
                "g\u{200B}o **v\u{00AD}i\u{FE0F}r\u{E0061}a\u{180B}l** _n\u{0600}o\u{1BCA0}w\u{FFF9}_"
            ),
            "go viral now"
        );
        assert_eq!(normalize_phrase_text("Go-**Vi\u{200B}ral**!"), "go viral!");
        assert_eq!(normalize_phrase_text("g\u{E0080}o"), "go");
        assert_eq!(
            normalize_phrase_text("\u{039A}\u{039F}\u{03A3}\u{039C}\u{039F}\u{03A3}"),
            normalize_phrase_text("\u{03BA}\u{03BF}\u{03C3}\u{03BC}\u{03BF}\u{03C2}")
        );
        for cp in [
            0x0600u32, 0x06DD, 0x070F, 0x0890, 0x08E2, 0xFFF0, 0xFFF9, 0x110BD, 0x110CD, 0x13430,
            0x1BCA0, 0x1D173, 0x1D17A, 0xE0080, 0xE0FFF,
        ] {
            let ch = char::from_u32(cp).expect("valid scalar");
            assert!(is_invisible(ch), "expected invisible U+{cp:04X}");
        }
    }

    #[test]
    fn detects_mixed_scripts_with_combining_marks_and_allows_han_iteration_mark() {
        let mixed = find_mixed_script_words(
            "g\u{043E} v\u{0456}ral \u{03BF}k e\u{0301}\u{0430} e\u{1D17A}\u{0430} e\u{0301}clair \u{4EBA}\u{3005} \u{043F}\u{0440}\u{0438}\u{0432}\u{0435}\u{0442}",
        );
        let words: Vec<_> = mixed.iter().map(|entry| entry.word.as_str()).collect();
        let expected = [
            "g\u{043E}",
            "v\u{0456}ral",
            "\u{03BF}k",
            "e\u{0301}\u{0430}",
            "e\u{0430}",
        ];
        assert_eq!(words, expected);
        assert_eq!(mixed[0].scripts, vec![Script::Latin, Script::Cyrillic]);
        assert_eq!(mixed[2].scripts, vec![Script::Latin, Script::Greek]);
        assert_eq!(mixed[3].scripts, vec![Script::Latin, Script::Cyrillic]);
        assert_eq!(mixed[4].scripts, vec![Script::Latin, Script::Cyrillic]);

        let obf = find_mixed_script_words("v**\u{200B}\u{0456}**ral");
        assert_eq!(obf.len(), 1);
        assert_eq!(obf[0].word, "v\u{0456}ral");
        assert!(find_mixed_script_words("\u{4EBA}\u{3005}").is_empty());
        assert!(find_mixed_script_words("\u{03B1}\u{0345}").is_empty());
        let dev_latin = find_mixed_script_words("\u{0915}\u{093C}a");
        assert_eq!(dev_latin.len(), 1);
        assert_eq!(
            dev_latin[0].scripts,
            vec![Script::Latin, Script::Devanagari]
        );
        assert!(find_mixed_script_words("o\u{FB03}ce").is_empty());
        assert!(find_mixed_script_words("\u{3089}\u{30FC}\u{3081}\u{3093}").is_empty());
        assert_eq!(find_mixed_script_words("\u{3089}\u{30A2}").len(), 1);

        // U1: honest Latin + Common/Inherited modifier letters must not false-fire.
        for honest in [
            "Hawai\u{02BB}i",
            "10\u{00B5}s",
            "n\u{00BA}",
            "don\u{02BC}t",
            "\u{212B}ngstrom",
            "x\u{2071}",
            "300\u{212A}",
            "chapter\u{2163}",
            "\u{4E8C}\u{3007}\u{4E8C}\u{56DB}",
        ] {
            assert!(
                find_mixed_script_words(honest).is_empty(),
                "false mixed-script hit on {honest:?}"
            );
        }
        let k_omega = find_mixed_script_words("k\u{03A9}");
        assert_eq!(k_omega.len(), 1);
        assert_eq!(k_omega[0].scripts, vec![Script::Latin, Script::Greek]);
    }
}
