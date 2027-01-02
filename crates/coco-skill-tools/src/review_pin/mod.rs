//! Read-only git diff pinning core: SHA-256, safe git helpers, and `compute_pin`.
#![forbid(unsafe_code)]

use std::collections::{BTreeMap, BTreeSet};
use std::ffi::OsString;
use std::fmt::Write as _;
use std::io::{ErrorKind, Write};
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};

/// Lowercase SHA-256 hex digest of an empty byte slice.
pub const EMPTY_DIFF_SHA256: &str =
    "e3b0c44298fc1c149afbf4c8996fb92427ae41e4649b934ca495991b7852b855";

/// Environment variable names forwarded into sanitized git subprocesses.
pub const SAFE_ENV_KEYS: [&str; 5] = ["PATH", "HOME", "TMPDIR", "LANG", "LC_ALL"];

const DIFF_COMMON: [&str; 8] = [
    "diff",
    "--no-ext-diff",
    "--no-textconv",
    "--no-color",
    "--diff-algorithm=myers",
    "--find-renames=50%",
    "--ignore-submodules=none",
    "-O/dev/null",
];
const DIFF_PATCH_FLAGS: [&str; 6] = [
    "--full-index",
    "--src-prefix=a/",
    "--dst-prefix=b/",
    "-U3",
    "--inter-hunk-context=0",
    "--submodule=short",
];
const K: [u32; 64] = [
    0x428a2f98, 0x71374491, 0xb5c0fbcf, 0xe9b5dba5, 0x3956c25b, 0x59f111f1, 0x923f82a4, 0xab1c5ed5,
    0xd807aa98, 0x12835b01, 0x243185be, 0x550c7dc3, 0x72be5d74, 0x80deb1fe, 0x9bdc06a7, 0xc19bf174,
    0xe49b69c1, 0xefbe4786, 0x0fc19dc6, 0x240ca1cc, 0x2de92c6f, 0x4a7484aa, 0x5cb0a9dc, 0x76f988da,
    0x983e5152, 0xa831c66d, 0xb00327c8, 0xbf597fc7, 0xc6e00bf3, 0xd5a79147, 0x06ca6351, 0x14292967,
    0x27b70a85, 0x2e1b2138, 0x4d2c6dfc, 0x53380d13, 0x650a7354, 0x766a0abb, 0x81c2c92e, 0x92722c85,
    0xa2bfe8a1, 0xa81a664b, 0xc24b8b70, 0xc76c51a3, 0xd192e819, 0xd6990624, 0xf40e3585, 0x106aa070,
    0x19a4c116, 0x1e376c08, 0x2748774c, 0x34b0bcb5, 0x391c0cb3, 0x4ed8aa4a, 0x5b9cca4f, 0x682e6ff3,
    0x748f82ee, 0x78a5636f, 0x84c87814, 0x8cc70208, 0x90befffa, 0xa4506ceb, 0xbef9a3f7, 0xc67178f2,
];

/// Pinned snapshot of an exact reviewed git diff range.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ReviewPin {
    /// Base ref name or commit expression supplied when pinning.
    pub base_ref: String,
    /// Resolved lowercase commit SHA for `base_ref`.
    pub base_sha: String,
    /// Resolved lowercase merge-base commit SHA between `base_sha` and `head_sha`.
    pub merge_base_sha: String,
    /// Resolved lowercase commit SHA for the pinned head ref.
    pub head_sha: String,
    /// Lowercase SHA-256 hex digest of the full-index diff bytes.
    pub diff_sha256: String,
    /// Lowercase `git patch-id --stable` digest, or empty for an empty diff.
    pub patch_id: String,
    /// Distinct tracked paths affected by the diff (including rename endpoints).
    pub file_count: usize,
    /// Total added lines across non-binary files in the diff.
    pub additions: u64,
    /// Total deleted lines across non-binary files in the diff.
    pub deletions: u64,
    /// Ordered list of distinct UTF-8 paths affected by the diff.
    pub files: Vec<String>,
    /// Per-path lowercase SHA-256 digests of full-index per-file diffs.
    pub file_sha256: BTreeMap<String, String>,
}

fn json_esc(s: &str) -> String {
    let mut out = String::with_capacity(s.len() + 2);
    out.push('"');
    for ch in s.chars() {
        match ch {
            '"' => out.push_str("\\\""),
            '\\' => out.push_str("\\\\"),
            '\u{08}' => out.push_str("\\b"),
            '\u{0c}' => out.push_str("\\f"),
            '\n' => out.push_str("\\n"),
            '\r' => out.push_str("\\r"),
            '\t' => out.push_str("\\t"),
            c if (c as u32) < 0x20 => {
                let _ = write!(out, "\\u{:04x}", c as u32);
            }
            c => out.push(c),
        }
    }
    out.push('"');
    out
}

fn fmt_list(open: char, close: char, items: Vec<String>) -> String {
    if items.is_empty() {
        format!("{open}{close}")
    } else {
        format!("{open}\n    {}\n  {close}", items.join(",\n    "))
    }
}

impl ReviewPin {
    /// Serialize this pin to deterministic, pretty-printed JSON with trailing newline.
    pub fn to_json(&self) -> String {
        let mut s = "{\n".to_owned();
        let pairs = [
            ("base_ref", self.base_ref.as_str()),
            ("base_sha", &self.base_sha),
            ("merge_base_sha", &self.merge_base_sha),
            ("head_sha", &self.head_sha),
            ("diff_sha256", &self.diff_sha256),
            ("patch_id", &self.patch_id),
        ];
        for (k, v) in pairs {
            let _ = writeln!(s, "  \"{k}\": {},", json_esc(v));
        }
        let fs = fmt_list('[', ']', self.files.iter().map(|p| json_esc(p)).collect());
        let hi = self.file_sha256.iter();
        let hm = fmt_list(
            '{',
            '}',
            hi.map(|(k, v)| format!("{}: {}", json_esc(k), json_esc(v)))
                .collect(),
        );
        let (fc, ad, dl) = (self.file_count, self.additions, self.deletions);
        let _ = write!(s, "  \"file_count\": {fc},\n  \"additions\": {ad},\n  \"deletions\": {dl},\n  \"files\": {fs},\n  \"file_sha256\": {hm}\n}}\n");
        s
    }
}

