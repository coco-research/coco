//! Pure syntactic scanners, classifiers, and wrapper flag helpers for `guard_hooks::cmdline`.
#![forbid(unsafe_code)]

use crate::guard_hooks::lex_core::Token;

/// Shell control-flow and grouping keywords stripped in command position.
pub const SHELL_KEYWORDS: &str =
    "if then elif else fi for in do done while until case esac { } ! coproc";

/// Wrapper specs as `(program, short value flags, optional attached short flags, long value flags, skip first positional)`.
pub const WRAPPER_SPECS: &[(&str, &str, &str, &str, bool)] = &[
    ("timeout", "ks", "", "--kill-after --signal", true),
    (
        "xargs",
        "adEIJLnPRSs",
        "eil",
        "--arg-file --delimiter --max-args --max-procs --max-chars --process-slot-var",
        false,
    ),
    ("nice", "n", "", "--adjustment", false),
    ("nohup", "", "", "", false),
    ("builtin", "", "", "", false),
    ("time", "fo", "", "--format --output", false),
    ("exec", "a", "", "", false),
    ("doas", "uC", "", "", false),
    ("caffeinate", "tw", "", "", false),
    ("stdbuf", "ioe", "", "--input --output --error", false),
    (
        "sudo",
        "ughprtCDRTU",
        "",
        "--user --group --host --prompt --role --type --close-from --chdir --chroot --command-timeout --other-user",
        false,
    ),
];

/// Return true if `needle` equals any ASCII whitespace-delimited word in `list`.
pub fn has_word(list: &str, needle: &str) -> bool {
    list.split_ascii_whitespace().any(|w| w == needle)
}

/// Return the trailing path component of `program`, or `program` if it contains no `/`.
pub fn basename(program: &str) -> &str {
    program.rsplit('/').next().unwrap_or(program)
}

/// Scan a POSIX identifier starting at `bytes[start]` and return its exclusive end index.
pub fn scan_ident(bytes: &[u8], start: usize) -> Option<usize> {
    if !bytes
        .get(start)
        .is_some_and(|b| b.is_ascii_alphabetic() || *b == b'_')
    {
        return None;
    }
    let mut end = start + 1;
    while bytes
        .get(end)
        .is_some_and(|b| b.is_ascii_alphanumeric() || *b == b'_')
    {
        end += 1;
    }
    Some(end)
}

/// Return true if `s` is a non-empty POSIX shell identifier.
pub fn is_posix_ident(s: &str) -> bool {
    !s.is_empty() && scan_ident(s.as_bytes(), 0) == Some(s.len())
}

/// Return true if `name` can trigger indirect shell execution (`PS4`, `PROMPT_COMMAND`, `BASH_ENV`, `ENV`).
pub fn is_c6_var(name: &str) -> bool {
    matches!(name, "PS4" | "PROMPT_COMMAND" | "BASH_ENV" | "ENV")
}

/// Extract the non-empty variable name before `=` in an `env` assignment argument.
pub fn env_arg_name(word: &str) -> Option<&str> {
    let (name, _) = word.split_once('=')?;
    (!name.is_empty()).then_some(name)
}

/// Advance past quotes or backslash escapes; returns true if `bytes[*idx]` was consumed.
pub fn step_quote(bytes: &[u8], idx: &mut usize, quote: &mut u8) -> bool {
    let b = bytes[*idx];
    match (*quote, b) {
        (b'\'' | b'c', b'\'') => *quote = 0,
        (b'c', b'\\') => *idx += 1,
        (b'\'' | b'c', _) => {}
        (_, b'\\') => *idx += 1,
        (_, b'"') => *quote ^= b'"',
        (0, b'$') if bytes.get(*idx + 1) == Some(&b'\'') => {
            *quote = b'c';
            *idx += 1;
        }
        (0, b'\'') => *quote = b'\'',
        _ => return false,
    }
    *idx += 1;
    true
}

