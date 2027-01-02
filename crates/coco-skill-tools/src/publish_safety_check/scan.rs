//! Span-mapped normalization views and built-in detectors for publish safety scanning.
#![forbid(unsafe_code)]

/// Inclusive-start, exclusive-end byte span in a UTF-8 line.
pub type Span = (usize, usize);

const INTERNAL_TLDS: [&[u8]; 3] = [b"local", b"internal", b"corp"];

/// Built-in fixed rule labels and native sensitivity flags.
pub const BUILTIN_RULES: [(&str, bool); 7] = [
    ("secret: pem block header", true),
    ("secret: prefixed token", true),
    ("secret: uppercase key id", true),
    ("machine path", false),
    ("windows machine path", false),
    ("email address", false),
    ("internal host", false),
];

const INVISIBLE_RANGES: [(char, char); 25] = [
    ('\u{00AD}', '\u{00AD}'),
    ('\u{034F}', '\u{034F}'),
    ('\u{0600}', '\u{0605}'),
    ('\u{061C}', '\u{061C}'),
    ('\u{06DD}', '\u{06DD}'),
    ('\u{070F}', '\u{070F}'),
    ('\u{0890}', '\u{0891}'),
    ('\u{08E2}', '\u{08E2}'),
    ('\u{115F}', '\u{1160}'),
    ('\u{17B4}', '\u{17B5}'),
    ('\u{180B}', '\u{180F}'),
    ('\u{200B}', '\u{200F}'),
    ('\u{202A}', '\u{202E}'),
    ('\u{2060}', '\u{206F}'),
    ('\u{3164}', '\u{3164}'),
    ('\u{FE00}', '\u{FE0F}'),
    ('\u{FEFF}', '\u{FEFF}'),
    ('\u{FFA0}', '\u{FFA0}'),
    ('\u{FFF0}', '\u{FFFB}'),
    ('\u{110BD}', '\u{110BD}'),
    ('\u{110CD}', '\u{110CD}'),
    ('\u{13430}', '\u{1343F}'),
    ('\u{1BCA0}', '\u{1BCA3}'),
    ('\u{1D173}', '\u{1D17A}'),
    ('\u{E0000}', '\u{E0FFF}'),
];

/// Return `true` if `c` is a Unicode Default_Ignorable or `Cf` format character.
pub fn is_zero_width(c: char) -> bool {
    INVISIBLE_RANGES.iter().any(|&(a, b)| a <= c && c <= b)
}

fn is_word(c: char) -> bool {
    c.is_alphanumeric() || c == '_'
}

fn is_path_seg(b: u8) -> bool {
    b.is_ascii_alphanumeric() || matches!(b, b'.' | b'_' | b'-')
}

fn ascii_alpha(c: u8, ci: bool, upper: bool) -> bool {
    if ci {
        c.is_ascii_alphabetic()
    } else if upper {
        c.is_ascii_uppercase()
    } else {
        c.is_ascii_lowercase()
    }
}

fn eq_bytes(a: &[u8], b: &[u8], ci: bool) -> bool {
    if ci {
        a.eq_ignore_ascii_case(b)
    } else {
        a == b
    }
}

fn is_word_boundary(s: &str, pos: usize) -> bool {
    let prev = s[..pos].chars().next_back().is_some_and(is_word);
    let next = s[pos..].chars().next().is_some_and(is_word);
    prev != next
}

fn take_while(b: &[u8], mut i: usize, p: fn(u8) -> bool) -> usize {
    while i < b.len() && p(b[i]) {
        i += 1;
    }
    i
}

fn ascii_runs(s: &str, p: fn(u8) -> bool) -> Vec<Span> {
    let (mut out, b, mut i) = (Vec::new(), s.as_bytes(), 0);
    while i < b.len() {
        if p(b[i]) {
            let st = i;
            i = take_while(b, i + 1, p);
            out.push((st, i));
        } else {
            i += 1;
        }
    }
    out
}

