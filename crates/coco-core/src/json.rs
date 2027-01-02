//! Strict bounded RFC 8259 JSON parser and writer using only the Rust standard library.
#![forbid(unsafe_code)]

use std::collections::btree_map::Entry;
use std::collections::BTreeMap;
use std::fmt::{self, Write as _};

/// Maximum JSON payload size in bytes for hook inputs and counters (64 KiB).
pub const MAX_HOOK_JSON_BYTES: usize = 65_536;
/// Maximum JSON payload size in bytes for CLI inputs and outputs (1 MiB).
pub const MAX_CLI_JSON_BYTES: usize = 1_048_576;
/// Maximum nesting depth allowed for JSON objects and arrays.
pub const MAX_JSON_DEPTH: usize = 64;

/// Lossless JSON number preserving exact 64-bit integers separately from floats.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum JsonNumber {
    /// Non-negative integer within `0..=u64::MAX`.
    U64(u64),
    /// Negative integer within `i64::MIN..=-1`, or non-negative integer stored as `i64`.
    I64(i64),
    /// Floating-point number, exponent notation, `-0`, or integer outside 64-bit bounds.
    F64(f64),
}

impl JsonNumber {
    /// Return an exact `u64`, rejecting negative values, floats, and `-0`.
    pub fn as_u64(&self) -> Option<u64> {
        match self {
            Self::U64(number) => Some(*number),
            Self::I64(number) => u64::try_from(*number).ok(),
            Self::F64(_) => None,
        }
    }
}

/// Parsed RFC 8259 JSON value.
#[derive(Clone, Debug, PartialEq)]
pub enum JsonValue {
    /// JSON `null`.
    Null,
    /// JSON boolean (`true` or `false`).
    Bool(bool),
    /// JSON number preserving integer vs. float representation.
    Number(JsonNumber),
    /// Decoded JSON string.
    String(String),
    /// Ordered JSON array.
    Array(Vec<JsonValue>),
    /// JSON object with unique keys in sorted order.
    Object(BTreeMap<String, JsonValue>),
}

impl JsonValue {
    /// Borrow the inner map when this value is a JSON object.
    pub fn as_object(&self) -> Option<&BTreeMap<String, JsonValue>> {
        match self {
            Self::Object(map) => Some(map),
            _ => None,
        }
    }

    /// Borrow the inner slice when this value is a JSON array.
    pub fn as_array(&self) -> Option<&[JsonValue]> {
        match self {
            Self::Array(items) => Some(items),
            _ => None,
        }
    }

    /// Borrow the inner string when this value is a JSON string.
    pub fn as_str(&self) -> Option<&str> {
        match self {
            Self::String(text) => Some(text),
            _ => None,
        }
    }

    /// Return the inner boolean when this value is a JSON boolean.
    pub fn as_bool(&self) -> Option<bool> {
        match self {
            Self::Bool(flag) => Some(*flag),
            _ => None,
        }
    }

    /// Return an exact `u64` when this value is an exact non-negative integer.
    pub fn as_u64(&self) -> Option<u64> {
        match self {
            Self::Number(number) => number.as_u64(),
            _ => None,
        }
    }

    /// Serialize this value to compact canonical RFC 8259 JSON.
    pub fn to_json(&self) -> Result<String, JsonError> {
        let mut output = String::new();
        write_json_value(self, &mut output, 0)?;
        Ok(output)
    }
}

/// Error returned by strict bounded JSON parsing or serialization.
#[derive(Clone, Debug, Eq, PartialEq)]
pub enum JsonError {
    /// Input exceeded the caller-supplied byte limit.
    InputTooLarge {
        /// Actual byte length of the rejected input.
        size: usize,
        /// Configured byte limit that was exceeded.
        limit: usize,
    },
    /// Container nesting exceeded [`MAX_JSON_DEPTH`].
    MaxDepthExceeded {
        /// Configured maximum nesting depth.
        limit: usize,
    },
    /// Input ended before the current value or token completed.
    UnexpectedEof,
    /// Non-whitespace bytes remained after the top-level value.
    TrailingData {
        /// Byte offset of the first trailing byte.
        offset: usize,
    },
    /// Input bytes were not valid UTF-8.
    InvalidUtf8,
    /// An object contained the same key more than once.
    DuplicateKey {
        /// Decoded key that appeared multiple times.
        key: String,
    },
    /// Input violated RFC 8259 syntax rules.
    InvalidSyntax {
        /// Byte offset where the syntax error occurred.
        offset: usize,
        /// Short static explanation of the failure.
        message: &'static str,
    },
    /// Attempted to serialize a non-finite floating-point value (`NaN` or infinity).
    NonFiniteNumber,
}

