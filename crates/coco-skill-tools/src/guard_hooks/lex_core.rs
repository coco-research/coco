//! Core types, bounds, ANSI-C decoder, and path/expansion helpers for guard hooks (stdlib only).
#![forbid(unsafe_code)]

use std::fmt;

/// Maximum accepted command length in bytes (128 KiB).
pub const MAX_COMMAND_BYTES: usize = 128 * 1024;

/// Maximum nesting depth for command/process/parameter substitutions and subshells.
pub const MAX_NESTING_DEPTH: usize = 8;

/// Maximum number of parsed command segments emitted per call.
pub const MAX_SEGMENTS: usize = 256;

/// Fail-closed error returned when a shell command cannot be safely parsed.
#[derive(Clone, Debug, Eq, PartialEq)]
pub enum ParseError {
    InputTooLarge { len: usize, max: usize },
    InvalidUtf8,
    ControlChar { code: u32, offset: usize },
    InvalidEscape { offset: usize },
    NestingTooDeep { max: usize },
    TooManySegments { max: usize },
    UnclosedQuote { kind: char },
    UnclosedSubstitution { opener: &'static str },
    UnclosedHeredoc { delimiter: String },
}

impl fmt::Display for ParseError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::InputTooLarge { len, max } => write!(f, "command length {len} exceeds {max}"),
            Self::InvalidUtf8 => f.write_str("command is not valid UTF-8"),
            Self::ControlChar { code, offset } => {
                write!(f, "control char U+{code:04X} at {offset}")
            }
            Self::InvalidEscape { offset } => write!(f, "invalid escape at byte {offset}"),
            Self::NestingTooDeep { max } => write!(f, "nesting depth exceeds {max}"),
            Self::TooManySegments { max } => write!(f, "segment count exceeds {max}"),
            Self::UnclosedQuote { kind } => write!(f, "unclosed quote '{kind}'"),
            Self::UnclosedSubstitution { opener } => write!(f, "unclosed '{opener}'"),
            Self::UnclosedHeredoc { delimiter } => write!(f, "unclosed heredoc '{delimiter}'"),
        }
    }
}

impl std::error::Error for ParseError {}

/// Single shell word token with raw text, decoded value, and expansion metadata.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct Token {
    pub raw: String,
    pub value: String,
    pub has_var_expansion: bool,
}

/// Redirection operator kind.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum RedirectKind {
    Input,
    Heredoc,
    HereString,
    Output,
    Append,
    Clobber,
    CombinedOutput,
}

/// Parsed shell redirection attached to a [`RawSegment`].
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct Redirection {
    pub kind: RedirectKind,
    pub fd: Option<u32>,
    pub target: String,
    pub has_unresolved_var: bool,
}

/// Single lexed shell segment before keyword or wrapper unwrapping.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct RawSegment {
    pub tokens: Vec<Token>,
    pub redirections: Vec<Redirection>,
    pub pipe_out: bool,
}

/// Output of lexing one shell command line.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct LexedCommand {
    pub segments: Vec<RawSegment>,
    pub nested_commands: Vec<String>,
}

/// Validate command byte length, UTF-8, and reject NUL or disallowed control characters.
pub fn validate_command_bytes(raw: &[u8]) -> Result<&str, ParseError> {
    if raw.len() > MAX_COMMAND_BYTES {
        return Err(ParseError::InputTooLarge {
            len: raw.len(),
            max: MAX_COMMAND_BYTES,
        });
    }
    let text = std::str::from_utf8(raw).map_err(|_| ParseError::InvalidUtf8)?;
    for (offset, ch) in text.char_indices() {
        let code = ch as u32;
        if matches!(code, 0x00..=0x08 | 0x0B..=0x0C | 0x0E..=0x1F | 0x7F..=0x9F) {
            return Err(ParseError::ControlChar { code, offset });
        }
    }
    Ok(text)
}