/// Skip a balanced non-empty `[...]` starting at `bytes[start]`, honoring quotes, `${...}`, and `$(...)`.
pub fn skip_bracket(bytes: &[u8], start: usize) -> Option<usize> {
    if bytes.get(start) != Some(&b'[') {
        return None;
    }
    let (mut idx, mut bdepth, mut quote, mut pdepth) = (start + 1, 1usize, 0u8, 0usize);
    let mut cmd_stack: Vec<(u8, usize)> = Vec::new();
    while idx < bytes.len() {
        if step_quote(bytes, &mut idx, &mut quote) {
            continue;
        }
        let b = bytes[idx];
        if matches!(quote, 0 | b'"') && b == b'$' && bytes.get(idx + 1) == Some(&b'(') {
            cmd_stack.push((quote, 0));
            quote = 0;
            idx += 2;
            continue;
        }
        if quote != 0 {
            idx += 1;
            continue;
        }
        if let Some(top) = cmd_stack.last_mut() {
            if b == b'(' {
                top.1 += 1;
            } else if b == b')' {
                if top.1 > 0 {
                    top.1 -= 1;
                } else if let Some((saved, _)) = cmd_stack.pop() {
                    quote = saved;
                }
            }
            idx += 1;
            continue;
        }
        if b == b'$' && bytes.get(idx + 1) == Some(&b'{') {
            pdepth += 1;
            idx += 2;
            continue;
        }
        if pdepth > 0 {
            pdepth -= usize::from(b == b'}');
        } else if b == b'[' {
            bdepth += 1;
        } else if b == b']' {
            bdepth -= 1;
            if bdepth == 0 {
                return (idx > start + 1).then_some(idx + 1);
            }
        }
        idx += 1;
    }
    None
}

/// Return the base identifier if `word` is a shell scalar, append, or indexed array assignment.
pub fn assign_name(word: &str) -> Option<&str> {
    let bytes = word.as_bytes();
    let mut idx = scan_ident(bytes, 0)?;
    let name = &word[..idx];
    if bytes.get(idx) == Some(&b'[') {
        idx = skip_bracket(bytes, idx)?;
    }
    idx += usize::from(bytes.get(idx) == Some(&b'+'));
    (bytes.get(idx) == Some(&b'=')).then_some(name)
}

/// Return true if a shell variable-attribute builtin receives an indirect-execution variable operand.
pub fn has_c6_builtin_operand(program: &str, args: &[Token]) -> bool {
    if !matches!(
        program,
        "export" | "declare" | "typeset" | "readonly" | "local"
    ) {
        return false;
    }
    let mut opts_done = false;
    for tok in args {
        let val = tok.value.as_str();
        if !opts_done {
            if val == "--" {
                opts_done = true;
                continue;
            }
            if val.len() > 1 && matches!(val.as_bytes()[0], b'-' | b'+') {
                continue;
            }
        }
        if assign_name(val).is_some_and(is_c6_var) || is_c6_var(val) {
            return true;
        }
    }
    false
}

/// Return true if `raw` has the form `{IDENT}` for a bash named-fd redirection prefix.
pub fn is_named_fd_prefix(raw: &str) -> bool {
    raw.strip_prefix('{')
        .and_then(|s| s.strip_suffix('}'))
        .is_some_and(is_posix_ident)
}

/// Return true if unquoted `raw_prefix` appears in `command` at a token boundary directly before `<` or `>`.
pub fn has_adjacent_named_fd(command: &str, raw_prefix: &str) -> bool {
    if !is_named_fd_prefix(raw_prefix) {
        return false;
    }
    let (bytes, needle) = (command.as_bytes(), raw_prefix.as_bytes());
    let (mut idx, mut quote, mut at_boundary) = (0usize, 0u8, true);
    while idx < bytes.len() {
        if step_quote(bytes, &mut idx, &mut quote) {
            at_boundary = false;
            continue;
        }
        if quote != 0 {
            at_boundary = false;
            idx += 1;
            continue;
        }
        if at_boundary
            && bytes.get(idx..idx + needle.len()) == Some(needle)
            && matches!(bytes.get(idx + needle.len()), Some(b'<' | b'>'))
        {
            return true;
        }
        let b = bytes[idx];
        at_boundary = b.is_ascii_whitespace() || matches!(b, b';' | b'|' | b'&' | b'(' | b')');
        idx += 1;
    }
    false
}

