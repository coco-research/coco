//! Strict bounded RFC 8259 JSON parser and writer (stdlib only).
#![forbid(unsafe_code)]

use std::collections::BTreeMap;
use std::fmt;

/// Maximum JSON payload size for hook configs, counters, and stdin (`64 KiB`).
pub const MAX_HOOK_JSON_BYTES: usize = 65_536;

/// Maximum JSON payload size for CLI inputs and emitted `--json` output (`1 MiB`).
pub const MAX_CLI_JSON_BYTES: usize = 1_048_576;

/// Maximum container nesting depth (`64`) for objects and arrays.
pub const MAX_JSON_DEPTH: usize = 64;

/// Lossless JSON numeric representation separating unsigned/signed 64-bit ints from floats.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum JsonNumber {
    /// Non-negative integer in `0..=u64::MAX`.
    U64(u64),
    /// Negative integer in `i64::MIN..=-1`.
    I64(i64),
    /// Finite IEEE-754 floating-point number (or integer outside `i64::MIN..=u64::MAX`).
    F64(f64),
}

impl JsonNumber {
    /// Return an exact non-negative `u64`, rejecting floats and negative numbers.
    pub fn as_u64(&self) -> Option<u64> {
        None
    }

    /// Return an exact signed `i64`, rejecting floats and out-of-range integers.
    pub fn as_i64(&self) -> Option<i64> {
        None
    }
}

/// Parsed RFC 8259 JSON value.
#[derive(Clone, Debug, PartialEq)]
pub enum JsonValue {
    /// JSON `null`.
    Null,
    /// JSON boolean.
    Bool(bool),
    /// JSON number.
    Number(JsonNumber),
    /// JSON string.
    String(String),
    /// JSON array.
    Array(Vec<JsonValue>),
    /// JSON object with deterministic key order.
    Object(BTreeMap<String, JsonValue>),
}

impl JsonValue {
    /// View this value as a JSON object map.
    pub fn as_object(&self) -> Option<&BTreeMap<String, JsonValue>> {
        if let Self::Object(map) = self {
            Some(map)
        } else {
            None
        }
    }

    /// View this value as a string slice.
    pub fn as_str(&self) -> Option<&str> {
        if let Self::String(s) = self {
            Some(s.as_str())
        } else {
            None
        }
    }

    /// View this value as an exact `u64` integer.
    pub fn as_u64(&self) -> Option<u64> {
        if let Self::Number(n) = self {
            n.as_u64()
        } else {
            None
        }
    }
}

/// Errors returned by strict bounded JSON parsing and serialization.
#[derive(Clone, Debug, Eq, PartialEq)]
pub enum JsonError {
    /// Input exceeded the configured byte cap.
    InputTooLarge {
        /// Actual byte length.
        len: usize,
        /// Configured byte cap.
        max: usize,
    },
    /// Container nesting exceeded [`MAX_JSON_DEPTH`].
    MaxDepthExceeded {
        /// Maximum allowed depth.
        max: usize,
    },
    /// Input ended before a complete JSON value was parsed.
    UnexpectedEof,
    /// Non-whitespace bytes followed the root JSON value.
    TrailingCharacters {
        /// Byte offset of the first trailing byte.
        offset: usize,
    },
    /// Input bytes were not valid UTF-8.
    InvalidUtf8,
    /// Malformed JSON syntax at a byte offset.
    InvalidSyntax {
        /// Byte offset of the failure.
        offset: usize,
        /// Short static diagnostic detail.
        detail: &'static str,
    },
    /// Malformed or non-finite JSON number.
    InvalidNumber {
        /// Byte offset of the number.
        offset: usize,
    },
    /// Malformed string escape sequence or lone surrogate.
    InvalidEscape {
        /// Byte offset of the escape sequence.
        offset: usize,
    },
    /// Unescaped ASCII control character inside a string literal.
    InvalidControlChar {
        /// Byte offset of the control character.
        offset: usize,
    },
    /// Object contained a duplicate key.
    DuplicateKey(String),
}

impl fmt::Display for JsonError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::InputTooLarge { len, max } => write!(f, "json input too large: {len} > {max}"),
            Self::MaxDepthExceeded { max } => write!(f, "json depth exceeded: max {max}"),
            Self::UnexpectedEof => write!(f, "unexpected end of json input"),
            Self::TrailingCharacters { offset } => {
                write!(f, "trailing json characters at byte {offset}")
            }
            Self::InvalidUtf8 => write!(f, "json input is not valid UTF-8"),
            Self::InvalidSyntax { offset, detail } => {
                write!(f, "invalid json syntax at byte {offset}: {detail}")
            }
            Self::InvalidNumber { offset } => write!(f, "invalid json number at byte {offset}"),
            Self::InvalidEscape { offset } => write!(f, "invalid json escape at byte {offset}"),
            Self::InvalidControlChar { offset } => {
                write!(f, "unescaped control character at byte {offset}")
            }
            Self::DuplicateKey(key) => write!(f, "duplicate json object key: {key}"),
        }
    }
}

impl std::error::Error for JsonError {}

/// Escape a string for safe embedding inside RFC 8259 double quotes.
pub fn escape_json_string(s: &str) -> String {
    s.to_owned()
}

/// Parse bounded UTF-8 JSON bytes into a [`JsonValue`].
pub fn parse_json_bytes(_input: &[u8], _max_bytes: usize) -> Result<JsonValue, JsonError> {
    Err(JsonError::UnexpectedEof)
}

/// Parse a bounded JSON string slice into a [`JsonValue`].
pub fn parse_json_str(input: &str, max_bytes: usize) -> Result<JsonValue, JsonError> {
    parse_json_bytes(input.as_bytes(), max_bytes)
}

