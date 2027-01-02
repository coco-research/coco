//! Bounded, fail-closed shell lexer built on `lex_core`, `lex_sub_state`, and `lex_sub` (stdlib only).
//! Known limit: bash 3.2 does not parse heredocs inside $(...) and ends at the first unbalanced ')' in heredoc text; this scanner follows bash 5 and zsh to avoid false blocks on commit messages containing '1)'.
#![forbid(unsafe_code)]

use crate::guard_hooks::lex_core::is_var_start;
pub use crate::guard_hooks::lex_core::{
    decode_ansi_c, has_unresolved_var, normalize_path_for_match, validate_command_bytes,
    LexedCommand, ParseError, RawSegment, RedirectKind, Redirection, Token, MAX_COMMAND_BYTES,
    MAX_NESTING_DEPTH, MAX_SEGMENTS,
};
use crate::guard_hooks::lex_sub::{PendingHeredoc, Scanner};
use crate::guard_hooks::lex_sub_state::{has_array_assign_close, WordAssign};

#[derive(Clone, Copy, Eq, PartialEq)]
enum RedirMode {
    File,
    GtAmp,
    LtAmp,
}

#[derive(Clone, Copy, Eq, PartialEq)]
enum GroupKind {
    Paren,
    Brace,
}

#[derive(Clone, Copy, Eq, PartialEq)]
enum CaseStage {
    Word,
    In,
    Pattern,
    Body,
}

#[derive(Clone, Copy, Eq, PartialEq)]
enum TopFollow {
    None,
    Time,
    FnName,
    CoprocOptName,
    LoopVar,
    LoopDo,
}

#[derive(Clone, Copy)]
struct CaseFrame {
    paren_depth: usize,
    stage: CaseStage,
}

struct PendingRedir {
    kind: RedirectKind,
    fd: Option<u32>,
    mode: RedirMode,
    strip_tabs: bool,
}

/// Lex raw command bytes into [`LexedCommand`] after validating size, UTF-8, and controls.
pub fn lex_command_bytes(raw: &[u8]) -> Result<LexedCommand, ParseError> {
    let text = validate_command_bytes(raw)?;
    lex_command_at(text, 0)
}

/// Lex a UTF-8 shell command line into [`LexedCommand`].
pub fn lex_command_line(command: &str) -> Result<LexedCommand, ParseError> {
    lex_command_bytes(command.as_bytes())
}

/// Lex a validated UTF-8 command starting at nesting `depth`.
pub fn lex_command_at(command: &str, depth: usize) -> Result<LexedCommand, ParseError> {
    if depth > MAX_NESTING_DEPTH {
        return Err(ParseError::NestingTooDeep {
            max: MAX_NESTING_DEPTH,
        });
    }
    Lexer::new(command, depth).lex_all()
}

struct Lexer<'a> {
    sc: Scanner<'a>,
    heredocs: Vec<PendingHeredoc>,
    segs: Vec<RawSegment>,
    toks: Vec<Token>,
    redirs: Vec<Redirection>,
    pending_redir: Option<PendingRedir>,
    group_stack: Vec<(GroupKind, usize)>,
    last_closed_group: Option<std::ops::Range<usize>>,
    paren_nest: usize,
    array_parens: Vec<(usize, bool, bool)>,
    subscript_depth: usize,
    subscript_parens: usize,
    array_ws: bool,
    case_stack: Vec<CaseFrame>,
    cmd_pos: bool,
    assign_pos: bool,
    follow: TopFollow,
    word_assign: WordAssign,
    val: String,
    raw_start: usize,
    active: bool,
    has_var: bool,
    had_quote: bool,
    all_digits: bool,
}

