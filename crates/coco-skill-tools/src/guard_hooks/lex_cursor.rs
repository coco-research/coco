//! Low-level byte/UTF-8 cursor, depth guard, quote scanner, and parameter-expansion state
//! for `guard_hooks::lex` (stdlib only).
#![forbid(unsafe_code)]

use crate::guard_hooks::lex_core::{
    decode_ansi_c, skip_line_continuations, ParseError, MAX_NESTING_DEPTH,
};

/// Cursor and nesting state shared by `guard_hooks::lex_sub` and `guard_hooks::lex`.
pub struct Scanner<'a> {
    pub src: &'a str,
    pub bytes: &'a [u8],
    pub pos: usize,
    pub cur_depth: usize,
    pub nested: Vec<String>,
}

impl<'a> Scanner<'a> {
    /// Construct a new scanner starting at byte offset `0` and nesting `base_depth`.
    pub fn new(src: &'a str, base_depth: usize) -> Self {
        Self {
            src,
            bytes: src.as_bytes(),
            pos: 0,
            cur_depth: base_depth,
            nested: Vec::new(),
        }
    }

    /// Peek the current raw byte without advancing.
    pub fn peek(&self) -> Option<u8> {
        self.bytes.get(self.pos).copied()
    }

    /// Peek the next byte after skipping consecutive Unix `\` + `\n` continuations.
    pub fn peek_after_cont(&self) -> Option<u8> {
        let idx = skip_line_continuations(self.bytes, self.pos);
        self.bytes.get(idx).copied()
    }

    /// Advance past any consecutive Unix `\` + `\n` continuations.
    pub fn skip_line_conts(&mut self) {
        self.pos = skip_line_continuations(self.bytes, self.pos);
    }

    /// Consume `expected` if it immediately follows.
    pub fn eat(&mut self, expected: u8) -> bool {
        if self.peek() == Some(expected) {
            self.pos += 1;
            true
        } else {
            false
        }
    }

    /// Skip `\` + `\n` continuations and consume `expected` only if it matches.
    pub fn eat_after_cont(&mut self, expected: u8) -> bool {
        let idx = skip_line_continuations(self.bytes, self.pos);
        if self.bytes.get(idx) == Some(&expected) {
            self.pos = idx + 1;
            true
        } else {
            false
        }
    }

    /// Advance by one raw byte and return it.
    pub fn next_byte(&mut self) -> Option<u8> {
        let b = self.peek()?;
        self.pos += 1;
        Some(b)
    }

    /// Consume UTF-8 continuation bytes belonging to `b` starting at `start`.
    pub fn take_utf8(&mut self, start: usize, b: u8) -> Result<&'a str, ParseError> {
        while b >= 0x80 && self.peek().is_some_and(|c| c & 0xC0 == 0x80) {
            self.pos += 1;
        }
        self.src.get(start..self.pos).ok_or(ParseError::InvalidUtf8)
    }

    /// Advance by one complete UTF-8 character and return its slice.
    ///
    /// Returns `None` without panicking at EOF or if `pos` is not on a UTF-8 char boundary.
    pub fn next_utf8(&mut self) -> Option<&'a str> {
        let start = self.pos;
        let ch = self.src.get(start..)?.chars().next()?;
        self.pos += ch.len_utf8();
        Some(&self.src[start..self.pos])
    }

    /// Increment cumulative nesting depth and fail closed at or above [`MAX_NESTING_DEPTH`].
    pub fn enter_depth(&mut self) -> Result<(), ParseError> {
        if self.cur_depth >= MAX_NESTING_DEPTH {
            return Err(ParseError::NestingTooDeep {
                max: MAX_NESTING_DEPTH,
            });
        }
        self.cur_depth += 1;
        Ok(())
    }

    /// Run `f` with cumulative nesting depth incremented by 1, always restoring depth on exit.
    pub fn with_depth<T, F>(&mut self, f: F) -> Result<T, ParseError>
    where
        F: FnOnce(&mut Self) -> Result<T, ParseError>,
    {
        let original_depth = self.cur_depth;
        self.enter_depth()?;
        let res = f(self);
        self.cur_depth = original_depth;
        res
    }

    /// Scan a single-quoted string starting immediately after the opening `'`.
    pub fn scan_single_quote(&mut self) -> Result<&'a str, ParseError> {
        let start = self.pos;
        while let Some(b) = self.next_byte() {
            if b == b'\'' {
                return self
                    .src
                    .get(start..self.pos - 1)
                    .ok_or(ParseError::InvalidUtf8);
            }
        }
        Err(ParseError::UnclosedQuote { kind: '\'' })
    }

    /// Decode an ANSI-C `$'...'` string starting immediately after `$'`.
    pub fn scan_ansi_c(&mut self) -> Result<String, ParseError> {
        let (decoded, next_pos) = decode_ansi_c(self.src, self.pos)?;
        self.pos = next_pos;
        Ok(decoded)
    }
}

