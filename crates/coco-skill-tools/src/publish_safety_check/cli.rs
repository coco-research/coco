//! CLI entrypoint for `coco-skill-tools publish-safety-check`.
//!
//! Exit codes:
//! - `0`: scan completed with zero findings (or `--help`).
//! - `1`: scan completed with one or more findings reported on stdout.
//! - `2`: policy, configuration, input, or usage error (sanitized message on stderr).
#![forbid(unsafe_code)]

use std::io::{self, Read};
use std::path::Path;

use super::{build_redacted_copy, format_report, load_blocklist, read_utf8_file, scan_text};
use crate::CliOutput;

const DEFAULT_BLOCKLIST: &str = ".publish-blocklist";
const MISSING_BLOCKLIST_NOTICE: &str = "no blocklist found, only built-in rules ran\n";
const USAGE: &str = concat!(
    "usage: coco-skill-tools publish-safety-check [file|-] [--text <text>]\n",
    "       [--blocklist <path>] [--no-default-blocklist] [--redacted]",
);

fn take_once(slot: &mut Option<String>, val: Option<String>, flag: &str) -> Result<(), String> {
    if slot.is_some() {
        return Err(format!("{flag} may only be provided once"));
    }
    *slot = Some(val.ok_or("invalid command-line arguments")?);
    Ok(())
}

fn run_cli_inner(
    args: &[String],
    cwd: &Path,
    stdin_ov: Option<&[u8]>,
) -> Result<CliOutput, String> {
    let (mut target, mut inline, mut bl_arg) = (None, None, None);
    let (mut no_def_bl, mut redacted, mut i) = (false, false, 0);
    while i < args.len() {
        let a = args[i].as_str();
        if matches!(a, "-h" | "--help") {
            return Ok(CliOutput::ok(format!("{USAGE}\n")));
        } else if a == "--no-default-blocklist" {
            no_def_bl = true;
        } else if a == "--redacted" {
            redacted = true;
        } else if let Some(v) = a.strip_prefix("--text=") {
            take_once(&mut inline, Some(v.to_owned()), "--text")?;
        } else if a == "--text" {
            i += 1;
            take_once(&mut inline, args.get(i).cloned(), "--text")?;
        } else if let Some(v) = a.strip_prefix("--blocklist=") {
            take_once(&mut bl_arg, Some(v.to_owned()), "--blocklist")?;
        } else if a == "--blocklist" {
            i += 1;
            take_once(&mut bl_arg, args.get(i).cloned(), "--blocklist")?;
        } else if a == "--rules" || a.starts_with("--rules=") {
            return Err(
                "custom --rules files are not supported in zero-dependency mode".to_owned(),
            );
        } else if (a.starts_with('-') && a != "-") || target.is_some() {
            return Err("invalid command-line arguments".to_owned());
        } else {
            target = Some(a.to_owned());
        }
        i += 1;
    }
    if target.is_some() && inline.is_some() {
        return Err("cannot combine input file with --text".to_owned());
    }
    let used_default_bl = bl_arg.is_none() && !no_def_bl;
    let bl = match bl_arg {
        Some(p) if p.is_empty() => return Err("blocklist path must not be empty".to_owned()),
        Some(p) => load_blocklist(Path::new(&p), true, true)?,
        None if !no_def_bl => load_blocklist(&cwd.join(DEFAULT_BLOCKLIST), false, false)?,
        None => Vec::new(),
    };
    let content = match inline {
        Some(t) => t,
        None => match target.as_deref().unwrap_or("-") {
            "-" => {
                let bytes = match stdin_ov {
                    Some(b) => b.to_vec(),
                    None => {
                        let mut buf = Vec::new();
                        io::stdin()
                            .read_to_end(&mut buf)
                            .map_err(|_| "cannot read stdin")?;
                        buf
                    }
                };
                String::from_utf8(bytes).map_err(|_| "stdin is not valid UTF-8")?
            }
            "" => return Err("input file path must not be empty".to_owned()),
            p => read_utf8_file(Path::new(p), "input")?,
        },
    };
    let hits = scan_text(&content, &bl);
    let mut stdout = format!("{}\n", format_report(&hits));
    if redacted {
        stdout.push_str("\n--- Redacted Copy ---\n");
        stdout.push_str(&build_redacted_copy(&content, &hits, &bl));
    }
    let stderr = if used_default_bl && bl.is_empty() {
        MISSING_BLOCKLIST_NOTICE
    } else {
        ""
    };
    Ok(CliOutput::with_exit_code(
        u8::from(!hits.is_empty()),
        stdout,
        stderr,
    ))
}