impl fmt::Display for JsonError {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::InputTooLarge { size, limit } => {
                write!(
                    formatter,
                    "JSON input too large: {size} bytes exceeds limit of {limit} bytes"
                )
            }
            Self::MaxDepthExceeded { limit } => {
                write!(formatter, "JSON nesting depth exceeded limit of {limit}")
            }
            Self::UnexpectedEof => write!(formatter, "unexpected end of JSON input"),
            Self::TrailingData { offset } => {
                write!(formatter, "trailing data after JSON value at byte {offset}")
            }
            Self::InvalidUtf8 => write!(formatter, "JSON input is not valid UTF-8"),
            Self::DuplicateKey { key } => {
                write!(formatter, "duplicate JSON object key: {key}")
            }
            Self::InvalidSyntax { offset, message } => {
                write!(formatter, "{message} at byte {offset}")
            }
            Self::NonFiniteNumber => {
                write!(formatter, "cannot serialize non-finite JSON number")
            }
        }
    }
}

impl std::error::Error for JsonError {}

/// Escape a string for safe embedding inside RFC 8259 double quotes.
///
/// Escapes `"`, `\`, `\b`, `\f`, `\n`, `\r`, `\t`, and every remaining
/// ASCII control character (`0x00..=0x1F`) as `\u00XX`.
pub fn escape_json_string(value: &str) -> String {
    let mut escaped = String::with_capacity(value.len());
    push_escaped_json_string(value, &mut escaped);
    escaped
}

fn push_escaped_json_string(value: &str, output: &mut String) {
    for character in value.chars() {
        match character {
            '"' => output.push_str("\\\""),
            '\\' => output.push_str("\\\\"),
            '\u{08}' => output.push_str("\\b"),
            '\u{0C}' => output.push_str("\\f"),
            '\n' => output.push_str("\\n"),
            '\r' => output.push_str("\\r"),
            '\t' => output.push_str("\\t"),
            ch if (ch as u32) <= 0x1F => {
                let _ = write!(output, "\\u00{:02x}", ch as u32);
            }
            ch => output.push(ch),
        }
    }
}

fn write_quoted_string(value: &str, output: &mut String) {
    output.push('"');
    push_escaped_json_string(value, output);
    output.push('"');
}

fn write_json_value(value: &JsonValue, output: &mut String, depth: usize) -> Result<(), JsonError> {
    match value {
        JsonValue::Null => output.push_str("null"),
        JsonValue::Bool(true) => output.push_str("true"),
        JsonValue::Bool(false) => output.push_str("false"),
        JsonValue::Number(JsonNumber::U64(number)) => {
            let _ = write!(output, "{number}");
        }
        JsonValue::Number(JsonNumber::I64(number)) => {
            let _ = write!(output, "{number}");
        }
        JsonValue::Number(JsonNumber::F64(number)) => {
            if !number.is_finite() {
                return Err(JsonError::NonFiniteNumber);
            }
            let formatted = number.to_string();
            output.push_str(&formatted);
            if !formatted.contains(['.', 'e', 'E']) {
                output.push_str(".0");
            }
        }
        JsonValue::String(text) => write_quoted_string(text, output),
        JsonValue::Array(items) => {
            let next_depth = depth + 1;
            if next_depth > MAX_JSON_DEPTH {
                return Err(JsonError::MaxDepthExceeded {
                    limit: MAX_JSON_DEPTH,
                });
            }
            output.push('[');
            for (index, item) in items.iter().enumerate() {
                if index > 0 {
                    output.push(',');
                }
                write_json_value(item, output, next_depth)?;
            }
            output.push(']');
        }
        JsonValue::Object(entries) => {
            let next_depth = depth + 1;
            if next_depth > MAX_JSON_DEPTH {
                return Err(JsonError::MaxDepthExceeded {
                    limit: MAX_JSON_DEPTH,
                });
            }
            output.push('{');
            for (index, (key, entry_value)) in entries.iter().enumerate() {
                if index > 0 {
                    output.push(',');
                }
                write_quoted_string(key, output);
                output.push(':');
                write_json_value(entry_value, output, next_depth)?;
            }
            output.push('}');
        }
    }
    Ok(())
}

