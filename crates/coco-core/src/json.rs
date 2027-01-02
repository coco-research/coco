//! Strict bounded RFC 8259 JSON parser and writer (stdlib only).
#![forbid(unsafe_code)]

use std::collections::BTreeMap;
use std::fmt;

/// Max JSON bytes for hooks, counters, and stdin (`64 KiB`).
pub const MAX_HOOK_JSON_BYTES: usize = 65_536;
/// Max JSON bytes for CLI inputs and `--json` output (`1 MiB`).
pub const MAX_CLI_JSON_BYTES: usize = 1_048_576;
/// Max container nesting depth (`64`) for objects and arrays.
pub const MAX_JSON_DEPTH: usize = 64;

type R<T> = Result<T, JsonError>;

/// Lossless JSON number separating 64-bit integers from floats.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum JsonNumber {
    U64(u64),
    I64(i64),
    F64(f64),
}

impl JsonNumber {
    /// Return an exact `u64`, rejecting floats and negative numbers.
    pub fn as_u64(&self) -> Option<u64> {
        match self {
            Self::U64(n) => Some(*n),
            Self::I64(n) => u64::try_from(*n).ok(),
            Self::F64(_) => None,
        }
    }
}

/// Parsed RFC 8259 JSON value.
#[derive(Clone, Debug, PartialEq)]
pub enum JsonValue {
    Null,
    Bool(bool),
    Number(JsonNumber),
    String(String),
    Array(Vec<JsonValue>),
    Object(BTreeMap<String, JsonValue>),
}

impl JsonValue {
    pub fn as_object(&self) -> Option<&BTreeMap<String, JsonValue>> {
        if let Self::Object(m) = self {
            return Some(m);
        }
        None
    }
    pub fn as_str(&self) -> Option<&str> {
        if let Self::String(s) = self {
            return Some(s);
        }
        None
    }
    pub fn as_u64(&self) -> Option<u64> {
        if let Self::Number(n) = self {
            return n.as_u64();
        }
        None
    }
}

/// Errors from strict bounded JSON parsing and serialization.
#[derive(Clone, Debug, Eq, PartialEq)]
pub enum JsonError {
    InputTooLarge { len: usize, max: usize },
    MaxDepthExceeded { max: usize },
    UnexpectedEof,
    TrailingCharacters(usize),
    InvalidUtf8,
    Invalid(usize, &'static str),
    DuplicateKey(String),
}

impl fmt::Display for JsonError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::InputTooLarge { len, max } => write!(f, "too large: {len} > {max}"),
            Self::MaxDepthExceeded { max } => write!(f, "depth > {max}"),
            Self::UnexpectedEof => write!(f, "unexpected eof"),
            Self::TrailingCharacters(o) => write!(f, "trailing at {o}"),
            Self::InvalidUtf8 => write!(f, "invalid UTF-8"),
            Self::Invalid(o, m) => write!(f, "{m} at {o}"),
            Self::DuplicateKey(k) => write!(f, "duplicate key: {k}"),
        }
    }
}

impl std::error::Error for JsonError {}

/// Escape a string for safe embedding inside RFC 8259 double quotes.
pub fn escape_json_string(s: &str) -> String {
    let mut o = String::with_capacity(s.len());
    for c in s.chars() {
        let e = match c {
            '"' => "\\\"",
            '\\' => "\\\\",
            '\u{08}' => "\\b",
            '\u{0C}' => "\\f",
            '\n' => "\\n",
            '\r' => "\\r",
            '\t' => "\\t",
            _ => "",
        };
        if !e.is_empty() {
            o.push_str(e);
        } else if (c as u32) <= 0x1F {
            o.push_str(&format!("\\u00{:02x}", c as u32));
        } else {
            o.push(c);
        }
    }
    o
}

/// Parse bounded UTF-8 JSON bytes into a [`JsonValue`].
pub fn parse_json_bytes(input: &[u8], max: usize) -> R<JsonValue> {
    if input.len() > max {
        return Err(JsonError::InputTooLarge {
            len: input.len(),
            max,
        });
    }
    let s = std::str::from_utf8(input).map_err(|_| JsonError::InvalidUtf8)?;
    let mut p = P(s, s.as_bytes(), 0, 0);
    p.ws();
    let v = p.val()?;
    p.ws();
    if p.2 != p.1.len() {
        return Err(JsonError::TrailingCharacters(p.2));
    }
    Ok(v)
}

/// Parse a bounded JSON string slice into a [`JsonValue`].
pub fn parse_json_str(input: &str, max: usize) -> R<JsonValue> {
    parse_json_bytes(input.as_bytes(), max)
}