fn run_cli_with_io(args: &[String], cwd: &Path, stdin_ov: Option<&[u8]>) -> CliOutput {
    match run_cli_inner(args, cwd, stdin_ov) {
        Ok(out) => out,
        Err(msg) => CliOutput::error(format!("publish-safety-check: {msg}\n")),
    }
}

/// Run the `publish-safety-check` CLI subcommand (`0` clean, `1` hits, `2` error).
pub fn run_cli(args: &[String]) -> CliOutput {
    run_cli_with_io(args, Path::new("."), None)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs;
    use std::path::PathBuf;
    use std::sync::atomic::{AtomicUsize, Ordering};

    struct TmpDir(PathBuf);
    impl TmpDir {
        fn new(tag: &str) -> Self {
            static SEQ: AtomicUsize = AtomicUsize::new(0);
            let n = SEQ.fetch_add(1, Ordering::Relaxed);
            let name = format!("coco-psc-cli-{}-{tag}-{n}", std::process::id());
            let p = std::env::temp_dir().join(name);
            let _ = fs::remove_dir_all(&p);
            fs::create_dir_all(&p).unwrap();
            Self(p)
        }
    }
    impl Drop for TmpDir {
        fn drop(&mut self) {
            let _ = fs::remove_dir_all(&self.0);
        }
    }

    fn args(xs: &[&str]) -> Vec<String> {
        xs.iter().map(|s| (*s).to_owned()).collect()
    }

    fn redacted_body(stdout: &str) -> &str {
        let marker = "\n--- Redacted Copy ---\n";
        let idx = stdout.find(marker).expect("missing redacted copy marker");
        &stdout[idx + marker.len()..]
    }

    #[test]
    fn never_edits_input_file_and_redacted_is_opt_in() {
        let tmp = TmpDir::new("file");
        let tok = "tok_00001111222233334444";
        let ur = "Users";
        let orig_text = format!("Path /{ur}/u/repo and token {tok}\n");
        let target = tmp.0.join("pr-body.md");
        fs::write(&target, &orig_text).unwrap();
        let t_s = target.to_str().unwrap();

        let r1 = run_cli(&args(&["--no-default-blocklist", t_s]));
        assert_eq!((r1.exit_code, r1.stderr.as_str()), (1, ""));
        assert_eq!(fs::read_to_string(&target).unwrap(), orig_text);
        assert!(!r1.stdout.contains("--- Redacted Copy ---"));

        let r2 = run_cli(&args(&["--no-default-blocklist", "--redacted", t_s]));
        assert_eq!((r2.exit_code, r2.stderr.as_str()), (1, ""));
        assert_eq!(fs::read_to_string(&target).unwrap(), orig_text);
        assert!(r2.stdout.contains("tok_****") && !r2.stdout.contains(tok));
        assert_eq!(
            redacted_body(&r2.stdout),
            "Path [REDACTED] and token [REDACTED]\n"
        );
    }

    #[test]
    fn policy_and_input_errors_return_exit_2_without_canary_leaks() {
        let tmp = TmpDir::new("err");
        let rx_bl = tmp.0.join("rx.bl");
        let empty_bl = tmp.0.join("empty.bl");
        let cmt_bl = tmp.0.join("cmt.bl");
        let bin_f = tmp.0.join("bad.bin");
        fs::write(&rx_bl, "regex:CANARY_RX_([\n").unwrap();
        fs::write(&empty_bl, "").unwrap();
        fs::write(&cmt_bl, "# only comment\n").unwrap();
        fs::write(&bin_f, [0xffu8, 0xfe, 0x80]).unwrap();
        let miss = tmp.0.join("canary_missing.bl");
        let mut cases: Vec<Vec<String>> = vec![
            args(&["--blocklist", miss.to_str().unwrap(), "--text", "ok"]),
            args(&["--blocklist", "", "--text", "ok"]),
            args(&["--blocklist", tmp.0.to_str().unwrap(), "--text", "ok"]),
            args(&["--blocklist", rx_bl.to_str().unwrap(), "--text", "ok"]),
            args(&["--blocklist", empty_bl.to_str().unwrap(), "--text", "ok"]),
            args(&["--blocklist", cmt_bl.to_str().unwrap(), "--text", "ok"]),
            args(&["--blocklist", bin_f.to_str().unwrap(), "--text", "ok"]),
            args(&["--blocklist", "bad\0path", "--text", "ok"]),
            args(&[
                "--rules",
                "r.json",
                "--no-default-blocklist",
                "--text",
                "ok",
            ]),
            args(&["--rules=", "--no-default-blocklist", "--text", "ok"]),
            args(&["--no-default-blocklist", miss.to_str().unwrap()]),
            args(&["--no-default-blocklist", bin_f.to_str().unwrap()]),
            args(&["--no-default-blocklist", tmp.0.to_str().unwrap()]),
            args(&["--no-default-blocklist", "bad\0input"]),
            args(&["--unknown-flag=CANARY_ARG_VAL"]),
            args(&["--blocklist"]),
        ];
        #[cfg(unix)]
        {
            use std::os::unix::fs::{symlink, PermissionsExt};
            let broken = tmp.0.join("broken.bl");
            symlink(tmp.0.join("missing-target"), &broken).unwrap();
            let self_loop = tmp.0.join("loop.bl");
            symlink(&self_loop, &self_loop).unwrap();
            cases.push(args(&[
                "--blocklist",
                broken.to_str().unwrap(),
                "--text",
                "ok",
            ]));
            cases.push(args(&[
                "--blocklist",
                self_loop.to_str().unwrap(),
                "--text",
                "ok",
            ]));
            let locked = tmp.0.join("locked.bl");
            fs::write(&locked, "STANDIN-LOCKED\n").unwrap();
            fs::set_permissions(&locked, fs::Permissions::from_mode(0o000)).unwrap();
            if fs::read(&locked).is_err() {
                cases.push(args(&[
                    "--blocklist",
                    locked.to_str().unwrap(),
                    "--text",
                    "ok",
                ]));
            }
        }
        for argv in cases {
            let out = run_cli_with_io(&argv, &tmp.0, None);
            assert_eq!(
                (out.exit_code, out.stdout.as_str()),
                (2, ""),
                "{argv:?}: {out:?}"
            );
            assert!(!out.stderr.trim().is_empty());
            assert!(!out.stderr.contains("CANARY_") && !out.stderr.contains("canary_missing"));
        }
        let stdin_args = args(&["--no-default-blocklist", "-"]);
        let bad_stdin = run_cli_with_io(&stdin_args, &tmp.0, Some(&[0xff, 0xfe]));
        assert_eq!((bad_stdin.exit_code, bad_stdin.stdout.as_str()), (2, ""));
    }

    #[test]
    fn rejects_combined_input_with_text_and_duplicate_flags() {
        let tmp = TmpDir::new("dup");
        let tok = "tok_00001111222233334444";
        let body = tmp.0.join("canary_body.md");
        fs::write(&body, format!("secret {tok}\n")).unwrap();
        let body_s = body.to_str().unwrap();
        let cases = [
            args(&[body_s, "--text", "ok"]),
            args(&[body_s, "--text=ok"]),
            args(&["-", "--text", "ok"]),
            args(&["--text", "CANARY_T1", "--text", "CANARY_T2"]),
            args(&["--text=CANARY_T1", "--text", "CANARY_T2"]),
            args(&["--blocklist", "canary_a.bl", "--blocklist", "canary_b.bl"]),
            args(&["--blocklist=canary_a.bl", "--blocklist", "canary_b.bl"]),
        ];
        for argv in cases {
            let out = run_cli_with_io(&argv, &tmp.0, Some(tok.as_bytes()));
            assert_eq!(
                (out.exit_code, out.stdout.as_str()),
                (2, ""),
                "{argv:?}: {out:?}"
            );
            assert!(!out.stderr.trim().is_empty(), "{argv:?}");
            for leak in [tok, "canary_body", "CANARY_T", "canary_a", "canary_b"] {
                assert!(!out.stderr.contains(leak), "{argv:?}: {out:?}");
            }
        }
    }

    #[test]
    fn default_blocklist_notice_emits_only_when_missing() {
        let cwd = TmpDir::new("cwd");
        let clean = run_cli_with_io(&args(&["--text", "STANDIN-CWD-TERM"]), &cwd.0, None);
        assert_eq!(
            (clean.exit_code, clean.stderr.as_str()),
            (0, MISSING_BLOCKLIST_NOTICE)
        );
        let hit_in = args(&["--text", "tok_00001111222233334444"]);
        let builtin = run_cli_with_io(&hit_in, &cwd.0, None);
        assert_eq!(
            (builtin.exit_code, builtin.stderr.as_str()),
            (1, MISSING_BLOCKLIST_NOTICE)
        );
        let skip = run_cli_with_io(
            &args(&["--no-default-blocklist", "--text", "STANDIN-CWD-TERM"]),
            &cwd.0,
            None,
        );
        assert_eq!((skip.exit_code, skip.stderr.as_str()), (0, ""));
        fs::write(cwd.0.join(DEFAULT_BLOCKLIST), "STANDIN-CWD-TERM\n").unwrap();
        let hit_cwd = run_cli_with_io(&args(&["--text", "STANDIN-CWD-TERM"]), &cwd.0, None);
        assert_eq!((hit_cwd.exit_code, hit_cwd.stderr.as_str()), (1, ""));
        assert!(hit_cwd.stdout.contains("**** (#1)"));
        assert!(!hit_cwd.stdout.contains("STANDIN-CWD-TERM"));
    }

    #[test]
    fn blocklist_strips_bom_and_invisible_prefixes_before_parsing() {
        let tmp = TmpDir::new("bom");
        let fail_cases = [
            ("bom-rx.bl", "\u{feff}regex:CANARY_BOM_RX\n", "unsupported"),
            ("zw-rx.bl", "\u{200b}regex:CANARY_ZW_RX\n", "unsupported"),
            (
                "bom-sp-rx.bl",
                "\u{feff}  regex:CANARY_BOM_SP_RX\n",
                "unsupported",
            ),
            ("bom-only.bl", "\u{feff}", "no active entries"),
            ("zw-only.bl", "\u{200b}\n", "empty or invisible literal"),
        ];
        for (name, body, needle) in fail_cases {
            let p = tmp.0.join(name);
            fs::write(&p, body).unwrap();
            let argv = args(&["--blocklist", p.to_str().unwrap(), "--text", "clean"]);
            let out = run_cli_with_io(&argv, &tmp.0, None);
            assert_eq!(
                (out.exit_code, out.stdout.as_str()),
                (2, ""),
                "{name}: {out:?}"
            );
            assert!(
                !out.stderr.trim().is_empty() && out.stderr.contains(needle),
                "{name}: {out:?}"
            );
            assert!(!out.stderr.contains("CANARY_"), "{name}: {out:?}");
        }

        let bom_cmt = tmp.0.join("bom-cmt.bl");
        fs::write(&bom_cmt, "\u{feff}# bom comment\nSTANDIN-BOM-TERM\n").unwrap();
        let cmt_skip = run_cli_with_io(
            &args(&[
                "--blocklist",
                bom_cmt.to_str().unwrap(),
                "--text",
                "# bom comment",
            ]),
            &tmp.0,
            None,
        );
        assert_eq!(
            (cmt_skip.exit_code, cmt_skip.stderr.as_str()),
            (0, ""),
            "{cmt_skip:?}"
        );
        let cmt_hit = run_cli_with_io(
            &args(&[
                "--blocklist",
                bom_cmt.to_str().unwrap(),
                "--text",
                "STANDIN-BOM-TERM",
            ]),
            &tmp.0,
            None,
        );
        assert_eq!(
            (cmt_hit.exit_code, cmt_hit.stderr.as_str()),
            (1, ""),
            "{cmt_hit:?}"
        );
        assert!(cmt_hit
            .stdout
            .contains("| 1 | **** (#1) | project blocklist |"));
        assert!(!cmt_hit.stdout.contains("STANDIN-BOM-TERM"));

        let bom_lit = tmp.0.join("bom-lit.bl");
        fs::write(&bom_lit, "\u{feff}STANDIN-BOM-LIT\n").unwrap();
        let lit_hit = run_cli_with_io(
            &args(&[
                "--blocklist",
                bom_lit.to_str().unwrap(),
                "--text",
                "STANDIN-BOM-LIT",
            ]),
            &tmp.0,
            None,
        );
        assert_eq!(
            (lit_hit.exit_code, lit_hit.stderr.as_str()),
            (1, ""),
            "{lit_hit:?}"
        );
        assert!(lit_hit
            .stdout
            .contains("| 1 | **** (#1) | project blocklist |"));
        assert!(!lit_hit.stdout.contains("STANDIN-BOM-LIT"));
    }
}