/// Detect unquoted glob (`*`, `?`, `[...]`), brace list (`{a,b}` / `{a..b}`), or leading tilde.
pub fn is_dynamic_program_raw(raw: &str) -> bool {
    let (bytes, mut idx, mut quote) = (raw.as_bytes(), 0usize, 0u8);
    let (mut saw_bracket, mut braces) = (false, Vec::new());
    if bytes.first() == Some(&b'~') {
        return true;
    }
    while idx < bytes.len() {
        if step_quote(bytes, &mut idx, &mut quote) {
            continue;
        }
        if quote == 0 {
            match bytes[idx] {
                b'*' | b'?' => return true,
                b'[' => saw_bracket = true,
                b']' if saw_bracket => return true,
                b'{' => braces.push(false),
                b',' | b'.' if bytes[idx] == b',' || bytes.get(idx + 1) == Some(&b'.') => {
                    if let Some(top) = braces.last_mut() {
                        *top = true;
                    }
                }
                b'}' if braces.pop() == Some(true) => return true,
                _ => {}
            }
        }
        idx += 1;
    }
    false
}

/// Return whether an `env` operand can expand dynamically into command words or names.
pub fn is_dynamic_env_operand(tok: &Token) -> bool {
    tok.has_var_expansion || is_dynamic_program_raw(&tok.raw)
}

#[derive(Clone, Copy)]
enum ScanFrame {
    Param(u8),
    Bracket(usize),
    CmdSub(u8, usize),
}

fn scan_prompt_frames(bytes: &[u8]) -> (Vec<usize>, Vec<usize>) {
    let mut ends = vec![0usize; bytes.len()];
    let (mut param_starts, mut stack) = (Vec::new(), Vec::new());
    let (mut param_positions, mut cmd_positions) = (Vec::new(), Vec::new());
    let (mut idx, mut quote) = (0usize, 0u8);
    while idx < bytes.len() {
        if step_quote(bytes, &mut idx, &mut quote) {
            continue;
        }
        let b = bytes[idx];
        if matches!(quote, 0 | b'"') && b == b'$' {
            if bytes.get(idx + 1) == Some(&b'{') {
                param_starts.push(idx + 2);
                param_positions.push(stack.len());
                stack.push(ScanFrame::Param(quote));
                quote = 0;
                idx += 2;
                continue;
            }
            if bytes.get(idx + 1) == Some(&b'(') {
                cmd_positions.push(stack.len());
                stack.push(ScanFrame::CmdSub(quote, 0));
                quote = 0;
                idx += 2;
                continue;
            }
        }
        if quote != 0 {
            idx += 1;
            continue;
        }
        let in_cmd = cmd_positions
            .last()
            .copied()
            .is_some_and(|cp| param_positions.last().copied().is_none_or(|pp| cp > pp));
        match b {
            b'(' if in_cmd => {
                if let Some(pos) = cmd_positions.last().copied() {
                    if let ScanFrame::CmdSub(_, depth) = &mut stack[pos] {
                        *depth += 1;
                    }
                }
            }
            b')' if in_cmd => {
                if let Some(pos) = cmd_positions.last().copied() {
                    let done = match &mut stack[pos] {
                        ScanFrame::CmdSub(_, depth) if *depth > 0 => {
                            *depth -= 1;
                            false
                        }
                        _ => true,
                    };
                    if done {
                        cmd_positions.pop();
                        if let ScanFrame::CmdSub(saved, _) = stack[pos] {
                            quote = saved;
                        }
                        stack.truncate(pos);
                        while param_positions.last().copied().is_some_and(|pp| pp >= pos) {
                            param_positions.pop();
                        }
                    }
                }
            }
            b'[' if !in_cmd => stack.push(ScanFrame::Bracket(idx)),
            b']' if !in_cmd => {
                if let Some(ScanFrame::Bracket(open)) = stack.last().copied() {
                    stack.pop();
                    if idx > open + 1 {
                        ends[open] = idx + 1;
                    }
                }
            }
            b'}' if !in_cmd => {
                if let Some(pos) = param_positions.pop() {
                    if let ScanFrame::Param(saved) = stack[pos] {
                        quote = saved;
                    }
                    stack.truncate(pos);
                    while cmd_positions.last().copied().is_some_and(|cp| cp >= pos) {
                        cmd_positions.pop();
                    }
                }
            }
            _ => {}
        }
        idx += 1;
    }
    (ends, param_starts)
}

