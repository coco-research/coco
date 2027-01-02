//! Pure command-position keyword tracking and heredoc delimiter helpers for `guard_hooks::lex`.
#![forbid(unsafe_code)]

use crate::guard_hooks::lex_core::ParseError;

/// Pending heredoc specification (`delimiter`, `<<-` tab-stripping, and quote flag).
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct PendingHeredoc {
    pub delimiter: String,
    pub strip_tabs: bool,
    pub quoted: bool,
}

/// Return whether `b` terminates an unquoted heredoc delimiter word (preserving `\r`).
pub fn is_heredoc_delim_stop(b: u8) -> bool {
    b" \t\n;|&<>()".contains(&b)
}

/// Return whether `line` ends in an odd number of consecutive backslashes.
pub fn has_odd_trailing_backslashes(line: &str) -> bool {
    line.bytes().rev().take_while(|&b| b == b'\\').count() % 2 == 1
}

/// Return whether `raw_line` terminates `hd`.
///
/// Matches the exact delimiter first so `<<-'\tEND'` closes on `\tEND`, and only strips leading
/// tabs for `<<-` when the exact line does not match.
pub fn matches_heredoc_delimiter(raw_line: &str, hd: &PendingHeredoc) -> bool {
    raw_line == hd.delimiter || (hd.strip_tabs && raw_line.trim_start_matches('\t') == hd.delimiter)
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
enum Follow {
    None,
    Time,
    FnName,
    CoprocOptName,
    LoopVar,
    LoopDo,
}

/// Tracks command position, prefix keywords, and optional names (`time`, `function`, `coproc`)
/// inside `$(...)` so a `case` keyword in command position always fails closed.
pub struct CmdTracker {
    pub cmd_pos: bool,
    follow: Follow,
    pub word: String,
    pub plain: bool,
}

impl Default for CmdTracker {
    fn default() -> Self {
        Self::new()
    }
}

impl CmdTracker {
    /// Create a tracker starting in command position with an empty plain word.
    pub fn new() -> Self {
        Self {
            cmd_pos: true,
            follow: Follow::None,
            word: String::new(),
            plain: true,
        }
    }

    /// Return whether any word characters or non-plain constructs were seen since the last reset.
    pub fn has_word(&self) -> bool {
        !self.word.is_empty() || !self.plain
    }

    /// Clear any pending `time`, `function`, or `coproc` follow-up expectation.
    pub fn reset_follow(&mut self) {
        self.follow = Follow::None;
    }

    /// Record a single ordinary word byte while tracking plain command keywords.
    pub fn push_byte(&mut self, b: u8) {
        let is_prefix = matches!(b, b'!' | b'{') && self.word.is_empty();
        let is_opt = self.follow == Follow::Time && b == b'-';
        if self.cmd_pos && self.plain && (b.is_ascii_alphabetic() || is_prefix || is_opt) {
            self.word.push(b as char);
        } else {
            self.plain = false;
        }
    }

    /// Finish the current word, fail closed on `case` in command position, and return whether the
    /// next word remains in command position.
    pub fn check_case(&mut self) -> Result<bool, ParseError> {
        let plain = self.plain;
        self.plain = true;
        let had_word = !self.word.is_empty() || !plain;
        if !self.cmd_pos || !had_word {
            if had_word {
                self.reset_follow();
            }
            self.word.clear();
            return Ok(false);
        }
        if self.follow == Follow::FnName {
            self.reset_follow();
            self.word.clear();
            return Ok(true);
        }
        if self.follow == Follow::LoopVar {
            self.follow = Follow::LoopDo;
            self.word.clear();
            return Ok(true);
        }
        if self.follow == Follow::LoopDo {
            let is_do = plain && matches!(self.word.as_str(), "do" | "{");
            self.reset_follow();
            self.word.clear();
            return Ok(is_do);
        }
        if plain && self.word == "case" {
            self.reset_follow();
            self.word.clear();
            return Err(ParseError::UnclosedSubstitution { opener: "case" });
        }
        if plain && matches!(self.word.as_str(), "for" | "select") {
            self.follow = Follow::LoopVar;
            self.word.clear();
            return Ok(true);
        }
        if plain && matches!(self.word.as_str(), "{" | "if" | "while" | "until") {
            self.reset_follow();
            self.word.clear();
            return Ok(true);
        }
        if self.follow == Follow::CoprocOptName {
            self.reset_follow();
            self.word.clear();
            return Ok(true);
        }
        if !plain || self.word.is_empty() {
            self.reset_follow();
            self.word.clear();
            return Ok(false);
        }
        if self.follow == Follow::Time {
            let is_opt = self.word == "--" || self.word.starts_with('-');
            if self.word == "--" || !is_opt {
                self.reset_follow();
            }
            if is_opt {
                self.word.clear();
                return Ok(true);
            }
        }
        let word = self.word.as_str();
        self.follow = match word {
            "time" => Follow::Time,
            "function" => Follow::FnName,
            "coproc" => Follow::CoprocOptName,
            _ => Follow::None,
        };
        let keep = matches!(
            word,
            "if" | "then"
                | "elif"
                | "else"
                | "do"
                | "while"
                | "until"
                | "!"
                | "{"
                | "time"
                | "function"
                | "coproc"
        );
        self.word.clear();
        Ok(keep)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn eval_words(seq: &[&str]) -> Result<bool, ParseError> {
        let mut tr = CmdTracker::new();
        for &tok in seq {
            match tok {
                ";" => {
                    let _ = tr.check_case()?;
                    tr.reset_follow();
                    tr.cmd_pos = true;
                }
                "\"" => tr.plain = false,
                _ => {
                    for b in tok.bytes() {
                        tr.push_byte(b);
                    }
                    let keep = tr.check_case()?;
                    tr.cmd_pos = keep;
                }
            }
        }
        Ok(tr.cmd_pos)
    }

    #[test]
    fn tracker_fails_closed_on_case_after_keywords_and_opt_names() {
        for seq in [
            &["case"][..],
            &["if", "true", ";", "then", "case"][..],
            &["!", "case"][..],
            &["{", "case"][..],
            &["time", "case"][..],
            &["time", "-p", "case"][..],
            &["function", "f", "{", "case"][..],
            &["function", "f_1", "{", "case"][..],
            &["function", "for", "{", "case"][..],
            &["function", "select", "{", "case"][..],
            &["function", "case", "{", "case"][..],
            &["coproc", "case"][..],
            &["coproc", "job", "case"][..],
            &["coproc", "{", "case"][..],
            &["coproc", "job", "{", "case"][..],
            &["coproc", "job_1", "{", "case"][..],
            &["coproc", "if", "true", ";", "then", "case"][..],
            &["time", "-p", "coproc", "job", "{", "case"][..],
            &["coproc", "\"", "{", "case"][..],
            &["for", "i", "do", "case"][..],
            &["for", "((;;))", "{", "case"][..],
            &["for", "((;;))", "do", "case"][..],
            &["select", "i", "do", "case"][..],
            &["coproc", "for", "i", "do", "case"][..],
        ] {
            assert_eq!(
                eval_words(seq),
                Err(ParseError::UnclosedSubstitution { opener: "case" }),
                "{seq:?}"
            );
        }

        assert_eq!(
            eval_words(&["for", "case", "in", "x", ";", "do", "echo"]),
            Ok(false)
        );
        assert_eq!(
            eval_words(&["for", "i", "in", "case", ";", "do", "echo"]),
            Ok(false)
        );
        assert_eq!(eval_words(&["echo", "for", "i", "do", "case"]), Ok(false));

        assert_eq!(eval_words(&["echo", "case"]), Ok(false));
        assert_eq!(eval_words(&["time", "-p", "echo", "case"]), Ok(false));
        assert_eq!(eval_words(&["coproc", "job", "echo"]), Ok(false));
        assert_eq!(eval_words(&["echo", ";", "pwd"]), Ok(false));
        let mut tr = CmdTracker::new();
        assert!(!tr.has_word());
        tr.push_byte(b'x');
        assert!(tr.has_word());
    }

    #[test]
    fn heredoc_helpers_handle_crlf_backslashes_and_tab_delimiters() {
        assert!(!is_heredoc_delim_stop(b'\r'));
        for b in *b" \t\n;|&<>()" {
            assert!(is_heredoc_delim_stop(b));
        }

        assert!(!has_odd_trailing_backslashes("abc"));
        assert!(has_odd_trailing_backslashes("abc\\"));
        assert!(!has_odd_trailing_backslashes("abc\\\\"));
        assert!(has_odd_trailing_backslashes("abc\\\\\\"));

        let tab_delim = PendingHeredoc {
            delimiter: "\tEND".to_owned(),
            strip_tabs: true,
            quoted: true,
        };
        assert!(matches_heredoc_delimiter("\tEND", &tab_delim));
        assert!(!matches_heredoc_delimiter("END", &tab_delim));

        let plain_strip = PendingHeredoc {
            delimiter: "END".to_owned(),
            strip_tabs: true,
            quoted: false,
        };
        assert!(matches_heredoc_delimiter("\t\tEND", &plain_strip));
        assert!(matches_heredoc_delimiter("END", &plain_strip));
        assert!(!matches_heredoc_delimiter("  END", &plain_strip));

        let exact_only = PendingHeredoc {
            delimiter: "END".to_owned(),
            strip_tabs: false,
            quoted: false,
        };
        assert!(matches_heredoc_delimiter("END", &exact_only));
        assert!(!matches_heredoc_delimiter("\tEND", &exact_only));
    }
}
