//! Offline, read-only publish safety scanner engine (stdlib only).
#![forbid(unsafe_code)]

pub mod cli;
pub mod scan;

use std::collections::BTreeMap;
use std::fs;
use std::io;
use std::path::Path;

use self::scan::{
    despace_view, find_emails, find_entropy, find_hosts, find_pem, find_unix_paths, find_win_paths,
    find_word_secrets, is_zero_width, norm_view, zw_view, Span, BUILTIN_RULES,
};

type OptSpan = (Option<usize>, Option<usize>);

/// One literal project blocklist entry loaded from `.publish-blocklist`.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct BlocklistEntry {
    id: usize,
    raw: String,
    norm: String,
    desp: String,
}

/// One resolved finding emitted by [`scan_text`].
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct Hit {
    /// 1-based line number in the scanned text.
    pub line: usize,
    /// Inclusive byte start offset within the line, if mapped.
    pub start: Option<usize>,
    /// Exclusive byte end offset within the line, if mapped.
    pub end: Option<usize>,
    /// Display hit string (masked when protected or overlapping a protected span).
    pub hit: String,
    /// Fixed built-in rule label (with `" (normalized)"` when detected after normalization).
    pub rule: String,
    /// Whether the finding is protected and masked.
    pub sensitive: bool,
}

#[derive(Clone, Copy, Debug, Eq, Ord, PartialEq, PartialOrd)]
enum Kind {
    Blocklist,
    Entropy,
    Rule,
}

struct Raw(OptSpan, Kind, usize, String, bool);

fn visible_chars(s: &str) -> String {
    s.chars()
        .filter(|&c| !is_zero_width(c) && !c.is_whitespace())
        .collect()
}

const MAX_REDACT_ROUNDS: usize = 8;

fn mask_secret(s: &str) -> String {
    let vis = visible_chars(s);
    if vis.chars().count() < 12 {
        "****".to_owned()
    } else {
        let prefix: String = vis.chars().take(4).collect();
        format!("{prefix}****")
    }
}

fn has_long_dotless_seg(s: &str) -> bool {
    visible_chars(s)
        .split(['.', '/', '\\'])
        .any(|seg| seg.chars().count() >= 20)
}

fn fs_err(err: io::Error, label: &str) -> String {
    if err.kind() == io::ErrorKind::NotFound {
        format!("{label} file not found")
    } else {
        format!("{label} path cannot be accessed")
    }
}

fn check_regular(path: &Path, label: &str, allow_absent: bool) -> Result<bool, String> {
    if let Err(err) = fs::symlink_metadata(path) {
        if allow_absent && err.kind() == io::ErrorKind::NotFound {
            return Ok(false);
        }
        return Err(fs_err(err, label));
    }
    let meta = fs::metadata(path).map_err(|e| fs_err(e, label))?;
    if !meta.is_file() {
        return Err(format!("{label} path is not a regular file"));
    }
    Ok(true)
}

/// Validate that `path` is a regular file and read its UTF-8 contents with sanitized errors.
pub fn read_utf8_file(path: &Path, label: &str) -> Result<String, String> {
    check_regular(path, label, false)?;
    let bytes = fs::read(path).map_err(|_| format!("cannot read {label} file"))?;
    String::from_utf8(bytes).map_err(|_| format!("{label} file is not valid UTF-8"))
}

/// Load literal entries from a `.publish-blocklist` file (`regex:` fails closed).
pub fn load_blocklist(
    path: &Path,
    required: bool,
    require_nonempty: bool,
) -> Result<Vec<BlocklistEntry>, String> {
    if !check_regular(path, "blocklist", !required)? {
        return Ok(Vec::new());
    }
    let content = read_utf8_file(path, "blocklist")?;
    let content = content.strip_prefix('\u{feff}').unwrap_or(&content);
    let mut entries = Vec::new();
    for (idx, raw_line) in content.lines().enumerate() {
        let trimmed = raw_line.trim();
        if trimmed.is_empty() {
            continue;
        }
        let ln = idx + 1;
        let stripped = zw_view(trimmed).0;
        let line = stripped.trim();
        if line.is_empty() {
            return Err(format!("empty or invisible literal in blocklist line {ln}"));
        }
        if line.starts_with('#') {
            continue;
        }
        if line.starts_with("regex:") {
            return Err(format!("unsupported regex entry in blocklist line {ln}"));
        }
        let norm = norm_view(line).0;
        let desp: String = norm.chars().filter(|c| !c.is_whitespace()).collect();
        if norm.is_empty() || desp.is_empty() {
            return Err(format!("empty or invisible literal in blocklist line {ln}"));
        }
        entries.push(BlocklistEntry {
            id: entries.len() + 1,
            raw: line.to_owned(),
            norm,
            desp,
        });
    }
    if require_nonempty && entries.is_empty() {
        return Err("blocklist file contains no active entries".to_owned());
    }
    Ok(entries)
}