fn is_prompt_param_at(bytes: &[u8], bracket_end: &[usize], mut j: usize) -> Option<bool> {
    j += usize::from(bytes.get(j) == Some(&b'!'));
    let first = *bytes.get(j)?;
    if matches!(first, b'@' | b'*') {
        j += 1;
    } else if first.is_ascii_digit() {
        while bytes.get(j).is_some_and(u8::is_ascii_digit) {
            j += 1;
        }
    } else {
        j = scan_ident(bytes, j)?;
        if bytes.get(j) == Some(&b'[') {
            let end = *bracket_end.get(j)?;
            if end == 0 {
                return None;
            }
            j = end;
        }
    }
    Some(bytes.get(j..j + 3) == Some(b"@P}"))
}

/// Detect unquoted or double-quoted `${...@P}` prompt-expansion operators in a raw token.
pub fn has_prompt_expand(raw: &str) -> bool {
    if !raw.contains("@P}") {
        return false;
    }
    let bytes = raw.as_bytes();
    let (bracket_end, param_starts) = scan_prompt_frames(bytes);
    param_starts
        .into_iter()
        .any(|start| is_prompt_param_at(bytes, &bracket_end, start) == Some(true))
}

/// Return the first required value-taking short flag char in `arg` and its suffix, stopping on `opt_short_val`.
pub fn first_short_val_with_opt<'a>(
    arg: &'a str,
    short_val: &str,
    opt_short_val: &str,
) -> Option<(char, &'a str)> {
    let cluster = arg
        .strip_prefix('-')
        .filter(|s| !s.is_empty() && !s.starts_with('-'))?;
    for (pos, ch) in cluster.char_indices() {
        if !ch.is_ascii() {
            continue;
        }
        let b = ch as u8;
        if opt_short_val.as_bytes().contains(&b) {
            return None;
        }
        if short_val.as_bytes().contains(&b) {
            return Some((ch, &cluster[pos + ch.len_utf8()..]));
        }
    }
    None
}

/// Return the first value-taking short flag char in `arg` and its attached suffix, if any.
pub fn first_short_val<'a>(arg: &'a str, short_val: &str) -> Option<(char, &'a str)> {
    first_short_val_with_opt(arg, short_val, "")
}

/// Advance past wrapper flags and optional positional operand; returns `None` on missing option value.
pub fn skip_flags(
    args: &[Token],
    sv: &str,
    opt_sv: &str,
    lv: &str,
    skip_pos: bool,
) -> Option<usize> {
    let mut idx = 0usize;
    while let Some(arg) = args.get(idx).map(|t| t.value.as_str()) {
        if arg.starts_with("--") && arg != "--" && !arg.contains('=') {
            if has_word(lv, arg) {
                if idx + 1 >= args.len() {
                    return None;
                }
                idx += 2;
            } else if lv.split_ascii_whitespace().any(|opt| opt.starts_with(arg)) {
                return None;
            } else {
                idx += 1;
            }
        } else if arg == "--" {
            idx += 1;
            break;
        } else if first_short_val_with_opt(arg, sv, opt_sv).is_some_and(|(_, s)| s.is_empty()) {
            if idx + 1 >= args.len() {
                return None;
            }
            idx += 2;
        } else if arg.starts_with('-') && arg != "-" {
            idx += 1;
        } else {
            break;
        }
    }
    if skip_pos && idx < args.len() {
        idx += 1;
    }
    Some(idx)
}