/// Return `true` if `tok` meets high-entropy secret thresholds (excluding hex digests and UUIDs).
pub fn is_high_entropy(tok: &str) -> bool {
    let b = tok.as_bytes();
    let is_hex = (32..=64).contains(&b.len()) && b.iter().all(u8::is_ascii_hexdigit);
    let is_uuid = b.len() == 36
        && b.iter().enumerate().all(|(i, &c)| {
            let dash = matches!(i, 8 | 13 | 18 | 23);
            (dash && c == b'-') || (!dash && c.is_ascii_hexdigit())
        });
    let classes = usize::from(b.iter().any(u8::is_ascii_lowercase))
        + usize::from(b.iter().any(u8::is_ascii_uppercase))
        + usize::from(b.iter().any(u8::is_ascii_digit));
    if b.len() < 24 || is_hex || is_uuid || classes < 3 {
        return false;
    }
    let mut counts = [0u32; 128];
    for &c in b {
        if (c as usize) < 128 {
            counts[c as usize] += 1;
        }
    }
    let mut ent = 0.0;
    for &c in counts.iter().filter(|&&c| c > 0) {
        let p = f64::from(c) / b.len() as f64;
        ent -= p * p.log2();
    }
    ent >= 3.8
}

/// Strip zero-width characters from `line`, returning per-byte original spans.
pub fn zw_view(line: &str) -> (String, Vec<Span>) {
    let mut out = String::with_capacity(line.len());
    let mut sp = Vec::with_capacity(line.len());
    for (i, ch) in line.char_indices() {
        if !is_zero_width(ch) {
            out.push(ch);
            sp.resize(out.len(), (i, i + ch.len_utf8()));
        }
    }
    (out, sp)
}

/// Strip zero-width characters, trim and collapse whitespace, and fold case (including `ß -> ss`).
pub fn norm_view(line: &str) -> (String, Vec<Span>) {
    let mut out = String::with_capacity(line.len());
    let mut sp = Vec::with_capacity(line.len());
    let mut ws: Option<Span> = None;
    for (i, ch) in line.char_indices() {
        let end = i + ch.len_utf8();
        if is_zero_width(ch) {
            if let Some(w) = &mut ws {
                w.1 = end;
            }
            continue;
        }
        if ch.is_whitespace() {
            if !out.is_empty() {
                ws = Some((ws.map_or(i, |w| w.0), end));
            }
            continue;
        }
        if let Some(w) = ws.take() {
            out.push(' ');
            sp.push(w);
        }
        if matches!(ch, 'ß' | 'ẞ') {
            out.push_str("ss");
        } else {
            out.extend(ch.to_lowercase());
        }
        sp.resize(out.len(), (i, end));
    }
    (out, sp)
}

#[derive(Clone, Copy)]
struct RunInfo {
    has_slash: bool,
    len: usize,
    first: u8,
    last: u8,
}

impl RunInfo {
    fn from_tok(tok: &str) -> Self {
        let b = tok.as_bytes();
        Self {
            has_slash: b.iter().any(|&c| c == b'/' || c == b'\\'),
            len: b.len(),
            first: b[0],
            last: b[b.len() - 1],
        }
    }

    fn push_tok(&mut self, tok: &str) {
        let b = tok.as_bytes();
        self.has_slash |= b.iter().any(|&c| c == b'/' || c == b'\\');
        self.len += b.len();
        self.last = b[b.len() - 1];
    }

    fn is_drive(&self) -> bool {
        self.len == 2 && self.last == b':' && self.first.is_ascii_alphabetic()
    }
}