fn map_span(sp: Option<&[Span]>, s: usize, e: usize, len: usize) -> OptSpan {
    match sp {
        None if s < e && e <= len => (Some(s), Some(e)),
        Some(v) if s < e && e <= v.len() && v[s].0 < v[e - 1].1 && v[e - 1].1 <= len => {
            (Some(v[s].0), Some(v[e - 1].1))
        }
        _ => (None, None),
    }
}

fn scan_view(
    out: &mut Vec<Raw>,
    len: usize,
    v: &str,
    sp: Option<&[Span]>,
    bl: &[BlocklistEntry],
    pass: u8,
) {
    let ci = pass != 0;
    let suf = if pass == 0 { "" } else { " (normalized)" };
    let mut add = |id: usize, spans: Vec<Span>| {
        let (lbl, sens) = BUILTIN_RULES[id - 1];
        for (s, e) in spans {
            let osp = map_span(sp, s, e, len);
            out.push(Raw(osp, Kind::Rule, id, format!("{lbl}{suf}"), sens));
        }
    };
    add(1, find_pem(v, ci));
    let (pref, keys) = find_word_secrets(v, ci);
    add(2, pref);
    add(3, keys);
    add(4, find_unix_paths(v, ci));
    add(5, find_win_paths(v, ci));
    add(6, find_emails(v));
    add(7, find_hosts(v, ci));
    for b in bl {
        let pat = [&b.raw, &b.norm, &b.desp][usize::from(pass.min(2))];
        for (s, m) in v.match_indices(pat.as_str()) {
            let osp = map_span(sp, s, s + m.len(), len);
            let rule = format!("project blocklist{suf}");
            out.push(Raw(osp, Kind::Blocklist, b.id, rule, true));
        }
    }
}

fn valid_span(line: &str, sp: OptSpan) -> Option<Span> {
    let (s, e) = (sp.0?, sp.1?);
    let ok = s < e && e <= line.len() && line.is_char_boundary(s) && line.is_char_boundary(e);
    ok.then_some((s, e))
}

fn overlaps(a: OptSpan, b: OptSpan) -> bool {
    match (a.0, a.1, b.0, b.1) {
        (Some(s1), Some(e1), Some(s2), Some(e2)) => s1 < e2 && s2 < e1,
        _ => true,
    }
}

fn merge_spans(mut spans: Vec<Span>) -> Vec<Span> {
    spans.sort_unstable();
    let mut merged: Vec<Span> = Vec::new();
    for (s, e) in spans {
        if let Some(last) = merged.last_mut().filter(|l| s <= l.1) {
            last.1 = last.1.max(e);
        } else {
            merged.push((s, e));
        }
    }
    merged
}

