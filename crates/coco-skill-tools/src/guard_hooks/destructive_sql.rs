//! Destructive SQL detection (conservative multi-dialect linear forward-DAG DP) and
//! production-marker matching for `guard-destructive` (stdlib only).
//!
//! Runs nine linear `O(n)` dialect passes using a single 8-bit state per byte offset
//! (`OUT` in bits 0..3 outside executable comments, `IN` in bits 4..7 inside an executed
//! conditional comment) across the 4 live states (`NONE`, `DROP`, `DROP_TEMP`, `TRUNCATE`):
//! - PostgreSQL (standard and legacy `standard_conforming_strings = off`): nested `/* ... */`,
//!   `--` without required space (CR or LF ends), `''` and `E'...'` (including newline-separated
//!   string continuations), and dollar-quoted strings (`$$...$$`, `$tag$...$tag$`, including
//!   non-ASCII UTF-8 tag bytes) not preceded by an identifier byte.
//! - SQLite: non-nested `/* ... */`, `--` without required space (LF-only), `''`, backtick and
//!   bracket identifiers, no dollar-quoting, no `#`, no executable comments.
//! - MySQL / `mariadb`: default `(true, true)`, `ANSI_QUOTES` `(true, false)`, and
//!   `NO_BACKSLASH_ESCAPES` `(false, false)` single/double-quote backslash policies; the DP
//!   simultaneously explores skipped and executed branches of every `/*!` (and `mariadb` `/*M!`)
//!   comment in a single `O(n)` sweep.
#![forbid(unsafe_code)]

#[derive(Clone, Copy)]
struct SqlDialect {
    nested_block_comments: bool,
    dash_comment_requires_ws: bool,
    cr_ends_line_comment: bool,
    single_quote_backslash: bool,
    double_quote_backslash: bool,
    pg_e_strings: bool,
    dollar_quotes: bool,
    hash_line_comments: bool,
    backtick_ident: bool,
    bracket_ident: bool,
    mysql_exec: bool,
    mariadb_exec: bool,
    sqlite_params: bool,
}

#[derive(Clone, Copy)]
struct PendingSet(u8);

impl PendingSet {
    const NONE: Self = Self(1 << 0);
    const DROP: Self = Self(1 << 1);
    const DROP_TEMP: Self = Self(1 << 2);
    const TRUNCATE: Self = Self(1 << 3);
}

const POSTGRES: SqlDialect = SqlDialect {
    nested_block_comments: true,
    dash_comment_requires_ws: false,
    cr_ends_line_comment: true,
    single_quote_backslash: false,
    double_quote_backslash: false,
    pg_e_strings: true,
    dollar_quotes: true,
    hash_line_comments: false,
    backtick_ident: false,
    bracket_ident: false,
    mysql_exec: false,
    mariadb_exec: false,
    sqlite_params: false,
};

const SQLITE: SqlDialect = SqlDialect {
    nested_block_comments: false,
    dash_comment_requires_ws: false,
    cr_ends_line_comment: false,
    single_quote_backslash: false,
    double_quote_backslash: false,
    pg_e_strings: false,
    dollar_quotes: false,
    hash_line_comments: false,
    backtick_ident: true,
    bracket_ident: true,
    mysql_exec: false,
    mariadb_exec: false,
    sqlite_params: true,
};

const fn mysql_dialect(mariadb_exec: bool, sq_bs: bool, dq_bs: bool) -> SqlDialect {
    SqlDialect {
        nested_block_comments: false,
        dash_comment_requires_ws: true,
        cr_ends_line_comment: false,
        single_quote_backslash: sq_bs,
        double_quote_backslash: dq_bs,
        pg_e_strings: false,
        dollar_quotes: false,
        hash_line_comments: true,
        backtick_ident: true,
        bracket_ident: false,
        mysql_exec: true,
        mariadb_exec,
        sqlite_params: false,
    }
}

const POSTGRES_LEGACY_BS: SqlDialect = SqlDialect {
    single_quote_backslash: true,
    ..POSTGRES
};

const DIALECTS: [SqlDialect; 9] = [
    POSTGRES,
    POSTGRES_LEGACY_BS,
    SQLITE,
    mysql_dialect(false, false, false),
    mysql_dialect(true, false, false),
    mysql_dialect(false, true, false),
    mysql_dialect(true, true, false),
    mysql_dialect(false, true, true),
    mysql_dialect(true, true, true),
];

/// Return the first configured production marker matching `text` using full Unicode case folding
/// after stripping invisible `Cf` / default-ignorable format characters.
pub fn find_production_marker<'a>(markers: &'a [String], text: &str) -> Option<&'a str> {
    if markers.is_empty() {
        return None;
    }
    let lowered = normalize_marker(text);
    markers.iter().map(String::as_str).find(|marker| {
        let cleaned = normalize_marker(marker);
        !cleaned.is_empty() && lowered.contains(&cleaned)
    })
}

