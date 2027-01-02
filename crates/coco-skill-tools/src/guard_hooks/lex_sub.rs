//! Quote, substitution, arithmetic, and heredoc scanner methods for `guard_hooks::lex` (stdlib only).
#![forbid(unsafe_code)]

pub use crate::guard_hooks::lex_cmd::PendingHeredoc;
use crate::guard_hooks::lex_cmd::{
    has_odd_trailing_backslashes, is_heredoc_delim_stop, matches_heredoc_delimiter, CmdTracker,
};
use crate::guard_hooks::lex_core::{is_var_start, ParseError};
pub use crate::guard_hooks::lex_cursor::{ParamPart, Scanner};

impl<'a> Scanner<'a> {
    /// Scan `$` followed by `'`, `((`, `(`, or `{` after line continuations.
    ///
    /// Returns `Ok(Some((text, is_var)))` when consumed, or `Ok(None)` for plain `$` / `$VAR`.
    pub fn scan_dollar_compound(
        &mut self,
        allow_ansi_c: bool,
        in_double: bool,
        record: bool,
    ) -> Result<Option<(String, bool)>, ParseError> {
        match self.peek_after_cont() {
            Some(b'$') => {
                self.skip_line_conts();
                self.pos += 1;
                Ok(Some(("$$".to_owned(), true)))
            }
            Some(b'\'') if allow_ansi_c => {
                self.skip_line_conts();
                self.pos += 1;
                Ok(Some((self.scan_ansi_c()?, false)))
            }
            Some(b'(') => {
                self.skip_line_conts();
                self.pos += 1;
                let after_first = self.pos;
                if self.eat_after_cont(b'(') {
                    if let Some(arith) = self.try_read_arith_speculative("$((", record)? {
                        return Ok(Some((arith, true)));
                    }
                    self.pos = after_first;
                }
                Ok(Some((self.read_sub("$(", record)?, true)))
            }
            Some(b'{') => {
                self.skip_line_conts();
                Ok(Some((self.read_param_expansion(in_double, record)?, true)))
            }
            _ => Ok(None),
        }
    }

    /// Scan a double-quoted string starting immediately after the opening `"`.
    pub fn scan_double_quote(&mut self, record: bool) -> Result<(String, bool), ParseError> {
        let (mut val, mut has_var) = (String::new(), false);
        while let Some(b) = self.next_byte() {
            match b {
                b'"' => return Ok((val, has_var)),
                b'\\' => {
                    let esc = self
                        .next_utf8()
                        .ok_or(ParseError::UnclosedQuote { kind: '"' })?;
                    if esc == "\n" {
                        continue;
                    }
                    if !matches!(esc, "\"" | "\\" | "$" | "`") {
                        val.push('\\');
                    }
                    val.push_str(esc);
                }
                b'$' => {
                    if let Some((text, var)) = self.scan_dollar_compound(false, true, record)? {
                        has_var |= var;
                        val.push_str(&text);
                    } else {
                        has_var |= self.peek_after_cont().is_some_and(is_var_start);
                        val.push('$');
                    }
                }
                b'`' => {
                    has_var = true;
                    val.push_str(&self.read_backtick(true, record)?);
                }
                _ => val.push_str(self.take_utf8(self.pos - 1, b)?),
            }
        }
        Err(ParseError::UnclosedQuote { kind: '"' })
    }

    /// Scan a backtick command substitution starting immediately after the opening `` ` ``.
    pub fn read_backtick(&mut self, in_double: bool, record: bool) -> Result<String, ParseError> {
        self.with_depth(|sc| {
            let mut inner = String::new();
            while let Some(b) = sc.next_byte() {
                if b == b'`' {
                    let full = format!("`{inner}`");
                    if record {
                        sc.nested.push(inner);
                    }
                    return Ok(full);
                }
                if b == b'\\' {
                    if let Some(esc) = sc.next_utf8() {
                        if !(matches!(esc, "`" | "\\" | "$") || in_double && esc == "\"") {
                            inner.push('\\');
                        }
                        inner.push_str(esc);
                    }
                } else {
                    inner.push_str(sc.take_utf8(sc.pos - 1, b)?);
                }
            }
            Err(ParseError::UnclosedQuote { kind: '`' })
        })
    }

