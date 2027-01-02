//! Command unwrapping, control-flow stripping, and pipeline awareness (stdlib only).
//! Known limits: indirect execution via `PS4='$(...)'` with `set -x`, `PROMPT_COMMAND`,
//! `BASH_ENV`, `ENV`, and `${x@P}` prompt expansion cannot be statically resolved; those
//! segments are flagged with `program_is_dynamic = true` so callers fail closed.
#![forbid(unsafe_code)]

use std::borrow::Cow;

use crate::guard_hooks::cmdline_scan::{
    assign_name, basename, env_arg_name, first_short_val, has_c6_builtin_operand,
    has_prompt_expand, has_word, is_c6_var, is_dynamic_env_operand, is_dynamic_program_raw,
    is_named_fd_prefix, skip_flags, step_quote, unwrap_command_builtin, SHELL_KEYWORDS,
    WRAPPER_SPECS,
};
use crate::guard_hooks::lex::{
    lex_command_at, validate_command_bytes, ParseError, RedirectKind, Redirection, Token,
    MAX_NESTING_DEPTH, MAX_SEGMENTS,
};

/// One unwrapped shell command segment extracted from a command line.
#[derive(Clone, Debug, Default, Eq, PartialEq)]
pub struct CommandSegment {
    pub program: String,
    pub args: Vec<String>,
    pub arg_tokens: Vec<Token>,
    pub raw_tokens: Vec<Token>,
    pub redirections: Vec<Redirection>,
    pub piped_to: Option<String>,
    pub program_is_dynamic: bool,
}

struct InnerSeg {
    seg: CommandSegment,
    top: bool,
    open: bool,
    in_open: bool,
}

#[derive(Clone, Copy)]
struct Dialect {
    allow_fn_kw: bool,
    allow_named_fd: bool,
}

impl Dialect {
    fn for_shell(base: &str) -> Self {
        Self {
            allow_fn_kw: base != "dash",
            allow_named_fd: !matches!(base, "sh" | "dash"),
        }
    }
}

enum UnwrapOutcome<'a> {
    Command {
        rest: Cow<'a, [Token]>,
        dynamic: bool,
    },
    Nested {
        cmd: String,
        depth: usize,
        dynamic: bool,
        dialect: Dialect,
    },
}

enum EnvStep {
    Advance(usize),
    Replaced(Vec<Token>),
    Stop,
}

/// Parse raw command bytes (validating size, UTF-8, and control characters) into unwrapped segments.
pub fn parse_command_bytes(raw: &[u8]) -> Result<Vec<CommandSegment>, ParseError> {
    let text = validate_command_bytes(raw)?;
    let top = Dialect::for_shell("bash");
    Ok(parse_inner(text, 0, &mut 0, top)?
        .into_iter()
        .map(|i| i.seg)
        .collect())
}

/// Parse a UTF-8 shell command line into unwrapped [`CommandSegment`] entries.
pub fn parse_command_line(command: &str) -> Result<Vec<CommandSegment>, ParseError> {
    parse_command_bytes(command.as_bytes())
}

fn is_stdin_redir(r: &Redirection) -> bool {
    matches!(
        r.kind,
        RedirectKind::Input | RedirectKind::Heredoc | RedirectKind::HereString
    ) && r.fd.is_none_or(|fd| fd == 0)
}

fn redir_seg(raw: Vec<Token>, redirs: Vec<Redirection>, dyn_f: bool) -> CommandSegment {
    CommandSegment {
        raw_tokens: raw,
        redirections: redirs,
        program_is_dynamic: dyn_f,
        ..Default::default()
    }
}

fn skip_sub_atom(bytes: &[u8], idx: &mut usize, depth_left: usize) -> bool {
    let (open, close) = match bytes.get(*idx..*idx + 2) {
        Some(b"$(") => (b'(', b')'),
        Some(b"${") => (b'{', b'}'),
        _ if bytes.get(*idx) == Some(&b'`') => {
            *idx += 1;
            while *idx < bytes.len() {
                let done = bytes[*idx] == b'`';
                *idx += 1 + usize::from(bytes[*idx] == b'\\' && *idx + 1 < bytes.len());
                if done {
                    break;
                }
            }
            return true;
        }
        _ => return false,
    };
    *idx += 2;
    let (mut depth, mut quote) = (1usize, 0u8);
    while *idx < bytes.len() && depth > 0 {
        if depth_left > 0 && matches!(quote, 0 | b'"') && skip_sub_atom(bytes, idx, depth_left - 1)
        {
            continue;
        }
        if step_quote(bytes, idx, &mut quote) {
            continue;
        }
        if quote == 0 {
            depth += usize::from(bytes[*idx] == open);
            depth -= usize::from(bytes[*idx] == close);
        }
        *idx += 1;
    }
    true
}