fn normalize_marker(raw: &str) -> String {
    let mut out = String::with_capacity(raw.len());
    for ch in raw.chars() {
        if !is_invisible_marker_char(ch) {
            push_unicode_casefold(ch, &mut out);
        }
    }
    out
}

fn push_unicode_casefold(c: char, out: &mut String) {
    match c {
        '\u{0131}' => out.push('\u{0131}'),
        '\u{1E9E}' => out.push_str("ss"),
        '\u{13A0}'..='\u{13F5}' | '\u{13F8}'..='\u{13FD}' | '\u{AB70}'..='\u{ABBF}' => {
            out.extend(c.to_uppercase());
        }
        _ => {
            for u in c.to_uppercase() {
                out.extend(u.to_lowercase());
            }
        }
    }
}

fn is_invisible_marker_char(ch: char) -> bool {
    matches!(
        ch,
        '\u{00AD}'
            | '\u{034F}'
            | '\u{0600}'..='\u{0605}'
            | '\u{061C}'
            | '\u{06DD}'
            | '\u{070F}'
            | '\u{0890}'..='\u{0891}'
            | '\u{08E2}'
            | '\u{115F}'..='\u{1160}'
            | '\u{17B4}'..='\u{17B5}'
            | '\u{180B}'..='\u{180F}'
            | '\u{200B}'..='\u{200F}'
            | '\u{202A}'..='\u{202E}'
            | '\u{2060}'..='\u{206F}'
            | '\u{3164}'
            | '\u{FE00}'..='\u{FE0F}'
            | '\u{FEFF}'
            | '\u{FFA0}'
            | '\u{FFF0}'..='\u{FFFB}'
            | '\u{110BD}'
            | '\u{110CD}'
            | '\u{13430}'..='\u{1343F}'
            | '\u{1BCA0}'..='\u{1BCA3}'
            | '\u{1D173}'..='\u{1D17A}'
            | '\u{E0000}'..='\u{E0FFF}'
    )
}

struct ScanTables<'a> {
    bytes: &'a [u8],
    next_close: Option<Vec<usize>>,
    next_open: Option<Vec<usize>>,
    nested_end: Option<Vec<usize>>,
    next_lf: Option<Vec<usize>>,
    next_crlf: Option<Vec<usize>>,
    sq_no_bs: Option<Vec<usize>>,
    sq_bs: Option<Vec<usize>>,
    dq_no_bs: Option<Vec<usize>>,
    dq_bs: Option<Vec<usize>>,
    bt_no_bs: Option<Vec<usize>>,
}

impl<'a> ScanTables<'a> {
    fn new(bytes: &'a [u8]) -> Self {
        Self {
            bytes,
            next_close: None,
            next_open: None,
            nested_end: None,
            next_lf: None,
            next_crlf: None,
            sq_no_bs: None,
            sq_bs: None,
            dq_no_bs: None,
            dq_bs: None,
            bt_no_bs: None,
        }
    }

    fn next_close(&mut self) -> &[usize] {
        let b = self.bytes;
        self.next_close
            .get_or_insert_with(|| compute_next_pair(b, b'*', b'/'))
    }

    fn next_open(&mut self) -> &[usize] {
        let b = self.bytes;
        self.next_open
            .get_or_insert_with(|| compute_next_pair(b, b'/', b'*'))
    }

    fn nested_end(&mut self) -> &[usize] {
        let b = self.bytes;
        self.nested_end.get_or_insert_with(|| compute_nested_end(b))
    }

    fn next_eol(&mut self, cr_ends: bool) -> &[usize] {
        let b = self.bytes;
        if cr_ends {
            self.next_crlf
                .get_or_insert_with(|| compute_next_eol(b, true))
        } else {
            self.next_lf
                .get_or_insert_with(|| compute_next_eol(b, false))
        }
    }

    fn quote_ends(&mut self, quote: u8, sq_bs: bool, dq_bs: bool) -> &[usize] {
        let b = self.bytes;
        match (quote, sq_bs, dq_bs) {
            (b'`', _, _) => self
                .bt_no_bs
                .get_or_insert_with(|| compute_quote_ends(b, b'`', false)),
            (b'\'', true, _) => self
                .sq_bs
                .get_or_insert_with(|| compute_quote_ends(b, b'\'', true)),
            (b'\'', false, _) => self
                .sq_no_bs
                .get_or_insert_with(|| compute_quote_ends(b, b'\'', false)),
            (_, _, true) => self
                .dq_bs
                .get_or_insert_with(|| compute_quote_ends(b, b'"', true)),
            (_, _, false) => self
                .dq_no_bs
                .get_or_insert_with(|| compute_quote_ends(b, b'"', false)),
        }
    }
}

fn compute_next_pair(bytes: &[u8], a: u8, b: u8) -> Vec<usize> {
    let n = bytes.len();
    let mut next = vec![n; n + 1];
    let mut i = n.saturating_sub(1);
    while i > 0 {
        i -= 1;
        next[i] = if bytes[i] == a && bytes[i + 1] == b {
            i
        } else {
            next[i + 1]
        };
    }
    next
}