/// Parse strict bounded RFC 8259 JSON bytes into a [`JsonValue`].
///
/// Rejects payloads larger than `max_bytes` before UTF-8 decoding, nesting deeper
/// than [`MAX_JSON_DEPTH`], invalid UTF-8, duplicate object keys, trailing tokens,
/// leading zeros, non-finite numbers, unescaped control characters, and invalid or
/// lone UTF-16 surrogates.
pub fn parse_json(bytes: &[u8], max_bytes: usize) -> Result<JsonValue, JsonError> {
    if bytes.len() > max_bytes {
        return Err(JsonError::InputTooLarge {
            size: bytes.len(),
            limit: max_bytes,
        });
    }
    let source = std::str::from_utf8(bytes).map_err(|_| JsonError::InvalidUtf8)?;
    let mut parser = Parser::new(source);
    parser.skip_whitespace();
    let value = parser.parse_value()?;
    parser.skip_whitespace();
    if parser.offset != parser.bytes.len() {
        return Err(JsonError::TrailingData {
            offset: parser.offset,
        });
    }
    Ok(value)
}

struct Parser<'a> {
    source: &'a str,
    bytes: &'a [u8],
    offset: usize,
    depth: usize,
}

impl<'a> Parser<'a> {
    fn new(source: &'a str) -> Self {
        Self {
            source,
            bytes: source.as_bytes(),
            offset: 0,
            depth: 0,
        }
    }

    fn skip_whitespace(&mut self) {
        while matches!(
            self.bytes.get(self.offset),
            Some(b' ' | b'\t' | b'\n' | b'\r')
        ) {
            self.offset += 1;
        }
    }

    fn peek_byte(&self) -> Result<u8, JsonError> {
        self.bytes
            .get(self.offset)
            .copied()
            .ok_or(JsonError::UnexpectedEof)
    }

    fn expect_bytes(&mut self, expected: &[u8], message: &'static str) -> Result<(), JsonError> {
        let end = self.offset.checked_add(expected.len());
        let actual = end.and_then(|stop| self.bytes.get(self.offset..stop));
        if actual != Some(expected) {
            return Err(JsonError::InvalidSyntax {
                offset: self.offset,
                message,
            });
        }
        self.offset += expected.len();
        Ok(())
    }

    fn parse_value(&mut self) -> Result<JsonValue, JsonError> {
        match self.peek_byte()? {
            b'{' => self.parse_object(),
            b'[' => self.parse_array(),
            b'"' => self.parse_string().map(JsonValue::String),
            b't' => {
                self.expect_bytes(b"true", "expected true literal")?;
                Ok(JsonValue::Bool(true))
            }
            b'f' => {
                self.expect_bytes(b"false", "expected false literal")?;
                Ok(JsonValue::Bool(false))
            }
            b'n' => {
                self.expect_bytes(b"null", "expected null literal")?;
                Ok(JsonValue::Null)
            }
            b'-' | b'0'..=b'9' => self.parse_number().map(JsonValue::Number),
            _ => Err(JsonError::InvalidSyntax {
                offset: self.offset,
                message: "unexpected token",
            }),
        }
    }

    fn enter_container(&mut self) -> Result<(), JsonError> {
        self.depth += 1;
        if self.depth > MAX_JSON_DEPTH {
            return Err(JsonError::MaxDepthExceeded {
                limit: MAX_JSON_DEPTH,
            });
        }
        self.offset += 1;
        self.skip_whitespace();
        Ok(())
    }

