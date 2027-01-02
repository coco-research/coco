//! Command unwrapping, control-flow stripping, and pipeline awareness (stdlib only).
#![forbid(unsafe_code)]

use std::borrow::Cow;

use crate::guard_hooks::lex::{
    lex_command_at, validate_command_bytes, ParseError, RedirectKind, Redirection, Token,
    MAX_SEGMENTS,
};

const SHELL_KEYWORDS: &str =
    "if then elif else fi for in do done while until case esac { } ! coproc";

// (program, short value flag chars, long value flags, skip first positional arg)
const WRAPPER_SPECS: &[(&str, &str, &str, bool)] = &[
    ("timeout", "ks", "--kill-after --signal", true),
    (
        "xargs",
        "adEIJLnPRSs",
        "--arg-file --delimiter --max-args --max-procs --max-chars --process-slot-var",
        false,
    ),
    ("nice", "n", "--adjustment", false),
    ("nohup", "", "", false),
    ("builtin", "", "", false),
    ("time", "fo", "--format --output", false),
    ("exec", "a", "", false),
    ("doas", "uC", "", false),
    ("caffeinate", "tw", "", false),
    ("stdbuf", "ioe", "--input --output --error", false),
    (
        "sudo",
        "ughprtCDRTU",
        "--user --group --host --prompt --role --type --close-from --chdir --chroot --command-timeout --other-user",
        false,
    ),
];

/// One unwrapped shell command segment extracted from a command line.
#[derive(Clone, Debug, Default, Eq, PartialEq)]
pub struct CommandSegment {
    pub program: String,
    pub args: Vec<String>,
    pub arg_tokens: Vec<Token>,
    pub raw_tokens: Vec<Token>,
    pub redirections: Vec<Redirection>,
    pub piped_to: Option<String>,
}

struct InnerSeg {
    seg: CommandSegment,
    top: bool,
    open: bool,
    in_open: bool,
}

enum UnwrapOutcome<'a> {
    Command(Cow<'a, [Token]>),
    Nested { cmd: String, depth: usize },
}

enum EnvStep {
    Advance(usize),
    Replaced(Vec<Token>),
    Stop,
}

/// Parse raw command bytes (validating size, UTF-8, and control characters) into unwrapped segments.
pub fn parse_command_bytes(raw: &[u8]) -> Result<Vec<CommandSegment>, ParseError> {
    let text = validate_command_bytes(raw)?;
    Ok(parse_inner(text, 0, &mut 0)?
        .into_iter()
        .map(|i| i.seg)
        .collect())
}

/// Parse a UTF-8 shell command line into unwrapped [`CommandSegment`] entries.
pub fn parse_command_line(command: &str) -> Result<Vec<CommandSegment>, ParseError> {
    parse_command_bytes(command.as_bytes())
}

fn has_word(list: &str, needle: &str) -> bool {
    list.split_ascii_whitespace().any(|w| w == needle)
}

fn is_stdin_redir(r: &Redirection) -> bool {
    matches!(
        r.kind,
        RedirectKind::Input | RedirectKind::Heredoc | RedirectKind::HereString
    ) && r.fd.is_none_or(|fd| fd == 0)
}

fn redir_seg(raw_tokens: Vec<Token>, redirections: Vec<Redirection>) -> CommandSegment {
    CommandSegment {
        raw_tokens,
        redirections,
        ..Default::default()
    }
}

