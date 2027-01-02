//! Extended publish safety check integration tests.

use std::fs::{self, OpenOptions};
use std::io::Write as _;
use std::path::Path;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::time::{SystemTime, UNIX_EPOCH};

use coco_skill_tools::publish_safety_check::scan::is_zero_width;
use coco_skill_tools::publish_safety_check::{
    build_redacted_copy, format_report, load_blocklist, read_utf8_file, scan_text, BlocklistEntry,
    Hit,
};

fn load_entries(tag: &str, body: &str) -> Vec<BlocklistEntry> {
    static SEQ: AtomicUsize = AtomicUsize::new(0);
    let n = SEQ.fetch_add(1, Ordering::Relaxed);
    let ns = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default()
        .as_nanos();
    let p = std::env::temp_dir().join(format!(
        "coco-pscb-{}-{tag}-{n}-{ns}.bl",
        std::process::id()
    ));
    let mut f = OpenOptions::new()
        .write(true)
        .create_new(true)
        .open(&p)
        .unwrap();
    f.write_all(body.as_bytes()).unwrap();
    drop(f);
    let res = load_blocklist(&p, true, true).unwrap();
    let _ = fs::remove_file(&p);
    res
}

fn squash(x: &str) -> String {
    x.chars()
        .filter(|&c| !is_zero_width(c) && !c.is_whitespace())
        .flat_map(|c| c.to_lowercase())
        .collect::<String>()
        .replace('ß', "ss")
}

#[test]
fn disguised_normalized_hits_and_bad_span_redaction() {
    let entries = load_entries("norm", "STANDIN-TERM-B\nSTRASSE-TERM\nalpha beta\n");
    let sample = concat!(
        "T1: tok\u{200b}_00001111222233334444 (k1)\n",
        "T2: t o k _ 0 0 0 0 1 1 1 1 2 2 2 2 3 3 3 3 4 4 4 4 (k2)\n",
        "T3: tok _ 00001111222233334444 (k3)\nT4: TOK_00001111222233334444 (k4)\n",
        "H1: metrics.prod.standin.inter\u{200b}nal (k5)\n",
        "H2: metrics . prod . standin . internal (k6)\n",
        "M1: user\u{200b}@example.invalid (k7)\nM2: user @ example . invalid (k8)\n",
        "B1: s t a n d i n - t e r m - b (k9)\nB2: STANDIN\u{200b}-TERM-B (k10)\n",
        "B3: standin-term-b (k11)\nE1: 9fK3mP8xQ2vL7nR4\u{200b}tW6yZ1cB5hJ0dS8u (k12)\n",
        "U1: Straße-Term (k13)\nD1: alphabeta (k14)\n",
    );
    let hits = scan_text(sample, &entries);
    let report = format_report(&hits);
    assert_eq!(hits.len(), 14, "{report}");
    assert!(hits.iter().all(|h| h.rule.contains("(normalized)")));
    for leak in ["tW6yZ1cB5hJ0dS8u", "STANDIN-TERM-B", "Straße-Term", "STAN"] {
        assert!(!report.contains(leak));
    }
    assert!(!report.contains("alphabeta"));
    let red = build_redacted_copy(sample, &hits, &entries);
    assert!(scan_text(&red, &entries).is_empty());
    for k in 1..=14 {
        assert!(red.contains(&format!("(k{k})")));
    }
    for (s, e) in [(None, None), (Some(0), Some(999)), (Some(8), Some(4))] {
        let h = Hit {
            line: 2,
            start: s,
            end: e,
            hit: "****".to_owned(),
            rule: "project blocklist".to_owned(),
            sensitive: true,
        };
        assert_eq!(
            build_redacted_copy("Safe\nSecret\nEnd\n", &[h], &[]),
            "Safe\n[REDACTED]\nEnd\n"
        );
    }
}