    /// Scan a balanced `${...}` expansion starting at `{`.
    ///
    /// When `in_double` is true, `'` is literal so `"${x:-'$(pwd)'}"` still scans `$(pwd)`.
    /// Bare `{` does not increment brace depth; only nested `${` recurses.
    pub fn read_param_expansion(
        &mut self,
        in_double: bool,
        record: bool,
    ) -> Result<String, ParseError> {
        self.with_depth(|sc| {
            sc.pos += 1;
            match sc.peek_after_cont() {
                Some(b' ' | b'\t' | b'\n') => {
                    return Err(ParseError::UnclosedSubstitution { opener: "${ " });
                }
                Some(b'|') => {
                    return Err(ParseError::UnclosedSubstitution { opener: "${|" });
                }
                _ => {}
            }
            let start = sc.pos;
            let (mut part, mut bracket) = (ParamPart::Start, 0usize);
            while let Some(b) = sc.next_byte() {
                match b {
                    b'\\' => {
                        let _ = sc.next_utf8();
                        part.mark_item();
                    }
                    b'\'' if !in_double || part.single_quotes_active() => {
                        let _ = sc.scan_single_quote()?;
                        part.mark_item();
                    }
                    b'"' => {
                        let _ = sc.scan_double_quote(record)?;
                        part.mark_item();
                    }
                    b'`' => {
                        let _ = sc.read_backtick(false, record)?;
                        part.mark_item();
                    }
                    b'$' => {
                        let _ = sc.scan_dollar_compound(true, in_double, record)?;
                        part.mark_item();
                    }
                    b'<' | b'>' if !in_double && sc.eat_after_cont(b'(') => {
                        let op = if b == b'<' { "<(" } else { ">(" };
                        let _ = sc.read_sub(op, record)?;
                        part.mark_item();
                    }
                    b'}' => {
                        let inner = sc
                            .src
                            .get(start..sc.pos - 1)
                            .ok_or(ParseError::InvalidUtf8)?;
                        return Ok(format!("${{{inner}}}"));
                    }
                    _ => part.advance(&mut bracket, b),
                }
            }
            Err(ParseError::UnclosedSubstitution { opener: "${" })
        })
    }

    /// Scan balanced `$(( ... ))` arithmetic expansion starting immediately after `$((`.
    ///
    /// Does not push the arithmetic expression itself to `nested`, while still scanning inner
    /// `$(...)`, `` `...` ``, and `${...}` expansions and enforcing cumulative depth.
    pub fn read_arith(&mut self, record: bool) -> Result<String, ParseError> {
        self.try_read_arith("$((", record)?
            .ok_or(ParseError::UnclosedSubstitution { opener: "$((" })
    }

    fn scan_arith_single_quote(&mut self, record: bool) -> Result<(), ParseError> {
        while let Some(b) = self.next_byte() {
            match b {
                b'\'' => return Ok(()),
                b'$' => {
                    let _ = self.scan_dollar_compound(true, true, record)?;
                }
                b'`' => {
                    let _ = self.read_backtick(false, record)?;
                }
                _ => {
                    let _ = self.take_utf8(self.pos - 1, b)?;
                }
            }
        }
        Err(ParseError::UnclosedQuote { kind: '\'' })
    }

    fn try_read_arith_speculative(
        &mut self,
        opener: &'static str,
        record: bool,
    ) -> Result<Option<String>, ParseError> {
        let saved_depth = self.cur_depth;
        let saved_nested = self.nested.len();
        match self.try_read_arith(opener, record) {
            Ok(Some(arith)) => Ok(Some(arith)),
            Err(
                err @ ParseError::UnclosedSubstitution {
                    opener: "case" | "${ " | "${|",
                },
            ) => {
                self.cur_depth = saved_depth;
                self.nested.truncate(saved_nested);
                Err(err)
            }
            Ok(None)
            | Err(ParseError::UnclosedQuote { .. } | ParseError::UnclosedSubstitution { .. }) => {
                self.cur_depth = saved_depth;
                self.nested.truncate(saved_nested);
                Ok(None)
            }
            Err(err) => {
                self.cur_depth = saved_depth;
                self.nested.truncate(saved_nested);
                Err(err)
            }
        }
    }