impl<'a> Lexer<'a> {
    fn new(src: &'a str, base_depth: usize) -> Self {
        Self {
            sc: Scanner::new(src, base_depth),
            heredocs: Vec::new(),
            segs: Vec::new(),
            toks: Vec::new(),
            redirs: Vec::new(),
            pending_redir: None,
            group_stack: Vec::new(),
            last_closed_group: None,
            paren_nest: 0,
            array_parens: Vec::new(),
            subscript_depth: 0,
            subscript_parens: 0,
            array_ws: false,
            case_stack: Vec::new(),
            cmd_pos: true,
            assign_pos: true,
            follow: TopFollow::None,
            word_assign: WordAssign::Empty,
            val: String::new(),
            raw_start: 0,
            active: false,
            has_var: false,
            had_quote: false,
            all_digits: true,
        }
    }

    fn in_array(&self) -> bool {
        self.array_parens
            .last()
            .is_some_and(|&(d, _, _)| d == self.paren_nest)
    }

    fn can_open_subscript(&self) -> bool {
        let rest = self.sc.bytes.get(self.sc.pos..).unwrap_or(&[]);
        self.subscript_depth > 0
            || (self.in_array() && self.array_ws && has_array_assign_close(rest))
            || (!self.in_array()
                && self.active
                && self.assign_pos
                && self.pending_redir.is_none()
                && self.word_assign == WordAssign::Name
                && has_array_assign_close(rest))
    }

    fn start_word(&mut self, offset: usize) {
        if !self.active {
            self.raw_start = offset;
            self.active = true;
            self.all_digits = true;
            self.had_quote = false;
            self.word_assign = WordAssign::Empty;
        }
    }

    fn mark_word_other(&mut self) {
        if self.subscript_depth == 0 {
            self.word_assign.mark_other();
        }
        self.array_ws = false;
    }

    fn push_str(&mut self, s: &str, var: bool, quoted: bool) {
        self.active = true;
        self.all_digits = false;
        self.has_var |= var;
        self.had_quote |= quoted;
        self.mark_word_other();
        self.val.push_str(s);
    }

    fn in_heredoc_delim(&self) -> bool {
        self.pending_redir
            .as_ref()
            .is_some_and(|r| r.kind == RedirectKind::Heredoc)
    }

    fn case_handles_rparen(&mut self) -> bool {
        if let Some(top) = self
            .case_stack
            .last_mut()
            .filter(|f| f.paren_depth == self.paren_nest && f.stage == CaseStage::Pattern)
        {
            top.stage = CaseStage::Body;
            return true;
        }
        false
    }

    fn case_to_pattern(&mut self) {
        if let Some(top) = self
            .case_stack
            .last_mut()
            .filter(|f| f.paren_depth == self.paren_nest && f.stage == CaseStage::Body)
        {
            top.stage = CaseStage::Pattern;
        }
    }