/// Collapse single-character spaced runs and isolated separators on a normalized view.
pub fn despace_view(norm: &str, nsp: &[Span]) -> (String, Vec<Span>) {
    const MARKER: &str = "[redacted]";
    let (mut toks, mut pos) = (Vec::new(), 0);
    for t in norm.split(' ') {
        if !t.is_empty() {
            let mut cur = 0;
            while t.len() >= MARKER.len() {
                let Some(rel) = t[cur..].find(MARKER) else {
                    break;
                };
                if rel > 0 {
                    toks.push((pos + cur, pos + cur + rel));
                }
                let ms = pos + cur + rel;
                toks.push((ms, ms + MARKER.len()));
                cur += rel + MARKER.len();
            }
            if cur < t.len() {
                toks.push((pos + cur, pos + t.len()));
            }
        }
        pos += t.len() + 1;
    }
    if toks.len() <= 1 {
        return (norm.to_owned(), nsp.to_vec());
    }
    let (mut drop, bytes, mut idx) = (vec![false; toks.len() - 1], norm.as_bytes(), 0);
    while idx < toks.len() {
        let mut end = idx;
        while end < toks.len() && nsp[toks[end].0] == nsp[toks[end].1 - 1] {
            end += 1;
        }
        if end - idx >= 3 {
            drop[idx..end - 1].fill(true);
            if idx > 0
                && toks[idx - 1].1 - toks[idx - 1].0 >= 2
                && norm[..toks[idx - 1].1].ends_with('_')
            {
                drop[idx - 1] = true;
            }
            if end < toks.len() && norm[toks[end].0..].starts_with('_') {
                drop[end - 1] = true;
            }
        }
        idx = end.max(idx + 1);
    }
    let mut prev_run: Option<RunInfo> = None;
    for (k, &(ts, te)) in toks.iter().enumerate() {
        let tok = &norm[ts..te];
        let mid = k > 0 && k + 1 < toks.len();
        let inline_sep = mid
            && matches!(tok, "_" | "-" | "@" | ".")
            && !norm[..toks[k - 1].1].ends_with(|c| ":,;([{\"'".contains(c))
            && !norm[toks[k + 1].0..].starts_with(['/', '\\']);
        let drive_colon = mid
            && tok == ":"
            && toks[k - 1].1 - toks[k - 1].0 == 1
            && bytes[toks[k - 1].0].is_ascii_alphabetic()
            && norm[toks[k + 1].0..].starts_with('\\');
        if inline_sep || drive_colon {
            drop[k - 1] = true;
            drop[k] = true;
        } else if matches!(tok, "/" | "\\") {
            if k + 1 < toks.len() {
                drop[k] = true;
            }
            if k > 0 && !drop[k - 1] && prev_run.is_some_and(|r| r.has_slash || r.is_drive()) {
                drop[k - 1] = true;
            }
        }
        if k > 0 && drop[k - 1] {
            if let Some(run) = &mut prev_run {
                run.push_tok(tok);
            } else {
                prev_run = Some(RunInfo::from_tok(tok));
            }
        } else {
            prev_run = Some(RunInfo::from_tok(tok));
        }
    }
    let mut out = String::with_capacity(norm.len());
    let mut sp = Vec::with_capacity(nsp.len());
    for (k, &(ts, te)) in toks.iter().enumerate() {
        out.push_str(&norm[ts..te]);
        sp.extend_from_slice(&nsp[ts..te]);
        if k + 1 < toks.len() && !drop[k] {
            out.push(' ');
            sp.push(nsp[te]);
        }
    }
    (out, sp)
}

/// Find PEM marker spans; `collapsed` allows despaced markers without inner spaces.
pub fn find_pem_markers(s: &str, ci: bool, collapsed: bool, is_end: bool) -> Vec<Span> {
    let (pre, suf) = match (ci, collapsed, is_end) {
        (true, true, false) => ("-----begin", "key-----"),
        (true, true, true) => ("-----end", "key-----"),
        (true, false, false) => ("-----begin ", " key-----"),
        (true, false, true) => ("-----end ", " key-----"),
        (false, _, false) => ("-----BEGIN ", " KEY-----"),
        (false, _, true) => ("-----END ", " KEY-----"),
    };
    let (mut out, mut next) = (Vec::new(), 0);
    for (i, _) in s.match_indices(pre) {
        if i < next {
            continue;
        }
        let rest = &s[i + pre.len()..];
        let max = 32.min(rest.len().saturating_sub(suf.len()));
        if let Some(n) = (3..=max).rev().find(|&n| {
            let mid = &rest.as_bytes()[..n];
            mid.iter().any(|&c| c != b' ')
                && mid
                    .iter()
                    .all(|&c| c == b' ' || c.is_ascii_digit() || ascii_alpha(c, ci, true))
                && rest[n..].starts_with(suf)
        }) {
            let end = i + pre.len() + n + suf.len();
            out.push((i, end));
            next = end;
        }
    }
    out
}