    fn try_read_arith(
        &mut self,
        opener: &'static str,
        record: bool,
    ) -> Result<Option<String>, ParseError> {
        self.with_depth(|sc| {
            let (start, mut pdepth) = (sc.pos, 2usize);
            while let Some(b) = sc.next_byte() {
                match b {
                    b'\\' => {
                        let _ = sc.next_utf8();
                    }
                    b'\'' => {
                        sc.scan_arith_single_quote(record)?;
                    }
                    b'"' => {
                        let _ = sc.scan_double_quote(record)?;
                    }
                    b'`' => {
                        let _ = sc.read_backtick(false, record)?;
                    }
                    b'$' => {
                        let _ = sc.scan_dollar_compound(true, false, record)?;
                    }
                    b'(' => {
                        pdepth += 1;
                        sc.enter_depth()?;
                    }
                    b')' => {
                        pdepth -= 1;
                        if pdepth == 1 {
                            let close_pos = sc.pos - 1;
                            if !sc.eat_after_cont(b')') {
                                return Ok(None);
                            }
                            let inner = sc
                                .src
                                .get(start..close_pos)
                                .ok_or(ParseError::InvalidUtf8)?;
                            return Ok(Some(format!("{opener}{inner}))")));
                        }
                        sc.cur_depth -= 1;
                    }
                    _ => {}
                }
            }
            Err(ParseError::UnclosedSubstitution { opener })
        })
    }