/// Compute the lowercase FIPS 180-4 SHA-256 hex digest of `data`.
pub fn sha256_hex(data: &[u8]) -> String {
    let mut h: [u32; 8] = [
        0x6a09e667, 0xbb67ae85, 0x3c6ef372, 0xa54ff53a, 0x510e527f, 0x9b05688c, 0x1f83d9ab,
        0x5be0cd19,
    ];
    let mut msg = [data, &[0x80]].concat();
    msg.resize((data.len() + 9).div_ceil(64) * 64 - 8, 0);
    msg.extend_from_slice(&((data.len() as u64).wrapping_mul(8)).to_be_bytes());
    let wa = u32::wrapping_add;
    for blk in msg.chunks_exact(64) {
        let mut w = [0u32; 64];
        for (i, c) in blk.chunks_exact(4).enumerate() {
            w[i] = u32::from_be_bytes([c[0], c[1], c[2], c[3]]);
        }
        for i in 16..64 {
            let (x, y) = (w[i - 15], w[i - 2]);
            let s0 = x.rotate_right(7) ^ x.rotate_right(18) ^ (x >> 3);
            let s1 = y.rotate_right(17) ^ y.rotate_right(19) ^ (y >> 10);
            w[i] = wa(wa(w[i - 16], s0), wa(w[i - 7], s1));
        }
        let [mut a, mut b, mut c, mut d, mut e, mut f, mut g, mut hh] = h;
        for i in 0..64 {
            let s1 = e.rotate_right(6) ^ e.rotate_right(11) ^ e.rotate_right(25);
            let ch = (e & f) ^ (!e & g);
            let t1 = wa(wa(hh, s1), wa(ch, wa(K[i], w[i])));
            let s0 = a.rotate_right(2) ^ a.rotate_right(13) ^ a.rotate_right(22);
            let t2 = wa(s0, (a & b) ^ (a & c) ^ (b & c));
            (hh, g, f, e, d, c, b, a) = (g, f, e, wa(d, t1), c, b, a, wa(t1, t2));
        }
        for (dst, add) in h.iter_mut().zip([a, b, c, d, e, f, g, hh]) {
            *dst = wa(*dst, add);
        }
    }
    h.iter().map(|x| format!("{x:08x}")).collect()
}

/// Build the sanitized environment passed to git subprocesses.
pub fn git_env() -> Vec<(&'static str, OsString)> {
    let fixed = [
        ("GIT_TERMINAL_PROMPT", OsString::from("0")),
        ("GIT_NO_LAZY_FETCH", OsString::from("1")),
        ("GIT_CONFIG_NOSYSTEM", OsString::from("1")),
        ("GIT_CONFIG_GLOBAL", OsString::from("/dev/null")),
        ("GIT_ATTR_NOSYSTEM", OsString::from("1")),
    ];
    let kept = SAFE_ENV_KEYS
        .into_iter()
        .filter_map(|k| std::env::var_os(k).map(|v| (k, v)));
    kept.chain(fixed).collect()
}

fn build_git_command(repo: &Path, attr_source: Option<&str>, args: &[&str]) -> Command {
    let mut cmd = Command::new("git");
    cmd.args([
        "--no-optional-locks",
        "--literal-pathspecs",
        "--no-replace-objects",
    ]);
    if let Some(tree_oid) = attr_source {
        cmd.arg(format!("--attr-source={tree_oid}"));
    }
    cmd.arg("-C")
        .arg(repo)
        .args(["-c", "core.quotepath=false"])
        .args(["-c", "core.attributesFile=/dev/null"])
        .args(["-c", "diff.external="])
        .args(["-c", "diff.textconv="])
        .args(["-c", "diff.noprefix=false"])
        .args(["-c", "diff.mnemonicPrefix=false"])
        .args(["-c", "diff.renames=true"])
        .args(["-c", "diff.suppressBlankEmpty=false"])
        .args(["-c", "fetch.negotiationAlgorithm=noop"])
        .args(["-c", "extensions.partialClone="])
        .args(args)
        .env_clear()
        .envs(git_env());
    cmd
}

/// Build a read-only, sanitized `git` command targeting `repo`.
pub fn git_command(repo: &Path, args: &[&str]) -> Command {
    build_git_command(repo, None, args)
}

fn run_git_with_attr_source(
    repo: &Path,
    attr_source: Option<&str>,
    args: &[&str],
    input: Option<&[u8]>,
) -> Result<Vec<u8>, String> {
    let mut cmd = build_git_command(repo, attr_source, args);
    let si = input.map_or_else(Stdio::null, |_| Stdio::piped());
    cmd.stdin(si).stdout(Stdio::piped()).stderr(Stdio::piped());
    let mut child = cmd.spawn().map_err(|e| format!("spawn git: {e}"))?;
    let writer = input.map(|bytes| {
        let (owned, mut pipe) = (bytes.to_vec(), child.stdin.take());
        std::thread::spawn(move || {
            pipe.as_mut()
                .ok_or_else(|| ErrorKind::BrokenPipe.into())
                .and_then(|w| w.write_all(&owned))
        })
    });
    let out = child.wait_with_output().map_err(|e| e.to_string())?;
    if let Some(h) = writer {
        let res = h.join().map_err(|_| "git stdin thread panicked")?;
        if let Err(e) = res {
            if e.kind() != ErrorKind::BrokenPipe && out.status.success() {
                return Err(format!("write git stdin: {e}"));
            }
        }
    }
    if !out.status.success() {
        let err = String::from_utf8_lossy(&out.stderr);
        return Err(format!("git {} failed: {}", args.join(" "), err.trim()));
    }
    Ok(out.stdout)
}

/// Execute a read-only, sanitized `git` command and return its raw stdout bytes.
pub fn run_git(repo: &Path, args: &[&str], input: Option<&[u8]>) -> Result<Vec<u8>, String> {
    run_git_with_attr_source(repo, None, args, input)
}

fn parse_git_version(text: &str) -> Result<(u32, u32), String> {
    let trimmed = text.trim();
    let ver_token = trimmed
        .strip_prefix("git version ")
        .and_then(|rest| rest.split_whitespace().next())
        .ok_or_else(|| format!("unparseable git --version output: {trimmed:?}"))?;
    let mut parts = ver_token.split('.');
    let major: u32 = parts
        .next()
        .and_then(|s| s.parse().ok())
        .ok_or_else(|| format!("unparseable git major version in {ver_token:?}"))?;
    let minor: u32 = parts
        .next()
        .and_then(|s| s.parse().ok())
        .ok_or_else(|| format!("unparseable git minor version in {ver_token:?}"))?;
    Ok((major, minor))
}

fn check_git_version_at_least(text: &str, min: (u32, u32)) -> Result<(), String> {
    let got = parse_git_version(text)?;
    if got < min {
        return Err(format!(
            "git >= {}.{} required for --attr-source isolation (found {}.{})",
            min.0, min.1, got.0, got.1
        ));
    }
    Ok(())
}

fn ensure_git_attr_source_supported(repo: &Path) -> Result<(), String> {
    let raw = run_git(repo, &["--version"], None)?;
    let text =
        String::from_utf8(raw).map_err(|_| "non-UTF-8 output from git --version".to_owned())?;
    check_git_version_at_least(&text, (2, 41))
}