fn resolve_line(lineno: usize, line: &str, raw: Vec<Raw>) -> Vec<Hit> {
    let prot: Vec<(OptSpan, usize, bool)> = raw
        .iter()
        .filter(|f| f.4)
        .map(|f| {
            let vlen = valid_span(line, f.0)
                .map_or(0, |(s, e)| visible_chars(&line[s..e]).chars().count());
            (f.0, vlen, f.1 == Kind::Blocklist)
        })
        .collect();
    let mut dedup: BTreeMap<(OptSpan, Kind, usize), Raw> = BTreeMap::new();
    for f in raw {
        dedup
            .entry((f.0, f.1, f.2))
            .and_modify(|c| c.4 |= f.4)
            .or_insert(f);
    }
    let expl = merge_spans(
        dedup
            .values()
            .filter(|f| f.1 != Kind::Entropy && f.4)
            .filter_map(|f| valid_span(line, f.0))
            .collect(),
    );
    let mut ret: Vec<Raw> = dedup
        .into_values()
        .filter(|f| {
            let covered = valid_span(line, f.0)
                .is_some_and(|(s, e)| expl.iter().any(|&(ms, me)| ms <= s && e <= me));
            !(f.1 == Kind::Entropy && covered)
        })
        .collect();
    ret.sort_by(|a, b| (a.0, a.1, a.2, a.3.as_str()).cmp(&(b.0, b.1, b.2, b.3.as_str())));
    ret.into_iter()
        .map(|f| {
            let sp = valid_span(line, f.0);
            let orig = sp.map_or("", |(s, e)| &line[s..e]);
            let (hit, sensitive) = if f.1 == Kind::Blocklist {
                (format!("**** (#{})", f.2), true)
            } else if !f.4 {
                if sp.is_none()
                    || prot.iter().any(|&(ps, _, _)| overlaps(f.0, ps))
                    || has_long_dotless_seg(orig)
                {
                    ("****".to_owned(), true)
                } else {
                    let clean: String = orig.chars().filter(|&c| !is_zero_width(c)).collect();
                    (clean.replace(['\r', '\n'], " "), false)
                }
            } else {
                let conflict = sp.is_some()
                    && prot.iter().any(|&(ps, pv, is_bl)| {
                        overlaps(f.0, ps) && (is_bl || ps.0 != f.0 .0 || pv < 12)
                    });
                let short = visible_chars(orig).chars().count() < 12;
                let disp = if sp.is_none() || short || conflict {
                    "****".to_owned()
                } else {
                    mask_secret(orig)
                };
                (disp, true)
            };
            Hit {
                line: lineno,
                start: f.0 .0,
                end: f.0 .1,
                hit,
                rule: f.3,
                sensitive,
            }
        })
        .collect()
}

fn strip_eol(raw_line: &str) -> &str {
    raw_line
        .strip_suffix("\r\n")
        .or_else(|| raw_line.strip_suffix('\n'))
        .unwrap_or(raw_line)
}

fn scan_line(lineno: usize, line: &str, blocklist: &[BlocklistEntry]) -> Vec<Hit> {
    let mut raw = Vec::new();
    scan_view(&mut raw, line.len(), line, None, blocklist, 0);
    let (norm, nsp) = norm_view(line);
    if !norm.is_empty() {
        scan_view(&mut raw, line.len(), &norm, Some(&nsp), blocklist, 1);
        let (desp, dsp) = despace_view(&norm, &nsp);
        if !desp.is_empty() {
            scan_view(&mut raw, line.len(), &desp, Some(&dsp), blocklist, 2);
        }
    }
    let (zw, zsp) = zw_view(line);
    let views: [(&str, Option<&[Span]>, &str); 2] =
        [(line, None, ""), (&zw, Some(&zsp), " (normalized)")];
    for (vi, (vt, vsp, suf)) in views.into_iter().enumerate() {
        if vi == 1 && vt == line {
            continue;
        }
        for (s, e) in find_entropy(vt) {
            let osp = map_span(vsp, s, e, line.len());
            let rule = format!("secret: high-entropy token{suf}");
            raw.push(Raw(osp, Kind::Entropy, 0, rule, true));
        }
    }
    resolve_line(lineno, line, raw)
}

/// Scan `text` line-by-line across raw, normalized, and de-spaced passes.
pub fn scan_text(text: &str, blocklist: &[BlocklistEntry]) -> Vec<Hit> {
    let mut hits = Vec::new();
    for (idx, raw_line) in text.split_inclusive('\n').enumerate() {
        hits.extend(scan_line(idx + 1, strip_eol(raw_line), blocklist));
    }
    hits
}

/// Render scan findings as a Markdown table report.
pub fn format_report(hits: &[Hit]) -> String {
    if hits.is_empty() {
        return "0 hits. Nothing was changed.".to_owned();
    }
    let mut lines = vec![
        "| line | hit | rule |".to_owned(),
        "| --- | --- | --- |".to_owned(),
    ];
    for h in hits {
        let ch = h.hit.replace('|', "\\|").replace(['\r', '\n'], " ");
        let cr = h.rule.replace('|', "\\|").replace(['\r', '\n'], " ");
        lines.push(format!("| {} | {ch} | {cr} |", h.line));
    }
    let noun = if hits.len() == 1 { "hit" } else { "hits" };
    lines.push(format!("{} {noun}. Nothing was changed.", hits.len()));
    lines.join("\n")
}