/// Advance past `command` builtin flags; returns `None` for lookup-only `-v`/`-V`.
pub fn unwrap_command_builtin(tail: &[Token]) -> Option<usize> {
    let mut idx = 0usize;
    while let Some(arg) = tail.get(idx).map(|t| t.value.as_str()) {
        if arg == "--" {
            return Some(idx + 1);
        }
        let cl = arg.strip_prefix('-').filter(|s| !s.is_empty());
        if !cl.is_some_and(|s| s.bytes().all(|b| matches!(b, b'p' | b'v' | b'V'))) {
            break;
        }
        if cl.is_some_and(|s| s.bytes().any(|b| matches!(b, b'v' | b'V'))) {
            return None;
        }
        idx += 1;
    }
    Some(idx)
}

/// Extract the command string passed to a shell invocation via `-c`, if present.
pub fn nested_shell_command(args: &[Token]) -> Option<String> {
    let (mut idx, mut saw_c) = (0usize, false);
    while let Some(arg) = args.get(idx).map(|t| t.value.as_str()) {
        if matches!(arg, "--" | "-") {
            idx += 1;
            break;
        }
        if matches!(arg, "--rcfile" | "--init-file") {
            idx += 2;
        } else if arg.starts_with("--") {
            idx += 1;
        } else if matches!(arg.as_bytes().first(), Some(b'-' | b'+')) && arg.len() > 1 {
            let (p, cl) = (arg.as_bytes()[0], &arg[1..]);
            if cl.as_bytes()[0] == p {
                break;
            }
            let mut extra = 0usize;
            for ch in cl.chars() {
                if p == b'-' && ch == 'c' {
                    saw_c = true;
                } else if matches!(ch, 'o' | 'O') {
                    extra += 1;
                }
            }
            idx += 1 + extra;
        } else {
            break;
        }
    }
    saw_c.then(|| args.get(idx).map(|t| t.value.clone()))?
}

#[cfg(test)]
mod tests {
    use super::*;

    fn tok(raw: &str, value: &str) -> Token {
        Token {
            raw: raw.to_owned(),
            value: value.to_owned(),
            has_var_expansion: false,
        }
    }

    fn toks(vals: &[&str]) -> Vec<Token> {
        vals.iter().map(|s| tok(s, s)).collect()
    }

