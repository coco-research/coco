//! Pure word, assignment, redirection, array-paren, and heredoc-body helpers shared by
//! `guard_hooks::lex_sub` and `guard_hooks::lex` (stdlib only).
#![forbid(unsafe_code)]

use crate::guard_hooks::lex_cmd::{
    has_odd_trailing_backslashes, matches_heredoc_delimiter, CmdTracker, PendingHeredoc,
};
use crate::guard_hooks::lex_core::ParseError;
use crate::guard_hooks::lex_cursor::Scanner;

/// Tracks whether the next word inside a simple command is a redirection target.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Redir {
    None,
    NeedTarget,
    InTarget,
}

/// Tracks whether the current word can keep assignment position, start `NAME=(`, or act as a
/// redirection fd prefix (`2>` or `{fd}>`).
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum WordAssign {
    Empty,
    Name,
    NameDone,
    Digits,
    BraceStart,
    BraceName,
    BraceFd,
    Plus,
    EqFresh,
    Eq,
    NotAssign,
}

impl WordAssign {
    /// Return whether the current word has already reached an assignment `=`.
    pub fn is_assign(self) -> bool {
        matches!(self, Self::EqFresh | Self::Eq)
    }

    /// Return whether the current word can precede a redirection without leaving assignment
    /// position (an fd number, `{fd}`, or an assignment word).
    pub fn keeps_assign_before_redir(self) -> bool {
        matches!(
            self,
            Self::Digits | Self::BraceFd | Self::EqFresh | Self::Eq
        )
    }

    /// Record a non-plain byte (for example a quote or expansion) inside the current word.
    pub fn mark_other(&mut self) {
        *self = if self.is_assign() {
            Self::Eq
        } else {
            Self::NotAssign
        };
    }

    /// Advance the word-assignment state with one ordinary byte.
    pub fn push_byte(&mut self, b: u8) {
        *self = match (*self, b) {
            (Self::Empty, b'a'..=b'z' | b'A'..=b'Z' | b'_') => Self::Name,
            (Self::Empty, b'0'..=b'9') => Self::Digits,
            (Self::Empty, b'{') => Self::BraceStart,
            (Self::Name, b'a'..=b'z' | b'A'..=b'Z' | b'0'..=b'9' | b'_') => Self::Name,
            (Self::Digits, b'0'..=b'9') => Self::Digits,
            (Self::BraceStart, b'a'..=b'z' | b'A'..=b'Z' | b'_') => Self::BraceName,
            (Self::BraceName, b'a'..=b'z' | b'A'..=b'Z' | b'0'..=b'9' | b'_') => Self::BraceName,
            (Self::BraceName, b'}') => Self::BraceFd,
            (Self::Name | Self::NameDone, b'+') => Self::Plus,
            (Self::Name | Self::NameDone | Self::Plus, b'=') => Self::EqFresh,
            (Self::EqFresh | Self::Eq, _) => Self::Eq,
            _ => Self::NotAssign,
        };
    }
}

/// Return whether `rest` (starting immediately after `[`) closes a balanced subscript followed by
/// `=` or `+=` before any unquoted newline or `;`.
pub fn has_array_assign_close(rest: &[u8]) -> bool {
    let (mut depth, mut idx) = (1usize, 0usize);
    let mut quote = 0u8;
    while idx < rest.len() {
        let b = rest[idx];
        if quote == b'\'' {
            if b == b'\'' {
                quote = 0;
            }
            idx += 1;
            continue;
        }
        if quote == b'"' {
            if b == b'\\' {
                idx = idx.saturating_add(2);
            } else {
                if b == b'"' {
                    quote = 0;
                }
                idx += 1;
            }
            continue;
        }
        match b {
            b'\\' => idx = idx.saturating_add(2),
            b'\'' | b'"' => {
                quote = b;
                idx += 1;
            }
            b'\n' | b';' => return false,
            b'[' => {
                depth += 1;
                idx += 1;
            }
            b']' => {
                depth -= 1;
                idx += 1;
                if depth == 0 {
                    return rest.get(idx) == Some(&b'=')
                        || (rest.get(idx) == Some(&b'+') && rest.get(idx + 1) == Some(&b'='));
                }
            }
            _ => idx += 1,
        }
    }
    false
}