/// Serialize a [`JsonValue`] to compact canonical RFC 8259 JSON.
pub fn stringify_json(v: &JsonValue) -> R<String> {
    let q = |s: &str| format!("\"{}\"", escape_json_string(s));
    let j = |ps: R<Vec<String>>, l, r| Ok(format!("{l}{}{r}", ps?.join(",")));
    match v {
        JsonValue::Null => Ok("null".into()),
        JsonValue::Bool(b) => Ok(if *b { "true" } else { "false" }.into()),
        JsonValue::Number(JsonNumber::U64(n)) => Ok(n.to_string()),
        JsonValue::Number(JsonNumber::I64(n)) => Ok(n.to_string()),
        JsonValue::Number(JsonNumber::F64(f)) if f.is_finite() => Ok(f.to_string()),
        JsonValue::Number(JsonNumber::F64(_)) => Err(JsonError::Invalid(0, "non-finite")),
        JsonValue::String(s) => Ok(q(s)),
        JsonValue::Array(xs) => j(xs.iter().map(stringify_json).collect(), '[', ']'),
        JsonValue::Object(m) => {
            let f = |(k, x): (&String, &JsonValue)| Ok(format!("{}:{}", q(k), stringify_json(x)?));
            j(m.iter().map(f).collect(), '{', '}')
        }
    }
}

struct P<'a>(&'a str, &'a [u8], usize, usize);