/// Find PEM key block header spans (`-----BEGIN ... KEY-----`).
pub fn find_pem(s: &str, ci: bool) -> Vec<Span> {
    find_pem_markers(s, ci, false, false)
}

/// Find PEM key block footer spans (`-----END ... KEY-----`).
pub fn find_pem_end(s: &str, ci: bool) -> Vec<Span> {
    find_pem_markers(s, ci, false, true)
}

/// Find prefixed secret tokens (`[a-z]{2,6}_[A-Za-z0-9]{20,}`) and 20-char uppercase key IDs.
pub fn find_word_secrets(s: &str, ci: bool) -> (Vec<Span>, Vec<Span>) {
    let (mut pref, mut keys) = (Vec::new(), Vec::new());
    for (st, en) in ascii_runs(s, |c| c.is_ascii_alphanumeric() || c == b'_') {
        if !is_word_boundary(s, st) || !is_word_boundary(s, en) {
            continue;
        }
        let tok = &s[st..en];
        if let Some((h, t)) = tok.split_once('_') {
            if (2..=6).contains(&h.len())
                && h.bytes().all(|c| ascii_alpha(c, ci, false))
                && t.len() >= 20
                && t.as_bytes().iter().all(u8::is_ascii_alphanumeric)
            {
                pref.push((st, en));
            }
        }
        if tok.len() == 20 {
            let (h, t) = tok.as_bytes().split_at(4);
            let h_ok = h.iter().all(|&c| ascii_alpha(c, ci, true));
            let t_ok = t
                .iter()
                .all(|&c| ascii_alpha(c, ci, true) || c.is_ascii_digit());
            if h_ok && t_ok && t.iter().any(u8::is_ascii_digit) {
                keys.push((st, en));
            }
        }
    }
    (pref, keys)
}

/// Find 20-char uppercase key ID windows inside longer de-spaced alphanumeric runs.
pub(crate) fn find_spaced_keys(desp: &str, dsp: &[Span], orig: &str) -> Vec<Span> {
    if dsp.len() < desp.len() {
        return Vec::new();
    }
    let (mut out, b) = (Vec::new(), desp.as_bytes());
    for (st, en) in ascii_runs(desp, |c| c.is_ascii_alphanumeric() || c == b'_') {
        if en - st <= 20 {
            continue;
        }
        for off in st..=en - 20 {
            let w = &b[off..off + 20];
            let ok = w[..4].iter().all(u8::is_ascii_alphabetic)
                && w[4..].iter().all(u8::is_ascii_alphanumeric)
                && w[4..].iter().any(u8::is_ascii_digit);
            if !ok {
                continue;
            }
            let (os, oe) = (dsp[off].0, dsp[off + 19].1);
            if orig.get(os..oe).is_some_and(|candidate| {
                candidate.chars().any(char::is_whitespace)
                    && !candidate.as_bytes().iter().any(u8::is_ascii_lowercase)
            }) {
                out.push((off, off + 20));
            }
        }
    }
    out
}

/// Find Unix home paths (5-letter macOS home root or Linux `/home/<user>/<rest>`).
pub fn find_unix_paths(s: &str, ci: bool) -> Vec<Span> {
    let (mut out, b, mut next) = (Vec::new(), s.as_bytes(), 0);
    for (i, _) in s.match_indices('/') {
        let file_ok = i >= 7 && eq_bytes(&b[i - 7..i], b"file://", ci);
        let after_file = file_ok && !s[..i - 7].ends_with(char::is_alphanumeric);
        let prev_path =
            s[..i].ends_with(|c: char| c.is_alphanumeric() || matches!(c, '.' | '_' | '-' | '/'));
        if i < next || (prev_path && !after_file) {
            continue;
        }
        let user_st = if i + 7 <= b.len()
            && b[i + 6] == b'/'
            && eq_bytes(&b[i + 1..i + 6], b"Users", ci)
        {
            i + 7
        } else if i + 6 <= b.len() && b[i + 5] == b'/' && eq_bytes(&b[i + 1..i + 5], b"home", ci) {
            i + 6
        } else {
            continue;
        };
        let j = take_while(b, user_st, is_path_seg);
        if j > user_st && j < b.len() && b[j] == b'/' {
            let k = take_while(b, j + 1, |c| is_path_seg(c) || c == b'/');
            if k > j + 1 {
                out.push((i, k));
                next = k;
            }
        }
    }
    out
}