fn compute_nested_end(bytes: &[u8]) -> Vec<usize> {
    let n = bytes.len();
    let (mut ends, mut stack, mut i) = (vec![usize::MAX; n + 1], Vec::new(), 0usize);
    while i + 1 < n {
        if bytes[i] == b'/' && bytes[i + 1] == b'*' {
            stack.push(i);
            i += 2;
        } else if bytes[i] == b'*' && bytes[i + 1] == b'/' && !stack.is_empty() {
            if let Some(open) = stack.pop() {
                ends[open] = i + 2;
            }
            i += 2;
        } else {
            i += 1;
        }
    }
    ends
}

fn compute_quote_ends(bytes: &[u8], quote: u8, allow_backslash: bool) -> Vec<usize> {
    let n = bytes.len();
    let mut ends = vec![usize::MAX; n + 1];
    for pos in (0..n).rev() {
        ends[pos] = if allow_backslash && bytes[pos] == b'\\' {
            ends[(pos + 2).min(n)]
        } else if bytes[pos] == quote {
            if pos + 1 < n && bytes[pos + 1] == quote {
                ends[pos + 2]
            } else {
                pos + 1
            }
        } else {
            ends[pos + 1]
        };
    }
    ends
}

/// Detect `TRUNCATE`, `DROP [TEMPORARY] TABLE`, `DROP DATABASE`, `DROP SCHEMA`, or unclosed
/// block/executable comments across PostgreSQL, SQLite, MySQL, and `mariadb` dialect passes.
pub fn find_destructive_sql(text: &str) -> Option<&'static str> {
    let mut tables = ScanTables::new(text.as_bytes());
    for (idx, dialect) in DIALECTS.into_iter().enumerate() {
        if let Some(hit) = scan_sql_dp(text, dialect, &mut tables) {
            return Some(hit);
        }
        match idx {
            1 => tables.next_crlf = None,
            4 => tables.sq_no_bs = None,
            6 => tables.dq_no_bs = None,
            _ => {}
        }
    }
    None
}

fn compute_next_eol(bytes: &[u8], cr_ends: bool) -> Vec<usize> {
    let n = bytes.len();
    let mut next = vec![n; n + 1];
    for i in (0..n).rev() {
        next[i] = if bytes[i] == b'\n' || (cr_ends && bytes[i] == b'\r') {
            i + 1
        } else {
            next[i + 1]
        };
    }
    next
}

fn flush_truncate(bits: u8, is_open_paren: bool) -> Result<u8, &'static str> {
    if bits != 0 && (bits & PendingSet::TRUNCATE.0 != 0) && !is_open_paren {
        return Err("TRUNCATE");
    }
    Ok(if bits != 0 { PendingSet::NONE.0 } else { 0 })
}

fn step_pending_word(bits: u8, word: &str) -> Result<u8, &'static str> {
    if bits == 0 {
        return Ok(0);
    }
    if bits & PendingSet::TRUNCATE.0 != 0 {
        return Err("TRUNCATE");
    }
    if word.eq_ignore_ascii_case("drop") {
        return Ok(PendingSet::DROP.0);
    }
    if (bits & PendingSet::DROP.0 != 0) && word.eq_ignore_ascii_case("temporary") {
        return Ok(PendingSet::DROP_TEMP.0);
    }
    if (bits & (PendingSet::DROP.0 | PendingSet::DROP_TEMP.0) != 0)
        && word.eq_ignore_ascii_case("table")
    {
        return Err("DROP TABLE");
    }
    if (bits & PendingSet::DROP.0 != 0) && word.eq_ignore_ascii_case("database") {
        return Err("DROP DATABASE");
    }
    if (bits & PendingSet::DROP.0 != 0) && word.eq_ignore_ascii_case("schema") {
        return Err("DROP SCHEMA");
    }
    if word.eq_ignore_ascii_case("truncate") {
        return Ok(PendingSet::TRUNCATE.0);
    }
    Ok(PendingSet::NONE.0)
}