#[test]
fn overlaps_nested_counts_boundary_trim_and_same_span_ids() {
    let bl = "STANDIN\nSTANDIN-TERM-A\nZETA\nP9_\nDUP-CODE-4821\nDUP-CODE-4821\n";
    let entries = load_entries("overlap", bl);
    let (tok_a, tok_b) = ("tok_00001111222233334444", "tok_55556666777788889999");
    let ur = "Users";
    let ent = "9fK3mP8xQ2vL7nR4tW6yZ1cB5hJ0dS8u";
    let sample = format!(
        "PathA: /{ur}/u/{tok_a}/c.json\nMailA: {tok_a}@example.invalid\n\
         PathB: /{ur}/STANDIN-TERM-A/app\nMailB: ZETA@example.invalid\n\
         MailC: {ent}@example.invalid\nDisjoint: /{ur}/u/ok.txt and {tok_a}\n\
         Dup: user@example.invalid and user@example.invalid\n\
         Two: {tok_a} and {tok_b}\nPartA: STANDIN-TERM-A_{ent} (k1)\n\
         PartB: P9_{ent} (k2)\nNested: STANDIN-TERM-A\n\
         Delim: `/home/u/f` and path=/{ur}/u/f\nSame: DUP-CODE-4821\n"
    );
    let hits = scan_text(&sample, &entries);
    let report = format_report(&hits);
    for s in [
        tok_a,
        tok_b,
        ent,
        "ZETA",
        "P9_",
        "STAN",
        "DUP-",
        "ok.txt",
        "example.invalid",
    ] {
        assert!(!report.contains(s), "leaked {s}:\n{report}");
    }
    for row in [
        "| 1 | **** | machine path |",
        "| 2 | **** | email address |",
        "| 3 | **** | machine path |",
        "| 4 | **** | email address |",
        "| 4 | **** (#3) | project blocklist |",
        "| 5 | **** | email address |",
        "| 9 | **** | secret: high-entropy token |",
        "| 10 | **** (#4) | project blocklist |",
        "| 10 | **** | secret: high-entropy token |",
        "| 13 | **** (#5) | project blocklist |",
        "| 13 | **** (#6) | project blocklist |",
    ] {
        assert!(report.contains(row), "missing {row}:\n{report}");
    }
    let on = |ln: usize| hits.iter().filter(|h| h.line == ln).count();
    assert_eq!((on(7), on(8), on(9), on(10), on(11)), (2, 2, 3, 2, 2));
    let red = build_redacted_copy(&sample, &hits, &entries);
    assert!(red.contains("Delim: `[REDACTED]` and path=[REDACTED]\n"));
    assert!(scan_text(&red, &entries).is_empty());
}

#[test]
fn hold_p1_blocklist_ids_and_glued_snippets() {
    let bl = load_entries("p1", "Acmex\nZenith\nCorvus\nStraße\n");
    for (idx, t) in ["Acmex", "Zenith", "Corvus"].iter().enumerate() {
        let rep = format_report(&scan_text(&format!("by {t} today\n"), &bl));
        let expected = format!("| 1 | **** (#{}) | project blocklist |", idx + 1);
        assert!(
            rep.contains(&expected) && !rep.contains(&t[..4]),
            "{t}: {rep}"
        );
    }
    let glued = "xSTND1111222233334444db.prod.internal\nok user@example.invalid\n";
    let rep = format_report(&scan_text(glued, &[]));
    assert!(
        !rep.contains("STND") && !rep.contains("example.invalid"),
        "{rep}"
    );
    assert!(rep.contains("| 1 | **** | internal host |"), "{rep}");
    assert!(rep.contains("| 2 | **** | email address |"), "{rep}");
    let sharp = "by S t r a ß e today\n";
    let sh_hits = scan_text(sharp, &bl);
    let sh_rep = format_report(&sh_hits);
    assert!(sh_rep.contains("| 1 | **** (#4) | project blocklist (normalized) |"));
    assert!(!sh_rep.to_lowercase().contains("stra"), "{sh_rep}");
    assert!(scan_text(&build_redacted_copy(sharp, &sh_hits, &bl), &bl).is_empty());
}