fn skip_redir_target(bytes: &[u8], idx: &mut usize) {
    *idx += match bytes.get(*idx..*idx + 2) {
        Some(b"&>") => 2 + usize::from(bytes.get(*idx + 2) == Some(&b'>')),
        Some(b"<<") => 2 + usize::from(matches!(bytes.get(*idx + 2), Some(b'-' | b'<'))),
        Some(b">>" | b">|" | b"<&" | b">&" | b"<>") => 2,
        _ => 1,
    };
    while bytes.get(*idx).is_some_and(|&b| matches!(b, b' ' | b'\t')) {
        *idx += 1;
    }
    let mut quote = 0u8;
    while *idx < bytes.len() {
        if step_quote(bytes, idx, &mut quote)
            || (matches!(quote, 0 | b'"') && skip_sub_atom(bytes, idx, MAX_NESTING_DEPTH))
        {
            continue;
        }
        if quote == 0
            && (bytes[*idx].is_ascii_whitespace()
                || matches!(bytes[*idx], b';' | b'|' | b'&' | b'(' | b')' | b'<' | b'>'))
        {
            break;
        }
        *idx += 1;
    }
}

fn find_unquoted_token(bytes: &[u8], start: usize, needle: &[u8]) -> Option<usize> {
    if needle.is_empty() {
        return None;
    }
    let at_sep = |b: u8| b.is_ascii_whitespace() || matches!(b, b';' | b'|' | b'&' | b'(' | b')');
    let mut at_bound = start == 0 || bytes.get(start - 1).is_some_and(|&b| at_sep(b));
    let (mut idx, mut quote) = (start, 0u8);
    while idx < bytes.len() {
        if quote == 0 && at_bound && bytes.get(idx..idx + needle.len()) == Some(needle) {
            return Some(idx);
        }
        if quote == 0 && at_bound && bytes[idx] == b'#' {
            while idx < bytes.len() && bytes[idx] != b'\n' {
                idx += 1;
            }
            at_bound = true;
            continue;
        }
        if quote == 0
            && (matches!(bytes[idx], b'<' | b'>') || bytes.get(idx..idx + 2) == Some(b"&>"))
        {
            skip_redir_target(bytes, &mut idx);
            at_bound = true;
            continue;
        }
        if matches!(quote, 0 | b'"') && skip_sub_atom(bytes, &mut idx, MAX_NESTING_DEPTH) {
            at_bound = false;
            continue;
        }
        if step_quote(bytes, &mut idx, &mut quote) {
            at_bound = false;
            continue;
        }
        if quote != 0 {
            at_bound = false;
            idx += 1;
            continue;
        }
        at_bound = at_sep(bytes[idx]);
        idx += 1;
    }
    None
}

fn strip_adjacent_named_fds<'a>(
    command: &str,
    scan_pos: &mut usize,
    tokens: &'a [Token],
    has_redirs: bool,
) -> Cow<'a, [Token]> {
    let bytes = command.as_bytes();
    let mut filtered: Option<Vec<Token>> = None;
    for (i, tok) in tokens.iter().enumerate() {
        let needle = tok.raw.as_bytes();
        let mut drop_tok = false;
        if let Some(pos) = find_unquoted_token(bytes, *scan_pos, needle) {
            let end = pos + needle.len();
            *scan_pos = end;
            drop_tok = has_redirs
                && is_named_fd_prefix(&tok.raw)
                && matches!(bytes.get(end), Some(b'<' | b'>'));
        }
        if drop_tok {
            if filtered.is_none() {
                filtered = Some(tokens[..i].to_vec());
            }
        } else if let Some(v) = filtered.as_mut() {
            v.push(tok.clone());
        }
    }
    match filtered {
        Some(v) => Cow::Owned(v),
        None => Cow::Borrowed(tokens),
    }
}