fn scan_sql_dp(
    text: &str,
    dialect: SqlDialect,
    tables: &mut ScanTables<'_>,
) -> Option<&'static str> {
    let bytes = text.as_bytes();
    let n = bytes.len();
    let mut active = vec![0u8; n + 1];
    active[0] = PendingSet::NONE.0;
    let (mut br_broken, mut dollar_broken, mut sqlite_paren_fail_until) = (false, false, 0usize);

    for i in 0..n {
        let state = active[i];
        if state == 0 {
            continue;
        }
        let out_bits = state & 0x0F;
        let mut in_bits = state >> 4;

        if in_bits != 0 && bytes.get(i..i + 2) == Some(b"*/") {
            active[i + 2] |= in_bits;
            if out_bits == 0 {
                continue;
            }
            in_bits = 0;
        }
        let packed = out_bits | (in_bits << 4);
        if (i == 0 || dialect.sqlite_params) && is_utf8_bom(bytes, i) {
            active[i + 3] |= packed;
            continue;
        }
        if is_sql_ws(bytes[i]) {
            active[i + 1] |= packed;
            continue;
        }
        if is_dash_comment_start(bytes, i, dialect.dash_comment_requires_ws) {
            active[tables.next_eol(dialect.cr_ends_line_comment)[i]] |= packed;
            continue;
        }
        if dialect.hash_line_comments && bytes[i] == b'#' {
            active[tables.next_eol(dialect.cr_ends_line_comment)[i]] |= packed;
            continue;
        }
        if bytes.get(i..i + 2) == Some(b"/*") {
            if out_bits != 0 {
                if let Some(body_start) = exec_comment_prefix_end(bytes, i, dialect) {
                    let flat_close = tables.next_close()[body_start];
                    if flat_close == n {
                        return Some("unclosed SQL comment");
                    }
                    active[flat_close + 2] |= out_bits;
                    active[body_start] |= out_bits << 4;
                    let ne = tables.nested_end()[i];
                    if ne != usize::MAX {
                        active[ne] |= out_bits;
                    }
                    if tables.next_open()[body_start] < flat_close && flat_close + 2 < n {
                        let c2 = tables.next_close()[flat_close + 2];
                        if c2 < n {
                            active[c2 + 2] |= out_bits;
                        }
                    }
                } else if dialect.nested_block_comments {
                    let end = tables.nested_end()[i];
                    if end == usize::MAX {
                        return Some("unclosed SQL comment");
                    }
                    active[end] |= out_bits;
                } else {
                    let close = tables.next_close()[i + 2];
                    if close == n {
                        return Some("unclosed SQL comment");
                    }
                    active[close + 2] |= out_bits;
                }
            }
            if in_bits != 0 {
                let close = tables.next_close()[i + 2];
                if close == n {
                    return Some("unclosed SQL comment");
                }
                let end = (close + 2).min(n);
                active[end] |= in_bits | (in_bits << 4);
            }
            continue;
        }
        if dialect.dollar_quotes && bytes[i] == b'$' && !is_prev_ident(bytes, i) {
            if let Some(tag) = parse_dollar_tag(bytes, i) {
                let next_state = match advance_trunc(out_bits, in_bits, false) {
                    Ok(s) => s,
                    Err(hit) => return Some(hit),
                };
                if !dollar_broken {
                    if let Some(end) = skip_dollar_quoted(bytes, i, tag) {
                        active[end] |= next_state;
                        continue;
                    }
                    dollar_broken = true;
                }
                active[i + tag.len()] |= next_state;
                continue;
            }
        }
        if dialect.sqlite_params {
            if let Some(end) = try_consume_sqlite_param(bytes, i, &mut sqlite_paren_fail_until) {
                let next_state = match advance_trunc(out_bits, in_bits, false) {
                    Ok(s) => s,
                    Err(hit) => return Some(hit),
                };
                active[end] |= next_state;
                continue;
            }
        }
        if dialect.backtick_ident && bytes[i] == b'`' {
            let next_state = match advance_trunc(out_bits, in_bits, false) {
                Ok(s) => s,
                Err(hit) => return Some(hit),
            };
            let end = tables.quote_ends(b'`', false, false)[i + 1];
            active[if end == usize::MAX { i + 1 } else { end }] |= next_state;
            continue;
        }
        if dialect.bracket_ident && bytes[i] == b'[' {
            let next_state = match advance_trunc(out_bits, in_bits, false) {
                Ok(s) => s,
                Err(hit) => return Some(hit),
            };
            if !br_broken {
                if let Some(end) = skip_bracket_ident(bytes, i) {
                    active[end] |= next_state;
                    continue;
                }
                br_broken = true;
            }
            active[i + 1] |= next_state;
            continue;
        }
        if matches!(bytes[i], b'\'' | b'"') {
            let next_state = match advance_trunc(out_bits, in_bits, false) {
                Ok(s) => s,
                Err(hit) => return Some(hit),
            };
            let end = tables.quote_ends(
                bytes[i],
                dialect.single_quote_backslash,
                dialect.double_quote_backslash,
            )[i + 1];
            active[if end == usize::MAX { i + 1 } else { end }] |= next_state;
            continue;
        }
        let Some((word, end)) = read_sql_word(text, i) else {
            let next_state = match advance_trunc(out_bits, in_bits, bytes[i] == b'(') {
                Ok(s) => s,
                Err(hit) => return Some(hit),
            };
            active[i + 1] |= next_state;
            continue;
        };
        if dialect.pg_e_strings
            && !is_prev_ident(bytes, i)
            && word.eq_ignore_ascii_case("e")
            && bytes.get(end) == Some(&b'\'')
        {
            let next_state = match advance_trunc(out_bits, in_bits, false) {
                Ok(s) => s,
                Err(hit) => return Some(hit),
            };
            let qend = consume_pg_e_string(bytes, end, tables).unwrap_or(end + 1);
            active[qend] |= next_state;
            continue;
        }
        let next_out = match step_pending_word(out_bits, word) {
            Ok(b) => b,
            Err(hit) => return Some(hit),
        };
        let next_in = match step_pending_word(in_bits, word) {
            Ok(b) => b,
            Err(hit) => return Some(hit),
        };
        active[end] |= next_out | (next_in << 4);
    }
    if (active[n] & PendingSet::TRUNCATE.0) != 0 {
        return Some("TRUNCATE");
    }
    if (active[n] >> 4) != 0 {
        return Some("unclosed SQL comment");
    }
    None
}