fn empty_tree_oid(repo: &Path) -> Result<String, String> {
    let raw = run_git(repo, &["hash-object", "-t", "tree", "--stdin"], Some(&[]))?;
    let oid = String::from_utf8(raw)
        .map_err(|_| "non-UTF-8 empty tree OID from git hash-object".to_owned())?
        .trim()
        .to_ascii_lowercase();
    is_lower_hex(&oid, &[40, 64])
        .then_some(oid)
        .ok_or_else(|| "bad empty tree OID from git hash-object".to_owned())
}

fn strip_git_line_ending(s: &str) -> &str {
    let without_lf = s.strip_suffix('\n').unwrap_or(s);
    #[cfg(windows)]
    {
        without_lf.strip_suffix('\r').unwrap_or(without_lf)
    }
    #[cfg(not(windows))]
    {
        without_lf
    }
}

fn resolve_repo_root(repo: &Path) -> Result<PathBuf, String> {
    let bare_raw = run_git(repo, &["rev-parse", "--is-bare-repository"], None)?;
    if bare_raw == b"true\n" || bare_raw == b"true\r\n" {
        return Ok(repo.to_path_buf());
    }
    let raw = run_git(repo, &["rev-parse", "--show-toplevel"], None)?;
    let text = String::from_utf8(raw)
        .map_err(|_| "non-UTF-8 path from git rev-parse --show-toplevel".to_owned())?;
    let root = strip_git_line_ending(&text);
    if root.is_empty() {
        return Err("git rev-parse --show-toplevel returned empty path".to_owned());
    }
    Ok(PathBuf::from(root))
}

fn parse_git_dir_pair(text: &str) -> Result<BTreeSet<&str>, String> {
    let mut paths = text.split_terminator('\n');
    let (Some(git_dir), Some(common_dir), None) = (paths.next(), paths.next(), paths.next()) else {
        return Err("ambiguous git rev-parse --git-dir output".to_owned());
    };
    #[cfg(windows)]
    let (git_dir, common_dir) = (
        git_dir.strip_suffix('\r').unwrap_or(git_dir),
        common_dir.strip_suffix('\r').unwrap_or(common_dir),
    );
    if git_dir.is_empty() || common_dir.is_empty() {
        return Err("git rev-parse returned an empty directory path".to_owned());
    }
    Ok(BTreeSet::from([git_dir, common_dir]))
}

fn check_no_info_attributes(repo_root: &Path, dir_raw: &str) -> Result<(), String> {
    let dir_path = Path::new(dir_raw);
    let resolved = if dir_path.is_absolute() {
        dir_path.to_path_buf()
    } else {
        repo_root.join(dir_path)
    };
    let attrs_path = resolved.join("info").join("attributes");
    match std::fs::symlink_metadata(&attrs_path) {
        Ok(_) => Err(format!(
            "refusing to run with .git/info/attributes present at {}",
            attrs_path.display()
        )),
        Err(e) if e.kind() == ErrorKind::NotFound => Ok(()),
        Err(e) => Err(format!(
            "cannot inspect .git/info/attributes at {}: {e}",
            attrs_path.display()
        )),
    }
}

fn ensure_no_info_attributes(repo_root: &Path) -> Result<(), String> {
    let raw = run_git(
        repo_root,
        &["rev-parse", "--git-dir", "--git-common-dir"],
        None,
    )?;
    let text = String::from_utf8(raw)
        .map_err(|_| "non-UTF-8 path from git rev-parse --git-dir".to_owned())?;
    let dirs = parse_git_dir_pair(&text)?;
    for dir in dirs {
        check_no_info_attributes(repo_root, dir)?;
    }
    Ok(())
}

fn validate_hex_oid(oid: &str, label: &str) -> Result<(), String> {
    if (oid.len() == 40 || oid.len() == 64) && oid.bytes().all(|b| b.is_ascii_hexdigit()) {
        return Ok(());
    }
    Err(format!(
        "invalid {label}: expected 40 or 64 ASCII hex characters (got {} bytes)",
        oid.len()
    ))
}

fn is_lower_hex(s: &str, lens: &[usize]) -> bool {
    lens.contains(&s.len())
        && s.bytes()
            .all(|b| b.is_ascii_digit() || (b'a'..=b'f').contains(&b))
}

fn is_valid_ref(r: &str) -> bool {
    !r.trim().is_empty() && !r.trim().starts_with('-') && !r.chars().any(char::is_control)
}

fn git_sha(repo: &Path, args: &[&str], label: &str) -> Result<String, String> {
    let raw = run_git(repo, args, None)?;
    let sha = String::from_utf8(raw)
        .map_err(|_| format!("non-UTF-8 {label}"))?
        .trim()
        .to_ascii_lowercase();
    is_lower_hex(&sha, &[40, 64])
        .then_some(sha)
        .ok_or_else(|| format!("bad SHA from {label}"))
}

/// Resolve `git_ref` to a lowercase 40- or 64-character commit SHA.
pub fn rev_parse_commit(repo: &Path, git_ref: &str) -> Result<String, String> {
    if !is_valid_ref(git_ref) {
        return Err(format!("invalid git ref: {git_ref:?}"));
    }
    let expr = format!("{git_ref}^{{commit}}");
    git_sha(repo, &["rev-parse", "--verify", &expr], "rev-parse")
}

/// Compute the lowercase merge-base commit SHA of `base_sha` and `head_sha`.
pub fn merge_base(repo: &Path, base_sha: &str, head_sha: &str) -> Result<String, String> {
    validate_hex_oid(base_sha, "base_sha")?;
    validate_hex_oid(head_sha, "head_sha")?;
    let root = resolve_repo_root(repo)?;
    git_sha(&root, &["merge-base", base_sha, head_sha], "merge-base")
}

fn git_diff_patch(repo: &Path, attr_source: &str, extra: &[&str]) -> Result<Vec<u8>, String> {
    let mut args = DIFF_COMMON.to_vec();
    args.extend_from_slice(&DIFF_PATCH_FLAGS);
    args.extend_from_slice(extra);
    run_git_with_attr_source(repo, Some(attr_source), &args, None)
}

fn git_diff_numstat(repo: &Path, attr_source: &str, range: &str) -> Result<Vec<u8>, String> {
    let mut args = DIFF_COMMON.to_vec();
    args.extend_from_slice(&["--numstat", "-z", range]);
    run_git_with_attr_source(repo, Some(attr_source), &args, None)
}

/// Return raw `git diff --full-index` bytes for `base_sha...head_sha`.
pub fn diff_full_index(repo: &Path, base_sha: &str, head_sha: &str) -> Result<Vec<u8>, String> {
    validate_hex_oid(base_sha, "base_sha")?;
    validate_hex_oid(head_sha, "head_sha")?;
    let root = resolve_repo_root(repo)?;
    ensure_git_attr_source_supported(&root)?;
    ensure_no_info_attributes(&root)?;
    let attr_source = empty_tree_oid(&root)?;
    git_diff_patch(&root, &attr_source, &[&format!("{base_sha}...{head_sha}")])
}