    fn finish_word_state(&mut self, value: &str, plain: bool) -> bool {
        if let Some(top) = self
            .case_stack
            .last_mut()
            .filter(|f| f.paren_depth == self.paren_nest)
        {
            match top.stage {
                CaseStage::Word => {
                    top.stage = CaseStage::In;
                    self.cmd_pos = false;
                    return true;
                }
                CaseStage::In => {
                    if plain && value == "in" {
                        top.stage = CaseStage::Pattern;
                        self.cmd_pos = true;
                    } else {
                        self.cmd_pos = false;
                    }
                    return true;
                }
                CaseStage::Pattern => {
                    if plain && value == "esac" && self.cmd_pos {
                        self.case_stack.pop();
                        self.cmd_pos = true;
                    } else {
                        self.cmd_pos = false;
                    }
                    return true;
                }
                CaseStage::Body => {}
            }
        }
        if plain
            && value == "}"
            && self.toks.is_empty()
            && self
                .group_stack
                .last()
                .is_some_and(|(k, _)| *k == GroupKind::Brace)
        {
            if let Some((_, start_seg)) = self.group_stack.pop() {
                self.last_closed_group =
                    (start_seg < self.segs.len()).then_some(start_seg..self.segs.len());
                self.cmd_pos = true;
                self.assign_pos = true;
                self.follow = TopFollow::None;
                return false;
            }
        }
        if self.cmd_pos {
            match self.follow {
                TopFollow::FnName => {
                    self.follow = TopFollow::None;
                    self.cmd_pos = true;
                    self.assign_pos = true;
                    return true;
                }
                TopFollow::LoopVar => {
                    self.follow = TopFollow::LoopDo;
                    self.cmd_pos = true;
                    self.assign_pos = true;
                    return true;
                }
                TopFollow::LoopDo => {
                    let is_do = plain && matches!(value, "do" | "{");
                    if is_do && value == "{" {
                        self.group_stack.push((GroupKind::Brace, self.segs.len()));
                    }
                    self.follow = TopFollow::None;
                    self.cmd_pos = is_do;
                    self.assign_pos = is_do;
                    return true;
                }
                TopFollow::CoprocOptName if !(plain && value == "case") => {
                    if plain && value == "{" {
                        self.group_stack.push((GroupKind::Brace, self.segs.len()));
                    }
                    self.follow = TopFollow::None;
                    self.cmd_pos = true;
                    self.assign_pos = true;
                    return true;
                }
                TopFollow::Time if plain && (value == "--" || value.starts_with('-')) => {
                    if value == "--" {
                        self.follow = TopFollow::None;
                    }
                    self.cmd_pos = true;
                    self.assign_pos = true;
                    return true;
                }
                _ => self.follow = TopFollow::None,
            }
        }
        if self.cmd_pos && plain {
            if value == "case" {
                self.case_stack.push(CaseFrame {
                    paren_depth: self.paren_nest,
                    stage: CaseStage::Word,
                });
            } else if value == "esac"
                && self
                    .case_stack
                    .last()
                    .is_some_and(|f| f.paren_depth == self.paren_nest)
            {
                self.case_stack.pop();
            } else if value == "{" {
                self.group_stack.push((GroupKind::Brace, self.segs.len()));
            }
            self.follow = match value {
                "time" => TopFollow::Time,
                "function" => TopFollow::FnName,
                "coproc" => TopFollow::CoprocOptName,
                "for" | "select" => TopFollow::LoopVar,
                _ => TopFollow::None,
            };
            self.cmd_pos = matches!(
                value,
                "if" | "then"
                    | "elif"
                    | "else"
                    | "do"
                    | "while"
                    | "until"
                    | "{"
                    | "!"
                    | "time"
                    | "function"
                    | "coproc"
                    | "for"
                    | "select"
            );
            if self.cmd_pos {
                self.assign_pos = true;
            }
        } else {
            self.follow = TopFollow::None;
            self.cmd_pos = false;
        }
        true
    }

    fn flush(&mut self, end: usize) -> Result<(), ParseError> {
        self.flush_inner(end, false)
    }

    fn flush_inner(&mut self, end: usize, is_redir_op: bool) -> Result<(), ParseError> {
        if !self.active {
            return Ok(());
        }
        let raw = self
            .sc
            .src
            .get(self.raw_start..end)
            .ok_or(ParseError::InvalidUtf8)?;
        let tok = Token {
            raw: raw.to_owned(),
            value: std::mem::take(&mut self.val),
            has_var_expansion: self.has_var,
        };
        let word_assign = self.word_assign;
        if let Some(pending) = self.pending_redir.take() {
            if pending.kind == RedirectKind::Heredoc {
                self.heredocs.push(PendingHeredoc {
                    delimiter: tok.value.clone(),
                    strip_tabs: pending.strip_tabs,
                    quoted: self.had_quote,
                });
            }
            let digits = tok.value.strip_suffix('-').unwrap_or(&tok.value);
            let is_fd = !tok.has_var_expansion
                && !tok.value.is_empty()
                && (tok.value == "-"
                    || (!digits.is_empty() && digits.bytes().all(|b| b.is_ascii_digit())));
            match pending.mode {
                RedirMode::GtAmp if is_fd => {}
                RedirMode::LtAmp if is_fd => {}
                RedirMode::LtAmp => {
                    return Err(ParseError::InvalidEscape {
                        offset: self.raw_start,
                    });
                }
                _ => self.redirs.push(Redirection {
                    kind: pending.kind,
                    fd: pending.fd,
                    target: tok.value,
                    has_unresolved_var: tok.has_var_expansion,
                }),
            }
        } else {
            let plain = !self.had_quote && !tok.has_var_expansion;
            let keep_assign = if is_redir_op {
                word_assign.keeps_assign_before_redir()
            } else {
                word_assign.is_assign()
            };
            if self.finish_word_state(&tok.value, plain) {
                if !self.cmd_pos && !keep_assign {
                    self.assign_pos = false;
                }
                self.toks.push(tok);
                self.last_closed_group = None;
            }
        }
        self.active = false;
        self.has_var = false;
        self.had_quote = false;
        self.all_digits = true;
        self.word_assign = WordAssign::Empty;
        Ok(())
    }