fn advance_trunc(out_bits: u8, in_bits: u8, is_open_paren: bool) -> Result<u8, &'static str> {
    let next_out = flush_truncate(out_bits, is_open_paren)?;
    let next_in = flush_truncate(in_bits, is_open_paren)?;
    Ok(next_out | (next_in << 4))
}

fn is_utf8_bom(bytes: &[u8], idx: usize) -> bool {
    bytes.get(idx..idx + 3) == Some(&[0xEF, 0xBB, 0xBF])
}

fn is_sql_ws(b: u8) -> bool {
    b.is_ascii_whitespace() || b == b'\x0b'
}

fn is_ident_byte(b: u8) -> bool {
    b.is_ascii_alphanumeric() || b == b'_' || b == b'$' || b >= 0x80
}

fn read_sql_word(text: &str, start: usize) -> Option<(&str, usize)> {
    let bytes = text.as_bytes();
    let mut end = start;
    while let Some(&b) = bytes.get(end) {
        if !is_ident_byte(b) {
            break;
        }
        end += 1;
    }
    (end > start).then(|| (&text[start..end], end))
}

fn is_dash_comment_start(bytes: &[u8], idx: usize, require_ws: bool) -> bool {
    if bytes.get(idx..idx + 2) != Some(b"--") {
        return false;
    }
    !require_ws
        || bytes
            .get(idx + 2)
            .is_none_or(|b| is_sql_ws(*b) || b.is_ascii_control())
}

fn try_consume_sqlite_param(
    bytes: &[u8],
    start: usize,
    paren_fail_until: &mut usize,
) -> Option<usize> {
    if !matches!(bytes.get(start), Some(b'$' | b':' | b'@' | b'#')) {
        return None;
    }
    let (mut j, mut saw_ident) = (start + 1, false);
    while j < bytes.len() {
        if bytes.get(j..j + 2) == Some(b"::") {
            j += 2;
        } else if is_ident_byte(bytes[j]) {
            saw_ident = true;
            j += 1;
        } else {
            break;
        }
    }
    if !saw_ident {
        return (j > start + 1).then_some(j);
    }
    if bytes.get(j) == Some(&b'(') && j >= *paren_fail_until {
        let mut k = j + 1;
        while k < bytes.len() && !is_sql_ws(bytes[k]) {
            if bytes[k] == b')' {
                return Some(k + 1);
            }
            k += 1;
        }
        *paren_fail_until = k;
    }
    Some(j)
}

fn exec_comment_prefix_end(bytes: &[u8], start: usize, dialect: SqlDialect) -> Option<usize> {
    let bang_end = if dialect.mariadb_exec && bytes.get(start..start + 4) == Some(b"/*M!") {
        start + 4
    } else if dialect.mysql_exec && bytes.get(start..start + 3) == Some(b"/*!") {
        start + 3
    } else {
        return None;
    };
    let mut idx = bang_end;
    while bytes.get(idx).is_some_and(u8::is_ascii_digit) {
        idx += 1;
    }
    Some(idx)
}

fn is_prev_ident(bytes: &[u8], idx: usize) -> bool {
    idx > 0
        && !(idx == 3 && is_utf8_bom(bytes, 0))
        && bytes.get(idx - 1).is_some_and(|b| is_ident_byte(*b))
}

fn parse_dollar_tag(bytes: &[u8], start: usize) -> Option<&[u8]> {
    if bytes.get(start) != Some(&b'$') {
        return None;
    }
    let mut idx = start + 1;
    if idx < bytes.len() && bytes[idx] != b'$' {
        if !(bytes[idx].is_ascii_alphabetic() || bytes[idx] == b'_' || bytes[idx] >= 0x80) {
            return None;
        }
        idx += 1;
        while idx < bytes.len()
            && (bytes[idx].is_ascii_alphanumeric() || bytes[idx] == b'_' || bytes[idx] >= 0x80)
        {
            idx += 1;
        }
    }
    (bytes.get(idx) == Some(&b'$')).then(|| &bytes[start..=idx])
}

fn skip_bracket_ident(bytes: &[u8], start: usize) -> Option<usize> {
    let mut idx = start + 1;
    while idx < bytes.len() {
        if bytes[idx] == b']' {
            return Some(idx + 1);
        }
        idx += 1;
    }
    None
}