fn parse_inner(
    command: &str,
    depth: usize,
    total: &mut usize,
    dialect: Dialect,
) -> Result<Vec<InnerSeg>, ParseError> {
    let lexed = lex_command_at(command, depth)?;
    let mut nested_cmds: Vec<(String, usize)> = lexed
        .nested_commands
        .into_iter()
        .map(|cmd| (cmd, depth))
        .collect();
    let may_have_named_fd =
        dialect.allow_named_fd && (command.contains("}<") || command.contains("}>"));
    let mut scan_pos = 0usize;
    let mut cmd_prompt_cache: Option<bool> = None;
    let mut out = Vec::new();
    let mut slots = Vec::with_capacity(lexed.segments.len());

    for raw_seg in lexed.segments {
        let (tokens, redirs, pipe_out) = (raw_seg.tokens, raw_seg.redirections, raw_seg.pipe_out);
        let has_redirs = !redirs.is_empty();
        let effective = if may_have_named_fd {
            strip_adjacent_named_fds(command, &mut scan_pos, &tokens, has_redirs)
        } else {
            Cow::Borrowed(tokens.as_slice())
        };
        let prompt_dyn = tokens.iter().any(|t| has_prompt_expand(&t.raw))
            || (redirs
                .iter()
                .any(|r| r.has_unresolved_var && r.target.contains("@P}"))
                && *cmd_prompt_cache.get_or_insert_with(|| has_prompt_expand(command)));
        let start = out.len();
        match unwrap_segment(&effective, depth, dialect, &mut nested_cmds)? {
            UnwrapOutcome::Nested {
                cmd,
                depth: eff_depth,
                dynamic,
                dialect: child_dialect,
            } => {
                // Segments created inside recursive parse_inner are already counted in total.
                let mut sub = parse_inner(&cmd, eff_depth + 1, total, child_dialect)?;
                let is_dyn = dynamic || prompt_dyn;
                let mut needs_marker = is_dyn;
                if is_dyn {
                    for item in sub.iter_mut().filter(|i| i.top) {
                        item.seg.program_is_dynamic = true;
                        needs_marker = false;
                    }
                }
                let unmatched = attach_redirs(&mut sub, redirs);
                if needs_marker || !unmatched.is_empty() {
                    push_top(&mut out, redir_seg(tokens, unmatched, is_dyn), total)?;
                }
                out.extend(sub);
            }
            UnwrapOutcome::Command { rest, dynamic } => {
                let is_dyn = dynamic || prompt_dyn;
                if let Some((prog, args)) = rest.split_first() {
                    let seg = CommandSegment {
                        program: basename(&prog.value).to_owned(),
                        args: args.iter().map(|t| t.value.clone()).collect(),
                        arg_tokens: args.to_vec(),
                        raw_tokens: tokens,
                        redirections: redirs,
                        piped_to: None,
                        program_is_dynamic: is_dyn,
                    };
                    push_top(&mut out, seg, total)?;
                } else if !redirs.is_empty() || is_dyn {
                    push_top(&mut out, redir_seg(tokens, redirs, is_dyn), total)?;
                }
            }
        }
        slots.push((start, out.len(), pipe_out));
    }

    // Resolve pipes on raw segment slots before dropped lookup-only/empty segments can bridge them.
    for (idx, &(start, end, pipe_out)) in slots.iter().enumerate() {
        if !pipe_out {
            continue;
        }
        let target = slots.get(idx + 1).and_then(|&(ns, ne, _)| {
            let first = out[ns..ne].iter().find(|i| i.top)?;
            (!first.seg.program.is_empty()).then(|| first.seg.program.clone())
        });
        for item in out[start..end].iter_mut().filter(|i| i.open) {
            item.open = false;
            if item.seg.piped_to.is_none() {
                item.seg.piped_to = target.clone();
            }
        }
        if let Some(&(ns, ne, _)) = slots.get(idx + 1) {
            for item in out[ns..ne].iter_mut().filter(|i| i.top) {
                item.in_open = false;
            }
        }
    }

    for (nested, eff_depth) in nested_cmds {
        // Nested substitutions are not top-level output producers and are already counted.
        for mut item in parse_inner(&nested, eff_depth + 1, total, dialect)? {
            (item.top, item.open, item.in_open) = (false, false, false);
            out.push(item);
        }
    }
    Ok(out)
}

fn attach_redirs(sub: &mut [InnerSeg], redirs: Vec<Redirection>) -> Vec<Redirection> {
    let mut unmatched = Vec::new();
    for r in redirs {
        let is_stdin = is_stdin_redir(&r);
        let any_top = !is_stdin && r.fd.is_some_and(|fd| fd != 1);
        let mut hit = false;
        for item in sub.iter_mut() {
            let matches = if is_stdin {
                item.top && item.in_open
            } else if any_top {
                item.top
            } else {
                item.open
            };
            if matches {
                item.seg.redirections.push(r.clone());
                if is_stdin {
                    item.in_open = false;
                }
                hit = true;
            }
        }
        if !hit {
            unmatched.push(r);
        }
    }
    unmatched
}

fn push_top(out: &mut Vec<InnerSeg>, seg: CommandSegment, n: &mut usize) -> Result<(), ParseError> {
    *n += 1;
    if *n > MAX_SEGMENTS {
        return Err(ParseError::TooManySegments { max: MAX_SEGMENTS });
    }
    let in_open = !seg.redirections.iter().any(is_stdin_redir);
    out.push(InnerSeg {
        seg,
        top: true,
        open: true,
        in_open,
    });
    Ok(())
}

fn finish_cmd<'a>(
    tokens: &'a [Token],
    owned: Option<Vec<Token>>,
    off: usize,
    dynamic: bool,
) -> UnwrapOutcome<'a> {
    let rest = match owned {
        None => Cow::Borrowed(&tokens[off..]),
        Some(mut v) => Cow::Owned(v.split_off(off)),
    };
    UnwrapOutcome::Command { rest, dynamic }
}