    fn parse_object(&mut self) -> Result<JsonValue, JsonError> {
        self.enter_container()?;
        let mut entries = BTreeMap::new();
        let mut expects_comma = false;

        while self.peek_byte()? != b'}' {
            if expects_comma {
                self.expect_bytes(b",", "expected comma between object entries")?;
                self.skip_whitespace();
            }
            if self.peek_byte()? != b'"' {
                return Err(JsonError::InvalidSyntax {
                    offset: self.offset,
                    message: "expected quoted object key",
                });
            }
            let key = self.parse_string()?;
            self.skip_whitespace();
            self.expect_bytes(b":", "expected colon after object key")?;
            self.skip_whitespace();
            let value = self.parse_value()?;
            match entries.entry(key) {
                Entry::Vacant(slot) => {
                    slot.insert(value);
                }
                Entry::Occupied(existing) => {
                    return Err(JsonError::DuplicateKey {
                        key: existing.key().clone(),
                    });
                }
            }
            expects_comma = true;
            self.skip_whitespace();
        }

        self.offset += 1;
        self.depth -= 1;
        Ok(JsonValue::Object(entries))
    }

    fn parse_array(&mut self) -> Result<JsonValue, JsonError> {
        self.enter_container()?;
        let mut items = Vec::new();
        let mut expects_comma = false;

        while self.peek_byte()? != b']' {
            if expects_comma {
                self.expect_bytes(b",", "expected comma between array elements")?;
                self.skip_whitespace();
            }
            items.push(self.parse_value()?);
            expects_comma = true;
            self.skip_whitespace();
        }

        self.offset += 1;
        self.depth -= 1;
        Ok(JsonValue::Array(items))
    }

    fn parse_string(&mut self) -> Result<String, JsonError> {
        self.offset += 1;
        let mut decoded = String::new();
        let mut segment_start = self.offset;

        while let Some(&byte) = self.bytes.get(self.offset) {
            match byte {
                b'"' => {
                    decoded.push_str(&self.source[segment_start..self.offset]);
                    self.offset += 1;
                    return Ok(decoded);
                }
                0x00..=0x1F => {
                    return Err(JsonError::InvalidSyntax {
                        offset: self.offset,
                        message: "unescaped control character in string",
                    });
                }
                b'\\' => {
                    decoded.push_str(&self.source[segment_start..self.offset]);
                    decoded.push(self.parse_escape()?);
                    segment_start = self.offset;
                }
                _ => self.offset += 1,
            }
        }

        Err(JsonError::UnexpectedEof)
    }

    fn parse_escape(&mut self) -> Result<char, JsonError> {
        let escape_offset = self.offset;
        self.offset += 1;
        let escaped = self.peek_byte()?;
        self.offset += 1;

        match escaped {
            b'"' => Ok('"'),
            b'\\' => Ok('\\'),
            b'/' => Ok('/'),
            b'b' => Ok('\u{08}'),
            b'f' => Ok('\u{0C}'),
            b'n' => Ok('\n'),
            b'r' => Ok('\r'),
            b't' => Ok('\t'),
            b'u' => self.parse_unicode_escape(escape_offset),
            _ => Err(JsonError::InvalidSyntax {
                offset: escape_offset,
                message: "invalid escape sequence",
            }),
        }
    }

    fn parse_unicode_escape(&mut self, escape_offset: usize) -> Result<char, JsonError> {
        let first_unit = self.parse_hex_u16(escape_offset)?;
        if (0xD800..=0xDBFF).contains(&first_unit) {
            self.expect_bytes(b"\\u", "expected low surrogate escape")?;
            let second_unit = self.parse_hex_u16(escape_offset)?;
            if !(0xDC00..=0xDFFF).contains(&second_unit) {
                return Err(JsonError::InvalidSyntax {
                    offset: escape_offset,
                    message: "invalid low surrogate",
                });
            }
            let code_point =
                0x10_000 + (u32::from(first_unit - 0xD800) << 10) + u32::from(second_unit - 0xDC00);
            char::from_u32(code_point).ok_or(JsonError::InvalidSyntax {
                offset: escape_offset,
                message: "invalid unicode scalar value",
            })
        } else if (0xDC00..=0xDFFF).contains(&first_unit) {
            Err(JsonError::InvalidSyntax {
                offset: escape_offset,
                message: "unexpected low surrogate",
            })
        } else {
            char::from_u32(u32::from(first_unit)).ok_or(JsonError::InvalidSyntax {
                offset: escape_offset,
                message: "invalid unicode scalar value",
            })
        }
    }