    fn emit_sep(&mut self, end: usize, pipe_out: bool) -> Result<(), ParseError> {
        self.flush(end)?;
        self.flush_pending_redir()?;
        if self.toks.is_empty() {
            if let Some(range) = self.last_closed_group.take() {
                let trailing = std::mem::take(&mut self.redirs);
                if let Some(segs) = self.segs.get_mut(range) {
                    for seg in segs {
                        if !trailing.is_empty() {
                            seg.redirections.extend(trailing.iter().cloned());
                        }
                        if pipe_out {
                            seg.pipe_out = true;
                        }
                    }
                }
                self.reset_cmd_boundary();
                return Ok(());
            }
            if self.redirs.is_empty() {
                self.reset_cmd_boundary();
                return Ok(());
            }
        }
        let seg = RawSegment {
            tokens: std::mem::take(&mut self.toks),
            redirections: std::mem::take(&mut self.redirs),
            pipe_out,
        };
        if self.segs.len() >= MAX_SEGMENTS {
            return Err(ParseError::TooManySegments { max: MAX_SEGMENTS });
        }
        self.segs.push(seg);
        self.last_closed_group = None;
        self.reset_cmd_boundary();
        Ok(())
    }

    fn reset_cmd_boundary(&mut self) {
        self.cmd_pos = true;
        self.assign_pos = true;
        self.follow = TopFollow::None;
        self.word_assign = WordAssign::Empty;
    }

    fn flush_pending_redir(&mut self) -> Result<(), ParseError> {
        let Some(pending) = self.pending_redir.take() else {
            return Ok(());
        };
        if pending.kind == RedirectKind::Heredoc {
            return Err(ParseError::UnclosedHeredoc {
                delimiter: String::new(),
            });
        }
        let opener = match (pending.mode, pending.kind) {
            (RedirMode::GtAmp, _) => ">&",
            (RedirMode::LtAmp, _) => "<&",
            (_, RedirectKind::Append) => ">>",
            (_, RedirectKind::Clobber) => ">|",
            (_, RedirectKind::CombinedOutput) => "&>",
            (_, RedirectKind::HereString) => "<<<",
            (_, RedirectKind::Output) => ">",
            _ => "<",
        };
        Err(ParseError::UnclosedSubstitution { opener })
    }