    #[test]
    fn basics_quotes_brackets_and_assignments() {
        assert!(has_word(SHELL_KEYWORDS, "coproc"));
        assert!(!has_word(SHELL_KEYWORDS, "copro"));
        assert_eq!(basename("/usr/bin/env"), "env");
        assert_eq!(basename("env"), "env");
        assert!(is_posix_ident("_a1") && !is_posix_ident("1a") && !is_posix_ident(""));
        assert_eq!(env_arg_name("A.B=1"), Some("A.B"));
        assert_eq!(env_arg_name("=1"), None);
        assert_eq!(skip_bracket(br#"b["]"]"#, 1), Some(6));
        assert_eq!(skip_bracket(br#"b[${i%]}]"#, 1), Some(9));
        assert_eq!(skip_bracket(b"b[]", 1), None);
        assert_eq!(skip_bracket(b"b[unclosed", 1), None);
        assert_eq!(assign_name(r#"b["]"]=1"#), Some("b"));
        assert_eq!(assign_name("arr[a[1]]+=x"), Some("arr"));
        assert_eq!(assign_name("arr[${i%}]=x"), Some("arr"));
        assert_eq!(assign_name("a[$(printf 0 ])]=x"), Some("a"));
        assert_eq!(assign_name("PATH+=:/bin"), Some("PATH"));
        assert_eq!(assign_name("b[]=1"), None);
        assert_eq!(assign_name("'b'=1"), None);
        assert_eq!(assign_name("+=x"), None);
        // Huge nested brackets and braces stay bounded without panic.
        let deep_br = format!("a{}{}", "[".repeat(512), "]".repeat(512));
        assert_eq!(skip_bracket(deep_br.as_bytes(), 1), Some(deep_br.len()));
        assert!(!is_dynamic_program_raw(&format!(
            "{}{}",
            "{".repeat(512),
            "}".repeat(512)
        )));
    }

    #[test]
    fn c6_builtins_and_adjacent_named_fd() {
        assert!(has_c6_builtin_operand(
            "export",
            &[tok("'BASH_ENV=./setup'", "BASH_ENV=./setup")]
        ));
        assert!(has_c6_builtin_operand("export", &toks(&["BASH_ENV"])));
        assert!(has_c6_builtin_operand(
            "declare",
            &[tok("-x", "-x"), tok("'PS4=$(id)'", "PS4=$(id)")]
        ));
        assert!(has_c6_builtin_operand(
            "typeset",
            &[tok("'PROMPT_COMMAND=id'", "PROMPT_COMMAND=id")]
        ));
        assert!(has_c6_builtin_operand(
            "readonly",
            &[tok("'ENV=./x'", "ENV=./x")]
        ));
        assert!(has_c6_builtin_operand(
            "local",
            &[tok("-x", "-x"), tok("BASH_ENV=./setup", "BASH_ENV=./setup")]
        ));
        assert!(has_c6_builtin_operand(
            "export",
            &[
                tok("--", "--"),
                tok("'BASH_ENV=./setup'", "BASH_ENV=./setup")
            ]
        ));
        assert!(!has_c6_builtin_operand(
            "echo",
            &[tok("'BASH_ENV=./setup'", "BASH_ENV=./setup")]
        ));
        assert!(!has_c6_builtin_operand(
            "export",
            &toks(&["-", "+", "FOO=1"])
        ));

        assert!(is_named_fd_prefix("{fd}"));
        assert!(!is_named_fd_prefix("{a,b}"));
        assert!(has_adjacent_named_fd("{fd}>o prog", "{fd}"));
        assert!(has_adjacent_named_fd(";{fd}>o prog", "{fd}"));
        assert!(has_adjacent_named_fd(":; {fd}<in prog", "{fd}"));
        assert!(has_adjacent_named_fd("({fd}>o prog)", "{fd}"));
        assert!(!has_adjacent_named_fd("echo foo\\ {fd}>out", "{fd}"));
        assert!(!has_adjacent_named_fd("{fd} prog >out", "{fd}"));
        assert!(!has_adjacent_named_fd(
            "echo '{fd}>o'; {fd} prog >out",
            "{fd}"
        ));
        assert!(!has_adjacent_named_fd("foo{fd}>o", "{fd}"));
        assert!(!has_adjacent_named_fd("{fd}>o", "{a,b}"));
    }

    #[test]
    fn dynamic_operands_prompt_expand_and_edge_cases() {
        for raw in ["./za*", "./zap?", "./[z]apx", "{a,b}", "{a..z}", "~/x"] {
            assert!(is_dynamic_program_raw(raw), "{raw}");
        }
        for raw in ["", "$", "'./za*'", "z\"ap\"x", "echo", "a.{b}", "\\~x"] {
            assert!(!is_dynamic_program_raw(raw), "{raw}");
        }
        let vtok = |raw: &str, value: &str, has_var_expansion: bool| Token {
            raw: raw.to_owned(),
            value: value.to_owned(),
            has_var_expansion,
        };
        for t in [
            vtok(r#"X="$@""#, "X=$@", true),
            vtok(r#"X="${arr[@]}""#, "X=${arr[@]}", true),
            vtok("PATH=$PATH", "PATH=$PATH", true),
            vtok("{echo,X=1}", "{echo,X=1}", false),
            vtok("$X=1", "$X=1", true),
        ] {
            assert!(is_dynamic_env_operand(&t), "{}", t.raw);
        }
        for t in [
            vtok("A.B=1", "A.B=1", false),
            vtok("FOO=1", "FOO=1", false),
            vtok("PATH='$PATH'", "PATH=$PATH", false),
        ] {
            assert!(!is_dynamic_env_operand(&t), "{}", t.raw);
        }
        for raw in [
            "${x@P}",
            "\"${x@P}\"",
            "${arr[0]@P}",
            r#"${arr["]"]@P}"#,
            r#""${arr["]"]@P}""#,
            "${arr[${i%}]@P}",
            "${arr[${i:-[}]@P}",
            "\"${arr[${i:-[}]@P}\"",
            r#""$(printf "it's")${x@P}""#,
            r#""$(printf "(it's)")${x@P}""#,
            r#""$(echo ${x@P})""#,
            r#""${a:-"it's"}${x@P}""#,
            "${arr[${x@P}]}",
            "${arr[a[1]]@P}",
            "${*@P}",
            "${@@P}",
            "${1@P}",
            "${!x@P}",
        ] {
            assert!(has_prompt_expand(raw), "{raw}");
        }
        for raw in [
            "",
            "$",
            "${",
            "'${x@P}'",
            "\\${x@P}",
            "\"${x:-user@P}\"",
            "${arr[]@P}",
            "${x@Q}",
            "${}",
        ] {
            assert!(!has_prompt_expand(raw), "{raw}");
        }
        let deep_p = format!("{}{}@P}}", "${a[".repeat(20_000), "]}".repeat(20_000));
        assert!(!has_prompt_expand(&deep_p));
        // Wrapper flag helpers.
        assert_eq!(first_short_val("-0n", "nPR"), Some(('n', "")));
        assert_eq!(first_short_val("-0n1", "nPR"), Some(('n', "1")));
        assert_eq!(
            skip_flags(&toks(&["-0n", "1", "rm"]), "n", "", "", false),
            Some(2)
        );
        assert_eq!(skip_flags(&toks(&["-0n"]), "n", "", "", false), None);
        let xargs_lv =
            "--arg-file --delimiter --max-args --max-procs --max-chars --process-slot-var";
        for args in [
            &["-in", "echo", "n"][..],
            &["-0in", "echo", "n"][..],
            &["-l2", "echo", "hi"][..],
            &["-en", "echo", "sample"][..],
            &["--max-lines", "echo", "hello"][..],
        ] {
            assert_eq!(
                skip_flags(&toks(args), "adEIJLnPRSs", "eil", xargs_lv, false),
                Some(1),
                "{args:?}"
            );
        }
        assert_eq!(
            skip_flags(
                &toks(&["--max-arg", "1", "echo", "hello"]),
                "adEIJLnPRSs",
                "eil",
                xargs_lv,
                false
            ),
            None
        );
        for args in [
            &["-0n", "1", "echo", "hi"][..],
            &["-I", "{}", "echo", "{}"][..],
        ] {
            assert_eq!(
                skip_flags(&toks(args), "adEIJLnPRSs", "eil", xargs_lv, false),
                Some(2)
            );
        }
        assert_eq!(unwrap_command_builtin(&toks(&["-pv", "cat"])), None);
        assert_eq!(unwrap_command_builtin(&toks(&["-p", "cat"])), Some(1));
        for (args, want) in [
            (
                &["-O", "extglob", "-co", "pipefail", "echo hi"][..],
                Some("echo hi"),
            ),
            (&["-oc", "pipefail", "echo hi"][..], Some("echo hi")),
            (&["-co", "pipefail", "echo hi"][..], Some("echo hi")),
            (
                &["-oOc", "pipefail", "extglob", "echo hi"][..],
                Some("echo hi"),
            ),
            (&["-c", "-", "echo hi"][..], Some("echo hi")),
            (&["-"][..], None),
            (&["-ocore", "script.sh"][..], None),
        ] {
            assert_eq!(
                nested_shell_command(&toks(args)).as_deref(),
                want,
                "{args:?}"
            );
        }
    }
}
