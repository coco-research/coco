//! WCAG 2.2 relative luminance and contrast ratio calculator (stdlib only).
#![forbid(unsafe_code)]

use std::fmt;

/// Normalized sRGB color with channels in `0.0..=1.0`.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Color {
    /// Red channel (`0.0..=1.0`).
    pub r: f64,
    /// Green channel (`0.0..=1.0`).
    pub g: f64,
    /// Blue channel (`0.0..=1.0`).
    pub b: f64,
    /// Alpha channel (`0.0..=1.0`).
    pub a: f64,
}

impl Color {
    /// Construct a color from normalized `0.0..=1.0` channels.
    pub const fn new(r: f64, g: f64, b: f64, a: f64) -> Self {
        Self { r, g, b, a }
    }
}

/// Errors returned when parsing or evaluating CSS colors.
#[derive(Clone, Debug, Eq, PartialEq)]
pub enum ColorError {
    /// Input does not match a supported CSS color syntax.
    InvalidFormat(String),
    /// A numeric channel value is outside its valid range or non-finite.
    OutOfRange(String),
    /// Background alpha is less than `1.0`, so contrast cannot be determined.
    NonOpaqueBackground,
}

impl fmt::Display for ColorError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::InvalidFormat(s) => write!(f, "invalid color format: {s}"),
            Self::OutOfRange(s) => write!(f, "color channel out of range: {s}"),
            Self::NonOpaqueBackground => write!(f, "background color must be opaque"),
        }
    }
}

impl std::error::Error for ColorError {}

/// WCAG 2.2 contrast ratio and threshold evaluation for one color pair.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Verdict {
    /// Unrounded WCAG 2.2 contrast ratio in `1.0..=21.0`.
    pub ratio: f64,
    /// SC 1.4.3 normal text (`>= 4.5`).
    pub aa_normal: bool,
    /// SC 1.4.3 large text (`>= 3.0`).
    pub aa_large: bool,
    /// SC 1.4.11 non-text / UI components (`>= 3.0`).
    pub aa_ui: bool,
    /// SC 1.4.6 enhanced normal text (`>= 7.0`).
    pub aaa_normal: bool,
    /// SC 1.4.6 enhanced large text (`>= 4.5`).
    pub aaa_large: bool,
}

impl Verdict {
    /// Build a threshold verdict from an unrounded contrast ratio.
    pub fn from_ratio(ratio: f64) -> Self {
        Self {
            ratio,
            aa_normal: ratio >= 4.5,
            aa_large: ratio >= 3.0,
            aa_ui: ratio >= 3.0,
            aaa_normal: ratio >= 7.0,
            aaa_large: ratio >= 4.5,
        }
    }
}

fn rgb8(r: u8, g: u8, b: u8, a: u8) -> Color {
    let f = |v| f64::from(v) / 255.0;
    Color::new(f(r), f(g), f(b), f(a))
}

/// Parse `#rgb`, `#rgba`, `#rrggbb`, `#rrggbbaa`, `rgb(...)`, `rgba(...)`, or basic CSS names.
pub fn parse_color(input: &str) -> Result<Color, ColorError> {
    let s = input.trim();
    if let Some(hex) = s.strip_prefix('#') {
        return parse_hex(hex, input);
    }
    let lo = s.to_ascii_lowercase();
    let inner = lo
        .strip_prefix("rgb(")
        .or_else(|| lo.strip_prefix("rgba("))
        .and_then(|r| r.strip_suffix(')'));
    if let Some(inner) = inner {
        return parse_rgb_fn(inner, input);
    }
    let [r, g, b, a] = match lo.as_str() {
        "black" => [0, 0, 0, 255],
        "white" => [255, 255, 255, 255],
        "red" => [255, 0, 0, 255],
        "green" => [0, 128, 0, 255],
        "blue" => [0, 0, 255, 255],
        "gray" | "grey" => [128, 128, 128, 255],
        "transparent" => [0, 0, 0, 0],
        _ => return Err(ColorError::InvalidFormat(input.to_owned())),
    };
    Ok(rgb8(r, g, b, a))
}

fn parse_hex(hex: &str, raw: &str) -> Result<Color, ColorError> {
    let err = || ColorError::InvalidFormat(raw.to_owned());
    let (step, mul) = match hex.len() {
        3 | 4 if hex.bytes().all(|b| b.is_ascii_hexdigit()) => (1, 17),
        6 | 8 if hex.bytes().all(|b| b.is_ascii_hexdigit()) => (2, 1),
        _ => return Err(err()),
    };
    let mut ch = [255u8; 4];
    for (slot, chunk) in ch.iter_mut().zip(hex.as_bytes().chunks_exact(step)) {
        let s = std::str::from_utf8(chunk).map_err(|_| err())?;
        *slot = u8::from_str_radix(s, 16).map_err(|_| err())? * mul;
    }
    Ok(rgb8(ch[0], ch[1], ch[2], ch[3]))
}

