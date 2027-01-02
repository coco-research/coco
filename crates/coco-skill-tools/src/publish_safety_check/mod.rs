//! Offline, read-only publish safety scanner engine (stdlib only).
#![forbid(unsafe_code)]

pub mod scan;

use std::collections::BTreeMap;
use std::fs;
use std::io;
use std::path::Path;

use self::scan::{
    despace_view, find_emails, find_entropy, find_hosts, find_pem_markers, find_spaced_keys,
    find_unix_paths, find_win_paths, find_word_secrets, is_zero_width, norm_view, zw_view, Span,
    BUILTIN_RULES,
};

type OptSpan = (Option<usize>, Option<usize>);

/// One literal project blocklist entry loaded from `.publish-blocklist`.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct BlocklistEntry {
    id: usize,
    raw: String,
    norm: String,
    desp: String,
    lps: [Vec<usize>; 3],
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

const MAX_REDACT_ROUNDS: usize = 8;

fn fs_err(err: io::Error, label: &str) -> String {
    if err.kind() == io::ErrorKind::NotFound {
        format!("{label} file not found")
    } else {
        format!("{label} path cannot be accessed")
    }
}

fn check_regular(path: &Path, label: &str, allow_absent: bool) -> Result<bool, String> {
    let meta = match fs::symlink_metadata(path) {
        Ok(m) => m,
        Err(err) if allow_absent && err.kind() == io::ErrorKind::NotFound => return Ok(false),
        Err(err) => return Err(fs_err(err, label)),
    };
    if meta.file_type().is_symlink() || !meta.is_file() {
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
    let mut entries = Vec::new();
    for (idx, raw_line) in read_utf8_file(path, "blocklist")?.lines().enumerate() {
        let trimmed = raw_line.trim();
        if trimmed.is_empty() {
            continue;
        }
        let ln = idx + 1;
        let stripped: String = trimmed.chars().filter(|&c| !is_zero_width(c)).collect();
        let line = stripped.trim();
        if line.is_empty() {
            return Err(format!("empty or invisible literal in blocklist line {ln}"));
        }
        if line.starts_with('#') {
            continue;
        }
        if line
            .get(..6)
            .is_some_and(|p| p.eq_ignore_ascii_case("regex:"))
        {
            return Err(format!("unsupported regex entry in blocklist line {ln}"));
        }
        let norm = norm_view(line).0;
        let desp: String = norm.chars().filter(|c| !c.is_whitespace()).collect();
        if norm.is_empty() || desp.is_empty() {
            return Err(format!("empty or invisible literal in blocklist line {ln}"));
        }
        let lps = [
            kmp_lps(line.as_bytes()),
            kmp_lps(norm.as_bytes()),
            kmp_lps(desp.as_bytes()),
        ];
        entries.push(BlocklistEntry {
            id: entries.len() + 1,
            raw: line.to_owned(),
            norm,
            desp,
            lps,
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

fn kmp_lps(pat: &[u8]) -> Vec<usize> {
    let mut lps = vec![0usize; pat.len()];
    let (mut len, mut i) = (0usize, 1usize);
    while i < pat.len() {
        if pat[i] == pat[len] {
            len += 1;
            lps[i] = len;
            i += 1;
        } else if len > 0 {
            len = lps[len - 1];
        } else {
            i += 1;
        }
    }
    lps
}

fn kmp_find_all(hay: &[u8], pat: &[u8], lps: &[usize]) -> Vec<usize> {
    if pat.is_empty() || pat.len() > hay.len() {
        return Vec::new();
    }
    let (mut out, mut j, mut k) = (Vec::new(), 0usize, 0usize);
    while k < hay.len() {
        if hay[k] == pat[j] {
            k += 1;
            j += 1;
            if j == pat.len() {
                out.push(k - j);
                j = lps[j - 1];
            }
        } else if j > 0 {
            j = lps[j - 1];
        } else {
            k += 1;
        }
    }
    out
}

fn pem_label(s: &str, is_end: bool) -> String {
    let norm: String = s
        .chars()
        .filter(|&c| !is_zero_width(c))
        .flat_map(char::to_lowercase)
        .collect();
    let pre = if is_end { "-----end" } else { "-----begin" };
    let inner = norm
        .strip_prefix(pre)
        .and_then(|r| r.strip_suffix("key-----"))
        .unwrap_or(&norm);
    inner.split_ascii_whitespace().collect::<Vec<_>>().join(" ")
}

type PemEvent = (OptSpan, bool, bool, String);

fn scan_view(
    out: &mut Vec<Raw>,
    pem_ev: &mut Vec<PemEvent>,
    orig: &str,
    v: &str,
    sp: Option<&[Span]>,
    bl: &[BlocklistEntry],
    pass: u8,
) {
    let (ci, len) = (pass != 0, orig.len());
    let suf = if pass == 0 { "" } else { " (normalized)" };
    for is_end in [false, true] {
        for (s, e) in find_pem_markers(v, ci, pass == 2, is_end) {
            if pass == 2 {
                let ks = e - "key-----".len();
                let ws = sp.is_some_and(|m| {
                    orig.get(m[ks - 1].0..m[ks + 2].1)
                        .is_some_and(|w| w.chars().any(char::is_whitespace))
                });
                if !ws {
                    continue;
                }
            }
            pem_ev.push((
                map_span(sp, s, e, len),
                is_end,
                ci,
                pem_label(&v[s..e], is_end),
            ));
        }
    }
    let mut add = |id: usize, spans: Vec<Span>| {
        let (lbl, sens) = BUILTIN_RULES[id - 1];
        for (s, e) in spans {
            out.push(Raw(
                map_span(sp, s, e, len),
                Kind::Rule,
                id,
                format!("{lbl}{suf}"),
                sens,
            ));
        }
    };
    let (pref, keys) = find_word_secrets(v, ci);
    add(2, pref);
    add(3, keys);
    add(4, find_unix_paths(v, ci));
    add(5, find_win_paths(v, ci));
    add(6, find_emails(v));
    add(7, find_hosts(v, ci));
    for b in bl {
        let idx = usize::from(pass.min(2));
        let pat = [&b.raw, &b.norm, &b.desp][idx].as_str();
        for s in kmp_find_all(v.as_bytes(), pat.as_bytes(), &b.lps[idx]) {
            let osp = map_span(sp, s, s + pat.len(), len);
            out.push(Raw(
                osp,
                Kind::Blocklist,
                b.id,
                format!("project blocklist{suf}"),
                true,
            ));
        }
    }
}

fn valid_span(line: &str, sp: OptSpan) -> Option<Span> {
    let (s, e) = (sp.0?, sp.1?);
    let ok = s < e && e <= line.len() && line.is_char_boundary(s) && line.is_char_boundary(e);
    ok.then_some((s, e))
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

fn resolve_pem(
    raw: &mut Vec<Raw>,
    line: &str,
    mut events: Vec<PemEvent>,
    in_pem: &mut BTreeMap<String, usize>,
) {
    events.sort_by_key(|(sp, is_end, is_norm, _)| (sp.0.unwrap_or(0), *is_end, *is_norm));
    let mut last: [Option<(usize, Option<Span>)>; 2] = [None, None];
    let mut dedup: Vec<PemEvent> = Vec::with_capacity(events.len());
    for ev in events {
        let cur = match (ev.0 .0, ev.0 .1) {
            (Some(s), Some(e)) => Some((s, e)),
            _ => None,
        };
        let slot = &mut last[usize::from(ev.1)];
        if let Some((idx, prev)) = slot {
            let overlap = match (*prev, cur) {
                (Some((ps, pe)), Some((s, e))) if s < pe => {
                    *prev = Some((ps, pe.max(e)));
                    true
                }
                (None, _) | (_, None) => {
                    *prev = None;
                    true
                }
                _ => false,
            };
            if overlap {
                dedup[*idx].2 &= ev.2;
                if ev.3.len() < dedup[*idx].3.len() {
                    dedup[*idx].3 = ev.3;
                }
                continue;
            }
        }
        *slot = Some((dedup.len(), cur));
        dedup.push(ev);
    }
    let mut line_start = (!in_pem.is_empty()).then_some((0usize, false));
    let mut end_pos = 0usize;
    let push_pem = |out: &mut Vec<Raw>, osp: OptSpan, norm: bool| {
        let suf = if norm { " (normalized)" } else { "" };
        out.push(Raw(
            osp,
            Kind::Rule,
            1,
            format!("{}{suf}", BUILTIN_RULES[0].0),
            true,
        ));
    };
    for (osp, is_end, is_norm, lbl) in dedup {
        let (s, e, mapped) = match valid_span(line, osp) {
            Some((s, e)) => (s, e, true),
            None => {
                push_pem(raw, (None, None), is_norm);
                (0, 0, false)
            }
        };
        if !is_end {
            *in_pem.entry(lbl).or_insert(0) += 1;
            line_start.get_or_insert((s, is_norm));
        } else if let Some(c) = in_pem.get_mut(&lbl) {
            if *c <= 1 {
                in_pem.remove(&lbl);
            } else {
                *c -= 1;
            }
            if in_pem.is_empty() {
                let (st, pnorm) = line_start.take().unwrap_or((s, is_norm));
                if mapped && e > end_pos {
                    push_pem(raw, (Some(st), Some(e)), pnorm || is_norm);
                    end_pos = e;
                }
            }
        } else if mapped && in_pem.is_empty() && line_start.is_none() && s >= end_pos {
            push_pem(raw, (Some(s), Some(e)), is_norm);
            end_pos = e;
        }
    }
    if let Some((st, pnorm)) = line_start {
        let osp = if st < line.len() {
            (Some(st), Some(line.len()))
        } else {
            (None, None)
        };
        push_pem(raw, osp, pnorm);
    }
}

fn resolve_line(lineno: usize, line: &str, raw: Vec<Raw>) -> Vec<Hit> {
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
            let hit = if f.1 == Kind::Blocklist {
                format!("**** (#{})", f.2)
            } else {
                "****".to_owned()
            };
            Hit {
                line: lineno,
                start: f.0 .0,
                end: f.0 .1,
                hit,
                rule: f.3,
                sensitive: true,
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

fn scan_line(
    lineno: usize,
    line: &str,
    blocklist: &[BlocklistEntry],
    in_pem: &mut BTreeMap<String, usize>,
) -> Vec<Hit> {
    let (mut raw, mut pem_ev) = (Vec::new(), Vec::new());
    scan_view(&mut raw, &mut pem_ev, line, line, None, blocklist, 0);
    let (norm, nsp) = norm_view(line);
    if !norm.is_empty() {
        scan_view(&mut raw, &mut pem_ev, line, &norm, Some(&nsp), blocklist, 1);
        let (desp, dsp) = despace_view(&norm, &nsp);
        if !desp.is_empty() {
            scan_view(&mut raw, &mut pem_ev, line, &desp, Some(&dsp), blocklist, 2);
            for (s, e) in find_spaced_keys(&desp, &dsp, line) {
                let rule = format!("{} (normalized)", BUILTIN_RULES[2].0);
                let osp = map_span(Some(&dsp), s, e, line.len());
                raw.push(Raw(osp, Kind::Rule, 3, rule, true));
            }
        }
    }
    resolve_pem(&mut raw, line, pem_ev, in_pem);
    let (zw, zsp) = zw_view(line);
    let views: [(&str, Option<&[Span]>, &str); 2] =
        [(line, None, ""), (&zw, Some(&zsp), " (normalized)")];
    for (vi, (vt, vsp, suf)) in views.into_iter().enumerate() {
        if vi == 1 && vt == line {
            continue;
        }
        for (s, e) in find_entropy(vt) {
            let osp = map_span(vsp, s, e, line.len());
            raw.push(Raw(
                osp,
                Kind::Entropy,
                0,
                format!("secret: high-entropy token{suf}"),
                true,
            ));
        }
    }
    resolve_line(lineno, line, raw)
}

/// Scan `text` line-by-line across raw, normalized, and de-spaced passes.
pub fn scan_text(text: &str, blocklist: &[BlocklistEntry]) -> Vec<Hit> {
    let (mut hits, mut in_pem) = (Vec::new(), BTreeMap::new());
    for (idx, raw_line) in text.split_inclusive('\n').enumerate() {
        hits.extend(scan_line(
            idx + 1,
            strip_eol(raw_line),
            blocklist,
            &mut in_pem,
        ));
    }
    hits
}

/// Render scan findings as a Markdown table report.
pub fn format_report(hits: &[Hit]) -> String {
    if hits.is_empty() {
        return "0 hits. Nothing was changed.".to_owned();
    }
    let clean = |s: &str| {
        s.chars()
            .filter(|&c| !is_zero_width(c))
            .collect::<String>()
            .replace('|', "\\|")
            .replace(['\r', '\n'], " ")
    };
    let mut lines = vec![
        "| line | hit | rule |".to_owned(),
        "| --- | --- | --- |".to_owned(),
    ];
    for h in hits {
        lines.push(format!(
            "| {} | {} | {} |",
            h.line,
            clean(&h.hit),
            clean(&h.rule)
        ));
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
            pending = scan_line(lineno, &cur, blocklist, &mut BTreeMap::new())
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
    fn planted_hits_clean_text_and_no_clear_text_report() {
        let clean = concat!(
            "# Release v2.4.0\nAdded pagination and internationalization support.\n",
            "Digest: 0123456789abcdef0123456789abcdef01234567\n",
            "Digest: ABCDEF0123456789ABCDEF0123456789ABCDEF01_ a b c\n",
            "-----BEGIN MONKEY-----\nsafe line\n",
            "Request ID: 550e8400-e29b-41d4-a716-446655440000\ncc @jane.doe\n",
            "Paths: /tools/a/b /audio/a/b /admin/a/b C:\\tools\\a\\b\n",
        );
        let clean_rep = format_report(&scan_text(clean, &[]));
        assert_eq!(clean_rep, "0 hits. Nothing was changed.");
        let ur = "Users";
        let entries = load_entries("planted", "# synthetic\n\nSTANDIN-TERM-A\n");
        let secrets = [
            "-----BEGIN STANDIN RSA BLOCK KEY-----",
            "tok_00001111222233334444",
            "STND1111222233334444",
            "9fK3mP8xQ2vL7nR4tW6yZ1cB5hJ0dS8u",
            "STANDIN-TERM-A",
        ];
        let sample = format!(
            "{}\naB==\n-----END STANDIN RSA BLOCK KEY-----\nP: {}\nK: {}\n\
             U: /{ur}/fixture-user/workspace/config.json\n\
             W: D:\\{ur}\\fixture-user\\workspace\\config.json\nE: fixture@example.invalid\n\
             H: metrics.staging.standin.internal\nR: {}\nC: {} release\n",
            secrets[0], secrets[1], secrets[2], secrets[3], secrets[4]
        );
        let hits = scan_text(&sample, &entries);
        let report = format_report(&hits);
        assert_eq!(hits.len(), 11, "{report}");
        for s in secrets {
            assert!(!report.contains(s) && !report.contains(&s[..4]));
        }
        assert!(report.contains("| 11 | **** (#1) | project blocklist |"));
        assert!(!report.contains("fixture-user") && !report.contains("example.invalid"));
        assert!(scan_text(&build_redacted_copy(&sample, &hits, &entries), &entries).is_empty());
    }

    #[test]
    fn multiline_and_unclosed_pem_blocks() {
        let pem = concat!(
            "pre\n-----BEGIN STANDIN RSA BLOCK KEY-----\n",
            "MIIBCgKCAQEAline01\n\naB==\n",
            "-----END STANDIN RSA BLOCK KEY-----\npost\n",
        );
        let ph = scan_text(pem, &[]);
        let pr = format_report(&ph);
        let pred = build_redacted_copy(pem, &ph, &[]);
        assert!(pred.starts_with("pre\n") && pred.ends_with("\npost\n"));
        assert!(!pred.contains("aB==") && !pred.contains("MIIBCgKCAQEAline01"));
        assert!(!pr.contains("aB==") && scan_text(&pred, &[]).is_empty());
        let open_pem = "ok\n-----BEGIN STANDIN RSA BLOCK KEY-----\nMIIBCgKCAQEA\nzX==\ntail\n";
        let ored = build_redacted_copy(open_pem, &scan_text(open_pem, &[]), &[]);
        assert!(ored.starts_with("ok\n") && !ored.contains("zX==") && !ored.contains("tail"));
        assert!(scan_text(&ored, &[]).is_empty());
        let cases = [
            "-----BEG\u{2063}IN RSA KEY-----\nxY==\n-----E N D R S A K E Y-----\n",
            "-----BEGIN STANDIN RSA BLOCK KEY-----\nline1\n-----END PUBLIC KEY-----\nxY==\n-----END STANDIN RSA BLOCK KEY-----\n",
            "-----BEGINBLOCK KEY-----\nxY==\n-----ENDBLOCK KEY-----\n",
            "-----BEGIN STANDIN A BLOCK KEY-----\n-----BEGIN STANDIN B BLOCK KEY-----\n-----END STANDIN A BLOCK KEY-----\nxY==\n-----END STANDIN B BLOCK KEY-----\n",
            "-----BEGIN STANDIN A BLOCK KEY-----\n-----BEGIN STANDIN A BLOCK KEY-----\n-----END STANDIN A BLOCK KEY-----\nxY==\n-----END STANDIN A BLOCK KEY-----\n",
            "-----BEGIN FOO BAR KEY-----\nline1\n-----END FOOBAR KEY-----\nxY==\n-----END FOO BAR KEY-----\n",
        ];
        for src in cases {
            let red = build_redacted_copy(src, &scan_text(src, &[]), &[]);
            assert!(!red.contains("xY==") && scan_text(&red, &[]).is_empty());
        }
        let sp_pem = "-----BEGIN R S A KEY-----\nbody\n-----END RSA KEY-----\nafter\n";
        let sp_red = build_redacted_copy(sp_pem, &scan_text(sp_pem, &[]), &[]);
        assert!(!sp_red.contains("body") && sp_red.contains("after"));
    }

    #[test]
    fn overlapping_blocklist_and_invisible_unicode() {
        let ov_bl = load_entries("ov2", "/host.internal/\n");
        let ov_txt = "/host.internal/host.internal/\n";
        let ov_h = scan_text(ov_txt, &ov_bl);
        let cnt = ov_h
            .iter()
            .filter(|h| h.rule.starts_with("project"))
            .count();
        assert_eq!(cnt, 2);
        let ov_red = build_redacted_copy(ov_txt, &ov_h, &ov_bl);
        assert!(!format_report(&ov_h).contains("host.internal"));
        assert_eq!(ov_red, "[REDACTED]\n");
        assert!(scan_text(&ov_red, &ov_bl).is_empty());

        let inv_bl = load_entries("inv", "acme\n");
        let inv_txt = "/Users/dev/ac\u{2063}me/app.txt\n";
        let inv_h = scan_text(inv_txt, &inv_bl);
        let inv_rep = format_report(&inv_h);
        let inv_red = build_redacted_copy(inv_txt, &inv_h, &inv_bl);
        assert!(inv_h.iter().any(|h| h.rule.starts_with("project")));
        assert!(!inv_rep.contains("acme") && !inv_rep.contains('\u{2063}'));
        assert!(!inv_red.contains("ac\u{2063}me") && scan_text(&inv_red, &inv_bl).is_empty());
    }

    #[test]
    fn rejects_symlinks_and_invisible_regex_entries() {
        static SYM_SEQ: AtomicUsize = AtomicUsize::new(0);
        let n = SYM_SEQ.fetch_add(1, Ordering::Relaxed);
        let dir = std::env::temp_dir().join(format!("coco-psc-sym-{}-{n}", std::process::id()));
        fs::create_dir(&dir).unwrap();
        let bom_rx = dir.join("bom-rx.bl");
        fs::write(&bom_rx, "\u{feff}regex:foo\n").unwrap();
        let err = load_blocklist(&bom_rx, true, true).unwrap_err();
        assert!(err.contains("unsupported regex"));
        #[cfg(unix)]
        {
            let real = dir.join("real.txt");
            let link = dir.join("link.txt");
            fs::write(&real, "STANDIN\n").unwrap();
            std::os::unix::fs::symlink(&real, &link).unwrap();
            assert!(read_utf8_file(&link, "input")
                .unwrap_err()
                .contains("not a regular"));
            assert!(load_blocklist(&link, true, true)
                .unwrap_err()
                .contains("not a regular"));
        }
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn spaced_key_prefix_and_redacted_marker_boundaries() {
        let bl = load_entries("edge", "STRASSE\nSTANDIN-TERM-A\n");
        for line in [
            "x S T N D 1 1 1 1 2 2 2 2 3 3 3 3 4 4 4 4\n",
            "X S T N D 1 1 1 1 2 2 2 2 3 3 3 3 4 4 4 4\n",
            "_ S T N D 1 1 1 1 2 2 2 2 3 3 3 3 4 4 4 4\n",
        ] {
            let hits = scan_text(line, &bl);
            let red = build_redacted_copy(line, &hits, &bl);
            assert!(!red.contains("S T N D") && !red.contains("4 4 4 4"));
            assert!(scan_text(&red, &bl).is_empty());
        }
        assert!(scan_text("internationalization1\n", &bl).is_empty());
        assert!(scan_text("i n t e r n a t i o n a l i z a t i o n 1\n", &bl).is_empty());
        let glued = "STRASSES T A N D I N - T E R M - A\n";
        let gred = build_redacted_copy(glued, &scan_text(glued, &bl), &bl);
        assert!(!gred.contains("T A N D I N") && scan_text(&gred, &bl).is_empty());
    }
}