    fn lex_redirect(&mut self, ch: u8, start: usize) -> Result<(), ParseError> {
        if self.pending_redir.is_some() {
            self.flush_inner(start, true)?;
        }
        let had_word = self.active;
        let fd = (self.active && self.all_digits)
            .then(|| self.val.parse::<u32>().ok())
            .flatten();
        if fd.is_some() {
            self.val.clear();
            self.active = false;
            self.had_quote = false;
            self.word_assign = WordAssign::Empty;
        } else {
            self.flush_inner(start, true)?;
        }
        self.flush_pending_redir()?;
        let pending = if ch == b'>' {
            let (kind, mode) = if self.sc.eat_after_cont(b'>') {
                (RedirectKind::Append, RedirMode::File)
            } else if self.sc.eat_after_cont(b'|') {
                (RedirectKind::Clobber, RedirMode::File)
            } else if self.sc.eat_after_cont(b'&') {
                (RedirectKind::CombinedOutput, RedirMode::GtAmp)
            } else {
                (RedirectKind::Output, RedirMode::File)
            };
            PendingRedir {
                kind,
                fd,
                mode,
                strip_tabs: false,
            }
        } else if self.sc.eat_after_cont(b'<') {
            let (kind, strip_tabs) = if self.sc.eat_after_cont(b'<') {
                (RedirectKind::HereString, false)
            } else {
                (RedirectKind::Heredoc, self.sc.eat_after_cont(b'-'))
            };
            PendingRedir {
                kind,
                fd,
                mode: RedirMode::File,
                strip_tabs,
            }
        } else if self.sc.eat_after_cont(b'&') {
            PendingRedir {
                kind: RedirectKind::Input,
                fd,
                mode: RedirMode::LtAmp,
                strip_tabs: false,
            }
        } else if self.sc.eat_after_cont(b'>') {
            PendingRedir {
                kind: RedirectKind::Output,
                fd,
                mode: RedirMode::File,
                strip_tabs: false,
            }
        } else {
            PendingRedir {
                kind: RedirectKind::Input,
                fd,
                mode: RedirMode::File,
                strip_tabs: false,
            }
        };
        if pending.kind != RedirectKind::Heredoc || had_word {
            self.cmd_pos = false;
            self.follow = TopFollow::None;
        }
        self.pending_redir = Some(pending);
        Ok(())
    }

    fn try_top_arith(&mut self, start: usize) -> Result<bool, ParseError> {
        if !self.sc.eat_after_cont(b'(') {
            return Ok(false);
        }
        if self.pending_redir.is_some() {
            return Err(ParseError::UnclosedSubstitution { opener: "((" });
        }
        if self.active {
            self.flush(start)?;
        }
        if !self.cmd_pos {
            return Err(ParseError::UnclosedSubstitution { opener: "((" });
        }
        match self.sc.read_arith(true) {
            Ok(_) => {
                let raw = self
                    .sc
                    .src
                    .get(start..self.sc.pos)
                    .ok_or(ParseError::InvalidUtf8)?;
                self.toks.push(Token {
                    raw: raw.to_owned(),
                    value: raw.to_owned(),
                    has_var_expansion: true,
                });
                if self.follow == TopFollow::LoopVar {
                    self.follow = TopFollow::LoopDo;
                    self.cmd_pos = true;
                } else {
                    self.follow = TopFollow::None;
                }
                self.assign_pos = false;
                self.last_closed_group = None;
                Ok(true)
            }
            Err(ParseError::UnclosedSubstitution {
                opener: "$(( (write $( ( with a blank)",
            }) => Err(ParseError::UnclosedSubstitution { opener: "((" }),
            Err(err) => Err(err),
        }
    }

    fn enter_array_assign(&mut self) -> Result<bool, ParseError> {
        if !self.active || self.pending_redir.is_some() || self.word_assign != WordAssign::EqFresh {
            return Ok(false);
        }
        self.array_parens
            .push((self.paren_nest + 1, self.assign_pos, self.cmd_pos));
        self.paren_nest += 1;
        self.sc.enter_depth()?;
        self.val.push('(');
        self.all_digits = false;
        self.array_ws = true;
        self.assign_pos = false;
        self.cmd_pos = false;
        self.word_assign = WordAssign::Empty;
        self.follow = TopFollow::None;
        Ok(true)
    }