/// Return true if ASCII byte `b` can begin a shell variable or substitution after `$`.
pub fn is_var_start(b: u8) -> bool {
    b.is_ascii_alphanumeric()
        || matches!(
            b,
            b'_' | b'{' | b'(' | b'[' | b'@' | b'*' | b'#' | b'?' | b'-' | b'$' | b'!'
        )
}

/// Skip consecutive Unix `\` + `\n` line continuations starting at `idx`.
///
/// Does not treat `\` + `\r\n` as a line continuation (Unix shell semantics).
pub fn skip_line_continuations(bytes: &[u8], mut idx: usize) -> usize {
    while bytes.get(idx) == Some(&b'\\') && bytes.get(idx + 1) == Some(&b'\n') {
        idx += 2;
    }
    idx
}

/// Return true if `token` contains `$VAR`, `${...}`, `$(...)`, or backticks outside single quotes.
///
/// Honors `\` + `\n` line continuations before checking `$` while keeping `\` + `\r\n` as an
/// escaped `\r` followed by a literal newline (Unix shell semantics).
pub fn has_unresolved_var(token: &str) -> bool {
    let (bytes, mut idx, mut quote) = (token.as_bytes(), 0usize, 0u8);
    while idx < bytes.len() {
        let ch = bytes[idx];
        if quote == b'\'' || quote == b'c' {
            if quote == b'c' && ch == b'\\' {
                idx += 1;
            } else if ch == b'\'' {
                quote = 0;
            }
        } else if ch == b'\\' {
            idx += 1;
        } else if ch == b'"' {
            quote = if quote == b'"' { 0 } else { b'"' };
        } else if quote == 0 && ch == b'\'' {
            quote = b'\'';
        } else if ch == b'`' {
            return true;
        } else if ch == b'$' {
            let next_idx = skip_line_continuations(bytes, idx + 1);
            if quote == 0 && bytes.get(next_idx) == Some(&b'\'') {
                quote = b'c';
                idx = next_idx;
            } else if bytes.get(next_idx).is_some_and(|b| is_var_start(*b)) {
                return true;
            }
        }
        idx += 1;
    }
    false
}

/// Normalize a path for case-insensitive matching.
///
/// Collapses `.`, `..`, redundant separators, and backslashes, and applies Unicode lowercase
/// folding via `str::to_lowercase`. Full Unicode canonical normalization (NFD/NFC) and
/// filesystem-specific collation rules are outside stdlib scope.
pub fn normalize_path_for_match(path: &str) -> String {
    let is_abs = path.starts_with('/') || path.starts_with('\\');
    let mut parts: Vec<String> = Vec::new();
    for piece in path.split(['/', '\\']) {
        if piece.is_empty() || piece == "." {
            continue;
        }
        if piece == ".." {
            if parts.last().is_some_and(|last| last != "..") {
                parts.pop();
            } else if !is_abs {
                parts.push("..".to_owned());
            }
        } else {
            parts.push(piece.to_lowercase());
        }
    }
    if is_abs {
        format!("/{}", parts.join("/"))
    } else if parts.is_empty() {
        ".".to_owned()
    } else {
        parts.join("/")
    }
}