#[test]
fn hold_p2_iterative_redaction_and_eight_round_fallback() {
    let bl = load_entries("p2", "Acmex\n");
    for line in [
        "db.prod.internal-----BEGIN STANDIN RSA BLOCK KEY-----\n",
        "tok_00001111222233334444Acmex\n",
        "9fK3mP8xQ2vL7nR4tW6yZ1cB5hJ0dS8uxuser@example.com\n",
        "STRASSES T A N D I N - T E R M - A\n",
    ] {
        let hits = scan_text(
            line,
            &load_entries("p2b", "STRASSE\nSTANDIN-TERM-A\nAcmex\n"),
        );
        let red = build_redacted_copy(
            line,
            &hits,
            &load_entries("p2c", "STRASSE\nSTANDIN-TERM-A\nAcmex\n"),
        );
        assert!(
            scan_text(
                &red,
                &load_entries("p2d", "STRASSE\nSTANDIN-TERM-A\nAcmex\n")
            )
            .is_empty(),
            "leftover in {red:?}"
        );
    }
    let self_hit = load_entries("p2fb", "ACT\n");
    let crlf = "safe line\nkeep tok_00001111222233334444\r\nend\n";
    let hits_crlf = scan_text(crlf, &self_hit);
    assert_eq!(
        build_redacted_copy(crlf, &hits_crlf, &self_hit),
        "safe line\n[REDACTED]\r\nend\n"
    );
    let no_eol = "keep tok_00001111222233334444";
    assert_eq!(
        build_redacted_copy(no_eol, &scan_text(no_eol, &self_hit), &self_hit),
        "[REDACTED]"
    );
    assert_eq!(build_redacted_copy("", &[], &bl), "");
    assert_eq!(
        load_blocklist(Path::new("/definitely-missing-coco-psc/bl"), true, true).unwrap_err(),
        "blocklist file not found"
    );
    assert_eq!(
        read_utf8_file(Path::new("/definitely-missing-coco-psc/file"), "input").unwrap_err(),
        "input file not found"
    );
    let ns = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default()
        .as_nanos();
    let tmp = std::env::temp_dir().join(format!("coco-pscb-io-{}-{ns}", std::process::id()));
    fs::create_dir(&tmp).unwrap();
    let bad = tmp.join("bad.bin");
    OpenOptions::new()
        .write(true)
        .create_new(true)
        .open(&bad)
        .unwrap()
        .write_all(&[0xffu8, 0xfe, 0x80])
        .unwrap();
    assert_eq!(
        read_utf8_file(&bad, "input").unwrap_err(),
        "input file is not valid UTF-8"
    );
    assert_eq!(
        read_utf8_file(&tmp, "input").unwrap_err(),
        "input path is not a regular file"
    );
    let _ = fs::remove_dir_all(&tmp);
    let lr = "users";
    let lower_hits = scan_text(
        &format!("/{lr}/u/app/f\n/HOME/u/app/f\nc:\\{lr}\\u\\app\\f\n"),
        &[],
    );
    assert_eq!(lower_hits.len(), 3);
    assert!(lower_hits.iter().all(|h| h.rule.contains("(normalized)")));
    let one_line = "ok -----BEGIN RSA KEY----- aB== -----END RSA KEY----- tail\n";
    assert_eq!(
        build_redacted_copy(one_line, &scan_text(one_line, &[]), &[]),
        "ok [REDACTED] tail\n"
    );
    let sp_txt = "/Users/fixture-user/9fK3mP8xQ2vL7nR4/tW6yZ1cB5hJ0dS8u/cfg.json\n";
    let sp_h = scan_text(sp_txt, &[]);
    let sp_rep = format_report(&sp_h);
    for frag in ["fixture-user", "9fK3mP8x", "tW6yZ1cB", "cfg.json", "Users"] {
        assert!(!sp_rep.contains(frag), "report leaked {frag}: {sp_rep}");
    }
    assert_eq!(build_redacted_copy(sp_txt, &sp_h, &[]), "[REDACTED]\n");
}