    fn parse_hex_u16(&mut self, escape_offset: usize) -> Result<u16, JsonError> {
        let end = self.offset.checked_add(4).ok_or(JsonError::InvalidSyntax {
            offset: escape_offset,
            message: "invalid unicode escape",
        })?;
        let hex_bytes = self
            .bytes
            .get(self.offset..end)
            .ok_or(JsonError::InvalidSyntax {
                offset: escape_offset,
                message: "truncated unicode escape",
            })?;
        if !hex_bytes.iter().all(u8::is_ascii_hexdigit) {
            return Err(JsonError::InvalidSyntax {
                offset: escape_offset,
                message: "invalid unicode escape",
            });
        }
        self.offset = end;
        let hex_str = std::str::from_utf8(hex_bytes).map_err(|_| JsonError::InvalidSyntax {
            offset: escape_offset,
            message: "invalid unicode escape",
        })?;
        u16::from_str_radix(hex_str, 16).map_err(|_| JsonError::InvalidSyntax {
            offset: escape_offset,
            message: "invalid unicode escape",
        })
    }

    fn consume_digits(&mut self, start_offset: usize) -> Result<(), JsonError> {
        let digits_start = self.offset;
        while matches!(self.bytes.get(self.offset), Some(b'0'..=b'9')) {
            self.offset += 1;
        }
        if self.offset == digits_start {
            return Err(JsonError::InvalidSyntax {
                offset: start_offset,
                message: "invalid number",
            });
        }
        Ok(())
    }