/// Decode an ANSI-C `$'...'` string body starting immediately after `$'`.
///
/// Returns `(decoded_utf8, index_after_closing_quote)`. Decodes escapes into raw bytes before
/// validating UTF-8; rejects NUL bytes, unknown escapes, octal values above `0xFF`, invalid
/// Unicode scalars, and invalid UTF-8 sequences with [`ParseError`].
pub fn decode_ansi_c(src: &str, start: usize) -> Result<(String, usize), ParseError> {
    let bytes = src.as_bytes();
    let mut pos = start;
    let mut out: Vec<u8> = Vec::new();

    while let Some(&b) = bytes.get(pos) {
        pos += 1;
        if b == b'\'' {
            let decoded = String::from_utf8(out).map_err(|_| ParseError::InvalidUtf8)?;
            return Ok((decoded, pos));
        }
        if b == 0 {
            return Err(ParseError::ControlChar {
                code: 0,
                offset: pos - 1,
            });
        }
        if b != b'\\' {
            out.push(b);
            continue;
        }
        let off = pos - 1;
        let &esc = bytes
            .get(pos)
            .ok_or(ParseError::UnclosedQuote { kind: '\'' })?;
        pos += 1;
        match esc {
            b'a' => out.push(0x07),
            b'b' => out.push(0x08),
            b'e' | b'E' => out.push(0x1b),
            b'f' => out.push(0x0c),
            b'n' => out.push(b'\n'),
            b'r' => out.push(b'\r'),
            b't' => out.push(b'\t'),
            b'v' => out.push(0x0b),
            b'\\' | b'\'' | b'"' | b'?' => out.push(esc),
            b'0'..=b'7' => {
                let mut val = u32::from(esc - b'0');
                for _ in 0..2 {
                    let Some(d) = bytes.get(pos).and_then(|c| (*c as char).to_digit(8)) else {
                        break;
                    };
                    val = val * 8 + d;
                    pos += 1;
                }
                if val == 0 {
                    return Err(ParseError::ControlChar {
                        code: 0,
                        offset: off,
                    });
                }
                if val > 0xFF {
                    return Err(ParseError::InvalidEscape { offset: off });
                }
                out.push(val as u8);
            }
            b'x' => out.push(decode_hex_seq(bytes, &mut pos, 2, off)? as u8),
            b'u' | b'U' => {
                let max = if esc == b'u' { 4 } else { 8 };
                let val = decode_hex_seq(bytes, &mut pos, max, off)?;
                let ch = char::from_u32(val).ok_or(ParseError::InvalidEscape { offset: off })?;
                let mut buf = [0u8; 4];
                out.extend_from_slice(ch.encode_utf8(&mut buf).as_bytes());
            }
            _ => return Err(ParseError::InvalidEscape { offset: off }),
        }
    }
    Err(ParseError::UnclosedQuote { kind: '\'' })
}