    /// Scan balanced `$(...)`, `<(...)`, or `>(...)` starting immediately after `(`.
    ///
    /// Tracks heredocs inside the substitution so a literal `)` inside a heredoc body does not
    /// prematurely terminate the substitution, recognizes `(( ... ))` arithmetic commands without
    /// treating `<<` as a heredoc, and fails closed with `opener: "case"` if the `case` keyword
    /// appears in command position so a pattern `)` can never truncate the substitution.
    pub fn read_sub(&mut self, opener: &'static str, record: bool) -> Result<String, ParseError> {
        self.with_depth(|sc| {
            let (start, mut pdepth, mut ws) = (sc.pos, 1usize, true);
            let mut subscript_depth = 0usize;
            let mut st = CmdTracker::new();
            let mut local_heredocs: Vec<PendingHeredoc> = Vec::new();
            while let Some(b) = sc.next_byte() {
                let mut next_ws = false;
                let mut next_cmd = st.cmd_pos;
                let mut finish_word = false;
                match b {
                    b'\\' => {
                        if sc.eat(b'\n') {
                            continue;
                        }
                        let _ = sc.next_utf8();
                        st.plain = false;
                    }
                    b'\'' => {
                        let _ = sc.scan_single_quote()?;
                        st.plain = false;
                    }
                    b'"' => {
                        let _ = sc.scan_double_quote(false)?;
                        st.plain = false;
                    }
                    b'`' => {
                        let _ = sc.read_backtick(false, false)?;
                        st.plain = false;
                    }
                    b'$' => {
                        let _ = sc.scan_dollar_compound(true, false, false)?;
                        st.plain = false;
                    }
                    b'<' | b'>' if sc.eat_after_cont(b'(') => {
                        let op = if b == b'<' { "<(" } else { ">(" };
                        let _ = sc.read_sub(op, false)?;
                        st.plain = false;
                    }
                    b'[' if subscript_depth > 0
                        || (!ws
                            && st.cmd_pos
                            && st.plain
                            && !st.word.is_empty()
                            && has_array_assign_close(&sc.bytes[sc.pos..])) =>
                    {
                        subscript_depth += 1;
                        st.plain = false;
                    }
                    b']' if subscript_depth > 0 => {
                        subscript_depth -= 1;
                        st.plain = false;
                    }
                    b'<' if sc.eat_after_cont(b'<') => {
                        if subscript_depth > 0 {
                            st.plain = false;
                        } else {
                            finish_word = true;
                            if sc.eat_after_cont(b'<') {
                                next_cmd = false;
                            } else {
                                let strip_tabs = sc.eat_after_cont(b'-');
                                sc.push_sub_heredoc(strip_tabs, &mut local_heredocs)?;
                            }
                            next_ws = true;
                        }
                    }
                    b'>' | b'<'
                        if sc.eat_after_cont(b'&') || (b == b'>' && sc.eat_after_cont(b'|')) =>
                    {
                        finish_word = true;
                        next_ws = true;
                        next_cmd = false;
                    }
                    b'&' if sc.eat_after_cont(b'>') => {
                        let _ = sc.eat_after_cont(b'>');
                        finish_word = true;
                        next_ws = true;
                        next_cmd = false;
                    }
                    b'#' if ws => {
                        while sc.peek().is_some_and(|c| c != b'\n') {
                            sc.pos += 1;
                        }
                        next_ws = true;
                    }
                    b'\n' => {
                        finish_word = true;
                        if !local_heredocs.is_empty() {
                            let queue = std::mem::take(&mut local_heredocs);
                            sc.consume_heredocs(queue, false)?;
                        }
                        next_ws = true;
                        next_cmd = true;
                        subscript_depth = 0;
                        st.reset_follow();
                    }
                    b'(' => {
                        let is_for_arith = st.cmd_pos && st.plain && st.word == "for";
                        if st.has_word() && st.check_case()? {
                            next_cmd = true;
                        }
                        let after_first = sc.pos;
                        if (ws || is_for_arith) && sc.eat_after_cont(b'(') {
                            if sc.try_read_arith_speculative("((", false)?.is_some() {
                                st.cmd_pos = next_cmd;
                                st.plain = false;
                                next_cmd = st.check_case()? || st.cmd_pos;
                                next_ws = true;
                            } else {
                                sc.pos = after_first;
                                pdepth += 1;
                                sc.enter_depth()?;
                                next_ws = true;
                                next_cmd = true;
                                st.reset_follow();
                            }
                        } else {
                            pdepth += 1;
                            sc.enter_depth()?;
                            next_ws = true;
                            next_cmd = true;
                            st.reset_follow();
                        }
                    }
                    b')' => {
                        st.check_case()?;
                        pdepth -= 1;
                        if pdepth == 0 {
                            if !local_heredocs.is_empty() {
                                return Err(ParseError::UnclosedHeredoc {
                                    delimiter: local_heredocs.remove(0).delimiter,
                                });
                            }
                            let inner = sc
                                .src
                                .get(start..sc.pos - 1)
                                .ok_or(ParseError::InvalidUtf8)?;
                            let full = format!("{opener}{inner})");
                            if record {
                                sc.nested.push(inner.to_owned());
                            }
                            return Ok(full);
                        }
                        sc.cur_depth -= 1;
                        next_ws = true;
                        next_cmd = true;
                        subscript_depth = 0;
                        st.reset_follow();
                    }
                    b';' | b'|' | b'&' => {
                        finish_word = true;
                        next_ws = true;
                        next_cmd = true;
                        subscript_depth = 0;
                        st.reset_follow();
                    }
                    b' ' | b'\t' => {
                        finish_word = true;
                        next_ws = true;
                    }
                    _ => st.push_byte(b),
                }
                if finish_word {
                    let had_word = st.has_word();
                    if st.check_case()? {
                        next_cmd = true;
                    } else if had_word && matches!(b, b' ' | b'\t' | b'<') {
                        next_cmd = false;
                    }
                }
                ws = next_ws;
                st.cmd_pos = next_cmd;
            }
            Err(ParseError::UnclosedSubstitution { opener })
        })
    }