fn unwrap_segment<'a>(
    tokens: &'a [Token],
    depth: usize,
    dialect: Dialect,
    nested_cmds: &mut Vec<(String, usize)>,
) -> Result<UnwrapOutcome<'a>, ParseError> {
    let mut owned: Option<Vec<Token>> = None;
    let (mut off, mut cur_depth, mut dynamic, mut at_shell_syntax) = (0usize, depth, false, true);
    loop {
        let cur: &[Token] = owned.as_deref().unwrap_or(tokens);
        let mut saw_assign = false;
        if at_shell_syntax {
            while let Some(tok) = cur.get(off) {
                if dialect.allow_fn_kw
                    && !saw_assign
                    && tok.raw == "function"
                    && cur.get(off + 2).is_some()
                {
                    off += 2;
                } else if let Some(name) = assign_name(&tok.raw) {
                    dynamic |= is_c6_var(name);
                    saw_assign = true;
                    off += 1;
                } else if !saw_assign && has_word(SHELL_KEYWORDS, &tok.value) {
                    off += 1;
                } else {
                    break;
                }
            }
        }
        let rest = &cur[off..];
        let Some(first) = rest.first() else {
            return Ok(finish_cmd(tokens, owned, off, dynamic));
        };
        let (base, tail) = (basename(&first.value), &rest[1..]);
        dynamic |= first.has_var_expansion || is_dynamic_program_raw(&first.raw);
        if let Some((_, sv, opt_sv, lv, sp)) = WRAPPER_SPECS.iter().find(|s| s.0 == base) {
            let Some(next) = skip_flags(tail, sv, opt_sv, lv, *sp) else {
                return Ok(finish_cmd(tokens, owned, off, true));
            };
            dynamic |= tail[..next].iter().any(is_dynamic_env_operand);
            off += 1 + next;
            if base == "sudo" {
                skip_env_assigns(cur, &mut off, &mut dynamic);
            }
            at_shell_syntax = at_shell_syntax && !saw_assign && first.raw == "time";
        } else if base == "env" {
            match unwrap_env(tail, &mut cur_depth, nested_cmds, &mut dynamic)? {
                EnvStep::Advance(next) => {
                    off += 1 + next;
                    at_shell_syntax = false;
                }
                EnvStep::Replaced(new_tokens) => {
                    owned = Some(new_tokens);
                    off = 0;
                    at_shell_syntax = false;
                }
                EnvStep::Stop => return Ok(finish_cmd(tokens, owned, off, dynamic)),
            }
        } else if base == "command" {
            let Some(next) = unwrap_command_builtin(tail) else {
                return Ok(finish_cmd(&[], None, 0, dynamic));
            };
            off += 1 + next;
            at_shell_syntax = false;
        } else if matches!(base, "sh" | "bash" | "zsh" | "dash" | "ksh") {
            let (cmd_opt, opts_dyn) = nested_shell_token(base, tail);
            dynamic |= opts_dyn;
            return Ok(match cmd_opt.filter(|t| !t.value.is_empty()) {
                Some(t) => UnwrapOutcome::Nested {
                    cmd: t.value.clone(),
                    depth: cur_depth,
                    dynamic: dynamic || t.has_var_expansion || is_dynamic_program_raw(&t.raw),
                    dialect: Dialect::for_shell(base),
                },
                None => finish_cmd(tokens, owned, off, dynamic),
            });
        } else {
            dynamic |= has_c6_builtin_operand(base, tail);
            return Ok(finish_cmd(tokens, owned, off, dynamic));
        }
    }
}

fn nested_shell_token<'a>(base: &str, args: &'a [Token]) -> (Option<&'a Token>, bool) {
    let (mut idx, mut saw_c, mut opts_dyn) = (0usize, false, false);
    while let Some(tok) = args.get(idx) {
        let arg = tok.value.as_str();
        if matches!(arg, "--" | "-") {
            idx += 1;
            break;
        }
        if matches!(arg, "--rcfile" | "--init-file") {
            opts_dyn |= args.get(idx + 1).is_some_and(is_dynamic_env_operand);
            idx += 2;
        } else if arg.starts_with("--") {
            opts_dyn |= is_dynamic_env_operand(tok);
            idx += 1;
        } else if matches!(arg.as_bytes().first(), Some(b'-' | b'+')) && arg.len() > 1 {
            let (p, cl) = (arg.as_bytes()[0], &arg[1..]);
            if cl.as_bytes()[0] == p {
                break;
            }
            opts_dyn |= is_dynamic_env_operand(tok);
            let mut extra = 0usize;
            for (pos, ch) in cl.char_indices() {
                if p == b'-' && ch == 'c' {
                    saw_c = true;
                } else if matches!(ch, 'o' | 'O') {
                    if base == "zsh" && pos + ch.len_utf8() < cl.len() {
                        break;
                    }
                    extra += 1;
                }
            }
            for step in 1..=extra {
                opts_dyn |= args.get(idx + step).is_some_and(is_dynamic_env_operand);
            }
            idx += 1 + extra;
        } else {
            break;
        }
    }
    if saw_c {
        (args.get(idx), opts_dyn)
    } else {
        opts_dyn |= args.get(idx).is_some_and(is_dynamic_env_operand);
        (None, opts_dyn)
    }
}