/// Tracks command position, prefix assignments, redirection targets, array subscripts, and
/// `NAME=( ... )` nesting inside `$(...)`, `<(...)`, and `>(...)`.
pub struct SubWordState {
    pub pdepth: usize,
    pub ws: bool,
    pub assign_pos: bool,
    pub pending_redir: Redir,
    pub word_assign: WordAssign,
    pub subscript_depth: usize,
    pub subscript_parens: usize,
    pub array_parens: Vec<(usize, bool, bool)>,
    pub st: CmdTracker,
}

impl Default for SubWordState {
    fn default() -> Self {
        Self::new()
    }
}

impl SubWordState {
    /// Create a fresh substitution-body word state positioned at command start.
    pub fn new() -> Self {
        Self {
            pdepth: 1,
            ws: true,
            assign_pos: true,
            pending_redir: Redir::None,
            word_assign: WordAssign::Empty,
            subscript_depth: 0,
            subscript_parens: 0,
            array_parens: Vec::new(),
            st: CmdTracker::new(),
        }
    }

    /// Return whether the current parenthesis depth is an open `NAME=( ... )` array literal.
    pub fn in_array(&self) -> bool {
        self.array_parens
            .last()
            .is_some_and(|&(d, _, _)| d == self.pdepth)
    }

    /// Return whether `[` at the current position opens an array assignment subscript.
    pub fn can_open_subscript(&self, rest: &[u8]) -> bool {
        self.subscript_depth > 0
            || (self.in_array() && self.ws && has_array_assign_close(rest))
            || (!self.in_array()
                && !self.ws
                && self.assign_pos
                && self.pending_redir == Redir::None
                && self.word_assign == WordAssign::Name
                && has_array_assign_close(rest))
    }

    /// Enter one level of array subscript `[...]`.
    pub fn open_subscript(&mut self) {
        self.subscript_depth += 1;
        self.st.plain = false;
        self.ws = false;
    }

    /// Leave one level of array subscript `[...]`, rejecting unclosed `(` inside the subscript.
    pub fn close_subscript(&mut self) -> Result<(), ParseError> {
        if self.subscript_depth == 0 {
            self.push_ordinary(b']');
            return Ok(());
        }
        self.subscript_depth -= 1;
        self.st.plain = false;
        self.ws = false;
        if self.subscript_depth == 0 {
            if self.subscript_parens > 0 {
                return Err(ParseError::UnclosedSubstitution { opener: "(" });
            }
            if !self.in_array() {
                self.word_assign = WordAssign::NameDone;
            }
        }
        Ok(())
    }

    /// Mark the current word as non-plain without altering assignment tracking.
    pub fn mark_plain_false(&mut self) {
        self.st.plain = false;
        self.ws = false;
    }

    /// Mark the current word as containing a non-plain construct (quote, escape, or expansion).
    pub fn mark_word_other(&mut self) {
        self.st.plain = false;
        if self.subscript_depth == 0 {
            self.word_assign.mark_other();
        }
        if self.pending_redir == Redir::NeedTarget {
            self.pending_redir = Redir::InTarget;
        }
        self.ws = false;
    }

    /// Record one ordinary unquoted byte in the current word.
    pub fn push_ordinary(&mut self, b: u8) {
        self.st.push_byte(b);
        if self.subscript_depth == 0 {
            self.word_assign.push_byte(b);
        }
        if self.pending_redir == Redir::NeedTarget {
            self.pending_redir = Redir::InTarget;
        }
        self.ws = false;
    }

    /// Consume `<` operators after the leading `<`, returning `Some(strip_tabs)` for heredocs.
    pub fn consume_lt(&mut self, sc: &mut Scanner<'_>) -> Result<Option<bool>, ParseError> {
        if sc.eat_after_cont(b'<') {
            if sc.eat_after_cont(b'<') {
                self.on_redir(b'<', Redir::NeedTarget, true)?;
                Ok(None)
            } else {
                Ok(Some(sc.eat_after_cont(b'-')))
            }
        } else {
            if !sc.eat_after_cont(b'&') {
                let _ = sc.eat_after_cont(b'>');
            }
            self.on_redir(b'<', Redir::NeedTarget, true)?;
            Ok(None)
        }
    }

    /// Consume `>` redirection suffixes after the leading `>` and update redirection state.
    pub fn consume_gt(&mut self, sc: &mut Scanner<'_>) -> Result<(), ParseError> {
        if !sc.eat_after_cont(b'&') && !sc.eat_after_cont(b'|') {
            let _ = sc.eat_after_cont(b'>');
        }
        self.on_redir(b'>', Redir::NeedTarget, true)
    }