impl<'a> P<'a> {
    fn ws(&mut self) {
        while matches!(self.1.get(self.2), Some(b' ' | b'\t' | b'\n' | b'\r')) {
            self.2 += 1;
        }
    }
    fn peek(&self) -> R<u8> {
        self.1.get(self.2).copied().ok_or(JsonError::UnexpectedEof)
    }
    fn eat(&mut self, lit: &[u8]) -> R<()> {
        if self.1.get(self.2..self.2 + lit.len()) != Some(lit) {
            return Err(JsonError::Invalid(self.2, "bad literal"));
        }
        self.2 += lit.len();
        Ok(())
    }
    fn val(&mut self) -> R<JsonValue> {
        match self.peek()? {
            b'{' => self.cont(b'}', true),
            b'[' => self.cont(b']', false),
            b'"' => self.str_lit().map(JsonValue::String),
            b't' => self.eat(b"true").map(|()| JsonValue::Bool(true)),
            b'f' => self.eat(b"false").map(|()| JsonValue::Bool(false)),
            b'n' => self.eat(b"null").map(|()| JsonValue::Null),
            b'-' | b'0'..=b'9' => self.num().map(JsonValue::Number),
            _ => Err(JsonError::Invalid(self.2, "bad token")),
        }
    }
    fn cont(&mut self, close: u8, obj: bool) -> R<JsonValue> {
        self.3 += 1;
        let max = MAX_JSON_DEPTH;
        if self.3 > max {
            return Err(JsonError::MaxDepthExceeded { max });
        }
        self.2 += 1;
        self.ws();
        let (mut arr, mut map, mut comma) = (Vec::new(), BTreeMap::new(), false);
        while self.peek()? != close {
            if comma {
                self.eat(b",")?;
                self.ws();
            }
            if obj {
                if self.peek()? != b'"' {
                    return Err(JsonError::Invalid(self.2, "key"));
                }
                let k = self.str_lit()?;
                self.ws();
                self.eat(b":")?;
                self.ws();
                if map.insert(k.clone(), self.val()?).is_some() {
                    return Err(JsonError::DuplicateKey(k));
                }
            } else {
                arr.push(self.val()?);
            }
            comma = true;
            self.ws();
        }
        self.2 += 1;
        self.3 -= 1;
        Ok(if obj {
            JsonValue::Object(map)
        } else {
            JsonValue::Array(arr)
        })
    }
    fn str_lit(&mut self) -> R<String> {
        self.2 += 1;
        let (mut out, mut st) = (String::new(), self.2);
        while let Some(&c) = self.1.get(self.2) {
            match c {
                b'"' => {
                    out.push_str(&self.0[st..self.2]);
                    self.2 += 1;
                    return Ok(out);
                }
                0..=0x1F => return Err(JsonError::Invalid(self.2, "control char")),
                b'\\' => {
                    out.push_str(&self.0[st..self.2]);
                    out.push(self.esc()?);
                    st = self.2;
                }
                _ => self.2 += 1,
            }
        }
        Err(JsonError::UnexpectedEof)
    }
    fn h4(&mut self, bad: &JsonError) -> R<u16> {
        let s = self.0.get(self.2..self.2 + 4).filter(|x| x.is_ascii());
        self.2 += 4;
        let ok = s.filter(|x| x.bytes().all(|b| b.is_ascii_hexdigit()));
        ok.and_then(|x| u16::from_str_radix(x, 16).ok())
            .ok_or_else(|| bad.clone())
    }
    fn esc(&mut self) -> R<char> {
        let bad = JsonError::Invalid(self.2, "bad escape");
        self.2 += 1;
        let c = self.peek()?;
        self.2 += 1;
        match c {
            b'"' | b'\\' | b'/' => Ok(c as char),
            b'b' => Ok('\u{08}'),
            b'f' => Ok('\u{0C}'),
            b'n' => Ok('\n'),
            b'r' => Ok('\r'),
            b't' => Ok('\t'),
            b'u' => {
                let hi = self.h4(&bad)?;
                if !(0xD800..=0xDBFF).contains(&hi) {
                    return char::from_u32(hi.into()).ok_or(bad);
                }
                self.eat(b"\\u").map_err(|_| bad.clone())?;
                let lo = self.h4(&bad)?;
                if !(0xDC00..=0xDFFF).contains(&lo) {
                    return Err(bad);
                }
                let cp = 0x10000 + (u32::from(hi - 0xD800) << 10) + u32::from(lo - 0xDC00);
                char::from_u32(cp).ok_or(bad)
            }
            _ => Err(bad),
        }
    }
    fn num(&mut self) -> R<JsonNumber> {
        let (st, bad) = (self.2, JsonError::Invalid(self.2, "bad number"));
        let digs = |p: &mut Self, req: bool| -> R<()> {
            let s = p.2;
            while matches!(p.1.get(p.2), Some(b'0'..=b'9')) {
                p.2 += 1;
            }
            if req && p.2 == s {
                Err(bad.clone())
            } else {
                Ok(())
            }
        };
        self.2 += usize::from(self.1.get(self.2) == Some(&b'-'));
        match self.peek().map_err(|_| bad.clone())? {
            b'0' if !matches!(self.1.get(self.2 + 1), Some(b'0'..=b'9')) => self.2 += 1,
            b'1'..=b'9' => digs(self, true)?,
            _ => return Err(bad),
        }
        let mut flt = false;
        if self.1.get(self.2) == Some(&b'.') {
            (flt, self.2) = (true, self.2 + 1);
            digs(self, true)?;
        }
        if matches!(self.1.get(self.2), Some(b'e' | b'E')) {
            (flt, self.2) = (true, self.2 + 1);
            self.2 += usize::from(matches!(self.1.get(self.2), Some(b'+' | b'-')));
            digs(self, true)?;
        }
        let raw = &self.0[st..self.2];
        if !flt {
            if let Ok(n) = raw.parse() {
                return Ok(JsonNumber::U64(n));
            }
            if raw != "-0" {
                if let Ok(n) = raw.parse() {
                    return Ok(JsonNumber::I64(n));
                }
            }
        }
        raw.parse::<f64>()
            .ok()
            .filter(|f| f.is_finite())
            .map(JsonNumber::F64)
            .ok_or(bad)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn json_round_trip_bounds_and_escapes() {
        let p = |s: &str| parse_json_str(s, MAX_HOOK_JSON_BYTES);
        let q = |s: &str| p(s).unwrap().as_u64();
        let e = stringify_json(
            &p("{\"b\":[true,false,null,-42,1.5,0,\"\\uD83D\\uDE00\"],\"a\":\"ok\"}").unwrap(),
        )
        .unwrap();
        assert_eq!(
            e,
            "{\"a\":\"ok\",\"b\":[true,false,null,-42,1.5,0,\"\u{1F600}\"]}"
        );
        let mx = format!("{{\"n\":{}}}", u64::MAX);
        assert_eq!(
            p(&mx).unwrap().as_object().unwrap()["n"].as_u64(),
            Some(u64::MAX)
        );
        assert_eq!(stringify_json(&p(&mx).unwrap()).unwrap(), mx);
        let bad = "| |01|00|-01|+1|1.|1e|1e+|NaN|Infinity|-Infinity|{} x|1 2|{\"a\":|[1,]|{\"a\":1,}|{\"a\":1,\"a\":2}|\"\n\"|\"\\uD800\"|\"\\uDC00\"|\"\\x20\"";
        assert!(bad.split('|').all(|s| p(s).is_err()));
        assert!("18446744073709551616|1.0|1e2|-1|-0"
            .split('|')
            .all(|s| q(s).is_none()));
        assert_eq!(
            parse_json_bytes(&[b'"', 0xff, b'"'], 64),
            Err(JsonError::InvalidUtf8)
        );
        assert!(stringify_json(&JsonValue::Number(JsonNumber::F64(f64::NAN))).is_err());
        assert!(p(&format!("\"{}\"", "a".repeat(65_534))).is_ok());
        assert!(matches!(
            p(&format!("\"{}\"", "a".repeat(65_535))),
            Err(JsonError::InputTooLarge { .. })
        ));
        let rep = |n, l: &str, m: &str, r: &str| format!("{}{m}{}", l.repeat(n), r.repeat(n));
        let md = Err(JsonError::MaxDepthExceeded { max: 64 });
        assert!(p(&rep(64, "[", "", "]")).is_ok() && p(&rep(65, "[", "", "]")) == md);
        assert_eq!(p(&rep(65, "{\"a\":", "1", "}")), md);
        let mut s = String::from("\"\\");
        (0u8..=0x1F).for_each(|b| s.push(b as char));
        let esc = escape_json_string(&s);
        assert!(esc.starts_with("\\\"\\\\\\u0000") && esc.ends_with("\\u001f"));
        assert!(
            esc.contains("\\b")
                && esc.contains("\\f")
                && esc.bytes().all(|b| (0x20..=0x7E).contains(&b))
        );
        assert_eq!(p(&format!("\"{esc}\"")).unwrap().as_str(), Some(s.as_str()));
    }
}