#[test]
fn hold_p2_fuzz_random_lines_never_leak_or_leave_hits() {
    let mut s = 732u64;
    let mut next = |m: usize| {
        s ^= s << 13;
        s ^= s >> 7;
        s ^= s << 17;
        (s % m as u64) as usize
    };
    let terms = [
        "Acmex",
        "Blue Harbor",
        "STANDIN-TERM-A",
        "Straße",
        "P9_",
        "/host.internal/",
        "acme",
    ];
    let bl = load_entries("fuzz", &format!("{}\n", terms.join("\n")));
    let secrets = [
        "tok_00001111222233334444",
        "STND1111222233334444",
        "9fK3mP8xQ2vL7nR4tW6yZ1cB5hJ0dS8u",
        "-----BEGIN STANDIN RSA BLOCK KEY-----",
    ];
    let split_path = "/Users/fixture-user/9fK3mP8xQ2vL7nR4/tW6yZ1cB5hJ0dS8u/cfg.json";
    let glue = [
        " ",
        "",
        "\u{200b}",
        "\u{2063}",
        "@",
        "/",
        "-",
        "_",
        ".",
        "x",
        "user@example.com",
        "db.prod.internal",
        "/Users/u/",
        "[REDACTED]",
        "İ",
    ];
    let assert_absent = |needle: &str, red: &str, rep: &str, doc: &str| {
        let nq = squash(needle);
        let nchars: Vec<char> = nq.chars().collect();
        let mut checks = vec![(needle, nq.clone())];
        let mid = nchars.len() / 2;
        if mid >= 8 {
            checks.push((needle, nchars[..mid].iter().collect()));
        }
        if nchars.len() - mid >= 8 {
            checks.push((needle, nchars[mid..].iter().collect()));
        }
        let (red_sq, rep_sq) = (squash(red), squash(rep));
        for (raw_n, sq_n) in checks {
            assert!(
                !red.contains(raw_n) && !red_sq.contains(&sq_n),
                "leaked in redacted ({sq_n:?}): doc={doc:?} red={red:?}"
            );
            assert!(
                !rep.contains(raw_n) && !rep_sq.contains(&sq_n),
                "leaked in report ({sq_n:?}): doc={doc:?} rep={rep:?}"
            );
        }
    };
    for case_idx in 0..2_500 {
        let mut doc = String::new();
        let mut planted: Vec<&str> = Vec::new();
        for _ in 0..1 + next(3) {
            let mut line = String::new();
            for _ in 0..1 + next(4) {
                match next(6) {
                    0 | 1 => {
                        let is_secret = next(2) != 0;
                        let t = if !is_secret {
                            terms[next(terms.len())]
                        } else {
                            secrets[next(secrets.len())]
                        };
                        if t.starts_with("-----BEGIN") {
                            doc.push_str(t);
                            doc.push_str("\nMIIBCgKCAQEAbodyLine01\n\naB==\n");
                            planted.extend([t, "MIIBCgKCAQEAbodyLine01", "aB=="]);
                            if next(2) == 0 {
                                doc.push_str("-----END STANDIN RSA BLOCK KEY-----\n");
                                planted.push("-----END STANDIN RSA BLOCK KEY-----");
                            }
                            continue;
                        }
                        let mode = if t == secrets[2] { next(2) } else { next(4) };
                        let t2: String = match mode {
                            0 => t.to_owned(),
                            1 => t
                                .chars()
                                .map(|c| {
                                    if next(5) == 0 {
                                        format!("{c}\u{2063}")
                                    } else {
                                        c.to_string()
                                    }
                                })
                                .collect(),
                            2 => t
                                .chars()
                                .map(|c| c.to_string())
                                .collect::<Vec<_>>()
                                .join(" "),
                            _ => t.to_uppercase(),
                        };
                        if mode == 2 && t == secrets[0] {
                            line.push('\n');
                            line.push_str(&t2);
                            line.push('\n');
                        } else if mode == 2 && next(3) == 0 {
                            let pre = ["x ", "X ", "_ ", "STRASSE", "[REDACTED]"][next(5)];
                            line.push(' ');
                            line.push_str(pre);
                            line.push_str(&t2);
                            line.push(' ');
                        } else {
                            line.push(' ');
                            line.push_str(&t2);
                            line.push(' ');
                        }
                        planted.push(t);
                    }
                    2 if next(4) == 0 => {
                        line.push_str("/host.internal/host.internal/");
                        planted.push("/host.internal/");
                    }
                    2 if next(4) == 1 => {
                        line.push_str(split_path);
                        planted.extend(["fixture-user", "9fK3mP8xQ2vL7nR4", "tW6yZ1cB5hJ0dS8u"]);
                    }
                    _ => line.push_str(glue[next(glue.len())]),
                }
            }
            doc.push_str(&line);
            doc.push('\n');
        }
        let hits = scan_text(&doc, &bl);
        let rep = format_report(&hits);
        let red = build_redacted_copy(&doc, &hits, &bl);
        assert!(
            scan_text(&red, &bl).is_empty(),
            "case {case_idx} leftover: doc={doc:?} -> red={red:?}"
        );
        for p in planted {
            assert_absent(p, &red, &rep, &doc);
        }
    }
}

#[test]
fn hold_p3_one_mb_long_lines_stay_linear() {
    let bl = load_entries("p3", "Acmex\n");
    let at_line = format!("@{}", "a-".repeat(500_000));
    let slash_line = "/ ".repeat(500_000);
    for (name, line) in [("at-dashes", at_line), ("slashes", slash_line)] {
        let t0 = std::time::Instant::now();
        let hits = scan_text(&line, &bl);
        let scan_dt = t0.elapsed();
        let t1 = std::time::Instant::now();
        let red = build_redacted_copy(&line, &hits, &bl);
        let red_dt = t1.elapsed();
        assert!(hits.is_empty() && red.len() == line.len(), "{name}");
        assert!(
            scan_dt + red_dt < std::time::Duration::from_secs(5),
            "{name} took {:?}",
            scan_dt + red_dt
        );
    }
    let rep_bl = load_entries("kmp", &format!("{}\n", "a".repeat(10_000)));
    let rep_line = format!("{}\n", "a".repeat(20_000));
    let t0 = std::time::Instant::now();
    let rh = scan_text(&rep_line, &rep_bl);
    let rred = build_redacted_copy(&rep_line, &rh, &rep_bl);
    assert_eq!(rh.len(), 10_001);
    assert_eq!(rred, "[REDACTED]\n");
    assert!(t0.elapsed() < std::time::Duration::from_secs(5));
}