    fn lex_all(mut self) -> Result<LexedCommand, ParseError> {
        while let Some(b) = self.sc.next_byte() {
            let start = self.sc.pos - 1;
            match b {
                b' ' | b'\t' if self.subscript_depth > 0 || self.in_array() => {
                    self.all_digits = false;
                    self.array_ws = self.subscript_depth == 0;
                    self.val.push(b as char);
                }
                b' ' | b'\t' => self.flush(start)?,
                b'\n' if self.in_array() => {
                    self.all_digits = false;
                    self.subscript_depth = 0;
                    self.subscript_parens = 0;
                    self.array_ws = true;
                    self.val.push('\n');
                }
                b'\n' => {
                    self.subscript_depth = 0;
                    self.subscript_parens = 0;
                    self.emit_sep(start, false)?;
                    if !self.heredocs.is_empty() {
                        let queue = std::mem::take(&mut self.heredocs);
                        self.sc.consume_heredocs(queue, true)?;
                    }
                }
                b';' | b'|' | b'&' if self.subscript_depth > 0 => {
                    self.start_word(start);
                    self.all_digits = false;
                    self.array_ws = false;
                    self.val.push(b as char);
                }
                b';' | b'|' | b'&' if self.in_array() => {
                    return Err(ParseError::UnclosedSubstitution { opener: "=(" });
                }
                b';' => {
                    let is_case_end = if self.sc.eat_after_cont(b';') {
                        let _ = self.sc.eat_after_cont(b'&');
                        true
                    } else {
                        self.sc.eat_after_cont(b'&')
                    };
                    self.emit_sep(start, false)?;
                    if is_case_end {
                        self.case_to_pattern();
                    }
                }
                b'(' if self.subscript_depth > 0 => {
                    self.sc.enter_depth()?;
                    self.subscript_parens += 1;
                    self.all_digits = false;
                    self.array_ws = false;
                    self.val.push('(');
                }
                b'(' if self.in_array() => {
                    return Err(ParseError::UnclosedSubstitution { opener: "=(" });
                }
                b'(' => {
                    if !self.try_top_arith(start)? && !self.enter_array_assign()? {
                        self.emit_sep(start, false)?;
                        self.paren_nest += 1;
                        self.sc.enter_depth()?;
                        self.group_stack.push((GroupKind::Paren, self.segs.len()));
                    }
                }
                b')' if self.subscript_parens > 0 => {
                    self.sc.cur_depth -= 1;
                    self.subscript_parens -= 1;
                    self.all_digits = false;
                    self.array_ws = false;
                    self.val.push(')');
                }
                b')' if self.in_array() => {
                    if let Some((_, prev_assign, prev_cmd)) = self.array_parens.pop() {
                        self.paren_nest -= 1;
                        self.sc.cur_depth -= 1;
                        self.all_digits = false;
                        self.had_quote = true;
                        self.array_ws = false;
                        self.subscript_depth = 0;
                        self.assign_pos = prev_assign;
                        self.cmd_pos = prev_cmd;
                        self.word_assign = if prev_assign {
                            WordAssign::Eq
                        } else {
                            WordAssign::NotAssign
                        };
                        self.val.push(')');
                    }
                }
                b')' => {
                    self.flush(start)?;
                    if self.case_handles_rparen() {
                        self.emit_sep(start, false)?;
                    } else if self.paren_nest == 0 {
                        return Err(ParseError::UnclosedSubstitution { opener: ")" });
                    } else {
                        let Some((GroupKind::Paren, start_seg)) = self.group_stack.pop() else {
                            return Err(ParseError::UnclosedSubstitution { opener: "{" });
                        };
                        self.paren_nest -= 1;
                        self.sc.cur_depth -= 1;
                        self.emit_sep(start, false)?;
                        self.last_closed_group =
                            (start_seg < self.segs.len()).then_some(start_seg..self.segs.len());
                    }
                }
                b'#' if self.subscript_depth == 0
                    && (!self.active || (self.in_array() && self.array_ws)) =>
                {
                    while self.sc.peek().is_some_and(|c| c != b'\n') {
                        self.sc.pos += 1;
                    }
                }
                b'[' if self.can_open_subscript() => {
                    self.start_word(start);
                    self.subscript_depth += 1;
                    self.all_digits = false;
                    self.array_ws = false;
                    self.val.push('[');
                }
                b']' if self.subscript_depth > 0 => {
                    self.subscript_depth -= 1;
                    self.all_digits = false;
                    self.array_ws = false;
                    self.val.push(']');
                    if self.subscript_depth == 0 {
                        if self.subscript_parens > 0 {
                            return Err(ParseError::UnclosedSubstitution { opener: "(" });
                        }
                        if !self.in_array() {
                            self.word_assign = WordAssign::NameDone;
                        }
                    }
                }
                b'|' => {
                    let pipe_out = !self.sc.eat_after_cont(b'|');
                    if pipe_out {
                        let _ = self.sc.eat_after_cont(b'&');
                    }
                    self.emit_sep(start, pipe_out)?;
                }
                b'&' if self.sc.eat_after_cont(b'>') => {
                    let _ = self.sc.eat_after_cont(b'>');
                    self.flush_inner(start, true)?;
                    self.flush_pending_redir()?;
                    self.cmd_pos = false;
                    self.follow = TopFollow::None;
                    self.pending_redir = Some(PendingRedir {
                        kind: RedirectKind::CombinedOutput,
                        fd: None,
                        mode: RedirMode::File,
                        strip_tabs: false,
                    });
                }
                b'&' => {
                    let _ = self.sc.eat_after_cont(b'&');
                    self.emit_sep(start, false)?;
                }
                b'>' | b'<' if self.subscript_depth > 0 => {
                    self.start_word(start);
                    self.all_digits = false;
                    self.array_ws = false;
                    self.val.push(b as char);
                }
                b'>' | b'<' if self.in_array() => {
                    return Err(ParseError::UnclosedSubstitution { opener: "=(" });
                }
                b'>' | b'<' if self.sc.peek_after_cont() == Some(b'(') => {
                    self.start_word(start);
                    self.sc.skip_line_conts();
                    self.sc.pos += 1;
                    let s = self
                        .sc
                        .read_sub(if b == b'>' { ">(" } else { "<(" }, true)?;
                    self.push_str(&s, false, false);
                }
                b'>' | b'<' => self.lex_redirect(b, start)?,
                b'\'' => {
                    self.start_word(start);
                    let s = self.sc.scan_single_quote()?;
                    self.push_str(s, false, true);
                }
                b'"' => {
                    self.start_word(start);
                    let record = !self.in_heredoc_delim();
                    let (s, var) = self.sc.scan_double_quote(record)?;
                    self.push_str(&s, var && record, true);
                }
                b'$' => {
                    self.start_word(start);
                    let record = !self.in_heredoc_delim();
                    if let Some((text, var)) = self.sc.scan_dollar_compound(true, false, record)? {
                        self.push_str(&text, var && record, !var);
                    } else if record && self.sc.peek_after_cont().is_some_and(is_var_start) {
                        self.has_var = true;
                        self.all_digits = false;
                        self.mark_word_other();
                        self.val.push('$');
                    } else {
                        self.all_digits = false;
                        self.mark_word_other();
                        self.val.push('$');
                    }
                }
                b'`' => {
                    self.start_word(start);
                    let record = !self.in_heredoc_delim();
                    let s = self.sc.read_backtick(false, record)?;
                    self.push_str(&s, record, false);
                }
                b'\\' => {
                    if self.sc.eat(b'\n') {
                        continue;
                    }
                    self.start_word(start);
                    if let Some(esc) = self.sc.next_utf8() {
                        self.push_str(esc, false, true);
                    } else {
                        self.push_str("\\", false, true);
                    }
                }
                _ => {
                    self.start_word(start);
                    if !b.is_ascii_digit() {
                        self.all_digits = false;
                    }
                    let slice = self.sc.take_utf8(start, b)?;
                    if self.subscript_depth == 0 {
                        if slice.len() == 1 {
                            self.word_assign.push_byte(b);
                        } else {
                            self.word_assign.mark_other();
                        }
                    }
                    self.array_ws = false;
                    self.val.push_str(slice);
                }
            }
        }
        self.emit_sep(self.sc.pos, false)?;
        if self.paren_nest > 0 {
            let opener = if !self.array_parens.is_empty() {
                "=("
            } else {
                "("
            };
            return Err(ParseError::UnclosedSubstitution { opener });
        }
        if !self.case_stack.is_empty() {
            return Err(ParseError::UnclosedSubstitution { opener: "case" });
        }
        if !self.heredocs.is_empty() {
            return Err(ParseError::UnclosedHeredoc {
                delimiter: self.heredocs.remove(0).delimiter,
            });
        }
        Ok(LexedCommand {
            segments: self.segs,
            nested_commands: self.sc.nested,
        })
    }
}