fn skip_env_assigns(cur: &[Token], idx: &mut usize, dynamic: &mut bool) {
    while let Some(tok) = cur.get(*idx) {
        if is_dynamic_env_operand(tok) {
            *dynamic = true;
            break;
        }
        let Some(name) = env_arg_name(&tok.value) else {
            break;
        };
        *dynamic |= is_c6_var(name);
        *idx += 1;
    }
}

fn next_static_env_val<'a>(cur: &'a [Token], idx: usize, dynamic: &mut bool) -> Option<&'a Token> {
    let tok = cur.get(idx + 1)?;
    if is_dynamic_env_operand(tok) {
        *dynamic = true;
        return None;
    }
    Some(tok)
}

fn env_step_at(owned: Option<Vec<Token>>, idx: usize) -> EnvStep {
    match owned {
        None => EnvStep::Advance(idx),
        Some(mut v) => EnvStep::Replaced(v.split_off(idx)),
    }
}

fn is_static_env_flag(arg: &str) -> bool {
    if matches!(
        arg,
        "-" | "--ignore-environment"
            | "--null"
            | "--debug"
            | "--block-signal"
            | "--default-signal"
            | "--ignore-signal"
            | "--list-signal-handling"
    ) {
        return true;
    }
    if let Some((k, _)) = arg.strip_prefix("--").and_then(|s| s.split_once('=')) {
        return matches!(
            k,
            "unset" | "chdir" | "argv0" | "block-signal" | "default-signal" | "ignore-signal"
        );
    }
    let Some(cl) = arg
        .strip_prefix('-')
        .filter(|s| !s.is_empty() && !s.starts_with('-'))
    else {
        return false;
    };
    for (i, b) in cl.bytes().enumerate() {
        if matches!(b, b'u' | b'C' | b'a' | b'P') {
            return i + 1 < cl.len();
        }
        if !matches!(b, b'i' | b'0' | b'v') {
            return false;
        }
    }
    true
}

fn unwrap_env(
    args: &[Token],
    cur_depth: &mut usize,
    nested_cmds: &mut Vec<(String, usize)>,
    dynamic: &mut bool,
) -> Result<EnvStep, ParseError> {
    let (mut owned, mut idx) = (None::<Vec<Token>>, 0usize);
    loop {
        let cur: &[Token] = owned.as_deref().unwrap_or(args);
        let Some(tok) = cur.get(idx) else {
            return Ok(match owned {
                None => EnvStep::Advance(idx),
                Some(_) => EnvStep::Replaced(Vec::new()),
            });
        };
        let arg = tok.value.as_str();
        if arg == "--" {
            idx += 1;
            skip_env_assigns(cur, &mut idx, dynamic);
            return Ok(env_step_at(owned, idx));
        }
        if is_dynamic_env_operand(tok) {
            *dynamic = true;
            return Ok(env_step_at(owned, idx));
        }
        let split = if let Some(val) = arg.strip_prefix("--split-string=") {
            Some((val.to_owned(), 1))
        } else if let Some(('S', suf)) =
            first_short_val(arg, "uCSaP").filter(|(_, s)| !s.is_empty())
        {
            Some((suf.to_owned(), 1))
        } else if arg == "--split-string" || first_short_val(arg, "uCSaP") == Some(('S', "")) {
            let Some(t) = next_static_env_val(cur, idx, dynamic) else {
                return Ok(EnvStep::Stop);
            };
            Some((t.value.clone(), 2))
        } else {
            None
        };
        if let Some((raw, consume)) = split {
            *cur_depth += 1;
            let mut combined = split_env_string(&raw, *cur_depth, nested_cmds)?;
            combined.extend_from_slice(&cur[idx + consume..]);
            (owned, idx) = (Some(combined), 0);
        } else if matches!(arg, "--unset" | "--chdir" | "--argv0")
            || first_short_val(arg, "uCaP").is_some_and(|(_, s)| s.is_empty())
        {
            if next_static_env_val(cur, idx, dynamic).is_none() {
                return Ok(EnvStep::Stop);
            }
            idx += 2;
        } else if env_arg_name(arg).is_some() {
            skip_env_assigns(cur, &mut idx, dynamic);
            return Ok(env_step_at(owned, idx));
        } else if is_static_env_flag(arg) {
            idx += 1;
        } else if arg.starts_with('-') {
            *dynamic = true;
            return Ok(EnvStep::Stop);
        } else {
            return Ok(env_step_at(owned, idx));
        }
    }
}