/// Tracks which segment of a Bash `${...}` expansion is being scanned so double-quoted
/// pattern-removal and pattern-substitution operands honor literal `'...'` quotes.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum ParamPart {
    Start,
    HashFirst,
    BangFirst,
    VarName,
    Pattern,
    SlashPattern { start: bool },
    Other,
}

impl ParamPart {
    /// Return whether single quotes remain active even inside a double-quoted `${...}`.
    pub fn single_quotes_active(self) -> bool {
        matches!(self, Self::Pattern | Self::SlashPattern { .. })
    }

    /// Record that a quoted, escaped, or substituted item appeared in the current operand.
    pub fn mark_item(&mut self) {
        if let Self::SlashPattern { start } = self {
            *start = false;
        }
    }

    /// Advance the parameter-expansion state on an ordinary byte `b`.
    pub fn advance(&mut self, bracket: &mut usize, b: u8) {
        if *bracket > 0 {
            if b == b'[' {
                *bracket += 1;
            } else if b == b']' {
                *bracket -= 1;
            }
            return;
        }
        *self = match (*self, b) {
            (Self::Start, b'#') => Self::HashFirst,
            (Self::Start, b'!') => Self::BangFirst,
            (Self::HashFirst, b'#' | b'%')
            | (Self::BangFirst, b'%')
            | (Self::VarName, b'#' | b'%')
            | (Self::HashFirst | Self::BangFirst | Self::VarName, b'^' | b',')
            | (Self::Pattern, _) => Self::Pattern,
            (Self::HashFirst | Self::BangFirst | Self::VarName, b'/') => {
                Self::SlashPattern { start: true }
            }
            (Self::Start, b'?' | b'$' | b'@' | b'*' | b'-')
            | (Self::BangFirst, b'#' | b'@' | b'*')
            | (
                Self::Start | Self::BangFirst | Self::VarName,
                b'0'..=b'9' | b'a'..=b'z' | b'A'..=b'Z' | b'_',
            ) => Self::VarName,
            (Self::VarName, b'[') => {
                *bracket = 1;
                Self::VarName
            }
            (Self::SlashPattern { start: true }, b'/') => Self::SlashPattern { start: false },
            (Self::SlashPattern { start: false }, b'/') => Self::Other,
            (Self::SlashPattern { .. }, _) => Self::SlashPattern { start: false },
            _ => Self::Other,
        };
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn walk_part(spec: &str) -> (ParamPart, usize) {
        let (mut part, mut bracket) = (ParamPart::Start, 0usize);
        for b in spec.bytes() {
            part.advance(&mut bracket, b);
        }
        (part, bracket)
    }

    #[test]
    fn cursor_skips_continuations_and_handles_bad_utf8_depth_and_huge_quotes() {
        let mut sc = Scanner::new("\\\n\\\n>rest", 0);
        assert_eq!(sc.peek_after_cont(), Some(b'>'));
        assert!(sc.eat_after_cont(b'>'));
        assert_eq!(&sc.src[sc.pos..], "rest");
        assert!(!sc.eat_after_cont(b'x'));
        sc.skip_line_conts();
        assert_eq!(sc.peek(), Some(b'r'));
        assert!(sc.eat(b'r'));

        let mut utf = Scanner::new("é", 0);
        assert_eq!(utf.next_byte(), Some(0xC3));
        assert_eq!(utf.next_utf8(), None);
        assert_eq!(utf.take_utf8(0, 0xC3), Ok("é"));

        let mut bad_utf = Scanner::new("€", 0);
        assert_eq!(bad_utf.next_byte(), Some(0xE2));
        assert_eq!(bad_utf.next_byte(), Some(0x82));
        assert_eq!(bad_utf.take_utf8(1, 0x82), Err(ParseError::InvalidUtf8));

        let mut mid_sq = Scanner::new("é'", 0);
        assert_eq!(mid_sq.next_byte(), Some(0xC3));
        assert_eq!(mid_sq.scan_single_quote(), Err(ParseError::InvalidUtf8));

        let mut ansi = Scanner::new(".\\145nv'", 0);
        assert_eq!(ansi.scan_ansi_c().unwrap(), ".env");
        let mut bad_ansi = Scanner::new("\\x00'", 0);
        assert!(bad_ansi.scan_ansi_c().is_err());

        let mut depth_sc = Scanner::new("", 0);
        let res: Result<(), ParseError> = depth_sc.with_depth(|inner| {
            assert_eq!(inner.cur_depth, 1);
            Err(ParseError::InvalidUtf8)
        });
        assert_eq!(res, Err(ParseError::InvalidUtf8));
        assert_eq!(depth_sc.cur_depth, 0);

        let mut max_sc = Scanner::new("", usize::MAX);
        assert_eq!(
            max_sc.enter_depth(),
            Err(ParseError::NestingTooDeep {
                max: MAX_NESTING_DEPTH
            })
        );
        assert_eq!(max_sc.cur_depth, usize::MAX);

        let huge_body = "a".repeat(200_000);
        let huge = format!("{huge_body}'tail");
        let mut huge_sc = Scanner::new(&huge, 0);
        assert_eq!(huge_sc.scan_single_quote().unwrap(), huge_body.as_str());
        assert_eq!(&huge_sc.src[huge_sc.pos..], "tail");
        assert_eq!(
            Scanner::new("unterminated", 0).scan_single_quote(),
            Err(ParseError::UnclosedQuote { kind: '\'' })
        );
    }

    #[test]
    fn param_part_tracks_pattern_slash_array_and_prefix_states() {
        assert_eq!(walk_part("#var"), (ParamPart::Other, 0));
        assert_eq!(walk_part("#-/tmp"), (ParamPart::Other, 0));
        assert_eq!(walk_part("!var"), (ParamPart::VarName, 0));
        assert_eq!(walk_part("!ref#"), (ParamPart::Pattern, 0));
        assert_eq!(walk_part("!#%"), (ParamPart::Pattern, 0));
        assert_eq!(walk_part("!-/tmp"), (ParamPart::Other, 0));
        assert_eq!(walk_part("!%"), (ParamPart::Pattern, 0));
        assert_eq!(
            walk_part("!/"),
            (ParamPart::SlashPattern { start: true }, 0)
        );
        assert_eq!(walk_part("##"), (ParamPart::Pattern, 0));
        assert_eq!(walk_part("#%"), (ParamPart::Pattern, 0));
        assert_eq!(
            walk_part("#/"),
            (ParamPart::SlashPattern { start: true }, 0)
        );
        assert_eq!(walk_part("var[0]"), (ParamPart::VarName, 0));
        assert_eq!(walk_part("var[a[0]]#"), (ParamPart::Pattern, 0));
        assert_eq!(walk_part("var[a#b]"), (ParamPart::VarName, 0));
        assert_eq!(walk_part("var#"), (ParamPart::Pattern, 0));
        assert_eq!(walk_part("var##"), (ParamPart::Pattern, 0));
        assert_eq!(walk_part("var%"), (ParamPart::Pattern, 0));
        assert_eq!(walk_part("var%%"), (ParamPart::Pattern, 0));
        assert_eq!(walk_part("var^^"), (ParamPart::Pattern, 0));
        assert_eq!(walk_part("var,"), (ParamPart::Pattern, 0));
        assert!(walk_part("var#").0.single_quotes_active());
        assert!(!walk_part("var:-").0.single_quotes_active());
        assert_eq!(walk_part("var:-"), (ParamPart::Other, 0));
        assert_eq!(
            walk_part("var/"),
            (ParamPart::SlashPattern { start: true }, 0)
        );
        assert_eq!(
            walk_part("var//"),
            (ParamPart::SlashPattern { start: false }, 0)
        );
        assert_eq!(walk_part("var/x/"), (ParamPart::Other, 0));
        assert_eq!(walk_part("var///"), (ParamPart::Other, 0));

        let (mut p, mut b) = walk_part("var/");
        p.mark_item();
        assert_eq!(p, ParamPart::SlashPattern { start: false });
        p.advance(&mut b, b'/');
        assert_eq!(p, ParamPart::Other);
    }
}