fn parse_rgb_fn(inner: &str, raw: &str) -> Result<Color, ColorError> {
    let err = || ColorError::InvalidFormat(raw.to_owned());
    let (p, alpha): (Vec<&str>, Option<&str>) = if inner.contains(',') {
        if inner.contains('/') {
            return Err(err());
        }
        let mut v: Vec<&str> = inner.split(',').map(str::trim).collect();
        let a = (v.len() == 4).then(|| v.pop()).flatten();
        (v, a)
    } else {
        match inner.split('/').collect::<Vec<_>>().as_slice() {
            [l] => (l.split_whitespace().collect(), None),
            [l, r] => (l.split_whitespace().collect(), Some(r.trim())),
            _ => return Err(err()),
        }
    };
    let [r, g, b] = p.as_slice() else {
        return Err(err());
    };
    let c = |tok, max| parse_ch(tok, max, raw);
    let a = alpha.map_or(Ok(1.0), |tok| c(tok, 1.0))?;
    Ok(Color::new(c(r, 255.0)?, c(g, 255.0)?, c(b, 255.0)?, a))
}

fn parse_ch(tok: &str, max: f64, raw: &str) -> Result<f64, ColorError> {
    let (num, scale) = tok.strip_suffix('%').map_or((tok, max), |p| (p, 100.0));
    let v: f64 = num
        .parse()
        .map_err(|_| ColorError::InvalidFormat(raw.to_owned()))?;
    if !v.is_finite() || v < 0.0 || v > scale {
        return Err(ColorError::OutOfRange(raw.to_owned()));
    }
    Ok(v / scale)
}

fn lin(c: f64) -> f64 {
    if c <= 0.04045 {
        c / 12.92
    } else {
        ((c + 0.055) / 1.055).powf(2.4)
    }
}

/// Compute WCAG 2.2 relative luminance for an opaque sRGB color.
pub fn relative_luminance(c: Color) -> f64 {
    0.2126 * lin(c.r) + 0.7152 * lin(c.g) + 0.0722 * lin(c.b)
}

/// Compute WCAG 2.2 contrast ratio, compositing translucent foreground over opaque background.
pub fn contrast_ratio(fg: Color, bg: Color) -> Result<f64, ColorError> {
    let ok = |v: f64| v.is_finite() && (0.0..=1.0).contains(&v);
    if [fg, bg]
        .into_iter()
        .any(|c| !(ok(c.r) && ok(c.g) && ok(c.b) && ok(c.a)))
    {
        return Err(ColorError::OutOfRange("channel outside 0..=1".to_owned()));
    }
    if bg.a < 1.0 {
        return Err(ColorError::NonOpaqueBackground);
    }
    let m = |f: f64, b: f64| f * fg.a + b * (1.0 - fg.a);
    let mix = Color::new(m(fg.r, bg.r), m(fg.g, bg.g), m(fg.b, bg.b), 1.0);
    let (l1, l2) = (relative_luminance(mix), relative_luminance(bg));
    Ok((l1.max(l2) + 0.05) / (l1.min(l2) + 0.05))
}

/// Evaluate WCAG 2.2 contrast thresholds for two parsed colors.
pub fn evaluate(fg: Color, bg: Color) -> Result<Verdict, ColorError> {
    Ok(Verdict::from_ratio(contrast_ratio(fg, bg)?))
}

/// Parse two CSS color strings and evaluate their WCAG 2.2 contrast verdict.
pub fn evaluate_str(fg: &str, bg: &str) -> Result<Verdict, ColorError> {
    evaluate(parse_color(fg)?, parse_color(bg)?)
}

/// Format a contrast ratio to one decimal place (e.g. `"2.8:1"`).
pub fn format_ratio(ratio: f64) -> String {
    format!("{ratio:.1}:1")
}