/// Find Windows machine home paths (`<Drive>:\<Users>\<user>\<rest>`).
pub fn find_win_paths(s: &str, ci: bool) -> Vec<Span> {
    let (mut out, b, mut next) = (Vec::new(), s.as_bytes(), 0);
    for (c, _) in s.match_indices(":\\") {
        if c == 0 || c - 1 < next || !b[c - 1].is_ascii_alphabetic() {
            continue;
        }
        let i = c - 1;
        if i + 9 >= b.len() || b[i + 8] != b'\\' || !eq_bytes(&b[i + 3..i + 8], b"Users", ci) {
            continue;
        }
        let j = take_while(b, i + 9, is_path_seg);
        if j > i + 9 && j < b.len() && b[j] == b'\\' {
            let rest = &s[j + 1..];
            let tail = rest
                .find(|ch: char| ch.is_whitespace() || ch == '"' || ch == '\'')
                .unwrap_or(rest.len());
            if tail > 0 {
                out.push((i, j + 1 + tail));
                next = j + 1 + tail;
            }
        }
    }
    out
}

/// Find email address spans (`local@domain.tld`), capping domain scans at 255 bytes past `@`.
pub fn find_emails(s: &str) -> Vec<Span> {
    let (mut out, b, mut min_st) = (Vec::new(), s.as_bytes(), 0);
    for (i, _) in s.match_indices('@') {
        if i < min_st {
            continue;
        }
        let mut st = i;
        while st > min_st && (is_path_seg(b[st - 1]) || matches!(b[st - 1], b'%' | b'+')) {
            st -= 1;
        }
        while st < i && !is_word_boundary(s, st) {
            st += 1;
        }
        let dom_lim = b.len().min(i + 1 + 255);
        let mut en = take_while(&b[..dom_lim], i + 1, |c| {
            c.is_ascii_alphanumeric() || matches!(c, b'.' | b'-')
        });
        let mut best = None;
        let mut dot = b[i + 1..en]
            .iter()
            .rposition(|&c| c == b'.')
            .map(|d| i + 1 + d);
        while let Some(dp) = dot {
            if en <= dp {
                dot = b[i + 1..en]
                    .iter()
                    .rposition(|&c| c == b'.')
                    .map(|d| i + 1 + d);
                continue;
            }
            if let Some(bad) = b[dp + 1..en].iter().position(|c| !c.is_ascii_alphabetic()) {
                en = dp + 1 + bad;
                continue;
            }
            if dp > i + 1 && is_word_boundary(s, en) && en - (dp + 1) >= 2 {
                best = Some(en);
                break;
            }
            en -= 1;
        }
        if let Some(end) = best.filter(|_| st < i) {
            out.push((st, end));
            min_st = end;
        }
    }
    out
}

/// Find internal hostname spans ending in `.local`, `.internal`, or `.corp`.
pub fn find_hosts(s: &str, ci: bool) -> Vec<Span> {
    let (mut out, b) = (Vec::new(), s.as_bytes());
    for (rst, ren) in ascii_runs(s, |c| c.is_ascii_alphanumeric() || matches!(c, b'-' | b'.')) {
        let mut seg = rst;
        for i in rst..=ren {
            let brk = b.get(i) == Some(&b'.')
                && (i == seg || i + 1 == ren || b.get(i + 1) == Some(&b'.'));
            if i < ren && !brk {
                continue;
            }
            let mut st = seg;
            while st < i && (!is_word_boundary(s, st) || b[st] == b'.') {
                st += 1;
            }
            let (mut best, mut cur) = (None, st);
            while cur < i {
                let ls = cur;
                cur = take_while(&b[..i], cur, |c| c != b'.');
                let lbl = &b[ls..cur];
                let ok = INTERNAL_TLDS.iter().any(|t| eq_bytes(lbl, t, ci));
                if ls > st && is_word_boundary(s, cur) && ok {
                    best = Some(cur);
                }
                cur += usize::from(cur < i);
            }
            if let Some(end) = best {
                out.push((st, end));
            }
            seg = i + 1;
        }
    }
    out
}