    /// Flush the current word on a redirection operator (`<` or `>`).
    pub fn on_redir(
        &mut self,
        b: u8,
        next_redir: Redir,
        clear_cmd: bool,
    ) -> Result<(), ParseError> {
        let had_word = self.st.has_word();
        let keep = self.st.check_case()?;
        if keep {
            self.st.cmd_pos = true;
            self.assign_pos = true;
        } else {
            if self.pending_redir == Redir::None
                && had_word
                && !self.word_assign.keeps_assign_before_redir()
            {
                self.assign_pos = false;
            }
            if clear_cmd || (had_word && b == b'<') {
                self.st.cmd_pos = false;
            }
        }
        self.word_assign = WordAssign::Empty;
        self.ws = true;
        self.pending_redir = next_redir;
        Ok(())
    }

    /// Flush the current word on unquoted horizontal whitespace.
    pub fn on_space(&mut self) -> Result<(), ParseError> {
        let had_word = self.st.has_word();
        let keep = self.st.check_case()?;
        if keep {
            self.st.cmd_pos = true;
            self.assign_pos = true;
        } else if had_word {
            if self.pending_redir == Redir::InTarget {
                self.pending_redir = Redir::None;
            } else if !self.word_assign.is_assign() {
                self.assign_pos = false;
            }
            self.st.cmd_pos = false;
        }
        self.word_assign = WordAssign::Empty;
        self.ws = true;
        Ok(())
    }

    /// Flush the current word on a command separator (`;`, `|`, `&`, or newline).
    pub fn on_sep(&mut self, newline: bool) -> Result<(), ParseError> {
        let _ = self.st.check_case()?;
        self.word_assign = WordAssign::Empty;
        self.ws = true;
        self.st.cmd_pos = true;
        self.assign_pos = true;
        self.pending_redir = Redir::None;
        if newline {
            self.subscript_depth = 0;
            self.subscript_parens = 0;
        }
        self.st.reset_follow();
        Ok(())
    }

    /// Validate that `((` is allowed at the current position and return whether a keyword preceded it.
    pub fn prepare_double_paren(&mut self) -> Result<bool, ParseError> {
        let keep = if self.st.has_word() {
            self.st.check_case()?
        } else {
            false
        };
        if !self.ws && !keep {
            return Err(ParseError::UnclosedSubstitution { opener: "((" });
        }
        Ok(keep)
    }

    /// Update command and assignment state immediately after closing `(( ... ))`.
    pub fn after_arith(&mut self, keep: bool) -> Result<(), ParseError> {
        if keep {
            self.st.cmd_pos = true;
        }
        self.st.plain = false;
        self.st.cmd_pos = self.st.check_case()? || self.st.cmd_pos;
        self.ws = true;
        self.assign_pos = false;
        self.pending_redir = Redir::None;
        self.word_assign = WordAssign::Empty;
        Ok(())
    }

    /// Open a single `(` as either an array literal (`NAME=(`) or a nested subshell.
    pub fn open_single_paren(&mut self, sc: &mut Scanner<'_>) -> Result<(), ParseError> {
        if !self.ws && self.word_assign == WordAssign::EqFresh {
            let _ = self.st.check_case()?;
            self.array_parens
                .push((self.pdepth + 1, self.assign_pos, self.st.cmd_pos));
            self.pdepth += 1;
            sc.enter_depth()?;
            self.st.cmd_pos = false;
            self.assign_pos = false;
        } else {
            if self.st.has_word() {
                let _ = self.st.check_case()?;
            }
            self.pdepth += 1;
            sc.enter_depth()?;
            self.st.cmd_pos = true;
            self.assign_pos = true;
        }
        self.ws = true;
        self.pending_redir = Redir::None;
        self.word_assign = WordAssign::Empty;
        self.st.reset_follow();
        Ok(())
    }