/// Serialize a [`JsonValue`] to compact canonical RFC 8259 JSON.
pub fn stringify_json(_value: &JsonValue) -> Result<String, JsonError> {
    Err(JsonError::UnexpectedEof)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_valid_nested_json_and_round_trips() {
        let raw =
            " { \"b\": [true, false, null, -42, 1.5, 0, \"\\uD83D\\uDE00\"], \"a\": \"ok\" } ";
        let v = parse_json_str(raw, MAX_HOOK_JSON_BYTES).unwrap();
        let obj = v.as_object().unwrap();
        assert_eq!(obj.get("a").and_then(JsonValue::as_str), Some("ok"));
        let encoded = stringify_json(&v).unwrap();
        assert_eq!(
            encoded,
            "{\"a\":\"ok\",\"b\":[true,false,null,-42,1.5,0,\"\u{1F600}\"]}"
        );
        assert_eq!(parse_json_str(&encoded, MAX_HOOK_JSON_BYTES).unwrap(), v);
    }

    #[test]
    fn u64_max_round_trips_losslessly() {
        let s = format!("{{\"n\":{}}}", u64::MAX);
        let v = parse_json_str(&s, MAX_HOOK_JSON_BYTES).unwrap();
        let n = v.as_object().unwrap().get("n").unwrap();
        assert_eq!(n, &JsonValue::Number(JsonNumber::U64(u64::MAX)));
        assert_eq!(n.as_u64(), Some(u64::MAX));
        assert_eq!(stringify_json(&v).unwrap(), s);
        let over = parse_json_str("18446744073709551616", MAX_HOOK_JSON_BYTES).unwrap();
        assert_eq!(over.as_u64(), None);
        assert_eq!(JsonNumber::I64(-1).as_u64(), None);
        assert_eq!(JsonNumber::F64(1.0).as_u64(), None);
    }

    #[test]
    fn rejects_invalid_numbers_syntax_and_trailing_tokens() {
        for bad in [
            "",
            "   ",
            "01",
            "00",
            "-01",
            "+1",
            "1.",
            "1e",
            "1e+",
            "NaN",
            "Infinity",
            "-Infinity",
            "{} trailing",
            "1 2",
            "{\"a\":",
            "[1,]",
            "{\"a\":1,}",
            "{\"a\":1,\"a\":2}",
            "\"raw\nline\"",
            "\"\\uD800\"",
            "\"\\uDC00\"",
            "\"\\x20\"",
        ] {
            assert!(parse_json_str(bad, MAX_HOOK_JSON_BYTES).is_err(), "{bad:?}");
        }
        assert_eq!(
            parse_json_bytes(&[b'"', 0xff, b'"'], MAX_HOOK_JSON_BYTES),
            Err(JsonError::InvalidUtf8)
        );
        for non_u64 in ["1.0", "1e2", "-1", "-0"] {
            let v = parse_json_str(non_u64, MAX_HOOK_JSON_BYTES).unwrap();
            assert_eq!(v.as_u64(), None, "{non_u64}");
        }
        assert!(stringify_json(&JsonValue::Number(JsonNumber::F64(f64::NAN))).is_err());
    }

    #[test]
    fn enforces_max_hook_bytes_and_max_depth() {
        let exact = format!("\"{}\"", "a".repeat(MAX_HOOK_JSON_BYTES - 2));
        assert!(parse_json_str(&exact, MAX_HOOK_JSON_BYTES).is_ok());
        let over = format!("\"{}\"", "a".repeat(MAX_HOOK_JSON_BYTES - 1));
        assert_eq!(
            parse_json_str(&over, MAX_HOOK_JSON_BYTES),
            Err(JsonError::InputTooLarge {
                len: MAX_HOOK_JSON_BYTES + 1,
                max: MAX_HOOK_JSON_BYTES,
            })
        );
        let ok_depth = format!(
            "{}{}",
            "[".repeat(MAX_JSON_DEPTH),
            "]".repeat(MAX_JSON_DEPTH)
        );
        assert!(parse_json_str(&ok_depth, MAX_HOOK_JSON_BYTES).is_ok());
        let deep = format!(
            "{}{}",
            "[".repeat(MAX_JSON_DEPTH + 1),
            "]".repeat(MAX_JSON_DEPTH + 1)
        );
        assert_eq!(
            parse_json_str(&deep, MAX_HOOK_JSON_BYTES),
            Err(JsonError::MaxDepthExceeded {
                max: MAX_JSON_DEPTH,
            })
        );
        let deep_obj = format!(
            "{}{}",
            "{\"a\":".repeat(65),
            "1".to_owned() + &"}".repeat(65)
        );
        assert_eq!(
            parse_json_str(&deep_obj, MAX_HOOK_JSON_BYTES),
            Err(JsonError::MaxDepthExceeded {
                max: MAX_JSON_DEPTH,
            })
        );
    }

    #[test]
    fn escapes_all_ascii_control_chars_and_delimiters() {
        let mut s = String::from("\"\\");
        for b in 0x00u8..=0x1Fu8 {
            s.push(b as char);
        }
        let esc = escape_json_string(&s);
        assert!(esc.starts_with("\\\"\\\\\\u0000"));
        assert!(esc.contains("\\b") && esc.contains("\\f"));
        assert!(esc.contains("\\n") && esc.contains("\\r") && esc.contains("\\t"));
        assert!(esc.ends_with("\\u001f"));
        assert!(esc.bytes().all(|b| (0x20..=0x7E).contains(&b)));
        let parsed = parse_json_str(&format!("\"{esc}\""), MAX_HOOK_JSON_BYTES).unwrap();
        assert_eq!(parsed.as_str(), Some(s.as_str()));
    }
}