/// Execute `wcag-contrast` arguments (`<fg> <bg> [--json]`).
pub fn run_cli(args: &[String]) -> Result<String, String> {
    let (mut json, mut pos) = (false, Vec::new());
    for arg in args {
        match arg.as_str() {
            "-h" | "--help" => {
                return Ok("usage: coco-skill-tools wcag-contrast <fg> <bg> [--json]".to_owned());
            }
            "--json" => json = true,
            a if a.starts_with("--") => return Err(format!("unknown flag: {a}")),
            _ => pos.push(arg.as_str()),
        }
    }
    let [raw_fg, raw_bg] = pos.as_slice() else {
        return Err("expected <fg> <bg> [--json]".to_owned());
    };
    let v = evaluate_str(raw_fg, raw_bg).map_err(|e| e.to_string())?;
    let d = format_ratio(v.ratio);
    if json {
        let fg = coco_core::json::escape_json_string(raw_fg);
        let bg = coco_core::json::escape_json_string(raw_bg);
        return Ok(format!(
            "{{\"foreground\":\"{fg}\",\"background\":\"{bg}\",\"ratio\":{:.4},\"display\":\"{d}\",\
             \"aa_normal\":{},\"aa_large\":{},\"aa_ui\":{},\"aaa_normal\":{},\"aaa_large\":{}}}",
            v.ratio, v.aa_normal, v.aa_large, v.aa_ui, v.aaa_normal, v.aaa_large
        ));
    }
    let p = |ok| if ok { "PASS" } else { "FAIL" };
    Ok(format!(
        "{d} (AA normal: {}, AA large: {}, AA UI: {}, AAA normal: {}, AAA large: {})",
        p(v.aa_normal),
        p(v.aa_large),
        p(v.aa_ui),
        p(v.aaa_normal),
        p(v.aaa_large)
    ))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn chk(fg: &str, bg: &str, exp: f64, disp: &str, bits: u8) {
        let v = evaluate_str(fg, bg).unwrap();
        assert!((v.ratio - exp).abs() <= 0.001, "{fg}/{bg}: {}", v.ratio);
        assert_eq!(format_ratio(v.ratio), disp, "{fg}/{bg}");
        let g = (u8::from(v.aa_normal) << 3)
            | (u8::from(v.aa_large && v.aa_ui) << 2)
            | (u8::from(v.aaa_normal) << 1)
            | u8::from(v.aaa_large);
        assert_eq!((g, v.aa_large), (bits, v.aa_ui), "{fg}/{bg}");
    }

    #[test]
    fn case_01_black_on_white_21() {
        chk("#000000", "#ffffff", 21.0, "21.0:1", 0b1111);
    }

    #[test]
    fn case_02_white_on_black_symmetric() {
        chk("#ffffff", "#000000", 21.0, "21.0:1", 0b1111);
    }

    #[test]
    fn case_03_identical_colors_ratio_1() {
        chk("#336699", "#336699", 1.0, "1.0:1", 0b0000);
    }

    #[test]
    fn case_04_ac08_grey_999999_on_white() {
        chk("#999999", "#ffffff", 2.849, "2.8:1", 0b0000);
    }

    #[test]
    fn case_05_aa_normal_pass_767676_on_white() {
        chk("#767676", "#ffffff", 4.542, "4.5:1", 0b1101);
    }

    #[test]
    fn case_06_aa_normal_fail_unrounded_777777() {
        chk("#777777", "#ffffff", 4.478, "4.5:1", 0b0100);
    }

    #[test]
    fn case_07_shorthand_777_on_fff() {
        chk("#777", "#fff", 4.478, "4.5:1", 0b0100);
    }

    #[test]
    fn case_08_aaa_normal_pass_595959_on_white() {
        chk("#595959", "#ffffff", 7.005, "7.0:1", 0b1111);
    }

    #[test]
    fn case_09_aa_large_pass_949494_on_white() {
        chk("#949494", "#ffffff", 3.033, "3.0:1", 0b0100);
    }

    #[test]
    fn case_10_aa_large_fail_959595_on_white() {
        chk("#959595", "#ffffff", 2.995, "3.0:1", 0b0000);
    }

    #[test]
    fn case_11_shorthand_hex_and_case_folding() {
        chk("#999", "#fff", 2.849, "2.8:1", 0b0000);
        assert_eq!(parse_color(" #AbC "), parse_color("#aabbcc"));
        assert_eq!(parse_color("#000f"), parse_color("#000000ff"));
    }

    #[test]
    fn case_12_hex_alpha_8_digit_composite() {
        chk("#00000080", "#ffffff", 4.004, "4.0:1", 0b0100);
    }

    #[test]
    fn case_13_hex_alpha_4_digit_composite() {
        chk("#0008", "#ffff", 4.478, "4.5:1", 0b0100);
    }

    #[test]
    fn case_14_transparent_fg_yields_1() {
        chk("transparent", "#ffffff", 1.0, "1.0:1", 0b0000);
        chk("#00000000", "#123456", 1.0, "1.0:1", 0b0000);
    }

    #[test]
    fn case_15_rgb_rgba_comma_syntax() {
        chk(
            "rgb(153,153,153)",
            "rgb(255,255,255)",
            2.849,
            "2.8:1",
            0b0000,
        );
        chk("rgba(0,0,0,0.5)", "#fff", 3.977, "4.0:1", 0b0100);
    }

    #[test]
    fn case_16_rgb_modern_space_slash_and_percent() {
        chk(
            "rgb(0 0 0 / 50%)",
            "rgb(255 255 255)",
            3.977,
            "4.0:1",
            0b0100,
        );
        chk(
            "rgb(60%,60%,60%)",
            "rgb(100%,100%,100%)",
            2.849,
            "2.8:1",
            0b0000,
        );
    }

    #[test]
    fn case_17_named_css_colors() {
        chk("black", "white", 21.0, "21.0:1", 0b1111);
        chk("gray", "grey", 1.0, "1.0:1", 0b0000);
    }

    #[test]
    fn case_18_relative_luminance_primaries_and_linear() {
        let l = |h| relative_luminance(parse_color(h).unwrap());
        let ok = |h, e: f64, eps| (l(h) - e).abs() <= eps;
        assert!(ok("#ff0000", 0.2126, 1e-6) && ok("#00ff00", 0.7152, 1e-6));
        assert!(ok("#0000ff", 0.0722, 1e-6) && ok("#0a0a0a", 10.0 / 255.0 / 12.92, 1e-9));
    }

    #[test]
    fn case_19_rejects_invalid_out_of_range_and_non_opaque_bg() {
        let bg = evaluate_str("#000", "rgba(255,255,255,0.5)");
        assert_eq!(bg, Err(ColorError::NonOpaqueBackground));
        let bad = contrast_ratio(Color::new(1.5, 0.0, 0.0, 1.0), rgb8(255, 255, 255, 255));
        assert!(matches!(bad, Err(ColorError::OutOfRange(_))));
        let f = "|fff|#12|#12345|#+ff|#gggggg|rgb(1,2)|rgb(1,2/0.5)|rgb(1 2 3/0.5/0.5)|rgb(1 2 3/)";
        assert!(f
            .split('|')
            .all(|s| matches!(parse_color(s), Err(ColorError::InvalidFormat(_)))));
        let r =
            "rgb(256,0,0)|rgb(-1,0,0)|rgba(0,0,0,1.1)|rgb(101%,0%,0%)|rgb(NaN,0,0)|rgb(inf,0,0)";
        assert!(r
            .split('|')
            .all(|s| matches!(parse_color(s), Err(ColorError::OutOfRange(_)))));
    }

    #[test]
    fn case_20_cli_text_json_help_and_errors() {
        let a = |xs: &[&str]| xs.iter().map(|s| (*s).to_owned()).collect::<Vec<_>>();
        let t = run_cli(&a(&["#999999", "#ffffff"])).unwrap();
        assert!(t.starts_with("2.8:1 (AA normal: FAIL, AA large: FAIL, AA UI: FAIL"));
        let j = run_cli(&a(&["#000000", "#ffffff", "--json"])).unwrap();
        assert!(j.contains("\"display\":\"21.0:1\"") && j.contains("\"aa_normal\":true"));
        assert!(run_cli(&a(&["--help"])).unwrap().contains("usage:"));
        assert!(
            [&["#000"][..], &["#000", "#fff", "--nope"], &["bad", "#fff"]]
                .into_iter()
                .all(|x| run_cli(&a(x)).is_err())
        );
    }

    #[test]
    fn case_21_json_escapes_control_chars() {
        let raw_fg = "\u{000B}\u{000C}\t\n\r #000000";
        let raw_bg = "\n #ffffff\r";
        let args = vec![raw_fg.to_owned(), raw_bg.to_owned(), "--json".to_owned()];
        let output =
            run_cli(&args).expect("wcag-contrast should accept whitespace-padded color inputs");

        assert!(
            output.bytes().all(|byte| byte >= 0x20),
            "JSON output contained raw control byte: {output:?}"
        );
        assert!(output.contains("\\u000b"));
        assert!(output.contains("\\f"));
        assert!(output.contains("\\t"));
        assert!(output.contains("\\n"));
        assert!(output.contains("\\r"));

        let parsed =
            coco_core::json::parse_json(output.as_bytes(), coco_core::json::MAX_CLI_JSON_BYTES)
                .expect("JSON output must parse strictly");
        let object = parsed.as_object().expect("JSON root must be an object");
        assert_eq!(
            object
                .get("foreground")
                .and_then(coco_core::json::JsonValue::as_str),
            Some(raw_fg)
        );
        assert_eq!(
            object
                .get("background")
                .and_then(coco_core::json::JsonValue::as_str),
            Some(raw_bg)
        );
    }
}