fn redact_line(line: &str, pending: &[OptSpan]) -> (String, bool) {
    let spans: Vec<Span> = pending
        .iter()
        .filter_map(|&sp| valid_span(line, sp))
        .collect();
    if spans.len() != pending.len() {
        return ("[REDACTED]".to_owned(), true);
    }
    let mut out = String::with_capacity(line.len());
    let mut cur = 0;
    for (s, e) in merge_spans(spans) {
        out.push_str(&line[cur..s]);
        out.push_str("[REDACTED]");
        cur = e;
    }
    out.push_str(&line[cur..]);
    (out, false)
}

/// Produce a redacted copy of `text` replacing every hit span with `[REDACTED]`.
///
/// Re-scans modified lines for up to 8 rounds so newly exposed boundary hits are also redacted;
/// any line that still has hits after 8 rounds (or an invalid span) becomes `[REDACTED]`.
pub fn build_redacted_copy(text: &str, hits: &[Hit], blocklist: &[BlocklistEntry]) -> String {
    if hits.is_empty() {
        return text.to_owned();
    }
    let mut by_line: BTreeMap<usize, Vec<OptSpan>> = BTreeMap::new();
    for h in hits {
        by_line.entry(h.line).or_default().push((h.start, h.end));
    }
    let mut out = String::with_capacity(text.len());
    for (idx, raw_line) in text.split_inclusive('\n').enumerate() {
        let lineno = idx + 1;
        let Some(mut pending) = by_line.remove(&lineno) else {
            out.push_str(raw_line);
            continue;
        };
        let mut cur = strip_eol(raw_line).to_owned();
        let eol = &raw_line[cur.len()..];
        for round in 0..MAX_REDACT_ROUNDS {
            let (next, forced_whole) = redact_line(&cur, &pending);
            cur = next;
            if forced_whole {
                break;
            }
            pending = scan_line(lineno, &cur, blocklist)
                .into_iter()
                .map(|h| (h.start, h.end))
                .collect();
            if pending.is_empty() {
                break;
            }
            if round + 1 == MAX_REDACT_ROUNDS {
                cur = "[REDACTED]".to_owned();
            }
        }
        out.push_str(&cur);
        out.push_str(eol);
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::atomic::{AtomicUsize, Ordering};

    fn load_entries(tag: &str, body: &str) -> Vec<BlocklistEntry> {
        static SEQ: AtomicUsize = AtomicUsize::new(0);
        let n = SEQ.fetch_add(1, Ordering::Relaxed);
        let p = std::env::temp_dir().join(format!("coco-psc-{}-{tag}-{n}.bl", std::process::id()));
        fs::write(&p, body).unwrap();
        let res = load_blocklist(&p, true, true).unwrap();
        let _ = fs::remove_file(&p);
        res
    }

    #[test]
    fn planted_hits_secret_masking_clean_text_and_lowercase_home_filter() {
        let clean = concat!(
            "# Release v2.4.0\nAdded pagination and internationalization support.\n",
            "Commit digest: 0123456789abcdef0123456789abcdef01234567\n",
            "Request ID: 550e8400-e29b-41d4-a716-446655440000\ncc @jane.doe\n",
            "Ordinary paths: /tools/a/b /audio/a/b /admin/a/b C:\\tools\\a\\b\n",
        );
        let clean_rep = format_report(&scan_text(clean, &[]));
        assert_eq!(clean_rep, "0 hits. Nothing was changed.");
        let (ur, lr) = ("Users", "users");
        let lower_home = format!("/{lr}/u/app/f\n/HOME/u/app/f\nc:\\{lr}\\u\\app\\f\n");
        let lower_hits = scan_text(&lower_home, &[]);
        assert_eq!(lower_hits.len(), 3);
        assert!(lower_hits.iter().all(|h| h.rule.contains("(normalized)")));
        let entries = load_entries("planted", "# synthetic\n\nSTANDIN-TERM-A\n");
        let secrets = [
            "-----BEGIN STANDIN RSA BLOCK KEY-----",
            "tok_00001111222233334444",
            "STND1111222233334444",
            "9fK3mP8xQ2vL7nR4tW6yZ1cB5hJ0dS8u",
            "STANDIN-TERM-A",
        ];
        let sample = format!(
            "{}\nP: {}\nK: {}\nU: /{ur}/fixture-user/workspace/config.json\n\
             W: D:\\{ur}\\fixture-user\\workspace\\config.json\nE: fixture@example.invalid\n\
             H: metrics.staging.standin.internal\nR: {}\nC: {} release\n",
            secrets[0], secrets[1], secrets[2], secrets[3], secrets[4]
        );
        let hits = scan_text(&sample, &entries);
        let report = format_report(&hits);
        assert_eq!(hits.len(), 9, "{report}");
        assert!(report.contains("9 hits. Nothing was changed."));
        for s in &secrets[..4] {
            assert!(!report.contains(s) && report.contains(&format!("{}****", &s[..4])));
        }
        assert!(
            !report.contains("STAN") && report.contains("| 9 | **** (#1) | project blocklist |")
        );
        assert!(scan_text(&build_redacted_copy(&sample, &hits, &entries), &entries).is_empty());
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
        for s in [tok_a, tok_b, ent, "ZETA", "P9_", "STAN", "DUP-"] {
            assert!(!report.contains(s), "leaked {s}:\n{report}");
        }
        assert!(report.contains(&format!("/{ur}/u/ok.txt")));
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
    fn hold_p1_masking_rules_and_glued_dotless_snippets() {
        let bl = load_entries("p1", "Acmex\nZenith\nCorvus\nStraße\n");
        for (idx, t) in ["Acmex", "Zenith", "Corvus"].iter().enumerate() {
            let rep = format_report(&scan_text(&format!("by {t} today\n"), &bl));
            let expected = format!("| 1 | **** (#{}) | project blocklist |", idx + 1);
            assert!(rep.contains(&expected), "{t}: {rep}");
            assert!(!rep.contains(&t[..4]), "{t}: {rep}");
        }
        assert_eq!(mask_secret("12345678901"), "****");
        assert_eq!(mask_secret("12345\u{200b}678901"), "****");
        assert_eq!(mask_secret("123456789012"), "1234****");
        let glued = concat!(
            "xSTND1111222233334444db.prod.internal\n",
            "xSTND1111222233334444@example.invalid\n",
            "/Users/u/xSTND1111222233334444\n",
            "ok user@example.invalid db.prod.internal\n",
        );
        let hits = scan_text(glued, &[]);
        let rep = format_report(&hits);
        assert!(!rep.contains("STND1111222233334444"), "{rep}");
        assert!(rep.contains("| 1 | **** | internal host |"), "{rep}");
        assert!(rep.contains("| 2 | **** | email address |"), "{rep}");
        assert!(rep.contains("| 3 | **** | machine path |"), "{rep}");
        assert!(rep.contains("user@example.invalid") && rep.contains("db.prod.internal"));
        let sharp = "by S t r a ß e today\n";
        let sh_hits = scan_text(sharp, &bl);
        let sh_rep = format_report(&sh_hits);
        assert!(
            sh_rep.contains("| 1 | **** (#4) | project blocklist (normalized) |"),
            "{sh_rep}"
        );
        assert!(!sh_rep.to_lowercase().contains("stra"), "{sh_rep}");
        assert!(scan_text(&build_redacted_copy(sharp, &sh_hits, &bl), &bl).is_empty());
        let short_ent = resolve_line(
            1,
            "12345678901",
            vec![Raw((Some(0), Some(11)), Kind::Entropy, 0, "s".into(), true)],
        );
        assert_eq!(short_ent[0].hit, "****");
        let twelve_ent = resolve_line(
            1,
            "123456789012",
            vec![Raw((Some(0), Some(12)), Kind::Entropy, 0, "s".into(), true)],
        );
        assert_eq!(twelve_ent[0].hit, "1234****");
        let bl_prefix_ent = resolve_line(
            1,
            "Acmex67890123456",
            vec![
                Raw(
                    (Some(0), Some(5)),
                    Kind::Blocklist,
                    1,
                    "project blocklist".into(),
                    true,
                ),
                Raw((Some(0), Some(16)), Kind::Entropy, 0, "s".into(), true),
            ],
        );
        assert_eq!(bl_prefix_ent[0].hit, "**** (#1)");
        assert_eq!(bl_prefix_ent[1].hit, "****");
    }

    #[test]
    fn hold_p2_iterative_redaction_and_eight_round_fallback() {
        let bl = load_entries("p2", "Acmex\n");
        for line in [
            "db.prod.internal-----BEGIN STANDIN RSA BLOCK KEY-----\n",
            "tok_00001111222233334444Acmex\n",
            "9fK3mP8xQ2vL7nR4tW6yZ1cB5hJ0dS8uxuser@example.com\n",
        ] {
            let hits = scan_text(line, &bl);
            let red = build_redacted_copy(line, &hits, &bl);
            assert!(scan_text(&red, &bl).is_empty(), "leftover in {red:?}");
        }
        let self_hit = load_entries("p2fb", "ACT\n");
        let crlf = "safe line\nkeep tok_00001111222233334444\r\nend\n";
        let hits_crlf = scan_text(crlf, &self_hit);
        assert_eq!(
            build_redacted_copy(crlf, &hits_crlf, &self_hit),
            "safe line\n[REDACTED]\r\nend\n"
        );
        let no_eol = "keep tok_00001111222233334444";
        let hits_no = scan_text(no_eol, &self_hit);
        assert_eq!(
            build_redacted_copy(no_eol, &hits_no, &self_hit),
            "[REDACTED]"
        );
        assert_eq!(build_redacted_copy("", &[], &bl), "");
        assert_eq!(
            read_utf8_file(Path::new("/definitely-missing-coco-psc/file"), "input").unwrap_err(),
            "input file not found"
        );
        assert_eq!(
            load_blocklist(Path::new("/definitely-missing-coco-psc/bl"), true, true).unwrap_err(),
            "blocklist file not found"
        );
        let dir_err = read_utf8_file(&std::env::temp_dir(), "input").unwrap_err();
        assert_eq!(dir_err, "input path is not a regular file");
        let bad_p = std::env::temp_dir().join(format!("coco-psc-bad-{}.txt", std::process::id()));
        fs::write(&bad_p, [0xffu8, 0xfe, 0x80]).unwrap();
        let utf8_err = read_utf8_file(&bad_p, "input").unwrap_err();
        let _ = fs::remove_file(&bad_p);
        assert_eq!(utf8_err, "input file is not valid UTF-8");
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
        let terms = ["Acmex", "Blue Harbor", "STANDIN-TERM-A", "Straße", "P9_"];
        let bl = load_entries("fuzz", &format!("{}\n", terms.join("\n")));
        let secrets = [
            "tok_00001111222233334444",
            "STND1111222233334444",
            "9fK3mP8xQ2vL7nR4tW6yZ1cB5hJ0dS8u",
            "-----BEGIN STANDIN RSA BLOCK KEY-----",
        ];
        let glue = [
            " ",
            "",
            "\u{200b}",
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
        let squash = |x: &str| {
            x.chars()
                .filter(|&c| !is_zero_width(c) && !c.is_whitespace())
                .flat_map(|c| c.to_lowercase())
                .collect::<String>()
                .replace('ß', "ss")
        };
        for _ in 0..5_000 {
            let mut line = String::new();
            let mut planted = Vec::new();
            for _ in 0..1 + next(6) {
                if next(5) < 2 {
                    let t = if next(2) == 0 {
                        terms[next(terms.len())]
                    } else {
                        secrets[next(secrets.len())]
                    };
                    let clean = (line.is_empty() || line.ends_with(' ')) && next(2) == 0;
                    let t2: String = match next(4) {
                        0 => t.to_owned(),
                        1 => t
                            .chars()
                            .map(|c| {
                                if next(6) == 0 {
                                    format!("{c}\u{200b}")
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
                    line.push_str(&t2);
                    if clean {
                        line.push(' ');
                    }
                    planted.push((t, clean));
                } else {
                    line.push_str(glue[next(glue.len())]);
                }
            }
            let text = format!("{line}\n");
            let hits = scan_text(&text, &bl);
            let rep = squash(&format_report(&hits));
            for (t, clean) in planted {
                let q = squash(t);
                assert!(
                    !(q.chars().count() > 4 && rep.contains(&q) && !hits.is_empty()),
                    "leak {t:?} in {line:?}: {rep}"
                );
                if clean && terms.contains(&t) {
                    assert!(
                        hits.iter().any(|h| h.rule.starts_with("project")),
                        "miss {t:?} in {line:?}"
                    );
                }
            }
            let red = build_redacted_copy(&text, &hits, &bl);
            assert!(
                scan_text(&red, &bl).is_empty(),
                "leftover {line:?} -> {red:?}"
            );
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
            println!("1MB {name}: scan {scan_dt:?}, redact {red_dt:?}");
            assert!(hits.is_empty() && red.len() == line.len(), "{name}");
            assert!(
                scan_dt + red_dt < std::time::Duration::from_secs(5),
                "{name} took {:?}",
                scan_dt + red_dt
            );
        }
    }
}