fn parse_inner(
    command: &str,
    depth: usize,
    total: &mut usize,
) -> Result<Vec<InnerSeg>, ParseError> {
    let lexed = lex_command_at(command, depth)?;
    let mut nested_cmds: Vec<(String, usize)> = lexed
        .nested_commands
        .into_iter()
        .map(|cmd| (cmd, depth))
        .collect();
    let mut out = Vec::new();
    let mut slots = Vec::with_capacity(lexed.segments.len());

    for raw_seg in lexed.segments {
        let (tokens, redirs, pipe_out) = (raw_seg.tokens, raw_seg.redirections, raw_seg.pipe_out);
        let start = out.len();
        match unwrap_segment(&tokens, depth, &mut nested_cmds)? {
            UnwrapOutcome::Nested {
                cmd,
                depth: eff_depth,
            } => {
                // Segments created inside recursive parse_inner are already counted in total.
                let mut sub = parse_inner(&cmd, eff_depth + 1, total)?;
                let unmatched = attach_redirs(&mut sub, redirs);
                if !unmatched.is_empty() {
                    push_top(&mut out, redir_seg(tokens, unmatched), total)?;
                }
                out.extend(sub);
            }
            UnwrapOutcome::Command(rest) => {
                if let Some((prog, args)) = rest.split_first() {
                    let seg = CommandSegment {
                        program: basename(&prog.value).to_owned(),
                        args: args.iter().map(|t| t.value.clone()).collect(),
                        arg_tokens: args.to_vec(),
                        raw_tokens: tokens,
                        redirections: redirs,
                        piped_to: None,
                    };
                    push_top(&mut out, seg, total)?;
                } else if !redirs.is_empty() {
                    push_top(&mut out, redir_seg(tokens, redirs), total)?;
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
        for mut item in parse_inner(&nested, eff_depth + 1, total)? {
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

fn push_top(
    out: &mut Vec<InnerSeg>,
    seg: CommandSegment,
    total: &mut usize,
) -> Result<(), ParseError> {
    *total += 1;
    if *total > MAX_SEGMENTS {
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

fn finish_cmd<'a>(tokens: &'a [Token], owned: Option<Vec<Token>>, off: usize) -> UnwrapOutcome<'a> {
    let cmd = match owned {
        None => Cow::Borrowed(&tokens[off..]),
        Some(mut v) => Cow::Owned(v.split_off(off)),
    };
    UnwrapOutcome::Command(cmd)
}

fn unwrap_segment<'a>(
    tokens: &'a [Token],
    depth: usize,
    nested_cmds: &mut Vec<(String, usize)>,
) -> Result<UnwrapOutcome<'a>, ParseError> {
    let mut owned: Option<Vec<Token>> = None;
    let (mut off, mut cur_depth) = (0usize, depth);
    loop {
        let cur: &[Token] = owned.as_deref().unwrap_or(tokens);
        while cur
            .get(off)
            .is_some_and(|t| has_word(SHELL_KEYWORDS, &t.value) || is_env_assignment(&t.value))
        {
            off += 1;
        }
        let rest = &cur[off..];
        let Some(first) = rest.first() else {
            return Ok(finish_cmd(tokens, owned, off));
        };
        let (base, tail) = (basename(&first.value), &rest[1..]);
        if let Some((_, sv, lv, sp)) = WRAPPER_SPECS.iter().find(|s| s.0 == base) {
            let Some(next) = skip_flags(tail, sv, lv, *sp) else {
                return Ok(finish_cmd(tokens, owned, off));
            };
            off += 1 + next;
        } else if base == "env" {
            match unwrap_env(tail, &mut cur_depth, nested_cmds)? {
                EnvStep::Advance(next) => off += 1 + next,
                EnvStep::Replaced(new_tokens) => {
                    owned = Some(new_tokens);
                    off = 0;
                }
                EnvStep::Stop => return Ok(finish_cmd(tokens, owned, off)),
            }
        } else if base == "command" {
            let Some(next) = unwrap_command_builtin(tail) else {
                return Ok(UnwrapOutcome::Command(Cow::Owned(Vec::new())));
            };
            off += 1 + next;
        } else if matches!(base, "sh" | "bash" | "zsh" | "dash" | "ksh") {
            return Ok(match nested_shell_command(tail).filter(|s| !s.is_empty()) {
                Some(cmd) => UnwrapOutcome::Nested {
                    cmd,
                    depth: cur_depth,
                },
                None => finish_cmd(tokens, owned, off),
            });
        } else {
            return Ok(finish_cmd(tokens, owned, off));
        }
    }
}

fn first_short_val<'a>(arg: &'a str, short_val: &str) -> Option<(char, &'a str)> {
    let cluster = arg
        .strip_prefix('-')
        .filter(|s| !s.is_empty() && !s.starts_with('-'))?;
    cluster.char_indices().find_map(|(pos, ch)| {
        (ch.is_ascii() && short_val.as_bytes().contains(&(ch as u8)))
            .then(|| (ch, &cluster[pos + ch.len_utf8()..]))
    })
}

fn skip_flags(args: &[Token], sv: &str, lv: &str, skip_pos: bool) -> Option<usize> {
    let mut idx = 0usize;
    while let Some(arg) = args.get(idx).map(|t| t.value.as_str()) {
        if arg == "--" {
            idx += 1;
            break;
        }
        if has_word(lv, arg) || first_short_val(arg, sv).is_some_and(|(_, s)| s.is_empty()) {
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

fn is_env_arg_assignment(word: &str) -> bool {
    word.find('=').is_some_and(|i| i > 0)
}

fn unwrap_env(
    args: &[Token],
    cur_depth: &mut usize,
    nested_cmds: &mut Vec<(String, usize)>,
) -> Result<EnvStep, ParseError> {
    let mut owned: Option<Vec<Token>> = None;
    let mut idx = 0usize;
    loop {
        let cur: &[Token] = owned.as_deref().unwrap_or(args);
        let Some(arg) = cur.get(idx).map(|t| t.value.as_str()) else {
            return Ok(match owned {
                None => EnvStep::Advance(idx),
                Some(_) => EnvStep::Replaced(Vec::new()),
            });
        };
        if arg == "--" {
            idx += 1;
            while cur
                .get(idx)
                .is_some_and(|t| is_env_arg_assignment(&t.value))
            {
                idx += 1;
            }
            return Ok(match owned {
                None => EnvStep::Advance(idx),
                Some(mut v) => EnvStep::Replaced(v.split_off(idx)),
            });
        }
        let split = if let Some(val) = arg.strip_prefix("--split-string=") {
            Some((val.to_owned(), 1))
        } else if let Some(('S', suf)) = first_short_val(arg, "uCaS").filter(|(_, s)| !s.is_empty())
        {
            Some((suf.to_owned(), 1))
        } else if arg == "--split-string" || first_short_val(arg, "uCaS") == Some(('S', "")) {
            let Some(t) = cur.get(idx + 1) else {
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
            owned = Some(combined);
            idx = 0;
        } else if matches!(arg, "--unset" | "--chdir" | "--argv0")
            || first_short_val(arg, "uCa").is_some_and(|(_, s)| s.is_empty())
        {
            if idx + 1 >= cur.len() {
                return Ok(EnvStep::Stop);
            }
            idx += 2;
        } else if arg.starts_with('-') || is_env_arg_assignment(arg) {
            idx += 1;
        } else {
            return Ok(match owned {
                None => EnvStep::Advance(idx),
                Some(mut v) => EnvStep::Replaced(v.split_off(idx)),
            });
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

fn unwrap_command_builtin(tail: &[Token]) -> Option<usize> {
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

fn nested_shell_command(args: &[Token]) -> Option<String> {
    let (mut idx, mut saw_c) = (0usize, false);
    while let Some(arg) = args.get(idx).map(|t| t.value.as_str()) {
        if arg == "--" {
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
            let mut next = false;
            for (pos, ch) in cl.char_indices() {
                if p == b'-' && ch == 'c' {
                    saw_c = true;
                } else if matches!(ch, 'o' | 'O') {
                    next = pos + ch.len_utf8() == cl.len();
                    break;
                }
            }
            idx += if next { 2 } else { 1 };
        } else {
            break;
        }
    }
    saw_c.then(|| args.get(idx).map(|t| t.value.clone()))?
}

fn is_env_assignment(word: &str) -> bool {
    let Some((name, _)) = word.split_once('=') else {
        return false;
    };
    let mut chars = name.strip_suffix('+').unwrap_or(name).chars();
    chars
        .next()
        .is_some_and(|c| c.is_ascii_alphabetic() || c == '_')
        && chars.all(|c| c.is_ascii_alphanumeric() || c == '_')
}

fn basename(program: &str) -> &str {
    program.rsplit('/').next().unwrap_or(program)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::guard_hooks::lex::{MAX_COMMAND_BYTES, MAX_NESTING_DEPTH};

    fn first(cmd: &str) -> CommandSegment {
        parse_command_line(cmd).unwrap().into_iter().next().unwrap()
    }

    fn progs(cmd: &str) -> Vec<String> {
        parse_command_line(cmd)
            .unwrap()
            .into_iter()
            .map(|s| s.program)
            .collect()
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
            "timeout -k 2 -s KILL 5 rm -rf /",
            "timeout --signal=TERM --kill-after=2s 10 rm -rf /",
            "timeout -k2 -sKILL 5s rm -rf /",
            "xargs -0 -I{} -n 1 rm -rf",
            "xargs -n1 -P4 -0 rm -rf",
            "nice -n 10 rm -rf /",
            "nohup rm -rf /",
            "time -p rm -rf /",
            "time -f '%e' rm -rf /",
            "env -i -u PATH FOO=1 rm -rf /",
            "env -S 'rm -rf /'",
            "command -p rm -rf /",
            "builtin -- rm -rf /",
            "exec -a fake -l rm -rf /",
            "sudo -u root -E rm -rf /",
            "sudo -uroot -- rm -rf /",
            "doas -u root -n rm -rf /",
            "caffeinate -di -t 60 rm -rf /",
            "stdbuf -o0 -eL rm -rf /",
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
        assert_eq!(
            parse_command_line(&d_sh),
            Err(ParseError::NestingTooDeep { max })
        );
        assert_eq!(
            parse_command_line(&d_env),
            Err(ParseError::NestingTooDeep { max })
        );
        // Combined env -S chain + sh -c must preserve accumulated depth.
        let mut mixed = "sh -c 'echo hi'".to_owned();
        for _ in 0..MAX_NESTING_DEPTH {
            mixed = format!("env -S '{}'", mixed.replace('\'', "'\\''"));
        }
        assert_eq!(
            parse_command_line(&mixed),
            Err(ParseError::NestingTooDeep { max })
        );
        let n = MAX_SEGMENTS / 2 + 20;
        let rep = |k| vec!["echo a"; k].join("; ");
        let max_s = Err(ParseError::TooManySegments { max: MAX_SEGMENTS });
        assert_eq!(parse_command_line(&rep(MAX_SEGMENTS + 1)), max_s);
        let nested = format!("sh -c \"sh -c '{}'\"", rep(n));
        assert_eq!(parse_command_line(&nested).unwrap().len(), n);
    }

    #[test]
    fn regression_fixes_and_attacker_checklist() {
        let p = parse_command_line("sh -c 'echo $(id)' | cat").unwrap();
        assert_eq!(
            (&*p[0].program, p[0].piped_to.as_deref()),
            ("echo", Some("cat"))
        );
        assert_eq!((&*p[1].program, p[1].piped_to.as_deref()), ("id", None));
        let r = parse_command_line("sh -c 'echo $(id)' > /etc/hosts").unwrap();
        assert_eq!(r[0].redirections[0].target, "/etc/hosts");
        assert!(r[1].program == "id" && r[1].redirections.is_empty());
        let m = parse_command_line("sh -c 'echo a; echo b' | psql").unwrap();
        assert_eq!(m[0].piped_to.as_deref(), Some("psql"));
        assert_eq!(m[1].piped_to.as_deref(), Some("psql"));
        let rr = parse_command_line("sh -c 'command -v $(id)' > /etc/hosts").unwrap();
        assert_eq!(rr[0].redirections[0].target, "/etc/hosts");
        assert!(rr[1].program == "id" && rr[1].redirections.is_empty());

        // Round 2: outer input redirections follow inherited stdin (skipping pipe receivers and own <).
        let seq_in = parse_command_line("sh -c 'true; cat' < input").unwrap();
        assert_eq!(seq_in[0].redirections[0].target, "input");
        assert_eq!(seq_in[1].redirections[0].target, "input");
        let pipe_in = parse_command_line("sh -c 'true | cat' < input").unwrap();
        assert_eq!(pipe_in[0].redirections[0].target, "input");
        assert!(pipe_in[1].redirections.is_empty());
        let own_in = parse_command_line("sh -c 'cat < own; wc' < outer").unwrap();
        assert_eq!(own_in[0].redirections[0].target, "own");
        assert_eq!(own_in[1].redirections[0].target, "outer");

        for cmd in [
            "sh -c 'echo a | command -v cat' | psql",
            "echo hi | sh -c 'command -v $(id)'",
            "echo hi | command -v cat; psql",
            "echo hi | command -pv cat; psql",
            "echo hi | command -v cat | psql",
        ] {
            assert_eq!(first(cmd).piped_to, None, "{cmd}");
        }
        for cmd in [
            "env -S 'sh -c' 'echo hello'",
            "env -iS 'sh -c' 'echo hello'",
            "env -S'sh -c' 'echo hello'",
            "env --split-string='sh -c' 'echo hello'",
            "env A.B=1 echo hello",
            "env -- A.B=1 echo hello",
            "bash -c 'PATH+=:/bin echo hello'",
            "xargs --max-lines echo hello",
            "bash -O extglob -c 'echo hello'",
            "bash +O extglob -c 'echo hello'",
            "bash -lO extglob -c 'echo hello'",
            "bash -co pipefail 'echo hello'",
            "bash --rcfile /tmp/rc -c 'echo hello'",
            "bash --init-file /tmp/rc -c 'echo hello'",
        ] {
            let s = first(cmd);
            assert_eq!(s.program, "echo", "{cmd}");
            assert_eq!(s.args, ["hello"], "{cmd}");
        }
        assert_eq!(first("=bad echo hello").program, "=bad");
        assert_eq!(first("+=bad echo hello").program, "+=bad");
        assert!(progs("env -S 'FOO=$(id) echo hi'").contains(&"id".to_owned()));
        for bad in [
            "env -S 'echo a; echo b'",
            "env -S 'echo a > /tmp/x'",
            "env -S 'echo a | sh'",
            "env -S \"'unclosed\"",
        ] {
            assert!(parse_command_line(bad).is_err(), "{bad}");
        }
        for cmd in [
            "xargs -0n 1 echo hi",
            "xargs -0n1 echo hi",
            "xargs -0I {} echo {}",
            "xargs -0P 4 echo hi",
            "sudo -Eu root echo hi",
            "timeout -vk 2 5 echo hi",
            "exec -la fake echo hi",
            "doas -nu root echo hi",
        ] {
            assert_eq!(first(cmd).program, "echo", "{cmd}");
        }
        assert!(parse_command_line("command -pv cat").unwrap().is_empty());
        for (cmd, want) in [
            ("bash +O", "bash"),
            ("bash -ocore script.sh", "bash"),
            ("bash -- -c 'rm -rf /'", "bash"),
            ("bash -c", "bash"),
            ("env -S", "env"),
            ("env -u", "env"),
            ("xargs -0n", "xargs"),
        ] {
            assert_eq!(progs(cmd), vec![want], "{cmd}");
        }
        assert_eq!(parse_command_bytes(&[0xff]), Err(ParseError::InvalidUtf8));
        let nul = Err(ParseError::ControlChar { code: 0, offset: 4 });
        assert_eq!(parse_command_bytes(b"echo\0hi"), nul);
        let (len, max) = (MAX_COMMAND_BYTES + 1, MAX_COMMAND_BYTES);
        let huge = Err(ParseError::InputTooLarge { len, max });
        assert_eq!(parse_command_bytes(&vec![b'a'; len]), huge);

        // Long wrapper chain uses linear slice advancement (no quadratic copying).
        let chain = format!("{}echo ok", "nohup ".repeat(2000));
        let last = first(&chain);
        assert_eq!(
            (&*last.program, &*last.args),
            ("echo", &["ok".to_owned()][..])
        );
    }
}