/// Find high-entropy secret token spans (`>= 24` chars, `>= 3` classes, entropy `>= 3.8`).
pub fn find_entropy(s: &str) -> Vec<Span> {
    let mut out = Vec::new();
    let runs = ascii_runs(s, |c| {
        c.is_ascii_alphanumeric() || matches!(c, b'_' | b'/' | b'+' | b'=' | b'-')
    });
    for (mut st, mut en) in runs {
        while st < en && !is_word_boundary(s, st) {
            st += 1;
        }
        while en > st && !is_word_boundary(s, en) {
            en -= 1;
        }
        if en - st >= 24 && is_high_entropy(&s[st..en]) {
            out.push((st, en));
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    fn slice<'a>(s: &'a str, sp: &[Span]) -> Vec<&'a str> {
        sp.iter().map(|&(a, b)| &s[a..b]).collect()
    }

    fn orig<'a>(s: &'a str, sp: &[Span], hit: Span) -> &'a str {
        &s[sp[hit.0].0..sp[hit.1 - 1].1]
    }

    #[test]
    fn builtin_detectors_match_planted_fixtures_and_ignore_clean_text() {
        let clean = concat!(
            "# Release v2.4.0\nAdded pagination and internationalization support.\n",
            "Digest: 0123456789abcdef0123456789abcdef01234567\n",
            "UUID: 550e8400-e29b-41d4-a716-446655440000\n",
            "cc @jane.doe foo.localized a_b.internal\n",
        );
        let (cp, ck) = find_word_secrets(clean, false);
        assert!(cp.is_empty() && ck.is_empty() && find_pem(clean, false).is_empty());
        assert!(find_unix_paths(clean, false).is_empty() && find_emails(clean).is_empty());
        assert!(find_win_paths(clean, false).is_empty() && find_hosts(clean, false).is_empty());
        assert!(find_entropy(clean).is_empty());

        let pem = "-----BEGIN STANDIN RSA BLOCK KEY-----";
        assert_eq!(slice(pem, &find_pem(pem, false)), [pem]);
        let tok = "P: tok_00001111222233334444 K: STND1111222233334444";
        let (p, k) = find_word_secrets(tok, false);
        assert_eq!(slice(tok, &p), ["tok_00001111222233334444"]);
        assert_eq!(slice(tok, &k), ["STND1111222233334444"]);
        let ur = "Users";
        let up = format!("path=/{ur}/fixture-user/workspace/config.json");
        assert_eq!(slice(&up, &find_unix_paths(&up, false)), [&up[5..]]);
        let wp = format!("W: D:\\{ur}\\fixture-user\\workspace\\config.json");
        assert_eq!(slice(&wp, &find_win_paths(&wp, false)), [&wp[3..]]);
        let em = "E: fixture@example.invalid. and a@b.invalid";
        let em_hits = slice(em, &find_emails(em));
        assert_eq!(em_hits, ["fixture@example.invalid", "a@b.invalid"]);
        let hs = "H: m.s.internal foo..bar.corp a.local.internal";
        let hs_hits = slice(hs, &find_hosts(hs, false));
        assert_eq!(hs_hits, ["m.s.internal", "bar.corp", "a.local.internal"]);
        let ent = "R: 9fK3mP8xQ2vL7nR4tW6yZ1cB5hJ0dS8u";
        assert_eq!(slice(ent, &find_entropy(ent)), [&ent[3..]]);
    }

    #[test]
    fn unix_paths_match_delimiters_file_urls_and_linux_home_not_urls_or_rel() {
        let up = format!("/{}/u/app/f", "Users");
        for p in [up.as_str(), "/home/u/app/f"] {
            for (l, r) in [
                ("`", "`"),
                ("path:", ""),
                ("[", "]"),
                ("<", ">"),
                ("a,", ""),
                ("file://", ""),
            ] {
                let s = format!("{l}{p}{r}");
                assert_eq!(slice(&s, &find_unix_paths(&s, false)), [p], "{s}");
            }
            for pre in ["https://example.com", "https://", "src"] {
                let s = format!("{pre}{p}");
                assert!(find_unix_paths(&s, false).is_empty(), "{s}");
            }
        }
        assert_eq!(find_unix_paths(&format!("/{}/u/a", "users"), true).len(), 1);
        assert_eq!(find_unix_paths("/HOME/u/app/f", true).len(), 1);
        for q in ["/docs/u/a", "/tools/u/a", "/audio/u/a", "/admin/u/a"] {
            assert!(find_unix_paths(q, true).is_empty(), "{q}");
        }
    }

    #[test]
    fn views_normalize_despace_and_map_spans_back_to_original_utf8() {
        let zw_raw = "9fK3mP8xQ2vL7nR4\u{200b}tW6yZ1cB5hJ0dS8u";
        let zw_line = format!("Rand: {zw_raw} (k1)");
        let (zw, zsp) = zw_view(&zw_line);
        assert_eq!(orig(&zw_line, &zsp, find_entropy(&zw)[0]), zw_raw);
        let sharp = "Unicode: Straße-Term (k2)";
        let (ns, nsp) = norm_view(sharp);
        let pos = ns.find("strasse-term").unwrap();
        assert_eq!(orig(sharp, &nsp, (pos, pos + 12)), "Straße-Term");
        let sp_line = "Mail: user @ example . invalid Host: metrics . prod . standin . internal";
        let (n, sp) = norm_view(sp_line);
        let (d, dsp) = despace_view(&n, &sp);
        let email_hit = orig(sp_line, &dsp, find_emails(&d)[0]);
        assert_eq!(email_hit, "user @ example . invalid");
        let host_hit = orig(sp_line, &dsp, find_hosts(&d, true)[0]);
        assert_eq!(host_hit, "metrics . prod . standin . internal");
        let tok_raw = "t o k _ 0 0 0 0 1 1 1 1 2 2 2 2 3 3 3 3 4 4 4 4";
        let tok_sp = format!("T: {tok_raw} (k3)");
        let (tn, tsp) = norm_view(&tok_sp);
        let (td, tdsp) = despace_view(&tn, &tsp);
        let tok_hit = orig(&tok_sp, &tdsp, find_word_secrets(&td, true).0[0]);
        assert_eq!(tok_hit, tok_raw);
        let (wn, wsp) = norm_view("W: d : \\ u s e r s \\ u \\ config.json");
        assert_eq!(find_win_paths(&despace_view(&wn, &wsp).0, true).len(), 1);
        let spaced_sharp = "S t r a ß e";
        let (ssn, sssp) = norm_view(spaced_sharp);
        assert_eq!(despace_view(&ssn, &sssp).0, "strasse");
        assert_eq!(
            orig(spaced_sharp, &despace_view(&ssn, &sssp).1, (0, 7)),
            spaced_sharp
        );
        let (drn, drsp) = norm_view("c: \\ users \\ u \\ f");
        assert_eq!(despace_view(&drn, &drsp).0, "c:\\users\\u\\f");
        let (abn, absp) = norm_view("ab / cd / ef");
        assert_eq!(despace_view(&abn, &absp).0, "ab /cd/ef");
    }

    #[test]
    fn email_domain_scan_handles_cap_and_tld_trimming() {
        let em = "a@b.com-foo c@d.com.123 e@f.com123 g@.com";
        assert_eq!(slice(em, &find_emails(em)), ["a@b.com", "c@d.com"]);
        let over = format!("u@{}.com", "a".repeat(255));
        assert!(find_emails(&over).is_empty());
        let fits = format!("u@{}.com", "a".repeat(251));
        assert_eq!(slice(&fits, &find_emails(&fits)), [fits.as_str()]);
    }
}