fn split_env_string(
    raw: &str,
    depth: usize,
    nested: &mut Vec<(String, usize)>,
) -> Result<Vec<Token>, ParseError> {
    let lexed = lex_command_at(raw, depth)?;
    nested.extend(lexed.nested_commands.into_iter().map(|cmd| (cmd, depth)));
    match lexed.segments.as_slice() {
        [] => Ok(Vec::new()),
        [seg] if !seg.pipe_out && seg.redirections.is_empty() => Ok(seg.tokens.clone()),
        _ => Err(ParseError::InvalidEscape { offset: 0 }),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::guard_hooks::lex::MAX_COMMAND_BYTES;

    fn ok(cmd: &str) -> Vec<CommandSegment> {
        parse_command_line(cmd).unwrap()
    }
    fn first(cmd: &str) -> CommandSegment {
        ok(cmd).into_iter().next().unwrap()
    }
    fn progs(cmd: &str) -> Vec<String> {
        ok(cmd).into_iter().map(|s| s.program).collect()
    }

    #[test]
    fn g1_keywords_wrappers_and_nested_shells() {
        let if_s = parse_command_line("if true; then rm -rf /; fi").unwrap();
        assert_eq!((if_s[1].program.as_str(), if_s[1].args.len()), ("rm", 2));
        for cmd in [
            "for f in *; do rm -rf /; done",
            "if false; then echo a; elif true; then rm -rf /; else echo b; fi",
            "while true; do rm -rf /; done",
            "until false; do rm -rf /; done",
            "case $x in a) rm -rf /;; esac",
            "{ rm -rf /; }",
            "! rm -rf /",
            "coproc rm -rf /",
            "FOO=1 BAR=baz /bin/rm -rf /tmp/x",
            "sh -c 'rm -rf /'",
            "bash -lc 'rm -rf /'",
            "zsh -c 'rm -rf /'",
            "dash -c 'rm -rf /'",
            "ksh -c 'rm -rf /'",
            "bash -o pipefail -c 'rm -rf /'",
            "echo $(rm -rf /)",
            "echo \"$(rm -rf /)\"",
            "echo `rm -rf /`",
            "echo \"`rm -rf /`\"",
            "cat <(rm -rf /)",
            "tee >(rm -rf /)",
            "(rm -rf /)",
        ] {
            assert!(progs(cmd).contains(&"rm".to_owned()), "{cmd}");
        }
        for cmd in [
            "timeout 5 rm -rf /",
            "xargs -0 -I{} -n 1 rm -rf",
            "env -i -u PATH FOO=1 rm -rf /",
            "env -S 'rm -rf /'",
            "command -p rm -rf /",
            "sudo -u root -E rm -rf /",
            "env -i sudo -u root timeout 5 nice -n 5 rm -rf /",
        ] {
            assert_eq!(first(cmd).program, "rm", "{cmd}");
        }
        assert!(parse_command_line("command -v rm").unwrap().is_empty());
        assert_eq!(progs("bash script.sh -c 'rm -rf /'"), vec!["bash"]);
        assert!(!progs("echo hi # rm -rf /").contains(&"rm".to_owned()));
        assert_eq!(first("FOO=1 > .env").redirections[0].target, ".env");
    }

    #[test]
    fn g9_tracks_piped_to_unwrapped_destination() {
        assert_eq!(first("echo DROP TABLE").piped_to, None);
        let p = parse_command_line("echo DROP TABLE | psql").unwrap();
        assert_eq!(p[0].piped_to.as_deref(), Some("psql"));
        assert_eq!(p[1].piped_to, None);
        let e = first("echo hi |& env FOO=1 sudo -u postgres psql");
        assert_eq!(e.piped_to.as_deref(), Some("psql"));
        let s = first("sh -c 'echo x' | psql");
        assert_eq!(s.piped_to.as_deref(), Some("psql"));
        let ch = parse_command_line("echo $(id) | cat && ls").unwrap();
        assert_eq!(ch[0].piped_to.as_deref(), Some("cat"));
        assert_eq!((&*ch[2].program, &*ch[3].program), ("ls", "id"));
        assert_eq!(ch[3].piped_to, None);
    }

    #[test]
    fn enforces_limits_and_no_double_counting() {
        let (mut d_sh, mut d_env) = ("true".to_owned(), "echo hi".to_owned());
        for _ in 0..=MAX_NESTING_DEPTH {
            d_sh = format!("sh -c '{}'", d_sh.replace('\'', "'\\''"));
            d_env = format!("env -S '{}'", d_env.replace('\'', "'\\''"));
        }
        let max = MAX_NESTING_DEPTH;
        let max_e = Err(ParseError::NestingTooDeep { max });
        let mut mixed = "sh -c 'echo hi'".to_owned();
        for _ in 0..MAX_NESTING_DEPTH {
            mixed = format!("env -S '{}'", mixed.replace('\'', "'\\''"));
        }
        for bad in [d_sh, d_env, mixed] {
            assert_eq!(parse_command_line(&bad), max_e, "{bad}");
        }
        let n = MAX_SEGMENTS / 2 + 20;
        let rep = |k| vec!["echo a"; k].join("; ");
        let max_s = Err(ParseError::TooManySegments { max: MAX_SEGMENTS });
        assert_eq!(parse_command_line(&rep(MAX_SEGMENTS + 1)), max_s);
        let nested = format!("sh -c \"sh -c '{}'\"", rep(n));
        assert_eq!(parse_command_line(&nested).unwrap().len(), n);
    }

    #[test]
    fn attacker_checklist_and_nested_pipe_regressions() {
        let p = ok("sh -c 'echo $(id)' | cat");
        assert!(p[0].program == "echo" && p[0].piped_to.as_deref() == Some("cat"));
        assert!(p[1].program == "id" && p[1].piped_to.is_none());
        for s in [
            ok("sh -c 'echo $(id)' > /etc/hosts"),
            ok("sh -c 'command -v $(id)' > /etc/hosts"),
        ] {
            assert_eq!(s[0].redirections[0].target, "/etc/hosts");
            assert!(s[1].program == "id" && s[1].redirections.is_empty());
        }
        let m = ok("sh -c 'echo a; echo b' | psql");
        assert!(m[..2].iter().all(|s| s.piped_to.as_deref() == Some("psql")));
        let seq = ok("sh -c 'true; cat' < input");
        assert!(seq[..2].iter().all(|s| s.redirections[0].target == "input"));
        let pi = ok("sh -c 'true | cat' < input");
        assert!(pi[0].redirections[0].target == "input" && pi[1].redirections.is_empty());
        let oi = ok("sh -c 'cat < own; wc' < outer");
        assert!(oi[0].redirections[0].target == "own" && oi[1].redirections[0].target == "outer");
        for cmd in [
            "sh -c 'echo a | command -v cat' | psql",
            "echo hi | sh -c 'command -v $(id)'",
            "echo hi | command -v cat; psql",
            "echo hi | command -pv cat; psql",
            "echo hi | command -v cat | psql",
        ] {
            assert_eq!(first(cmd).piped_to, None, "{cmd}");
        }
        let ds = first("env --default-signal echo hello");
        assert!(ds.program == "echo" && ds.args == ["hello"] && !ds.program_is_dynamic);
        assert!(progs("env -S 'FOO=$(id) echo hi'").contains(&"id".to_owned()));
        for bad in [
            "env -S 'echo a; echo b'",
            "env -S 'echo a > /tmp/x'",
            "env -S 'echo a | sh'",
            "env -S \"'unclosed\"",
        ] {
            assert!(parse_command_line(bad).is_err(), "{bad}");
        }
        assert!(first("xargs --max-arg 1 echo hello").program_is_dynamic);
        for (cmd, p, a) in [
            ("X=1 function f echo", "function", &["f", "echo"][..]),
            ("dash -c 'function f echo'", "function", &["f", "echo"][..]),
            ("dash -c '{fd}>out echo'", "{fd}", &["echo"][..]),
            ("env X=1 -S 'echo hi'", "-S", &["echo hi"][..]),
        ] {
            let s = first(cmd);
            assert!(
                s.program == p && s.args == a && !s.program_is_dynamic,
                "{cmd}"
            );
        }
        let b = parse_command_bytes;
        assert_eq!(b(&[0xff]), Err(ParseError::InvalidUtf8));
        let cc = Err(ParseError::ControlChar { code: 0, offset: 4 });
        assert_eq!(b(b"echo\0hi"), cc);
        let (len, max) = (MAX_COMMAND_BYTES + 1, MAX_COMMAND_BYTES);
        let tl = Err(ParseError::InputTooLarge { len, max });
        assert_eq!(b(&vec![b'a'; len]), tl);
        let last = first(&format!("{}echo ok", "nohup ".repeat(2000)));
        assert!(last.program == "echo" && last.args == ["ok"]);
    }

    #[test]
    fn fuzz_c1_through_c6_and_ocr_regressions() {
        let chk = |cmd: &str, p: &str, a: &[&str], dyn_f: bool| {
            let s = first(cmd);
            assert!(
                s.program == p && s.args == a && s.program_is_dynamic == dyn_f,
                "{cmd}"
            );
        };
        for cmd in [
            "b[0]=1 prog a",
            "b[0]+=1 prog a",
            "arr[a[1]]+=x prog a",
            "arr[${i%]}]=x prog a",
            "{fd}>o prog a",
            "exec -a n {fd}>o prog a",
            "env -u X {fd}>o prog a",
            "env -u {fd}>out X prog a",
            "nice {fd}>o prog a",
            "function f { prog a; }; f",
            "env -P /usr/bin prog a",
            "env -P/usr/bin prog a",
            "time b=1 prog a",
            "sudo -u root FOO=bar prog a",
        ] {
            chk(cmd, "prog", &["a"], false);
        }
        let fp = ok("function f() { prog a; }; f");
        assert!(fp
            .iter()
            .any(|s| s.program == "prog" && s.args == ["a"] && !s.program_is_dynamic));
        chk("bash -oc pipefail 'echo hi'", "echo", &["hi"], false);
        chk("bash -c - 'echo hi'", "echo", &["hi"], false);
        chk("zsh -oerrexit -c 'echo hi'", "echo", &["hi"], false);
        for (cmd, p, a) in [
            ("{prog,a}", "{prog,a}", &[][..]),
            ("'{fd}'>o prog a", "{fd}", &["prog", "a"][..]),
            ("{fd} prog >out", "{fd}", &["prog"][..]),
            ("env function prog", "function", &["prog"][..]),
            ("/usr/bin/time X=1 prog", "X=1", &["prog"][..]),
            ("env time X=1 prog", "X=1", &["prog"][..]),
            ("b[]=1 prog a", "b[]=1", &["prog", "a"][..]),
            ("echo > out {fd} prog", "echo", &["{fd}", "prog"][..]),
        ] {
            let s = first(cmd);
            assert!(s.program == p && s.args == a, "{cmd}: {s:?}");
        }
        let fd_mix = ok("{fd} prog >out; {fd}>o echo hi");
        assert!(fd_mix[0].program == "{fd}" && fd_mix[0].args == ["prog"]);
        assert!(fd_mix[1].program == "echo" && fd_mix[1].args == ["hi"]);
        for (cmd, p0, t0) in [
            ("echo > {fd}; {fd}>out prog a", "echo", "{fd}"),
            ("cat < {fd}; {fd}>out prog a", "cat", "{fd}"),
            (
                "echo >$(printf {fd}); {fd}>out prog a",
                "echo",
                "$(printf {fd})",
            ),
            (
                r#"echo >"$(printf " {fd} ")"; {fd}>out prog a"#,
                "echo",
                r#"$(printf " {fd} ")"#,
            ),
        ] {
            let v = ok(cmd);
            let (t, u) = (&v[0].redirections[0].target, &v[1].redirections[0].target);
            assert!(
                v[0].program == p0 && t == t0 && v[1].program == "prog" && u == "out",
                "{cmd}"
            );
        }
        let be = ok("BASH_ENV=x sh -c 'X=1' >out");
        assert!(be.len() == 1 && be[0].program_is_dynamic && be[0].redirections[0].target == "out");
        for cmd in [
            "./pro* a",
            "./[p]rog a",
            "./pro? a",
            "{prog,a}",
            "~+/zapx a",
            "PS4='$(id)'; set -x; :",
            "PROMPT_COMMAND='id'",
            "BASH_ENV=x",
            "ENV=x",
            "env BASH_ENV=x bash",
            "sudo -u root BASH_ENV=x prog a",
            "export 'BASH_ENV=./setup'",
            "local -x BASH_ENV=./setup",
            "declare -x 'PS4=$(id)'",
            "typeset 'PROMPT_COMMAND=id'",
            "readonly 'ENV=./x'",
            "x='$(id)'; : ${x@P}",
            ": \"${x@P}\"",
            ": >\"${x@P}\"",
            ": >\"'${x@P}'\"",
            ": >\"\\\"${x@P}\"",
            "echo \"${arr[0]@P}\"",
            r#"echo "${arr["]"]@P}""#,
            "echo \"${arr[${i:-[}]@P}\"",
            "echo \"${*@P}\"",
            "echo \"${@@P}\"",
        ] {
            assert!(ok(cmd).iter().any(|s| s.program_is_dynamic), "{cmd}");
        }
        for cmd in [
            "env {echo,X=1} true",
            "env -- {echo,X=1} true",
            "env X=\"$@\" true",
            "env X=$v true",
            "env -u \"$@\" true",
            "env -S \"$cmd\"",
            "sudo -u root {echo,X=1} true",
            "sudo -u root X=\"$@\" true",
        ] {
            let s = first(cmd);
            assert!(s.program_is_dynamic && s.program != "true", "{cmd}: {s:?}");
        }
        for (cmd, want) in [
            ("sudo -u \"$@\" true", "true"),
            ("bash -o \"$@\"", "bash"),
            ("bash \"$@\"", "bash"),
            ("env --chd /tmp prog a", "env"),
            ("./*/bash -c 'echo ok'", "echo"),
            ("bash -c \"echo $extra\"", "echo"),
            ("bash -o \"$@\" -c 'echo hi'", "echo"),
        ] {
            let s = first(cmd);
            assert!(s.program == want && s.program_is_dynamic, "{cmd}: {s:?}");
        }
        for safe in [
            "'./pro*' a",
            "z\"ap\"x a",
            "echo '${x@P}'",
            "echo PS4=foo",
            "echo 'BASH_ENV=./setup'",
            ": >'${x@P}'",
            ": >\"$dir/\\${x@P}\"",
            "echo \"${x:-user@P}\"",
            "bash -c 'echo $extra'",
            "bash -c \"echo hello\"",
        ] {
            assert!(!first(safe).program_is_dynamic, "{safe}");
        }
    }
}