    fn parse_number(&mut self) -> Result<JsonNumber, JsonError> {
        let start = self.offset;
        let invalid_number = JsonError::InvalidSyntax {
            offset: start,
            message: "invalid number",
        };

        if self.bytes.get(self.offset) == Some(&b'-') {
            self.offset += 1;
        }

        match self.peek_byte().map_err(|_| invalid_number.clone())? {
            b'0' => {
                self.offset += 1;
                if matches!(self.bytes.get(self.offset), Some(b'0'..=b'9')) {
                    return Err(invalid_number);
                }
            }
            b'1'..=b'9' => {
                self.consume_digits(start)?;
            }
            _ => return Err(invalid_number),
        }

        let mut is_float = false;
        if self.bytes.get(self.offset) == Some(&b'.') {
            is_float = true;
            self.offset += 1;
            self.consume_digits(start)?;
        }

        if matches!(self.bytes.get(self.offset), Some(b'e' | b'E')) {
            is_float = true;
            self.offset += 1;
            if matches!(self.bytes.get(self.offset), Some(b'+' | b'-')) {
                self.offset += 1;
            }
            self.consume_digits(start)?;
        }

        let raw = &self.source[start..self.offset];
        if !is_float {
            if let Ok(unsigned) = raw.parse::<u64>() {
                return Ok(JsonNumber::U64(unsigned));
            }
            if raw != "-0" {
                if let Ok(signed) = raw.parse::<i64>() {
                    return Ok(JsonNumber::I64(signed));
                }
            }
        }

        raw.parse::<f64>()
            .ok()
            .filter(|number| number.is_finite())
            .map(JsonNumber::F64)
            .ok_or(invalid_number)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn parse_hook(input: &str) -> Result<JsonValue, JsonError> {
        parse_json(input.as_bytes(), MAX_HOOK_JSON_BYTES)
    }

    #[test]
    fn parses_and_serializes_nested_values_canonically() {
        let input = "{\"b\":[true,false,null,-42,1.5,0,\"\\uD83D\\uDE00\"],\"a\":\"ok\"}";
        let value = parse_hook(input).expect("valid nested JSON should parse");
        let serialized = value.to_json().expect("parsed value should serialize");
        assert_eq!(
            serialized,
            "{\"a\":\"ok\",\"b\":[true,false,null,-42,1.5,0,\"\u{1F600}\"]}"
        );
    }

    #[test]
    fn parses_u64_max_and_i64_min_boundaries() {
        let max_json = format!("{{\"n\":{}}}", u64::MAX);
        let max_value = parse_hook(&max_json).expect("u64::MAX should parse");
        let max_object = max_value.as_object().expect("root should be an object");
        assert_eq!(max_object["n"].as_u64(), Some(u64::MAX));
        assert_eq!(max_value.to_json().expect("should serialize"), max_json);

        let min_json = format!("{}", i64::MIN);
        let min_value = parse_hook(&min_json).expect("i64::MIN should parse");
        assert_eq!(min_value, JsonValue::Number(JsonNumber::I64(i64::MIN)));
        assert_eq!(min_value.as_u64(), None);
        assert_eq!(min_value.to_json().expect("should serialize"), min_json);
    }

    #[test]
    fn as_u64_rejects_negative_float_negative_zero_and_overflow() {
        assert_eq!(parse_hook("0").expect("0 should parse").as_u64(), Some(0));
        assert_eq!(
            parse_hook(&u64::MAX.to_string())
                .expect("u64::MAX should parse")
                .as_u64(),
            Some(u64::MAX)
        );

        let rejected = ["18446744073709551616", "1.0", "1e2", "-1", "-0", "-0.0"];
        for sample in rejected {
            let value = parse_hook(sample).expect("number syntax is valid");
            assert_eq!(value.as_u64(), None, "expected None for {sample}");
        }
        assert_eq!(
            parse_hook("-0").expect("-0 should parse"),
            JsonValue::Number(JsonNumber::F64(-0.0))
        );
    }

    #[test]
    fn accessors_return_expected_variants() {
        let object_val = parse_hook("{\"items\":[true,\"hi\",7]}").expect("should parse");
        let object = object_val.as_object().expect("should be object");
        let items = object["items"].as_array().expect("should be array");

        assert_eq!(items[0].as_bool(), Some(true));
        assert_eq!(items[1].as_str(), Some("hi"));
        assert_eq!(items[2].as_u64(), Some(7));
        assert!(items[0].as_str().is_none());
        assert!(items[1].as_u64().is_none());
        assert!(items[2].as_bool().is_none());
        assert!(items[2].as_array().is_none());
        assert!(items[2].as_object().is_none());
    }

    #[test]
    fn rejects_empty_and_whitespace_only_input() {
        for sample in ["", "   ", "\t\r\n "] {
            assert_eq!(parse_hook(sample), Err(JsonError::UnexpectedEof));
        }
    }

    #[test]
    fn rejects_trailing_tokens_and_invalid_whitespace() {
        assert!(matches!(
            parse_hook("{} x"),
            Err(JsonError::TrailingData { offset: 3 })
        ));
        assert!(matches!(
            parse_hook("1 2"),
            Err(JsonError::TrailingData { offset: 2 })
        ));
        assert!(matches!(
            parse_hook("true false"),
            Err(JsonError::TrailingData { offset: 5 })
        ));
        assert!(matches!(
            parse_hook("\x0c{}"),
            Err(JsonError::InvalidSyntax { .. })
        ));
        assert!(matches!(
            parse_hook("\x0b[]"),
            Err(JsonError::InvalidSyntax { .. })
        ));
    }

    #[test]
    fn rejects_malformed_numbers_and_non_finite_literals() {
        let bad_samples = [
            "01",
            "00",
            "-01",
            "+1",
            "1.",
            ".5",
            "-.5",
            "1e",
            "1e+",
            "1e-",
            "-",
            "NaN",
            "Infinity",
            "-Infinity",
            "1e500",
        ];
        for sample in bad_samples {
            assert!(
                parse_hook(sample).is_err(),
                "expected error for malformed number or literal: {sample}"
            );
        }
    }

    #[test]
    fn rejects_malformed_containers_and_duplicate_keys() {
        let bad_samples = [
            "{\"a\":",
            "[1,]",
            "{\"a\":1,}",
            "[,]",
            "{,}",
            "{\"a\" 1}",
            "[1 2]",
            "{1:2}",
        ];
        for sample in bad_samples {
            assert!(
                parse_hook(sample).is_err(),
                "expected error for malformed container: {sample}"
            );
        }
        assert_eq!(
            parse_hook("{\"a\":1,\"a\":2}"),
            Err(JsonError::DuplicateKey {
                key: "a".to_owned()
            })
        );
        assert_eq!(
            parse_hook("{\"a\":1,\"\\u0061\":2}"),
            Err(JsonError::DuplicateKey {
                key: "a".to_owned()
            })
        );
    }

    #[test]
    fn rejects_unescaped_control_chars_and_bad_escapes() {
        for code in 0u8..=0x1F {
            let unescaped = format!("\"{}\"", code as char);
            assert!(
                parse_hook(&unescaped).is_err(),
                "expected control byte 0x{code:02x} to be rejected"
            );
        }

        let bad_escapes = [
            "\"\\x20\"",
            "\"\\a\"",
            "\"\\'\"",
            "\"\\",
            "\"\\u12\"",
            "\"\\u+123\"",
            "\"\\uD800\"",
            "\"\\uD800a\"",
            "\"\\uD800\\u0041\"",
            "\"\\uD800\\uD800\"",
            "\"\\uDC00\"",
            "\"\\uDFFF\"",
        ];
        for sample in bad_escapes {
            assert!(
                parse_hook(sample).is_err(),
                "expected bad escape to be rejected: {sample}"
            );
        }
    }

    #[test]
    fn rejects_invalid_utf8_bytes() {
        assert_eq!(
            parse_json(&[b'"', 0xff, b'"'], 64),
            Err(JsonError::InvalidUtf8)
        );
        let bom_prefixed = [0xEF, 0xBB, 0xBF, b'{', b'}'];
        assert!(matches!(
            parse_json(&bom_prefixed, 64),
            Err(JsonError::InvalidSyntax { offset: 0, .. })
        ));
    }

    #[test]
    fn enforces_byte_limit_with_exact_size_and_limit() {
        assert_eq!(MAX_HOOK_JSON_BYTES, 65_536);
        assert_eq!(MAX_CLI_JSON_BYTES, 1_048_576);

        let exact = format!("\"{}\"", "a".repeat(MAX_HOOK_JSON_BYTES - 2));
        assert_eq!(exact.len(), MAX_HOOK_JSON_BYTES);
        assert!(parse_hook(&exact).is_ok());

        let too_large = format!("\"{}\"", "a".repeat(MAX_HOOK_JSON_BYTES - 1));
        assert_eq!(too_large.len(), MAX_HOOK_JSON_BYTES + 1);
        let error = parse_hook(&too_large).expect_err("payload over limit must fail");
        assert_eq!(
            error,
            JsonError::InputTooLarge {
                size: MAX_HOOK_JSON_BYTES + 1,
                limit: MAX_HOOK_JSON_BYTES,
            }
        );
        let rendered = error.to_string();
        assert!(rendered.contains(&(MAX_HOOK_JSON_BYTES + 1).to_string()));
        assert!(rendered.contains(&MAX_HOOK_JSON_BYTES.to_string()));
    }

    #[test]
    fn enforces_nesting_depth_limit() {
        assert_eq!(MAX_JSON_DEPTH, 64);
        let max_arrays = format!("{}{}", "[".repeat(64), "]".repeat(64));
        assert!(parse_hook(&max_arrays).is_ok());

        let deep_arrays = format!("{}{}", "[".repeat(65), "]".repeat(65));
        assert_eq!(
            parse_hook(&deep_arrays),
            Err(JsonError::MaxDepthExceeded {
                limit: MAX_JSON_DEPTH
            })
        );

        let max_objects = format!("{}1{}", "{\"a\":".repeat(64), "}".repeat(64));
        assert!(parse_hook(&max_objects).is_ok());

        let deep_objects = format!("{}1{}", "{\"a\":".repeat(65), "}".repeat(65));
        assert_eq!(
            parse_hook(&deep_objects),
            Err(JsonError::MaxDepthExceeded {
                limit: MAX_JSON_DEPTH
            })
        );

        let mixed = format!("{}[1]{}", "[{\"a\":".repeat(32), "}]".repeat(32));
        assert_eq!(
            parse_hook(&mixed),
            Err(JsonError::MaxDepthExceeded {
                limit: MAX_JSON_DEPTH
            })
        );
    }

    #[test]
    fn escapes_quotes_backslashes_and_all_control_chars() {
        let mut raw = String::from("\"\\");
        for code in 0u8..=0x1F {
            raw.push(code as char);
        }
        raw.push_str("café\u{1F600}");

        let escaped = escape_json_string(&raw);
        assert!(escaped.starts_with("\\\"\\\\\\u0000"));
        assert!(escaped.contains("\\b"));
        assert!(escaped.contains("\\f"));
        assert!(escaped.contains("\\n"));
        assert!(escaped.contains("\\r"));
        assert!(escaped.contains("\\t"));
        assert!(escaped.contains("\\u001f"));
        assert!(escaped.ends_with("café\u{1F600}"));
        assert!(escaped.bytes().all(|byte| byte >= 0x20));

        let wrapped = format!("\"{escaped}\"");
        let parsed = parse_hook(&wrapped).expect("escaped string must parse back");
        assert_eq!(parsed.as_str(), Some(raw.as_str()));
    }

    #[test]
    fn to_json_rejects_non_finite_floats() {
        for bad_float in [f64::NAN, f64::INFINITY, f64::NEG_INFINITY] {
            let value = JsonValue::Number(JsonNumber::F64(bad_float));
            assert_eq!(value.to_json(), Err(JsonError::NonFiniteNumber));
        }
    }

    #[test]
    fn to_json_preserves_float_representation_on_round_trip() {
        let cases = [
            (1.0, "1.0"),
            (0.0, "0.0"),
            (-0.0, "-0.0"),
            (-42.0, "-42.0"),
            (1.5, "1.5"),
            (1e20, "100000000000000000000.0"),
        ];

        for (number, expected_json) in cases {
            let value = JsonValue::Number(JsonNumber::F64(number));
            let serialized = value.to_json().expect("finite float should serialize");
            assert_eq!(serialized, expected_json, "unexpected JSON for {number}");

            let reparsed = parse_hook(&serialized).expect("serialized float should re-parse");
            match reparsed {
                JsonValue::Number(JsonNumber::F64(parsed)) => {
                    assert_eq!(
                        parsed.to_bits(),
                        number.to_bits(),
                        "expected exact f64 bit pattern for {expected_json}"
                    );
                }
                other => {
                    panic!("expected F64 after round-trip of {expected_json}, got {other:?}")
                }
            }
        }
    }

    fn nested_array(depth: usize) -> JsonValue {
        let mut current = JsonValue::Number(JsonNumber::U64(1));
        for _ in 0..depth {
            current = JsonValue::Array(vec![current]);
        }
        current
    }

    fn nested_object(depth: usize) -> JsonValue {
        let mut current = JsonValue::Number(JsonNumber::U64(1));
        for _ in 0..depth {
            let mut entries = BTreeMap::new();
            entries.insert("a".to_owned(), current);
            current = JsonValue::Object(entries);
        }
        current
    }

    #[test]
    fn to_json_enforces_nesting_depth_limit() {
        let max_array = nested_array(MAX_JSON_DEPTH);
        let max_array_json = max_array
            .to_json()
            .expect("array at MAX_JSON_DEPTH should serialize");
        assert_eq!(
            parse_hook(&max_array_json).expect("serialized max-depth array should re-parse"),
            max_array
        );

        let too_deep_array = nested_array(MAX_JSON_DEPTH + 1);
        assert_eq!(
            too_deep_array.to_json(),
            Err(JsonError::MaxDepthExceeded {
                limit: MAX_JSON_DEPTH
            })
        );

        let max_object = nested_object(MAX_JSON_DEPTH);
        let max_object_json = max_object
            .to_json()
            .expect("object at MAX_JSON_DEPTH should serialize");
        assert_eq!(
            parse_hook(&max_object_json).expect("serialized max-depth object should re-parse"),
            max_object
        );

        let too_deep_object = nested_object(MAX_JSON_DEPTH + 1);
        assert_eq!(
            too_deep_object.to_json(),
            Err(JsonError::MaxDepthExceeded {
                limit: MAX_JSON_DEPTH
            })
        );
    }

    #[test]
    fn error_display_messages_are_descriptive() {
        let cases = [
            (
                JsonError::InputTooLarge {
                    size: 100,
                    limit: 64,
                },
                "100",
            ),
            (JsonError::MaxDepthExceeded { limit: 64 }, "64"),
            (JsonError::UnexpectedEof, "unexpected end"),
            (JsonError::TrailingData { offset: 7 }, "7"),
            (JsonError::InvalidUtf8, "UTF-8"),
            (
                JsonError::DuplicateKey {
                    key: "dup".to_owned(),
                },
                "dup",
            ),
            (
                JsonError::InvalidSyntax {
                    offset: 3,
                    message: "bad token",
                },
                "bad token",
            ),
            (JsonError::NonFiniteNumber, "non-finite"),
        ];
        for (error, expected_substring) in cases {
            let rendered = error.to_string();
            assert!(
                rendered.contains(expected_substring),
                "expected {rendered:?} to contain {expected_substring:?}"
            );
        }
    }
}