    /// Handle `)`. Returns `Ok(true)` when the outer substitution paren closes (`pdepth == 0`).
    pub fn on_close_paren(&mut self, sc: &mut Scanner<'_>) -> Result<bool, ParseError> {
        if self.subscript_parens > 0 {
            sc.cur_depth -= 1;
            self.subscript_parens -= 1;
            self.ws = false;
            return Ok(false);
        }
        self.st.check_case()?;
        if let Some((_, prev_assign, prev_cmd)) =
            self.in_array().then(|| self.array_parens.pop()).flatten()
        {
            self.pdepth -= 1;
            sc.cur_depth -= 1;
            self.ws = false;
            self.assign_pos = prev_assign;
            self.st.cmd_pos = prev_cmd;
            self.pending_redir = Redir::None;
            self.subscript_depth = 0;
            self.st.plain = false;
            self.word_assign = if prev_assign {
                WordAssign::Eq
            } else {
                WordAssign::NotAssign
            };
            return Ok(false);
        }
        self.word_assign = WordAssign::Empty;
        self.pdepth -= 1;
        if self.pdepth == 0 {
            return Ok(true);
        }
        sc.cur_depth -= 1;
        self.ws = true;
        self.st.cmd_pos = true;
        self.assign_pos = true;
        self.pending_redir = Redir::None;
        self.subscript_depth = 0;
        self.st.reset_follow();
        Ok(false)
    }
}