/// Compute lowercase `git patch-id --stable` for `diff_bytes`, or empty if empty.
pub fn patch_id_stable(repo: &Path, diff_bytes: &[u8]) -> Result<String, String> {
    if diff_bytes.is_empty() {
        return Ok(String::new());
    }
    let raw = run_git(repo, &["patch-id", "--stable"], Some(diff_bytes))?;
    let s = String::from_utf8_lossy(&raw);
    let pid = s
        .lines()
        .next()
        .and_then(|l| l.split_whitespace().next())
        .unwrap_or("")
        .to_ascii_lowercase();
    if pid.is_empty() {
        return Err("git patch-id returned no id for non-empty diff".to_owned());
    }
    if !is_lower_hex(&pid, &[40, 64]) {
        return Err(format!("bad patch-id: {pid:?}"));
    }
    Ok(pid)
}

fn add_stat(total: &mut u64, s: &str) -> Result<(), String> {
    if !s.is_empty() && s.bytes().all(|b| b.is_ascii_digit()) {
        let n: u64 = s.parse().map_err(|_| "numstat overflow")?;
        *total = total.checked_add(n).ok_or("numstat overflow")?;
    }
    Ok(())
}

type DiffStats = (Vec<String>, u64, u64, BTreeMap<String, String>);

fn collect_stats_and_hashes(
    repo: &Path,
    attr_source: &str,
    base: &str,
    head: &str,
) -> Result<DiffStats, String> {
    let range = format!("{base}...{head}");
    let out = String::from_utf8(git_diff_numstat(repo, attr_source, &range)?)
        .map_err(|_| "unsupported non-UTF-8 path in git diff --numstat -z")?;
    let (mut files, mut seen, mut recs) = (Vec::new(), BTreeSet::new(), Vec::new());
    let (mut adds, mut dels, mut i) = (0u64, 0u64, 0usize);
    let toks: Vec<&str> = out.split('\0').collect();
    while i < toks.len() {
        let tok = toks[i];
        i += 1;
        if tok.is_empty() {
            continue;
        }
        let mut pts = tok.splitn(3, '\t');
        let (Some(a), Some(d), Some(path)) = (pts.next(), pts.next(), pts.next()) else {
            return Err(format!("unexpected numstat record: {tok:?}"));
        };
        add_stat(&mut adds, a)?;
        add_stat(&mut dels, d)?;
        let paths = if path.is_empty() {
            let (Some(old_p), Some(new_p)) = (toks.get(i), toks.get(i + 1)) else {
                return Err("truncated rename record in git diff --numstat -z".into());
            };
            i += 2;
            vec![(*old_p).to_owned(), (*new_p).to_owned()]
        } else {
            vec![path.to_owned()]
        };
        for p in &paths {
            if seen.insert(p.clone()) {
                files.push(p.clone());
            }
        }
        recs.push(paths);
    }
    let mut grouped: BTreeMap<String, Vec<String>> = BTreeMap::new();
    for paths in recs {
        let mut extra = vec![range.as_str(), "--"];
        extra.extend(paths.iter().map(String::as_str));
        let digest = sha256_hex(&git_diff_patch(repo, attr_source, &extra)?);
        for p in paths {
            grouped.entry(p).or_default().push(digest.clone());
        }
    }
    let hashes = grouped.into_iter().map(|(p, mut ds)| {
        if ds.len() > 1 {
            ds.sort();
            return (p, sha256_hex(ds.join("\n").as_bytes()));
        }
        (p, ds.pop().unwrap_or_default())
    });
    Ok((files, adds, dels, hashes.collect()))
}