    fn push_sub_heredoc(
        &mut self,
        strip_tabs: bool,
        out: &mut Vec<PendingHeredoc>,
    ) -> Result<(), ParseError> {
        while let Some(b) = self.peek() {
            if b == b' ' || b == b'\t' {
                self.pos += 1;
            } else if b == b'\\' && self.bytes.get(self.pos + 1) == Some(&b'\n') {
                self.pos += 2;
            } else {
                break;
            }
        }
        let (mut delimiter, mut quoted, mut any) = (String::new(), false, false);
        while let Some(b) = self.peek() {
            if is_heredoc_delim_stop(b) {
                break;
            }
            self.pos += 1;
            match b {
                b'\'' => {
                    any = true;
                    quoted = true;
                    delimiter.push_str(self.scan_single_quote()?);
                }
                b'"' => {
                    any = true;
                    quoted = true;
                    let (part, _) = self.scan_double_quote(false)?;
                    delimiter.push_str(&part);
                }
                b'`' => {
                    any = true;
                    let start = self.pos - 1;
                    let _ = self.read_backtick(false, false)?;
                    delimiter.push_str(
                        self.src
                            .get(start..self.pos)
                            .ok_or(ParseError::InvalidUtf8)?,
                    );
                }
                b'$' => {
                    any = true;
                    if self.peek_after_cont() == Some(b'"') {
                        self.skip_line_conts();
                        self.pos += 1;
                        let (text, _) = self.scan_double_quote(false)?;
                        delimiter.push_str(&text);
                        quoted = true;
                    } else if let Some((text, is_var)) =
                        self.scan_dollar_compound(true, false, false)?
                    {
                        delimiter.push_str(&text);
                        quoted |= !is_var;
                    } else {
                        delimiter.push('$');
                    }
                }
                b'\\' => {
                    if self.eat(b'\n') {
                        continue;
                    }
                    any = true;
                    quoted = true;
                    if let Some(esc) = self.next_utf8() {
                        delimiter.push_str(esc);
                    }
                }
                _ => {
                    any = true;
                    delimiter.push_str(self.take_utf8(self.pos - 1, b)?);
                }
            }
        }
        if !any || (!quoted && delimiter.is_empty()) {
            return Err(ParseError::UnclosedHeredoc {
                delimiter: String::new(),
            });
        }
        out.push(PendingHeredoc {
            delimiter,
            strip_tabs,
            quoted,
        });
        Ok(())
    }

    /// Consume queued heredoc bodies starting at `self.pos`.
    ///
    /// For unquoted heredocs, buffers the full `\` + `\n`-joined logical line before applying
    /// `<<-` leading-tab stripping and appends only the resulting non-delimiter `candidate` line.
    pub fn consume_heredocs(
        &mut self,
        queue: Vec<PendingHeredoc>,
        record: bool,
    ) -> Result<(), ParseError> {
        for hd in queue {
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
                        delimiter: hd.delimiter,
                    });
                };
                let had_nl = self.eat(b'\n');
                if !hd.quoted {
                    if had_nl && has_odd_trailing_backslashes(raw_line) {
                        logical.push_str(&raw_line[..raw_line.len() - 1]);
                        continue;
                    }
                    logical.push_str(raw_line);
                    if matches_heredoc_delimiter(&logical, &hd) {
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
                } else if matches_heredoc_delimiter(raw_line, &hd) {
                    closed = true;
                    break;
                }
            }
            if !closed {
                return Err(ParseError::UnclosedHeredoc {
                    delimiter: hd.delimiter,
                });
            }
            if !hd.quoted {
                self.scan_heredoc_body(&body, record)?;
            }
        }
        Ok(())
    }

    fn scan_heredoc_body(&mut self, body: &str, record: bool) -> Result<(), ParseError> {
        let mut sub = Scanner::new(body, self.cur_depth);
        while let Some(b) = sub.next_byte() {
            match b {
                b'\\' => {
                    let _ = sub.next_utf8();
                }
                b'$' => {
                    let _ = sub.scan_dollar_compound(false, true, record)?;
                }
                b'`' => {
                    let _ = sub.read_backtick(false, record)?;
                }
                _ => {}
            }
        }
        if record {
            self.nested.extend(sub.nested);
        }
        Ok(())
    }
}