fn decode_hex_seq(
    bytes: &[u8],
    pos: &mut usize,
    max: usize,
    offset: usize,
) -> Result<u32, ParseError> {
    let (mut val, mut count) = (0u32, 0usize);
    while count < max {
        let Some(d) = bytes.get(*pos).and_then(|c| (*c as char).to_digit(16)) else {
            break;
        };
        val = val * 16 + d;
        *pos += 1;
        count += 1;
    }
    if count == 0 {
        return Err(ParseError::InvalidEscape { offset });
    }
    if val == 0 {
        return Err(ParseError::ControlChar { code: 0, offset });
    }
    Ok(val)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn validates_command_bytes_size_utf8_and_controls() {
        let huge = vec![b'a'; MAX_COMMAND_BYTES + 1];
        assert!(matches!(
            validate_command_bytes(&huge),
            Err(ParseError::InputTooLarge { len, max })
                if len == MAX_COMMAND_BYTES + 1 && max == MAX_COMMAND_BYTES
        ));
        assert_eq!(
            validate_command_bytes(&[0xff, 0xfe]),
            Err(ParseError::InvalidUtf8)
        );
        assert!(matches!(
            validate_command_bytes(b"echo ok\0rm"),
            Err(ParseError::ControlChar { code: 0, offset: 7 })
        ));
        assert!(matches!(
            validate_command_bytes(b"echo \x1b[31mhi"),
            Err(ParseError::ControlChar {
                code: 0x1b,
                offset: 5
            })
        ));
        assert_eq!(validate_command_bytes(b"a\tb\nc\r"), Ok("a\tb\nc\r"));
    }

    #[test]
    fn g6_detects_expansions_with_line_continuations_and_crlf() {
        for tok in [
            "$PWD",
            "${PWD}",
            "$HOME",
            "\"$PWD/x\"",
            "$(pwd)",
            "`pwd`",
            "'$PWD'$HOME",
            "$\\\nHOME/file",
            "\"$\\\nHOME/file\"",
            "\"\\\r\n$HOME\"",
        ] {
            assert!(has_unresolved_var(tok), "{tok}");
        }
        for tok in [
            "'$PWD'",
            "'${HOME}'",
            "'$(rm)'",
            "\\$PWD",
            "\"\\$PWD\"",
            "\\$\\\nHOME",
            "$'a\\n$HOME'",
            "echo $ ",
        ] {
            assert!(!has_unresolved_var(tok), "{tok}");
        }
    }

    #[test]
    fn g5_normalizes_paths_with_unicode_case_folding() {
        for (raw, want) in [
            (".ENV", ".env"),
            ("./INFRA//Sub\\Main.TF/", "infra/sub/main.tf"),
            ("./a/../.ENV", ".env"),
            ("../Secret/.ENV", "../secret/.env"),
            ("/ETC//Passwd/", "/etc/passwd"),
            ("///", "/"),
            ("./.", "."),
        ] {
            assert_eq!(normalize_path_for_match(raw), want, "{raw}");
        }
        assert_eq!(
            normalize_path_for_match("CAFÉ/Main.TF"),
            normalize_path_for_match("café/main.tf")
        );
    }

    #[test]
    fn finding4_decodes_ansi_c_bytes_and_rejects_bad_escapes() {
        assert_eq!(decode_ansi_c(".\\145nv'", 0), Ok((".env".to_owned(), 8)));
        assert_eq!(decode_ansi_c("\\xC3\\xA9'", 0), Ok(("é".to_owned(), 9)));
        assert_eq!(
            decode_ansi_c("\\u00e9\\U00000041'", 0),
            Ok(("éA".to_owned(), 17))
        );
        assert_eq!(
            decode_ansi_c("\\a\\b\\e\\E\\f\\n\\r\\t\\v\\\\\\'\\\"\\?'", 0),
            Ok(("\x07\x08\x1b\x1b\x0c\n\r\t\x0b\\'\"?".to_owned(), 27))
        );
        assert_eq!(
            decode_ansi_c("echo $'bad\\x00'", 7),
            Err(ParseError::ControlChar {
                code: 0,
                offset: 10
            })
        );
        assert_eq!(
            decode_ansi_c("echo $'\\0'", 7),
            Err(ParseError::ControlChar { code: 0, offset: 7 })
        );
        assert_eq!(
            decode_ansi_c("echo $'\\u0000'", 7),
            Err(ParseError::ControlChar { code: 0, offset: 7 })
        );
        assert_eq!(
            decode_ansi_c("echo $'\\400'", 7),
            Err(ParseError::InvalidEscape { offset: 7 })
        );
        assert_eq!(
            decode_ansi_c("echo $'\\q'", 7),
            Err(ParseError::InvalidEscape { offset: 7 })
        );
        assert_eq!(
            decode_ansi_c("echo $'\\x'", 7),
            Err(ParseError::InvalidEscape { offset: 7 })
        );
        assert_eq!(
            decode_ansi_c("echo $'\\uD800'", 7),
            Err(ParseError::InvalidEscape { offset: 7 })
        );
        assert_eq!(
            decode_ansi_c("echo $'\\xFF'", 7),
            Err(ParseError::InvalidUtf8)
        );
        assert_eq!(
            decode_ansi_c("a\0b'", 0),
            Err(ParseError::ControlChar { code: 0, offset: 1 })
        );
        assert!(has_unresolved_var("$[UID]"));
        assert_eq!(
            decode_ansi_c("echo $'unclosed", 7),
            Err(ParseError::UnclosedQuote { kind: '\'' })
        );
    }
}
