//! Quote, substitution, arithmetic, and heredoc scanner methods for `guard_hooks::lex` (stdlib only).
//! Known limit: bash 3.2 does not parse heredocs inside $(...) and ends at the first unbalanced ')' in heredoc text; this scanner follows bash 5 and zsh to avoid false blocks on commit messages containing '1)'.
#![forbid(unsafe_code)]

use crate::guard_hooks::lex_cmd::is_heredoc_delim_stop;
pub use crate::guard_hooks::lex_cmd::PendingHeredoc;
use crate::guard_hooks::lex_core::{is_var_start, ParseError};
pub use crate::guard_hooks::lex_cursor::{ParamPart, Scanner};
use crate::guard_hooks::lex_sub_state::{Redir, SubWordState};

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
            Some(b'[') => Err(ParseError::UnclosedSubstitution { opener: "$[" }),
            Some(b'(') => {
                self.skip_line_conts();
                self.pos += 1;
                if self.eat_after_cont(b'(') {
                    return Ok(Some((self.read_arith(record)?, true)));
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
    /// `$(...)`, `` `...` ``, and `${...}` expansions and enforcing cumulative depth. Refuses any
    /// `$((` that does not close as arithmetic so callers write `$( (` with a blank.
    pub fn read_arith(&mut self, record: bool) -> Result<String, ParseError> {
        match self.try_read_arith("$((", record) {
            Ok(Some(arith)) => Ok(arith),
            Err(
                err @ ParseError::UnclosedSubstitution {
                    opener: "case" | "${ " | "${|" | "$[",
                },
            ) => Err(err),
            Ok(None)
            | Err(ParseError::UnclosedQuote { .. } | ParseError::UnclosedSubstitution { .. }) => {
                Err(ParseError::UnclosedSubstitution {
                    opener: "$(( (write $( ( with a blank)",
                })
            }
            Err(err) => Err(err),
        }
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

    fn try_read_arith(
        &mut self,
        opener: &'static str,
        record: bool,
    ) -> Result<Option<String>, ParseError> {
        self.with_depth(|sc| {
            let (start, mut pdepth, mut bracket_depth) = (sc.pos, 2usize, 0usize);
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
                    b'[' => bracket_depth += 1,
                    b']' => {
                        if bracket_depth == 0 {
                            return Ok(None);
                        }
                        bracket_depth -= 1;
                    }
                    b'(' => {
                        pdepth += 1;
                        sc.enter_depth()?;
                    }
                    b')' => {
                        pdepth -= 1;
                        if pdepth == 1 {
                            let close_pos = sc.pos - 1;
                            if bracket_depth > 0 || !sc.eat_after_cont(b')') {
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
        if opener == "$(" && self.eat_after_cont(b'(') {
            return self.read_arith(record);
        }
        self.with_depth(|sc| {
            let start = sc.pos;
            let mut sub = SubWordState::new();
            let mut local_heredocs: Vec<PendingHeredoc> = Vec::new();
            while let Some(b) = sc.next_byte() {
                let in_array = sub.in_array();
                match b {
                    b'\\' => {
                        if sc.eat(b'\n') {
                            continue;
                        }
                        let _ = sc.next_utf8();
                        sub.mark_word_other();
                    }
                    b'\'' => {
                        let _ = sc.scan_single_quote()?;
                        sub.mark_word_other();
                    }
                    b'"' => {
                        let _ = sc.scan_double_quote(false)?;
                        sub.mark_word_other();
                    }
                    b'`' => {
                        let _ = sc.read_backtick(false, false)?;
                        sub.mark_word_other();
                    }
                    b'$' => {
                        let _ = sc.scan_dollar_compound(true, false, false)?;
                        sub.mark_word_other();
                    }
                    b'<' | b'>' if sc.eat_after_cont(b'(') => {
                        if in_array && sub.subscript_depth == 0 {
                            return Err(ParseError::UnclosedSubstitution { opener: "=(" });
                        }
                        let op = if b == b'<' { "<(" } else { ">(" };
                        let _ = sc.read_sub(op, false)?;
                        sub.mark_word_other();
                    }
                    b'[' if sub.can_open_subscript(&sc.bytes[sc.pos..]) => sub.open_subscript(),
                    b']' if sub.subscript_depth > 0 => sub.close_subscript()?,
                    b'<' | b'>' if in_array && sub.subscript_depth == 0 => {
                        return Err(ParseError::UnclosedSubstitution { opener: "=(" });
                    }
                    b'<' if sub.subscript_depth == 0 => {
                        if let Some(strip_tabs) = sub.consume_lt(sc)? {
                            sc.push_sub_heredoc(strip_tabs, &mut local_heredocs)?;
                            sub.on_redir(b, Redir::None, false)?;
                        }
                    }
                    b'>' if sub.subscript_depth == 0 => sub.consume_gt(sc)?,
                    b'&' if sub.subscript_depth == 0 && !in_array && sc.eat_after_cont(b'>') => {
                        let _ = sc.eat_after_cont(b'>');
                        sub.on_redir(b, Redir::NeedTarget, true)?;
                    }
                    b'<' | b'>' => sub.mark_plain_false(),
                    b'#' if sub.ws && sub.subscript_depth == 0 => {
                        while sc.peek().is_some_and(|c| c != b'\n') {
                            sc.pos += 1;
                        }
                        sub.ws = true;
                    }
                    b'\n' => {
                        sub.on_sep(true)?;
                        if !local_heredocs.is_empty() {
                            let queue = std::mem::take(&mut local_heredocs);
                            sc.consume_heredocs(queue, false)?;
                        }
                    }
                    b'(' => {
                        if sub.subscript_depth > 0 {
                            sc.enter_depth()?;
                            sub.subscript_parens += 1;
                            sub.ws = false;
                        } else if in_array {
                            return Err(ParseError::UnclosedSubstitution { opener: "=(" });
                        } else if sc.eat_after_cont(b'(') {
                            let keep = sub.prepare_double_paren()?;
                            if sc.try_read_arith("((", false)?.is_none() {
                                return Err(ParseError::UnclosedSubstitution { opener: "((" });
                            }
                            sub.after_arith(keep)?;
                        } else {
                            sub.open_single_paren(sc)?;
                        }
                    }
                    b')' => {
                        if sub.on_close_paren(sc)? {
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
                    }
                    b';' | b'|' | b'&' if sub.subscript_depth == 0 => {
                        if in_array {
                            return Err(ParseError::UnclosedSubstitution { opener: "=(" });
                        }
                        sub.on_sep(false)?;
                    }
                    b';' | b'|' | b'&' => sub.mark_plain_false(),
                    b' ' | b'\t' if sub.subscript_depth > 0 => sub.mark_plain_false(),
                    b' ' | b'\t' => sub.on_space()?,
                    _ => sub.push_ordinary(b),
                }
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
            if let Some(body) = self.extract_heredoc_body(&hd)? {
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
        for src in ["((pwd); id)", "((echo '$('); pwd)"] {
            let err = Scanner::new(src, 0)
                .scan_dollar_compound(true, false, true)
                .unwrap_err();
            assert!(err.to_string().contains("write $( ( with a blank"), "{src}");
        }

        for cmd in [
            "echo \\\n# )\npwd)",
            " ((x = 1 << 3)); echo \"$x\" )",
            "echo case)",
            "cat <<')'\nfoo\n)\n)",
            "for((i=1;i<4;i=i<<1)); do echo \"$i\"; done)",
            " (true)# )\npwd)",
            " ((1))# )\npwd)",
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

        assert_eq!(
            Scanner::new(" ((echo '$('); pwd) )", 0).read_sub("$(", true),
            Err(ParseError::UnclosedQuote { kind: '\'' })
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

    #[test]
    fn r3_q1_through_q5_regressions() {
        for expr in [
            "$[1<<2]\n: a)",
            "\"$[1<<2]\")",
            "$\\\n[1<<2])",
            "${x:-$[1<<2]})",
            "$(( $[1] )))",
        ] {
            assert_eq!(
                Scanner::new(expr, 0).read_sub("$(", true),
                Err(ParseError::UnclosedSubstitution { opener: "$[" }),
                "{expr:?}"
            );
        }
        assert_eq!(
            Scanner::new("$[1<<2]\nEOF\n", 0).consume_heredocs(hd("EOF", false), true),
            Err(ParseError::UnclosedSubstitution { opener: "$[" })
        );

        for cmd in [
            "!((1<<2))\n: a)",
            "if((1<<2))\nthen : a; fi)",
            "while((1<<2))\ndo break; done)",
            "until((1<<2))\ndo break; done)",
            "time((1<<2))\n: a)",
            "time -p((1<<2))\n: a)",
            "coproc((1<<2))\n: a)",
            "coproc job((1<<2))\n: a)",
            "{((1<<2))\n: a; })",
            "if :; then((1<<2))\n: a; fi)",
            "while :; do((1<<2))\nbreak; done)",
            "if false; then :; elif((1<<2))\nthen : a; fi)",
            "if false; then :; else((1<<2))\n: a; fi)",
            "for((i=1;i<2;i=i<<1))\ndo break; done)",
            "function f((1<<2))\n: a)",
            "f()((1<<2))\n: a)",
        ] {
            assert_eq!(
                Scanner::new(cmd, 0).read_sub("$(", true).unwrap(),
                format!("$({cmd}"),
                "{cmd:?}"
            );
        }
        for cmd in [
            "foo((1<<2)))",
            "a=((1<<2)))",
            "a=1((1<<2)))",
            ">&2((1<<2)))",
        ] {
            assert_eq!(
                Scanner::new(cmd, 0).read_sub("$(", true),
                Err(ParseError::UnclosedSubstitution { opener: "((" }),
                "{cmd:?}"
            );
        }

        for cmd in [
            "a=1 b[1<<2]=x\n: a)",
            "a[1]=1 b[1<<2]=x\n: a)",
            "a=(1) b[1<<2]=x\n: a)",
            ">&2 b[1<<2]=x\n: a)",
            "2>err b[1<<2]=x\n: a)",
            ">out b[1<<2]=x\n: a)",
            "<in b[1<<2]=x\n: a)",
            "<<<x b[1<<2]=x\n: a)",
            ">|out b[1<<2]=x\n: a)",
            "&>out b[1<<2]=x\n: a)",
            "{fd}>out b[1<<2]=x\n: a)",
            "<<EOF b[1<<2]=x\nEOF\n: a)",
            "a[(1+2)<<1]=x\n: a)",
            "a[1&1<<2]=x\n: a)",
            "b=([1<<2]=x)\n: a)",
            "b+=([1<<2]=x)\n: a)",
            "b=( [1<<2]=x [3<<1]=y )\n: a)",
            "declare b=([1<<2]=x)\n: a)",
            "forb+=([1<<2]=x)]: b[1<<2]=x|:\n)",
            "b=(1)]: c[1<<2]=x\n)",
        ] {
            assert_eq!(
                Scanner::new(cmd, 0).read_sub("$(", true).unwrap(),
                format!("$({cmd}"),
                "{cmd:?}"
            );
        }
        for cmd in [
            "b=([1<<2]=x; :)",
            "b=([1<<2]=x &)",
            "b=([1<<2]=x | cat)",
            "b=(a<<2)",
            "b=(a >out)",
        ] {
            assert_eq!(
                Scanner::new(cmd, 0).read_sub("$(", true),
                Err(ParseError::UnclosedSubstitution { opener: "=(" }),
                "{cmd:?}"
            );
        }
        assert_eq!(
            Scanner::new("b=((1))", 0).read_sub("$(", true),
            Err(ParseError::UnclosedSubstitution { opener: "((" })
        );

        for expr in [" 1<<2)\n)", " x #)\n: a)", "pwd); id)"] {
            let err = Scanner::new(expr, 0).read_arith(true).unwrap_err();
            assert!(
                err.to_string().contains("write $( ( with a blank"),
                "{expr:?}: {err}"
            );
        }
        for expr in [
            "( 1<<2)\n)",
            "(<<<2 #)\n: a)",
            "\\\n( 1<<2)\n)",
            "( (1<<2)]a=(<<2 ]]\n: a)\necho TOP0\n2))\n)",
        ] {
            let err = Scanner::new(expr, 0).read_sub("$(", true).unwrap_err();
            assert!(
                err.to_string().contains("write $( ( with a blank"),
                "{expr:?}: {err}"
            );
        }
        assert_eq!(
            Scanner::new("(a[1<<2]+1))", 0).read_sub("$(", true),
            Ok("$((a[1<<2]+1))".to_owned())
        );
        assert_eq!(
            Scanner::new("(1+2))", 0).read_sub("$(", true),
            Ok("$((1+2))".to_owned())
        );
    }
}