fn has_array_assign_close(rest: &[u8]) -> bool {
    let (mut depth, mut idx) = (1usize, 0usize);
    while idx < rest.len() {
        match rest[idx] {
            b'\\' => idx = idx.saturating_add(2),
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

#[cfg(test)]
mod tests {
    use super::*;

    fn hd(delimiter: &str, strip_tabs: bool) -> Vec<PendingHeredoc> {
        vec![PendingHeredoc {
            delimiter: delimiter.to_owned(),
            strip_tabs,
            quoted: false,
        }]
    }

    #[test]
    fn scanner_covers_heredocs_params_arith_and_depth() {
        let mut sc = Scanner::new("tr\\\nue\npwd\ntrue\n", 0);
        sc.consume_heredocs(hd("true", false), true).unwrap();
        assert_eq!(&sc.src[sc.pos..], "pwd\ntrue\n");

        let mut dq = Scanner::new("{x:-'$(pwd)'}", 0);
        assert_eq!(
            dq.read_param_expansion(true, true).unwrap(),
            "${x:-'$(pwd)'}"
        );
        assert_eq!(dq.nested, vec!["pwd".to_owned()]);

        let mut bare = Scanner::new("{x:-{}; pwd", 0);
        assert_eq!(bare.read_param_expansion(false, true).unwrap(), "${x:-{}");
        assert_eq!(&bare.src[bare.pos..], "; pwd");

        let mut sub = Scanner::new("cat <<'END'\n)\nEND\npwd\n)", 0);
        assert_eq!(
            sub.read_sub("$(", true).unwrap(),
            "$(cat <<'END'\n)\nEND\npwd\n)"
        );

        for (expr, expected_nested) in [
            ("1 + 2))", vec![]),
            ("1 + $(id)))", vec!["id"]),
            ("1 + len(\")\") + len(')')))", vec![]),
            (" '$(printf 1)' ))", vec!["printf 1"]),
            (" '1))' + $(printf 9) ))", vec!["printf 9"]),
        ] {
            let mut sc = Scanner::new(expr, 0);
            assert_eq!(sc.read_arith(true).unwrap(), format!("$(({expr}"));
            assert_eq!(sc.nested, expected_nested, "{expr}");
        }

        let deep = format!("{}id{}", "\"$(echo ".repeat(9), ")\"".repeat(9));
        let mut sc_d = Scanner::new(&deep, 0);
        sc_d.pos = 2;
        assert!(matches!(
            sc_d.read_sub("$(", false),
            Err(ParseError::NestingTooDeep { max: 8 })
        ));
    }

    #[test]
    fn ocr_v1_through_v3_regressions() {
        let mut sub_fb = Scanner::new("((pwd); id)", 0);
        assert_eq!(
            sub_fb.scan_dollar_compound(true, false, true).unwrap(),
            Some(("$((pwd); id)".to_owned(), true))
        );
        assert_eq!(sub_fb.nested, vec!["(pwd); id".to_owned()]);

        for cmd in [
            "echo \\\n# )\npwd)",
            " ((x = 1 << 3)); echo \"$x\" )",
            "echo case)",
            "cat <<')'\nfoo\n)\n)",
            "for((i=1;i<4;i=i<<1)); do echo \"$i\"; done)",
            " (true)# )\npwd)",
            "((1))# )\npwd)",
            "echo <(printf x)#suffix)",
            "cat <<`printf END`\nbody\n`printf END`\n)",
            "cat <<EOF\r\nbody\r\nEOF\r\n)",
            "echo >&case)",
            "echo <&case)",
            "echo &>case)",
            "printf x\r#y)",
            "cat<<<case)",
            "echo >|case)",
            "a[1<<2]=x; echo ok)",
            "a[ 1 << 2 ]=x; echo ok)",
            "echo<<EOF case\nEOF\n)",
        ] {
            assert_eq!(
                Scanner::new(cmd, 0).read_sub("$(", true).unwrap(),
                format!("$({cmd}"),
                "{cmd}"
            );
        }

        for cmd in [
            "case x in x) pwd;; esac)",
            "if true; then case x in x) pwd;; esac; fi)",
            "! case x in x) pwd;; esac)",
            "time case x in x) pwd;; esac)",
            "time -p case x in x) pwd;; esac)",
            " case x in x) pwd;; esac)",
            "{ case x in x) pwd;; esac; })",
            "f() { case x in x) echo ok;; esac; }; f)",
            "f() case x in x) echo ok;; esac)",
            "f () case x in a) echo hi;; esac)",
            "function f () case x in a) echo hi;; esac)",
            "function f { case x in x) echo ok;; esac; })",
            "function f_1 { case x in x) echo ok;; esac; })",
            "ca\\\nse x in a) echo hi;; esac)",
            "for ((i=0;i<1;i++)) do case x in x) echo ok;; esac; done)",
            "for((i=0;i<1;i++)) do case a in a) echo inside;; esac; done)",
            "for ((;;)) { case a in a) echo inside; break;; esac; })",
            "for((;;)) { case a in a) echo inside; break;; esac; })",
            "if ((1)) then case a in a) echo hi;; esac; fi)",
            "while ((1)) do case a in a) echo hi;; esac; done)",
            "echo ok\n{ case a in a) ;; esac; })",
            "true && { case a in a) ;; esac; })",
            "false || { case a in a) ;; esac; })",
            "echo ok | { case a in a) ;; esac; })",
            "echo ok & { case a in a) ;; esac; })",
            "# comment\n{ case a in a) ;; esac; })",
            "coproc case x in x) echo ok;; esac)",
            "coproc job case x in x) echo ok;; esac)",
            "coproc job { case x in x) echo ok;; esac; })",
        ] {
            assert_eq!(
                Scanner::new(cmd, 0).read_sub("$(", true),
                Err(ParseError::UnclosedSubstitution { opener: "case" }),
                "{cmd}"
            );
        }

        for (src, delim, strip_tabs, expected) in [
            ("E\\\n\tOF\n$(id)\nEOF\n", "EOF", true, vec!["id"]),
            ("E\\\n`id`\n", "E`id`", false, vec![]),
            (
                "$(echo ok # \\\n)\npwd)\nEOF\n",
                "EOF",
                false,
                vec!["echo ok # )\npwd"],
            ),
            (
                "\t$(cat <<-IN\n\t\thello\n\tIN\n\t)\nEOF\n",
                "EOF",
                true,
                vec!["cat <<-IN\nhello\nIN\n"],
            ),
            ("${x:-'$(pwd)'}\nEOF\n", "EOF", false, vec!["pwd"]),
        ] {
            let mut sc = Scanner::new(src, 0);
            sc.consume_heredocs(hd(delim, strip_tabs), true).unwrap();
            assert_eq!(sc.nested, expected, "{src:?}");
        }

        let mut depth_sc = Scanner::new("(", 0);
        assert!(depth_sc.read_sub("$(", true).is_err());
        assert_eq!(depth_sc.cur_depth, 0);

        assert_eq!(
            Scanner::new("\\é\"", 0).scan_double_quote(true).unwrap(),
            ("\\é".to_owned(), false)
        );
        let mut bt_utf = Scanner::new("\\é`", 0);
        assert_eq!(bt_utf.read_backtick(false, true).unwrap(), "`\\é`");
        assert_eq!(bt_utf.nested, vec!["\\é".to_owned()]);

        for s in ["foo\\", "foo\\\n"] {
            assert_eq!(
                Scanner::new(s, 0).consume_heredocs(hd("EOF", false), true),
                Err(ParseError::UnclosedHeredoc {
                    delimiter: "EOF".to_owned()
                })
            );
        }
        assert_eq!(
            Scanner::new("cat <<\n)", 0).read_sub("$(", true),
            Err(ParseError::UnclosedHeredoc {
                delimiter: String::new()
            })
        );
        assert_eq!(
            Scanner::new("cat <<'EOF\n)", 0).read_sub("$(", true),
            Err(ParseError::UnclosedQuote { kind: '\'' })
        );

        let mut pid_sc = Scanner::new("$$(pwd)\"", 0);
        assert_eq!(
            pid_sc.scan_double_quote(true).unwrap(),
            ("$$(pwd)".to_owned(), true)
        );
        assert!(pid_sc.nested.is_empty());

        let mut proc_p = Scanner::new("{x:-<(pwd)}", 0);
        assert_eq!(
            proc_p.read_param_expansion(false, true).unwrap(),
            "${x:-<(pwd)}"
        );
        assert_eq!(proc_p.nested, vec!["pwd".to_owned()]);

        let mut lit_d = Scanner::new("cat <<$(pwd)\ntext\n$(pwd)\n)", 0);
        assert_eq!(
            lit_d.read_sub("$(", true).unwrap(),
            "$(cat <<$(pwd)\ntext\n$(pwd)\n)"
        );
        assert_eq!(
            lit_d.nested,
            vec!["cat <<$(pwd)\ntext\n$(pwd)\n".to_owned()]
        );

        let mut mid_hd = Scanner::new("é\nEND\n", 0);
        assert_eq!(mid_hd.next_byte(), Some(0xC3));
        assert_eq!(
            mid_hd.consume_heredocs(hd("END", false), true),
            Err(ParseError::UnclosedHeredoc {
                delimiter: "END".to_owned()
            })
        );

        for (src, expected_delim) in [
            ("$'$END'\n$(pwd)\n$END\n", "$END"),
            ("$\"END\"\n$(pwd)\nEND\n", "END"),
        ] {
            let mut sc = Scanner::new(src, 0);
            let mut hds = Vec::new();
            sc.push_sub_heredoc(false, &mut hds).unwrap();
            assert!(hds[0].quoted && hds[0].delimiter == expected_delim);
            assert!(sc.eat(b'\n'));
            sc.consume_heredocs(hds, true).unwrap();
            assert!(sc.nested.is_empty(), "{src:?}");
        }

        for (expr, expected) in [
            ("{value#'$(pwd)'}", vec![]),
            ("{value##'$(pwd)'}", vec![]),
            ("{value%'$(pwd)'}", vec![]),
            ("{value%%'$(pwd)'}", vec![]),
            ("{value/'$(pwd)'/x}", vec![]),
            ("{value//'$(pwd)'/x}", vec![]),
            ("{arr[0]#'$(pwd)'}", vec![]),
            ("{value:-'$(pwd)'}", vec!["pwd"]),
            ("{value/x/'$(pwd)'}", vec!["pwd"]),
            ("{value///'$(pwd)'}", vec!["pwd"]),
            ("{value#\"$(pwd)\"}", vec!["pwd"]),
            ("{value/'$(pwd)'/'$(id)'}", vec!["id"]),
        ] {
            let mut sc = Scanner::new(expr, 0);
            assert_eq!(
                sc.read_param_expansion(true, true).unwrap(),
                format!("${expr}")
            );
            assert_eq!(sc.nested, expected, "{expr}");
        }

        for (expr, expected_opener) in [
            ("{ pwd; }", "${ "),
            ("{\tpwd; }", "${ "),
            ("{\npwd;\n}", "${ "),
            ("{| pwd; }", "${|"),
        ] {
            assert_eq!(
                Scanner::new(expr, 0).read_param_expansion(false, true),
                Err(ParseError::UnclosedSubstitution {
                    opener: expected_opener
                }),
                "{expr:?}"
            );
            let dq = format!("${expr}\"");
            assert_eq!(
                Scanner::new(&dq, 0).scan_double_quote(true),
                Err(ParseError::UnclosedSubstitution {
                    opener: expected_opener
                }),
                "{dq:?}"
            );
            let sub = format!("${expr})");
            assert_eq!(
                Scanner::new(&sub, 0).read_sub("$(", true),
                Err(ParseError::UnclosedSubstitution {
                    opener: expected_opener
                }),
                "{sub:?}"
            );
        }

        for expr in ["{var}", "{#var}", "{!ref}", "{var:-x}"] {
            assert_eq!(
                Scanner::new(expr, 0).read_param_expansion(false, true),
                Ok(format!("${expr}")),
                "{expr:?}"
            );
        }

        let mut arith_fb = Scanner::new("((echo '$('); pwd)", 0);
        assert_eq!(
            arith_fb.scan_dollar_compound(true, false, true).unwrap(),
            Some(("$((echo '$('); pwd)".to_owned(), true))
        );
        assert_eq!(arith_fb.nested, vec!["(echo '$('); pwd".to_owned()]);
        assert_eq!(
            Scanner::new(" ((echo '$('); pwd) )", 0)
                .read_sub("$(", true)
                .unwrap(),
            "$( ((echo '$('); pwd) )"
        );
        assert_eq!(
            Scanner::new("(( '$(case x in x) printf 1;; esac)' ))", 0)
                .scan_dollar_compound(true, false, true),
            Err(ParseError::UnclosedSubstitution { opener: "case" })
        );
        assert_eq!(
            Scanner::new("echo x[ <<'END'\n)\nEND\npwd\n)", 0)
                .read_sub("$(", true)
                .unwrap(),
            "$(echo x[ <<'END'\n)\nEND\npwd\n)"
        );

        let mut tab_lit = Scanner::new("body\n\tEND\n", 0);
        let tab_hd = PendingHeredoc {
            delimiter: "\tEND".to_owned(),
            strip_tabs: true,
            quoted: true,
        };
        tab_lit.consume_heredocs(vec![tab_hd], true).unwrap();
        assert_eq!(tab_lit.pos, tab_lit.bytes.len());
    }
}