impl<'a> Scanner<'a> {
    /// Consume one heredoc body starting at `self.pos`.
    ///
    /// Returns `Ok(Some(body))` for unquoted heredocs (with `\` + `\n` continuations joined and
    /// `<<-` leading tabs stripped after delimiter matching) and `Ok(None)` for quoted heredocs.
    pub fn extract_heredoc_body(
        &mut self,
        hd: &PendingHeredoc,
    ) -> Result<Option<String>, ParseError> {
        let mut body = String::new();
        let mut logical = String::new();
        let mut closed = false;
        while self.pos < self.bytes.len() {
            let start = self.pos;
            while self.peek().is_some_and(|c| c != b'\n') {
                self.pos += 1;
            }
            let Some(raw_line) = self.src.get(start..self.pos) else {
                return Err(ParseError::UnclosedHeredoc {
                    delimiter: hd.delimiter.clone(),
                });
            };
            let had_nl = self.eat(b'\n');
            if !hd.quoted {
                if had_nl && has_odd_trailing_backslashes(raw_line) {
                    logical.push_str(&raw_line[..raw_line.len() - 1]);
                    continue;
                }
                logical.push_str(raw_line);
                if matches_heredoc_delimiter(&logical, hd) {
                    closed = true;
                    break;
                }
                let candidate = if hd.strip_tabs {
                    logical.trim_start_matches('\t')
                } else {
                    logical.as_str()
                };
                body.push_str(candidate);
                if had_nl {
                    body.push('\n');
                }
                logical.clear();
            } else if matches_heredoc_delimiter(raw_line, hd) {
                closed = true;
                break;
            }
        }
        if !closed {
            return Err(ParseError::UnclosedHeredoc {
                delimiter: hd.delimiter.clone(),
            });
        }
        Ok((!hd.quoted).then_some(body))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn feed_word(word: &str) -> WordAssign {
        let mut wa = WordAssign::Empty;
        for b in word.bytes() {
            wa.push_byte(b);
        }
        wa
    }

    #[test]
    fn word_assign_and_array_close_cover_names_fds_and_boundaries() {
        assert_eq!(feed_word("a="), WordAssign::EqFresh);
        assert_eq!(feed_word("a+="), WordAssign::EqFresh);
        assert_eq!(feed_word("a=1"), WordAssign::Eq);
        assert!(feed_word("a=1").is_assign());
        assert_eq!(feed_word("2"), WordAssign::Digits);
        assert!(feed_word("2").keeps_assign_before_redir());
        assert_eq!(feed_word("{fd}"), WordAssign::BraceFd);
        assert!(feed_word("{fd}").keeps_assign_before_redir());
        assert_eq!(feed_word("echo"), WordAssign::Name);
        assert!(!feed_word("echo").keeps_assign_before_redir());
        assert_eq!(feed_word("1a="), WordAssign::NotAssign);

        let mut eq = WordAssign::EqFresh;
        eq.mark_other();
        assert_eq!(eq, WordAssign::Eq);
        let mut nm = WordAssign::Name;
        nm.mark_other();
        assert_eq!(nm, WordAssign::NotAssign);

        assert!(has_array_assign_close(b"1<<2]=x"));
        assert!(has_array_assign_close(b"1<<2]+=x"));
        assert!(has_array_assign_close(b"a[1<<2]]=x"));
        assert!(has_array_assign_close(b"']']=x"));
        assert!(has_array_assign_close(b"\"]\"]=x"));
        assert!(has_array_assign_close(b"\"\\\"]\"]=x"));
        assert!(!has_array_assign_close(b"1<<2\n]=x"));
        assert!(!has_array_assign_close(b"1<<2;]=x"));
        assert!(!has_array_assign_close(b" <<'END'"));
    }

    #[test]
    fn sub_word_state_tracks_assign_redir_array_and_subscripts() {
        let mut sc = Scanner::new("", 0);
        let mut st = SubWordState::new();
        st.close_subscript().unwrap();
        assert_eq!(st.subscript_depth, 0);
        assert_eq!(st.word_assign, WordAssign::NotAssign);
        st = SubWordState::new();
        for b in b"a=1" {
            st.push_ordinary(*b);
        }
        st.on_space().unwrap();
        assert!(st.assign_pos);
        assert!(!st.can_open_subscript(b"1<<2]=x"));
        st.push_ordinary(b'b');
        assert!(st.can_open_subscript(b"1<<2]=x"));
        st.open_subscript();
        st.subscript_parens = 1;
        assert_eq!(
            st.close_subscript(),
            Err(ParseError::UnclosedSubstitution { opener: "(" })
        );
        st.subscript_depth = 1;
        st.subscript_parens = 0;
        st.close_subscript().unwrap();
        assert_eq!(st.word_assign, WordAssign::NameDone);

        let mut arr = SubWordState::new();
        for b in b"b+=" {
            arr.push_ordinary(*b);
        }
        arr.open_single_paren(&mut sc).unwrap();
        assert!(arr.in_array() && arr.ws);
        assert!(arr.can_open_subscript(b"1<<2]=x"));
        assert!(!arr.on_close_paren(&mut sc).unwrap());
        assert!(!arr.ws && arr.assign_pos && arr.word_assign == WordAssign::Eq);

        let mut kw = SubWordState::new();
        kw.push_ordinary(b'!');
        assert!(kw.prepare_double_paren().unwrap());
        kw.after_arith(true).unwrap();
        assert!(!kw.assign_pos && kw.ws);

        let mut non_kw = SubWordState::new();
        for b in b"foo" {
            non_kw.push_ordinary(*b);
        }
        assert_eq!(
            non_kw.prepare_double_paren(),
            Err(ParseError::UnclosedSubstitution { opener: "((" })
        );

        let mut rd = SubWordState::new();
        rd.on_redir(b'>', Redir::NeedTarget, true).unwrap();
        rd.push_ordinary(b'2');
        assert_eq!(rd.pending_redir, Redir::InTarget);
        rd.on_space().unwrap();
        assert!(rd.assign_pos && rd.pending_redir == Redir::None);
        rd.on_sep(true).unwrap();
        assert!(rd.assign_pos && rd.st.cmd_pos);
    }

    #[test]
    fn extract_heredoc_body_handles_continuations_huge_input_bad_utf8_and_eof() {
        let plain = PendingHeredoc {
            delimiter: "EOF".to_owned(),
            strip_tabs: true,
            quoted: false,
        };
        let mut sc = Scanner::new("\thello\\\nworld\n\tE\\\nOF\nrest", 0);
        assert_eq!(
            sc.extract_heredoc_body(&plain).unwrap(),
            Some("helloworld\n".to_owned())
        );
        assert_eq!(&sc.src[sc.pos..], "rest");

        let huge_line = "x".repeat(150_000);
        let huge = format!("{huge_line}\nEOF\n");
        let mut huge_sc = Scanner::new(&huge, 0);
        assert_eq!(
            huge_sc.extract_heredoc_body(&plain).unwrap(),
            Some(format!("{huge_line}\n"))
        );

        let mut mid = Scanner::new("é\nEOF\n", 0);
        assert_eq!(mid.next_byte(), Some(0xC3));
        assert_eq!(
            mid.extract_heredoc_body(&plain),
            Err(ParseError::UnclosedHeredoc {
                delimiter: "EOF".to_owned()
            })
        );

        let quoted = PendingHeredoc {
            delimiter: "\tEND".to_owned(),
            strip_tabs: true,
            quoted: true,
        };
        let mut q_sc = Scanner::new("body\n\tEND\n", 0);
        assert_eq!(q_sc.extract_heredoc_body(&quoted).unwrap(), None);
        assert_eq!(q_sc.pos, q_sc.bytes.len());
    }
}