fn skip_dollar_quoted(bytes: &[u8], start: usize, tag: &[u8]) -> Option<usize> {
    let mut idx = start + tag.len();
    while idx + tag.len() <= bytes.len() {
        if &bytes[idx..idx + tag.len()] == tag {
            return Some(idx + tag.len());
        }
        idx += 1;
    }
    None
}

fn consume_pg_e_string(bytes: &[u8], start: usize, tables: &mut ScanTables<'_>) -> Option<usize> {
    let mut end = tables.quote_ends(b'\'', true, false)[start + 1];
    if end == usize::MAX {
        return None;
    }
    loop {
        let Some((gap_end, saw_nl)) = scan_pg_ws_and_comments(bytes, end, tables) else {
            return Some(end);
        };
        if saw_nl && bytes.get(gap_end) == Some(&b'\'') {
            let next_end = tables.quote_ends(b'\'', true, false)[gap_end + 1];
            if next_end == usize::MAX {
                return Some(end);
            }
            end = next_end;
            continue;
        }
        return Some(end);
    }
}

fn scan_pg_ws_and_comments(
    bytes: &[u8],
    mut idx: usize,
    tables: &mut ScanTables<'_>,
) -> Option<(usize, bool)> {
    let mut saw_nl = false;
    while idx < bytes.len() {
        if is_sql_ws(bytes[idx]) {
            if matches!(bytes[idx], b'\n' | b'\r') {
                saw_nl = true;
            }
            idx += 1;
        } else if bytes.get(idx..idx + 2) == Some(b"--") {
            let eol = tables.next_eol(true)[idx];
            if eol < bytes.len() || bytes.last().is_some_and(|b| matches!(b, b'\n' | b'\r')) {
                saw_nl = true;
            }
            idx = eol;
        } else if bytes.get(idx..idx + 2) == Some(b"/*") {
            let start = idx;
            let end = tables.nested_end()[start];
            if end == usize::MAX {
                return None;
            }
            if bytes[start..end]
                .iter()
                .any(|&b| matches!(b, b'\n' | b'\r'))
            {
                saw_nl = true;
            }
            idx = end;
        } else {
            break;
        }
    }
    Some((idx, saw_nl))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn sql_detection_covers_all_dialects_and_findings() {
        let (dt, dd, tr, uc) = (
            Some("DROP TABLE"),
            Some("DROP DATABASE"),
            Some("TRUNCATE"),
            Some("unclosed SQL comment"),
        );
        let many_dash = "/*! -- */ ".repeat(50_000);
        let many_hash = "/*! # */ ".repeat(50_000);
        let plain_mb = "SELECT 1; ".repeat(100_000);

        for (sql, expected) in [
            ("drop/**/table users", dt),
            ("DROP /* outer /* inner */ remainder */ TABLE users", dt),
            ("DROP TEMPORARY TABLE t", dt),
            ("DROP /* c */ TEMPORARY /* c */ TABLE t", dt),
            ("DROP /* unclosed", uc),
            ("SELECT /* /* */ DROP TABLE users /* */", uc),
            ("drop -- note\ndatabase prod", dd),
            ("DROP SCHEMA staging", Some("DROP SCHEMA")),
            ("ALTER TABLE users DROP COLUMN email", None),
            ("DELETE FROM users WHERE id = 1", None),
            ("SELECT 1; -- DROP TABLE old_table", None),
            ("-- note\rDROP TABLE users;", dt),
            ("-- note\r'\nDROP TABLE t; -- '", dt),
            ("DROP\x0bTABLE users", dt),
            ("DROP\x0bDATABASE prod", dd),
            ("SELECT /* DROP TABLE x */ 1", None),
            ("SELECT 'TRUNCATE'", None),
            ("SELECT 'it''s TRUNCATE'", None),
            ("SELECT E'it\\'s TRUNCATE'", tr),
            ("SELECT e'\\' FROM t; DROP TABLE t; -- '", dt),
            ("SELECT E'a'\n'it\\'s'; DROP--note\nTABLE t; -- '", dt),
            ("SELECT e'a' /* c\n */ 'it\\'s'; DROP TABLE t; -- '", dt),
            ("SELECT E'a'\n'DROP TABLE t'", None),
            ("SELECT \"TRUNCATE\" FROM t", None),
            ("SELECT 'a\\'; DROP TABLE users; --'", dt),
            ("SELECT E'a\\\\'; DROP TABLE users", dt),
            ("SELECT 'ok; DROP TABLE users", dt),
            ("SELECT 'caf\u{00e9}'; DROP TABLE users", dt),
            ("SELECT caf\u{00e9}truncate FROM t", None),
            ("SELECT $truncate FROM t", None),
            ("SELECT '\0'; DROP TABLE u", dt),
            ("TRUNCATE logs", tr),
            ("TRUNCATE TABLE logs", tr),
            ("SELECT TRUNCATE(3.14159, 2);", None),
            ("SELECT TRUNCATE /* c */ (price, 2)", None),
            ("/*!50000 TRUNCATE */ /*!80400 (1,2) */ users", tr),
            ("TRUNCATE /*!99999 ( */ logs", tr),
            ("TRUNCATE /*!99999 ignored */ (price, 2)", tr),
            ("TRUNCATE /* unclosed", uc),
            ("drop_table truncated", None),
            ("\u{feff}DROP TABLE users", dt),
            ("DROP\u{feff}TABLE users", None),
            ("SELECT 1 AS `-- a`; DROP TABLE t;", dt),
            ("SELECT 1 AS [-- a]; DROP TABLE t;", dt),
            ("SELECT 1 AS `a``b`; SELECT 2;", None),
            ("SELECT 'it\\'s'; DROP--note\nTABLE t; -- '", dt),
            ("SELECT 'it\\'s'; DROP TABLE t; SELECT 'ok';", dt),
            ("SELECT 'it\\'s'; SELECT 'ok';", None),
            ("SELECT 'it\\'s \"ok\"'", None),
            ("SELECT \"a\\\"\"; DROP TABLE t; SELECT \"ok\";", dt),
            ("SELECT 'a\\'; /*! DROP TABLE t */; -- '", dt),
            ("SELECT 'a\\'; /*M! DROP TABLE t */; -- '", dt),
            ("SELECT 'it\\'s' AS \"a\\\"; DROP TABLE t; -- \"'", dt),
            (
                "SELECT 'it\\'s' AS \"a\\\"; /*M! DROP TABLE t */; -- \"'",
                dt,
            ),
            ("/*! DROP TABLE users */;", dt),
            ("/*!50000 DROP TABLE users */;", dt),
            ("DROP/*!50000*/TABLE users;", dt),
            ("/*!50000 DROP */ TABLE users;", dt),
            ("/*!50000 DROP */ /*!80400 ignored */ TABLE t;", dt),
            ("/*!50000 DROP */ /*!80400 ' */ TABLE t; -- '", dt),
            ("/*!50000 'a */ b' */ DROP TABLE t;", dt),
            (
                "/*!99999 ' */ /*!50000 SELECT '*/' */; DROP TABLE t; -- '",
                dt,
            ),
            (
                "SELECT /* safe */ 1; /*!50000 DROP */ SELECT 1; TABLE t;",
                None,
            ),
            ("/*!50000 SELECT 1 */;", None),
            ("/*M! DROP TABLE t */", dt),
            ("/*M!100500 DROP TABLE t */", dt),
            ("DROP/*M!100500*/TABLE t;", dt),
            ("/*M!100500 SELECT 1 */", None),
            ("DROP /*! annotation */ TABLE t", dt),
            ("DROP /*!999999 ignored */ TABLE t", dt),
            ("/*! SELECT 1", uc),
            ("/*M! SELECT 1", uc),
            ("DROP /*! comment */ 1", None),
            ("/*!50000 DROP */ /*!99999 ignored */ TABLE t", dt),
            ("DROP /*!99999 ignored */ /*!50000 TABLE */ t", dt),
            ("/*!99999 ' */ /*! DROP TABLE t */ /*!99999 ' */;", dt),
            ("/*!80000 ' */ /*! DROP TABLE t */ /*!80000 ' */;", dt),
            ("/*! DROP */ /*M! ignored */ TABLE t;", dt),
            ("DROP /*!50000 TABLE */ t", dt),
            ("DROP /*!99999 ignored */ 1", None),
            ("DROP /*!99999 unclosed", uc),
            ("SELECT /*M! 1 */", None),
            ("SELECT 1 AS a$$; DROP TABLE t; SELECT 2 AS b$$;", dt),
            ("SELECT 1 AS a$tag$; DROP TABLE t; SELECT 2 AS b$tag$;", dt),
            ("SELECT $$; DROP TABLE t; SELECT $$;", dt),
            ("SELECT $$it's$$; DROP TABLE users; SELECT $$it's$$;", dt),
            ("SELECT $$DROP TABLE t$$;", None),
            ("SELECT $tag$DROP TABLE t$tag$;", None),
            ("SELECT $\u{00e9}$-- $\u{00e9}$; DROP TABLE t;", dt),
            ("SELECT $1; DROP TABLE users;", dt),
            ("SELECT $$unclosed; DROP TABLE users;", dt),
            ("DROP--note\nTABLE t;", dt),
            ("SELECT 1--1; DROP TABLE users;", dt),
            ("/* outer /* inner */ DROP TABLE t; -- */", dt),
            ("DROP # note\nTABLE t;", dt),
            ("DROP # note\rcontinued\nTABLE t", dt),
            ("SELECT 1; # DROP TABLE t;", dt),
            ("SELECT 1; # safe comment", None),
            ("SELECT '\u{fffd}'; DROP TABLE t", dt),
            ("\u{0000}\u{0001}DROP TABLE t", dt),
            ("/*!50000 DROP */ /*!99999 /* inner */ ignored */ TABLE t;", dt),
            ("/*!50000 DROP */ /*!99999 /* a */ /* b */ ignored */ TABLE t;", dt),
            ("/*!50000 '/*' */ DROP TABLE t;", uc),
            ("/*!50000 SELECT '*/'", uc),
            ("/*!50000 SELECT 'a' */", None),
            ("SELECT */* columns */ FROM t;", None),
            (many_dash.as_str(), uc),
            (many_hash.as_str(), uc),
            (plain_mb.as_str(), None),
            ("DROP \u{feff}TABLE t", dt),
            ("SELECT $p('); DROP TABLE t; SELECT $p(');", dt),
            ("SELECT :p('); DROP TABLE t; SELECT :p(');", dt),
            ("SELECT @p('); DROP TABLE t; SELECT @p(');", dt),
            ("SELECT #p('); DROP TABLE t; SELECT #p(');", dt),
            ("SELECT $a::b('); DROP TABLE t; SELECT $a::b(');", dt),
            ("SELECT $p::('); DROP TABLE t; SELECT $p::(');", dt),
            ("SELECT $::a('); DROP TABLE t; SELECT $::a(');", dt),
            (
                "SELECT 1 AS a\u{feff}$$; DROP /* outer /* inner */ tail */ TABLE t; SELECT 2 AS b\u{feff}$$;",
                dt,
            ),
            (
                "SELECT 1--\u{feff}x FROM (SELECT 1 AS \u{feff}x) d; DROP TABLE t;",
                dt,
            ),
        ] {
            assert_eq!(find_destructive_sql(sql), expected, "sql_len={}", sql.len());
        }
        let mut plain_tables = ScanTables::new(b"SELECT 1; DROP TABLE t;");
        assert_eq!(
            scan_sql_dp("SELECT 1; DROP TABLE t;", POSTGRES, &mut plain_tables),
            dt
        );
        assert!(
            plain_tables.next_close.is_none()
                && plain_tables.next_open.is_none()
                && plain_tables.nested_end.is_none()
                && plain_tables.next_lf.is_none()
                && plain_tables.next_crlf.is_none()
                && plain_tables.sq_no_bs.is_none()
                && plain_tables.sq_bs.is_none()
                && plain_tables.dq_no_bs.is_none()
                && plain_tables.dq_bs.is_none()
                && plain_tables.bt_no_bs.is_none()
        );
        let mut mb_tables = ScanTables::new(plain_mb.as_bytes());
        assert_eq!(scan_sql_dp(&plain_mb, POSTGRES, &mut mb_tables), None);
        assert!(mb_tables.next_close.is_none() && mb_tables.sq_no_bs.is_none());
        for (sql, dialect, expected) in [
            ("SELECT E'it\\'s TRUNCATE'", POSTGRES, None),
            ("SELECT E'a'\n'DROP TABLE t'", POSTGRES, None),
            ("/*! SELECT 1", mysql_dialect(false, true, true), uc),
            ("/*M! SELECT 1", mysql_dialect(true, true, true), uc),
            (
                "/*!50000 '/*' */ DROP TABLE t;",
                mysql_dialect(false, true, true),
                dt,
            ),
        ] {
            let mut t = ScanTables::new(sql.as_bytes());
            assert_eq!(scan_sql_dp(sql, dialect, &mut t), expected);
        }
    }

    #[test]
    fn production_markers_use_full_unicode_casefold_and_strip_invisible_chars() {
        let markers = vec!["prod\u{206a}-clu\u{fe0f}ster".to_owned(), "".to_owned()];
        assert_eq!(
            find_production_marker(&markers, "deploy PROD\u{200b}\u{feff}-cluster"),
            Some("prod\u{206a}-clu\u{fe0f}ster")
        );
        for (marker, text) in [
            ("prod-cluster", "deploy PROD-CLU\u{017f}TER"),
            ("stra\u{00df}e", "STRASSE"),
            ("stra\u{00df}e", "STRA\u{1e9e}E"),
            ("\u{039f}\u{03a3}", "deploy \u{039f}\u{03a3}\u{0391}"),
            ("\u{039f}\u{03a3}", "deploy \u{03bf}\u{03c2}"),
            ("off", "o\u{fb00}"),
            ("file", "\u{fb01}le"),
            ("prod", "deploy pr\u{180b}od"),
            ("prod", "deploy pr\u{180f}od"),
            ("prod", "deploy pr\u{1bca0}od"),
            ("prod", "deploy pr\u{e01f0}od"),
            ("prod\u{034f}-cl\u{1d173}uster", "prod-cluster"),
            ("pr\u{00f6}d", "deploy PR\u{00d6}D"),
        ] {
            assert_eq!(
                find_production_marker(&[marker.to_owned()], text),
                Some(marker)
            );
        }
        assert_eq!(find_production_marker(&markers, "deploy staging"), None);
        assert_eq!(find_production_marker(&[], "prod-cluster"), None);
    }
}