/// Compute a `ReviewPin` for `base_ref...head_ref` inside `repo`.
pub fn compute_pin(repo: &Path, base_ref: &str, head_ref: &str) -> Result<ReviewPin, String> {
    let root = resolve_repo_root(repo)?;
    ensure_git_attr_source_supported(&root)?;
    ensure_no_info_attributes(&root)?;
    let attr_source = empty_tree_oid(&root)?;
    let base_sha = rev_parse_commit(&root, base_ref)?;
    let head_sha = rev_parse_commit(&root, head_ref)?;
    let merge_base_sha = git_sha(&root, &["merge-base", &base_sha, &head_sha], "merge-base")?;
    let diff = git_diff_patch(&root, &attr_source, &[&format!("{base_sha}...{head_sha}")])?;
    let (files, additions, deletions, file_sha256) =
        collect_stats_and_hashes(&root, &attr_source, &base_sha, &head_sha)?;
    Ok(ReviewPin {
        base_ref: base_ref.to_owned(),
        base_sha,
        merge_base_sha,
        head_sha,
        diff_sha256: sha256_hex(&diff),
        patch_id: patch_id_stable(&root, &diff)?,
        file_count: files.len(),
        additions,
        deletions,
        files,
        file_sha256,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs;
    use std::path::PathBuf;
    use std::sync::atomic::{AtomicU64, Ordering};

    static COUNTER: AtomicU64 = AtomicU64::new(0);
    struct TempDir(PathBuf);
    impl TempDir {
        fn new(tag: &str) -> Self {
            let id = COUNTER.fetch_add(1, Ordering::Relaxed);
            let p = std::env::temp_dir().join(format!("coco-rp-{tag}-{}-{id}", std::process::id()));
            let _ = fs::remove_dir_all(&p);
            fs::create_dir_all(&p).unwrap();
            Self(p)
        }
    }
    impl Drop for TempDir {
        fn drop(&mut self) {
            let _ = fs::remove_dir_all(&self.0);
        }
    }

    fn g(repo: &Path, args: &[&str], input: Option<&[u8]>) -> String {
        let mut isolated_args = vec!["-c", "core.hooksPath=/dev/null"];
        isolated_args.extend_from_slice(args);
        let out = run_git(repo, &isolated_args, input).unwrap();
        String::from_utf8(out).unwrap().trim().to_owned()
    }
    fn gc(repo: &Path, extra: &[&str]) -> String {
        let mut args = vec!["-c", "user.name=T", "-c", "user.email=t@e"];
        args.extend_from_slice(extra);
        g(repo, &args, None)
    }
    fn init_repo(repo: &Path) {
        g(repo, &["init", "-b", "main"], None);
        fs::write(repo.join("app.py"), "line1\nline2\nline3\n").unwrap();
        g(repo, &["add", "app.py"], None);
        gc(repo, &["commit", "-m", "initial"]);
    }

    #[test]
    fn sha256_matches_nist_vectors() {
        let cases = [
            (b"".as_slice(), EMPTY_DIFF_SHA256),
            (b"abc", "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad"),
            (b"abcdbcdecdefdefgefghfghighijhijkijkljklmklmnlmnomnopnopq", "248d6a61d20638b8e5c026930c3e6039a33ce45964ff2167f6ecedd419db06c1"),
            (b"abcdefghbcdefghicdefghijdefghijkefghijklfghijklmghijklmnhijklmnoijklmnopjklmnopqklmnopqrlmnopqrsmnopqrstnopqrstu", "cf5b16a778af8380036ce59e7b0492370b249b11e8f07a51afac45037afee9d1"),
        ];
        for (inp, exp) in cases {
            assert_eq!(sha256_hex(inp), exp);
        }
    }

    #[test]
    fn git_command_guards_and_sanitized_env() {
        let env = git_env();
        let ex = [
            "GIT_TERMINAL_PROMPT",
            "GIT_NO_LAZY_FETCH",
            "GIT_CONFIG_NOSYSTEM",
            "GIT_CONFIG_GLOBAL",
            "GIT_ATTR_NOSYSTEM",
        ];
        assert!(env
            .iter()
            .all(|(k, _)| SAFE_ENV_KEYS.contains(k) || ex.contains(k)));
        for (k, v) in ex.into_iter().zip(["0", "1", "1", "/dev/null", "1"]) {
            assert!(env.iter().any(|(ek, ev)| *ek == k && ev == v));
        }
        let cmd = git_command(Path::new("/tmp/r"), &["diff"]);
        let args: Vec<_> = cmd
            .get_args()
            .map(|a| a.to_string_lossy().into_owned())
            .collect();
        let flags = [
            "--no-optional-locks",
            "--literal-pathspecs",
            "--no-replace-objects",
            "core.quotepath=false",
            "core.attributesFile=/dev/null",
            "diff.external=",
            "diff.textconv=",
            "diff.noprefix=false",
            "diff.mnemonicPrefix=false",
            "diff.renames=true",
            "diff.suppressBlankEmpty=false",
            "fetch.negotiationAlgorithm=noop",
            "extensions.partialClone=",
        ];
        assert!(flags.iter().all(|f| args.iter().any(|a| a == f)));
    }

    #[test]
    fn compute_pin_normal_rename_binary_spaces_utf8() {
        let td = TempDir::new("main");
        init_repo(&td.0);
        let old_p = "dir with spaces/old name.txt";
        let new_p = "dir with spaces/new name.txt";
        let (utf8_p, edge_p) = ("caf\u{00e9}.txt", " lead.txt ");
        fs::create_dir_all(td.0.join("dir with spaces")).unwrap();
        fs::write(td.0.join(old_p), "a\nb\nc\n").unwrap();
        fs::write(td.0.join(edge_p), "one\n").unwrap();
        g(&td.0, &["add", old_p, edge_p], None);
        gc(&td.0, &["commit", "-m", "add spaced"]);
        g(&td.0, &["switch", "-c", "feat"], None);
        g(&td.0, &["mv", old_p, new_p], None);
        fs::write(td.0.join(new_p), "a\nb\nd\n").unwrap();
        fs::write(td.0.join(edge_p), "one\ntwo\n").unwrap();
        fs::write(td.0.join(utf8_p), "bonjour\n").unwrap();
        fs::write(td.0.join("blob.bin"), [0u8, 1, 2, 255, 0]).unwrap();
        g(&td.0, &["add", "-A"], None);
        gc(&td.0, &["commit", "-m", "mixed changes"]);
        let pin = compute_pin(&td.0, "main", "HEAD").unwrap();
        let (b, h, pid, d) = (
            pin.base_sha.len(),
            pin.head_sha.len(),
            pin.patch_id.len(),
            pin.diff_sha256.len(),
        );
        assert_eq!(
            (b, h, pid, d, pin.merge_base_sha.as_str()),
            (40, 40, 40, 64, pin.base_sha.as_str())
        );
        assert_eq!((pin.additions, pin.deletions, pin.file_count), (3, 1, 5));
        for p in [old_p, new_p, edge_p, utf8_p, "blob.bin"] {
            assert!(
                pin.files.iter().any(|f| f == p)
                    && pin.file_sha256[p] != EMPTY_DIFF_SHA256
                    && !p.contains("=>")
            );
        }
        assert_eq!(pin, compute_pin(&td.0, "main", "HEAD").unwrap());
        let json = pin.to_json();
        assert!(json == pin.to_json() && json.ends_with("}\n"));
        for needle in [
            "\"base_ref\": \"main\"",
            "\"file_count\": 5",
            "\"blob.bin\"",
        ] {
            assert!(json.contains(needle), "missing {needle}");
        }
    }

    #[test]
    fn compute_pin_empty_range_and_error_cases() {
        let td = TempDir::new("err");
        init_repo(&td.0);
        let empty = compute_pin(&td.0, "main", "HEAD").unwrap();
        assert_eq!(empty.diff_sha256, EMPTY_DIFF_SHA256);
        assert!(
            empty.patch_id.is_empty() && empty.files.is_empty() && empty.file_sha256.is_empty()
        );
        assert_eq!(
            (empty.file_count, empty.additions, empty.deletions),
            (0, 0, 0)
        );
        assert!(patch_id_stable(&td.0, b"").unwrap().is_empty());
        let plain = TempDir::new("nogit");
        for (repo, r) in [
            (&td.0, "missing"),
            (&td.0, "-flag"),
            (&td.0, ""),
            (&plain.0, "main"),
        ] {
            assert!(compute_pin(repo, r, "HEAD").is_err());
        }
        assert!(compute_pin(&plain.0.join("nope"), "main", "HEAD").is_err());
        #[cfg(unix)]
        {
            let blob = g(&td.0, &["hash-object", "-w", "--stdin"], Some(b"raw\n"));
            let entry = [format!("100644 blob {blob}\tbad").as_bytes(), b"\xffname\0"].concat();
            let tree = g(&td.0, &["mktree", "-z"], Some(&entry));
            let base = g(&td.0, &["rev-parse", "main"], None);
            let bad = gc(&td.0, &["commit-tree", &tree, "-p", &base, "-m", "bad"]);
            assert!(compute_pin(&td.0, "main", &bad)
                .unwrap_err()
                .contains("non-UTF-8"));
        }
    }

    fn json_field(json: &str, key: &str) -> String {
        let prefix = format!("  \"{key}\": \"");
        json.lines()
            .find_map(|line| {
                line.strip_prefix(&prefix)
                    .and_then(|rest| rest.strip_suffix("\","))
            })
            .unwrap_or("")
            .to_owned()
    }

    fn json_file_sha256_block(json: &str) -> String {
        json.split("  \"file_sha256\": ")
            .nth(1)
            .unwrap_or("")
            .to_owned()
    }

    fn run_pin_in_child_env(
        repo: &Path,
        out_file: &Path,
        home: &Path,
        global_config: &Path,
        hostile_hooks: Option<&Path>,
    ) {
        let exe = std::env::current_exe().unwrap();
        let mut cmd = Command::new(exe);
        cmd.args([
            "--exact",
            "review_pin::tests::compute_pin_ignores_repo_and_global_diff_config_and_hooks",
            "--nocapture",
        ])
        .env("COCO_RP_CHILD_REPO", repo)
        .env("COCO_RP_CHILD_OUT", out_file)
        .env("HOME", home)
        .env("GIT_CONFIG_GLOBAL", global_config)
        .env_remove("XDG_CONFIG_HOME");
        if let Some(hooks_dir) = hostile_hooks {
            cmd.env("COCO_RP_CHILD_CHECK_COMMIT", "1");
            cmd.env("COCO_RP_CHILD_HOOKS", hooks_dir);
        }
        let status = cmd.status().unwrap();
        assert!(
            status.success(),
            "child pin check failed with status {status}"
        );
    }

    fn write_hostile_global_config(root: &Path) -> (PathBuf, PathBuf, PathBuf) {
        let hostile_home = root.join("hostile-home");
        let hostile_hooks = root.join("hostile-hooks");
        fs::create_dir_all(&hostile_home).unwrap();
        fs::create_dir_all(&hostile_hooks).unwrap();
        let pre_commit = hostile_hooks.join("pre-commit");
        fs::write(&pre_commit, "#!/bin/sh\necho hostile-hook >&2\nexit 99\n").unwrap();
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            let mut perms = fs::metadata(&pre_commit).unwrap().permissions();
            perms.set_mode(0o755);
            fs::set_permissions(&pre_commit, perms).unwrap();
        }
        let config_body = format!(
            "[diff]\n\tnoprefix = true\n\tcontext = 9\n\talgorithm = patience\n\trenames = false\n\tmnemonicPrefix = true\n[core]\n\thooksPath = {}\n",
            hostile_hooks.display()
        );
        let home_gitconfig = hostile_home.join(".gitconfig");
        let global_gitconfig = root.join("hostile.gitconfig");
        fs::write(&home_gitconfig, &config_body).unwrap();
        fs::write(&global_gitconfig, &config_body).unwrap();
        (hostile_home, global_gitconfig, hostile_hooks)
    }

    #[test]
    fn compute_pin_ignores_repo_and_global_diff_config_and_hooks() {
        if let Some(repo_arg) = std::env::var_os("COCO_RP_CHILD_REPO") {
            let repo = PathBuf::from(repo_arg);
            let out_path = PathBuf::from(std::env::var_os("COCO_RP_CHILD_OUT").unwrap());
            let pin = compute_pin(&repo, "main", "HEAD").unwrap();
            fs::write(&out_path, pin.to_json()).unwrap();
            if std::env::var_os("COCO_RP_CHILD_CHECK_COMMIT").is_some() {
                let commit_td = TempDir::new("hostile-commit");
                let hostile_hooks =
                    PathBuf::from(std::env::var_os("COCO_RP_CHILD_HOOKS").unwrap_or_default());
                init_repo(&commit_td.0);
                if !hostile_hooks.as_os_str().is_empty() {
                    g(
                        &commit_td.0,
                        &["config", "core.hooksPath", hostile_hooks.to_str().unwrap()],
                        None,
                    );
                }
                fs::write(commit_td.0.join("app.py"), "line1\nchanged\nline3\n").unwrap();
                g(&commit_td.0, &["add", "app.py"], None);
                gc(
                    &commit_td.0,
                    &["commit", "-m", "commit under hostile hooks"],
                );
            }
            return;
        }

        let td = TempDir::new("hostile-cfg");
        let repo = td.0.join("repo");
        fs::create_dir_all(&repo).unwrap();
        init_repo(&repo);
        let original = (1..=16)
            .map(|n| {
                if n == 7 {
                    "\n".to_owned()
                } else {
                    format!("line-{n:02}\n")
                }
            })
            .collect::<String>();
        fs::write(repo.join("sample.txt"), &original).unwrap();
        fs::write(
            repo.join("renamed_old.txt"),
            "alpha\nbeta\ngamma\ndelta\nepsilon\nzeta\n",
        )
        .unwrap();
        g(&repo, &["add", "sample.txt", "renamed_old.txt"], None);
        gc(&repo, &["commit", "-m", "seed baseline files"]);

        g(&repo, &["switch", "-c", "feature"], None);
        let updated = (1..=16)
            .map(|n| {
                if n == 7 {
                    "\n".to_owned()
                } else if n == 8 {
                    "line-08-modified\n".to_owned()
                } else {
                    format!("line-{n:02}\n")
                }
            })
            .collect::<String>();
        fs::write(repo.join("sample.txt"), updated).unwrap();
        g(&repo, &["mv", "renamed_old.txt", "renamed_new.txt"], None);
        fs::write(
            repo.join("renamed_new.txt"),
            "alpha\nbeta\ngamma\ndelta\nepsilon\nzeta-edited\n",
        )
        .unwrap();
        g(&repo, &["add", "-A"], None);
        gc(&repo, &["commit", "-m", "edit and rename"]);

        let clean_home = td.0.join("clean-home");
        fs::create_dir_all(&clean_home).unwrap();
        let default_out = td.0.join("default.json");
        run_pin_in_child_env(
            &repo,
            &default_out,
            &clean_home,
            Path::new("/dev/null"),
            None,
        );
        let default_json = fs::read_to_string(&default_out).unwrap();

        let (hostile_home, hostile_global_cfg, hostile_hooks) = write_hostile_global_config(&td.0);

        let global_out = td.0.join("hostile-global.json");
        run_pin_in_child_env(&repo, &global_out, &hostile_home, &hostile_global_cfg, None);
        let global_json = fs::read_to_string(&global_out).unwrap();
        assert_eq!(
            json_field(&global_json, "diff_sha256"),
            json_field(&default_json, "diff_sha256"),
            "pin_hostile_global.diff_sha256 must match pin_default.diff_sha256"
        );
        assert_eq!(
            json_field(&global_json, "patch_id"),
            json_field(&default_json, "patch_id"),
            "pin_hostile_global.patch_id must match pin_default.patch_id"
        );
        assert_eq!(
            json_file_sha256_block(&global_json),
            json_file_sha256_block(&default_json),
            "pin_hostile_global.file_sha256 must match pin_default.file_sha256"
        );
        assert_eq!(global_json, default_json);

        let order_file = td.0.join("diff.order");
        fs::write(&order_file, "sample.txt\nrenamed_new.txt\n").unwrap();
        let order_file_str = order_file.to_str().unwrap();
        for (key, value) in [
            ("diff.noprefix", "true"),
            ("diff.context", "5"),
            ("diff.interHunkContext", "4"),
            ("diff.algorithm", "patience"),
            ("diff.renames", "false"),
            ("diff.mnemonicPrefix", "true"),
            ("diff.submodule", "diff"),
            ("diff.suppressBlankEmpty", "true"),
            ("diff.orderFile", order_file_str),
        ] {
            g(&repo, &["config", key, value], None);
        }
        let repo_and_global_out = td.0.join("hostile-both.json");
        run_pin_in_child_env(
            &repo,
            &repo_and_global_out,
            &hostile_home,
            &hostile_global_cfg,
            None,
        );
        let both_json = fs::read_to_string(&repo_and_global_out).unwrap();
        assert_eq!(
            json_field(&both_json, "diff_sha256"),
            json_field(&default_json, "diff_sha256"),
            "pin_hostile.diff_sha256 must match pin_default.diff_sha256"
        );
        assert_eq!(
            json_field(&both_json, "patch_id"),
            json_field(&default_json, "patch_id"),
            "pin_hostile.patch_id must match pin_default.patch_id"
        );
        assert_eq!(
            json_file_sha256_block(&both_json),
            json_file_sha256_block(&default_json),
            "pin_hostile.file_sha256 must match pin_default.file_sha256"
        );
        assert_eq!(both_json, default_json);

        let commit_check_out = td.0.join("commit-check.json");
        run_pin_in_child_env(
            &repo,
            &commit_check_out,
            &hostile_home,
            &hostile_global_cfg,
            Some(&hostile_hooks),
        );
    }

    fn make_branch_with_edit(repo: &Path, path: &str, before: &str, after: &str) {
        init_repo(repo);
        if let Some(parent) = Path::new(path).parent() {
            fs::create_dir_all(repo.join(parent)).unwrap();
        }
        fs::write(repo.join(path), before).unwrap();
        g(repo, &["add", path], None);
        gc(repo, &["commit", "-m", "seed target"]);
        g(repo, &["switch", "-c", "feat"], None);
        fs::write(repo.join(path), after).unwrap();
        g(repo, &["add", path], None);
        gc(repo, &["commit", "-m", "edit target"]);
    }

    #[test]
    fn compute_pin_ignores_diff_ignore_submodules_config() {
        let td = TempDir::new("submod");
        init_repo(&td.0);
        let base = g(&td.0, &["rev-parse", "main"], None);
        let entry1 = format!("160000 commit {}\tsub\0", "1".repeat(40));
        let entry2 = format!("160000 commit {}\tsub\0", "2".repeat(40));
        let tree1 = g(&td.0, &["mktree", "-z"], Some(entry1.as_bytes()));
        let tree2 = g(&td.0, &["mktree", "-z"], Some(entry2.as_bytes()));
        let c1 = gc(&td.0, &["commit-tree", &tree1, "-p", &base, "-m", "sub1"]);
        let c2 = gc(&td.0, &["commit-tree", &tree2, "-p", &c1, "-m", "sub2"]);
        g(&td.0, &["update-ref", "refs/heads/main", &c1], None);
        g(&td.0, &["update-ref", "refs/heads/feat", &c2], None);

        let expected = compute_pin(&td.0, "main", "feat").unwrap();
        assert_ne!(expected.diff_sha256, EMPTY_DIFF_SHA256);
        assert_eq!(expected.file_count, 1);

        g(&td.0, &["config", "diff.ignoreSubmodules", "all"], None);
        let actual = compute_pin(&td.0, "main", "feat").unwrap();
        assert_eq!(actual, expected);
    }

    #[test]
    fn compute_pin_ignores_git_replace_refs() {
        let td = TempDir::new("replace");
        make_branch_with_edit(&td.0, "note.txt", "one\n", "two\n");
        let expected = compute_pin(&td.0, "main", "HEAD").unwrap();
        assert_ne!(expected.diff_sha256, EMPTY_DIFF_SHA256);

        let main_sha = g(&td.0, &["rev-parse", "main"], None);
        let head_sha = g(&td.0, &["rev-parse", "HEAD"], None);
        g(&td.0, &["replace", &head_sha, &main_sha], None);
        let actual = compute_pin(&td.0, "main", "HEAD").unwrap();
        assert_eq!(actual, expected);
    }

    #[test]
    fn compute_pin_ignores_user_attributes_file() {
        let td = TempDir::new("user-attrs");
        let repo = td.0.join("repo");
        fs::create_dir_all(&repo).unwrap();
        make_branch_with_edit(&repo, "notes.txt", "alpha\nbeta\n", "alpha\ngamma\n");

        let clean_home = td.0.join("clean-home");
        fs::create_dir_all(&clean_home).unwrap();
        let default_out = td.0.join("default.json");
        run_pin_in_child_env(
            &repo,
            &default_out,
            &clean_home,
            Path::new("/dev/null"),
            None,
        );
        let default_json = fs::read_to_string(&default_out).unwrap();

        let attr_home = td.0.join("attr-home");
        let attr_dir = attr_home.join(".config").join("git");
        fs::create_dir_all(&attr_dir).unwrap();
        fs::write(attr_dir.join("attributes"), "*.txt binary\n*.txt -diff\n").unwrap();
        let attr_out = td.0.join("attrs.json");
        run_pin_in_child_env(&repo, &attr_out, &attr_home, Path::new("/dev/null"), None);
        let attr_json = fs::read_to_string(&attr_out).unwrap();

        assert_eq!(
            json_field(&attr_json, "diff_sha256"),
            json_field(&default_json, "diff_sha256")
        );
        assert_eq!(attr_json, default_json);
    }

    #[test]
    fn compute_pin_from_subdirectory_matches_repo_root() {
        let td = TempDir::new("subdir");
        make_branch_with_edit(&td.0, "sub/keep.txt", "a\n", "b\n");
        let root_pin = compute_pin(&td.0, "main", "HEAD").unwrap();
        let sub_dir = td.0.join("sub");
        let sub_pin = compute_pin(&sub_dir, "main", "HEAD").unwrap();

        assert_eq!(sub_pin, root_pin);
        assert_ne!(sub_pin.file_sha256["sub/keep.txt"], EMPTY_DIFF_SHA256);

        let root_diff = diff_full_index(&td.0, &root_pin.base_sha, &root_pin.head_sha).unwrap();
        let sub_diff = diff_full_index(&sub_dir, &root_pin.base_sha, &root_pin.head_sha).unwrap();
        assert_eq!(sub_diff, root_diff);
    }

    #[test]
    fn public_oid_apis_reject_non_hex_and_option_injection() {
        let td = TempDir::new("oid-guard");
        make_branch_with_edit(&td.0, "item.txt", "old\n", "new\n");
        let base = rev_parse_commit(&td.0, "main").unwrap();
        let head = rev_parse_commit(&td.0, "HEAD").unwrap();
        let out_file = td.0.join("should-not-exist");
        let opt = format!("--output={}", out_file.display());
        let non_hex = "z".repeat(40);
        let huge = "a".repeat(100_000);

        assert!(diff_full_index(&td.0, &opt, &head).is_err());
        assert!(
            !out_file.exists(),
            "diff_full_index created injected output"
        );
        assert!(diff_full_index(&td.0, &base, &opt).is_err());
        assert!(
            !out_file.exists(),
            "diff_full_index created injected output"
        );

        for bad in [
            "",
            "main",
            "HEAD",
            &base[..12],
            non_hex.as_str(),
            huge.as_str(),
        ] {
            assert!(diff_full_index(&td.0, bad, &head).is_err(), "diff {bad:?}");
            assert!(diff_full_index(&td.0, &base, bad).is_err(), "diff {bad:?}");
            assert!(merge_base(&td.0, bad, &head).is_err(), "mb {bad:?}");
            assert!(merge_base(&td.0, &base, bad).is_err(), "mb {bad:?}");
        }
        for bad_ref in ["", "   ", "-flag", " -flag", "--output=/tmp/x"] {
            assert!(rev_parse_commit(&td.0, bad_ref).is_err(), "ref {bad_ref:?}");
        }
        let upper_base = base.to_ascii_uppercase();
        let upper_head = head.to_ascii_uppercase();
        assert_eq!(merge_base(&td.0, &upper_base, &upper_head).unwrap(), base);
        assert!(!diff_full_index(&td.0, &upper_base, &upper_head)
            .unwrap()
            .is_empty());
    }

    #[test]
    fn patch_id_stable_rejects_non_empty_unparseable_diff() {
        let td = TempDir::new("bad-patch-id");
        init_repo(&td.0);
        assert!(patch_id_stable(&td.0, b"").unwrap().is_empty());
        let err = patch_id_stable(&td.0, b"not a valid diff payload\n").unwrap_err();
        assert!(err.contains("no id"), "unexpected error: {err}");
    }

    #[test]
    fn compute_pin_refuses_git_info_attributes() {
        let td = TempDir::new("info-attrs");
        make_branch_with_edit(&td.0, "sub/file.txt", "before\n", "after\n");
        let base = rev_parse_commit(&td.0, "main").unwrap();
        let head = rev_parse_commit(&td.0, "HEAD").unwrap();
        let info_dir = td.0.join(".git").join("info");
        fs::create_dir_all(&info_dir).unwrap();
        let attrs = info_dir.join("attributes");
        fs::write(&attrs, "*.txt binary\n").unwrap();

        let err = compute_pin(&td.0, "main", "HEAD").unwrap_err();
        assert!(err.contains(".git/info/attributes"), "got: {err}");
        let sub_err = compute_pin(&td.0.join("sub"), "main", "HEAD").unwrap_err();
        assert!(sub_err.contains(".git/info/attributes"), "got: {sub_err}");
        let diff_err = diff_full_index(&td.0, &base, &head).unwrap_err();
        assert!(diff_err.contains(".git/info/attributes"), "got: {diff_err}");

        #[cfg(unix)]
        {
            fs::remove_file(&attrs).unwrap();
            std::os::unix::fs::symlink(td.0.join("missing-target"), &attrs).unwrap();
            let sym_err = compute_pin(&td.0, "main", "HEAD").unwrap_err();
            assert!(sym_err.contains(".git/info/attributes"), "got: {sym_err}");
        }
    }

    #[test]
    fn compute_pin_supports_bare_repo_and_strict_git_dir_parsing() {
        let td = TempDir::new("bare-repo");
        let src = td.0.join("src");
        let bare = td.0.join("repo.git");
        fs::create_dir_all(&src).unwrap();
        make_branch_with_edit(&src, "sub/file.txt", "before\n", "after\n");
        let src_pin = compute_pin(&src, "main", "feat").unwrap();

        let status = Command::new("git")
            .args([
                "clone",
                "--bare",
                src.to_str().unwrap(),
                bare.to_str().unwrap(),
            ])
            .status()
            .unwrap();
        assert!(status.success());

        let bare_pin = compute_pin(&bare, "main", "feat").unwrap();
        assert_eq!(bare_pin, src_pin);

        assert_eq!(strip_git_line_ending("/tmp/repo\n\n"), "/tmp/repo\n");
        assert!(parse_git_dir_pair(".git\n.git\n").is_ok());
        assert!(parse_git_dir_pair(".git\n/tmp/bad\nline\n").is_err());
        assert!(parse_git_dir_pair(".git\n\n").is_err());
    }

    #[test]
    fn compute_pin_ignores_loose_worktree_gitattributes() {
        let td = TempDir::new("loose-attrs");
        let before = "def outer_header():\n    pass\n\nfn alpha() {\n    let a = 1;\n    let b = 2;\n    let c = 3;\n    let x = 1;\n}\n";
        let after = "def outer_header():\n    pass\n\nfn alpha() {\n    let a = 1;\n    let b = 2;\n    let c = 3;\n    let x = 2;\n}\n";
        make_branch_with_edit(&td.0, "src/sample.rs", before, after);
        let clean_pin = compute_pin(&td.0, "main", "HEAD").unwrap();
        let clean_diff = diff_full_index(&td.0, &clean_pin.base_sha, &clean_pin.head_sha).unwrap();
        assert_eq!(clean_pin.additions, 1);
        assert_eq!(clean_pin.deletions, 1);

        let attrs_path = td.0.join(".gitattributes");
        fs::write(&attrs_path, "*.rs binary\n").unwrap();
        let bin_pin = compute_pin(&td.0, "main", "HEAD").unwrap();
        let bin_diff = diff_full_index(&td.0, &clean_pin.base_sha, &clean_pin.head_sha).unwrap();
        assert_eq!(bin_pin, clean_pin);
        assert_eq!(bin_pin.additions, 1);
        assert_eq!(bin_pin.deletions, 1);
        assert_eq!(bin_diff, clean_diff);

        fs::write(&attrs_path, "*.rs diff=python\n").unwrap();
        let drv_pin = compute_pin(&td.0, "main", "HEAD").unwrap();
        let drv_diff = diff_full_index(&td.0, &clean_pin.base_sha, &clean_pin.head_sha).unwrap();
        assert_eq!(drv_pin, clean_pin);
        assert_eq!(drv_pin.additions, 1);
        assert_eq!(drv_pin.deletions, 1);
        assert_eq!(drv_diff, clean_diff);

        assert!(check_git_version_at_least("git version 2.40.9\n", (2, 41)).is_err());
        assert!(
            check_git_version_at_least("git version 2.39.5 (Apple Git-154)\n", (2, 41)).is_err()
        );
        assert!(check_git_version_at_least("garbage\n", (2, 41)).is_err());
        assert!(check_git_version_at_least("git version 2.41.0\n", (2, 41)).is_ok());
        assert!(check_git_version_at_least("git version 2.41.0.windows.1\n", (2, 41)).is_ok());
        assert!(check_git_version_at_least("git version 2.98.0\n", (2, 41)).is_ok());
        assert!(check_git_version_at_least("git version 3.0.0\n", (2, 41)).is_ok());
    }
}
