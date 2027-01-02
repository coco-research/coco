//! Read-only git diff pinning core: SHA-256, safe git helpers, and validation.
#![forbid(unsafe_code)]

use std::collections::BTreeMap;
use std::ffi::OsString;
use std::path::Path;
use std::process::Command;

/// Lowercase SHA-256 hex digest of an empty byte slice.
pub const EMPTY_DIFF_SHA256: &str =
    "e3b0c44298fc1c149afbf4c8996fb92427ae41e4649b934ca495991b7852b855";

/// Environment variable names forwarded into sanitized git subprocesses.
pub const SAFE_ENV_KEYS: [&str; 5] = ["PATH", "HOME", "TMPDIR", "LANG", "LC_ALL"];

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

impl ReviewPin {
    /// Serialize this pin to deterministic, pretty-printed JSON with trailing newline.
    pub fn to_json(&self) -> String {
        String::new()
    }
}

/// Compute the lowercase FIPS 180-4 SHA-256 hex digest of `data`.
pub fn sha256_hex(_data: &[u8]) -> String {
    String::new()
}

/// Build the sanitized environment passed to git subprocesses.
pub fn git_env() -> Vec<(&'static str, OsString)> {
    Vec::new()
}

/// Build a read-only, sanitized `git` command targeting `repo`.
pub fn git_command(_repo: &Path, _args: &[&str]) -> Command {
    Command::new("git")
}

/// Execute a read-only, sanitized `git` command and return its raw stdout bytes.
pub fn run_git(_repo: &Path, _args: &[&str], _input: Option<&[u8]>) -> Result<Vec<u8>, String> {
    Err("not implemented".to_owned())
}

/// Resolve `git_ref` to a lowercase 40- or 64-character commit SHA.
pub fn rev_parse_commit(_repo: &Path, _git_ref: &str) -> Result<String, String> {
    Err("not implemented".to_owned())
}

/// Compute the lowercase merge-base commit SHA of `base_sha` and `head_sha`.
pub fn merge_base(_repo: &Path, _base_sha: &str, _head_sha: &str) -> Result<String, String> {
    Err("not implemented".to_owned())
}

/// Return raw `git diff --full-index` bytes for `base_sha...head_sha`.
pub fn diff_full_index(_repo: &Path, _base_sha: &str, _head_sha: &str) -> Result<Vec<u8>, String> {
    Err("not implemented".to_owned())
}

/// Compute lowercase `git patch-id --stable` for `diff_bytes`, or empty if empty.
pub fn patch_id_stable(_repo: &Path, _diff_bytes: &[u8]) -> Result<String, String> {
    Err("not implemented".to_owned())
}

/// Validate all schema and endpoint invariants on a `ReviewPin`.
pub fn validate_pin(_pin: &ReviewPin) -> Result<(), String> {
    Err("not implemented".to_owned())
}

/// Parse and strictly validate a `ReviewPin` from JSON text.
pub fn parse_pin_json(_raw: &str) -> Result<ReviewPin, String> {
    Err("not implemented".to_owned())
}

/// Compute a `ReviewPin` for `base_ref...head_ref` inside `repo`.
pub fn compute_pin(_repo: &Path, _base_ref: &str, _head_ref: &str) -> Result<ReviewPin, String> {
    Err("not implemented".to_owned())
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
        fn path(&self) -> &Path {
            &self.0
        }
    }
    impl Drop for TempDir {
        fn drop(&mut self) {
            let _ = fs::remove_dir_all(&self.0);
        }
    }

    fn git_ok(repo: &Path, args: &[&str], input: Option<&[u8]>) -> String {
        let mut cmd = Command::new("git");
        cmd.env_clear()
            .envs(git_env())
            .env("GIT_AUTHOR_NAME", "Test User")
            .env("GIT_AUTHOR_EMAIL", "test@example.com")
            .env("GIT_COMMITTER_NAME", "Test User")
            .env("GIT_COMMITTER_EMAIL", "test@example.com")
            .arg("-C")
            .arg(repo)
            .args(args);
        if input.is_some() {
            cmd.stdin(std::process::Stdio::piped());
        }
        cmd.stdout(std::process::Stdio::piped())
            .stderr(std::process::Stdio::piped());
        let mut child = cmd.spawn().unwrap();
        if let Some(bytes) = input {
            use std::io::Write;
            child.stdin.take().unwrap().write_all(bytes).unwrap();
        }
        let out = child.wait_with_output().unwrap();
        let err = String::from_utf8_lossy(&out.stderr);
        assert!(out.status.success(), "git {args:?}: {err}");
        String::from_utf8(out.stdout).unwrap().trim().to_owned()
    }

    fn init_repo(repo: &Path) {
        git_ok(repo, &["init", "-b", "main"], None);
        fs::write(repo.join("app.py"), "line1\nline2\nline3\n").unwrap();
        git_ok(repo, &["add", "app.py"], None);
        git_ok(repo, &["commit", "-m", "initial"], None);
    }

    fn sample_pin() -> ReviewPin {
        let mut file_sha256 = BTreeMap::new();
        file_sha256.insert("app.py".to_owned(), "c".repeat(64));
        ReviewPin {
            base_ref: "main".to_owned(),
            base_sha: "1".repeat(40),
            merge_base_sha: "1".repeat(40),
            head_sha: "2".repeat(40),
            diff_sha256: "a".repeat(64),
            patch_id: "b".repeat(40),
            file_count: 1,
            additions: 2,
            deletions: 1,
            files: vec!["app.py".to_owned()],
            file_sha256,
        }
    }

    #[test]
    fn sha256_matches_nist_vectors() {
        assert_eq!(sha256_hex(b""), EMPTY_DIFF_SHA256);
        assert_eq!(
            sha256_hex(b"abc"),
            "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad"
        );
        assert_eq!(
            sha256_hex(b"abcdbcdecdefdefgefghfghighijhijkijkljklmklmnlmnomnopnopq"),
            "248d6a61d20638b8e5c026930c3e6039a33ce45964ff2167f6ecedd419db06c1"
        );
        assert_eq!(
            sha256_hex(b"abcdefghbcdefghicdefghijdefghijkefghijklfghijklmghijklmnhijklmnoijklmnopjklmnopqklmnopqrlmnopqrsmnopqrstnopqrstu"),
            "cf5b16a778af8380036ce59e7b0492370b249b11e8f07a51afac45037afee9d1"
        );
    }

    #[test]
    fn git_command_guards_and_sanitized_env() {
        let env = git_env();
        let mut ok_env = true;
        let allowed = [
            "PATH",
            "HOME",
            "TMPDIR",
            "LANG",
            "LC_ALL",
            "GIT_TERMINAL_PROMPT",
            "GIT_NO_LAZY_FETCH",
            "GIT_CONFIG_NOSYSTEM",
        ];
        ok_env &= env.iter().all(|(k, _)| allowed.contains(k));
        for (k, v) in [
            ("GIT_TERMINAL_PROMPT", "0"),
            ("GIT_NO_LAZY_FETCH", "1"),
            ("GIT_CONFIG_NOSYSTEM", "1"),
        ] {
            ok_env &= env.iter().any(|(ek, ev)| *ek == k && ev == v);
        }
        assert!(ok_env, "unexpected git env: {env:?}");
        let cmd = git_command(Path::new("/tmp/r"), &["diff"]);
        let args: Vec<String> = cmd
            .get_args()
            .map(|a| a.to_string_lossy().into_owned())
            .collect();
        for flag in [
            "--no-optional-locks",
            "--literal-pathspecs",
            "core.quotepath=false",
            "diff.external=",
            "diff.textconv=",
            "fetch.negotiationAlgorithm=noop",
            "extensions.partialClone=",
        ] {
            assert!(args.iter().any(|a| a == flag), "missing {flag} in {args:?}");
        }
    }

    #[test]
    fn validate_pin_and_parse_json_fail_closed() {
        let ok = sample_pin();
        assert!(validate_pin(&ok).is_ok());
        let json = ok.to_json();
        assert_eq!(parse_pin_json(&json).unwrap(), ok);
        assert_eq!(parse_pin_json(&json).unwrap().to_json(), json);

        let bad = |mutate: fn(&mut ReviewPin)| {
            let mut p = ok.clone();
            mutate(&mut p);
            assert!(validate_pin(&p).is_err(), "expected err for {p:?}");
        };
        bad(|p| p.base_sha = "1234".into());
        bad(|p| p.head_sha = "A".repeat(40));
        bad(|p| p.diff_sha256 = "A".repeat(64));
        bad(|p| p.patch_id = "xyz".into());
        bad(|p| p.file_count = 2);
        bad(|p| {
            p.files = vec!["".into()];
            p.file_sha256 = BTreeMap::from([("".into(), "c".repeat(64))]);
        });
        bad(|p| {
            p.files = vec!["a\0b".into()];
            p.file_sha256 = BTreeMap::from([("a\0b".into(), "c".repeat(64))]);
        });
        bad(|p| {
            p.files = vec!["a\nb".into()];
            p.file_sha256 = BTreeMap::from([("a\nb".into(), "c".repeat(64))]);
        });
        bad(|p| {
            p.files = vec!["app.py".into(), "app.py".into()];
            p.file_count = 2;
        });
        bad(|p| p.file_sha256 = BTreeMap::from([("other.py".into(), "c".repeat(64))]));
        bad(|p| p.base_ref = "-flag".into());
        bad(|p| p.merge_base_sha = p.head_sha.clone());
        bad(|p| p.base_sha = p.head_sha.clone());
        bad(|p| p.diff_sha256 = EMPTY_DIFF_SHA256.into());
        bad(|p| {
            p.files.clear();
            p.file_count = 0;
            p.file_sha256.clear();
        });

        let c64 = "c".repeat(64);
        let dup_top = format!(
            "{}, \"base_ref\": \"main\"}}",
            json.trim_end().trim_end_matches('}')
        );
        let dup_nested = json.replace(
            &format!("\"app.py\": \"{c64}\""),
            &format!("\"app.py\": \"{c64}\", \"app.py\": \"{c64}\""),
        );
        let bad_json = [
            "{broken".to_owned(),
            "[]".to_owned(),
            "\"str\"".to_owned(),
            "123".to_owned(),
            "null".to_owned(),
            dup_top,
            dup_nested,
            json.replace("\"additions\": 2", "\"additions\": -1"),
            json.replace("\"file_count\": 1", "\"file_count\": true"),
            json.replace("\"file_count\": 1,", ""),
            json.replace("\"app.py\"", "\"bad\\ud800.py\""),
            json.replace(&"b".repeat(40), &"B".repeat(40)),
        ];
        for raw in &bad_json {
            assert!(parse_pin_json(raw).is_err(), "expected err for {raw}");
        }
        let no_pid = json.replace(&format!("  \"patch_id\": \"{}\",\n", "b".repeat(40)), "");
        assert_eq!(parse_pin_json(&no_pid).unwrap().patch_id, "");
    }

    #[test]
    fn compute_pin_normal_rename_binary_spaces_utf8() {
        let td = TempDir::new("main");
        init_repo(td.path());
        let old_p = "dir with spaces/old name.txt";
        let new_p = "dir with spaces/new name.txt";
        let utf8_p = "caf\u{00e9}.txt";
        let edge_p = " lead.txt ";
        fs::create_dir_all(td.path().join("dir with spaces")).unwrap();
        fs::write(td.path().join(old_p), "a\nb\nc\n").unwrap();
        fs::write(td.path().join(edge_p), "one\n").unwrap();
        git_ok(td.path(), &["add", old_p, edge_p], None);
        git_ok(td.path(), &["commit", "-m", "add spaced"], None);

        git_ok(td.path(), &["switch", "-c", "feat"], None);
        git_ok(td.path(), &["mv", old_p, new_p], None);
        fs::write(td.path().join(new_p), "a\nb\nd\n").unwrap();
        fs::write(td.path().join(edge_p), "one\ntwo\n").unwrap();
        fs::write(td.path().join(utf8_p), "bonjour\n").unwrap();
        fs::write(td.path().join("blob.bin"), [0u8, 1, 2, 255, 0]).unwrap();
        git_ok(td.path(), &["add", "-A"], None);
        git_ok(td.path(), &["commit", "-m", "mixed changes"], None);

        let pin = compute_pin(td.path(), "main", "HEAD").unwrap();
        validate_pin(&pin).unwrap();
        assert_eq!(pin.base_sha.len(), 40);
        assert_eq!(pin.merge_base_sha, pin.base_sha);
        assert_eq!(pin.head_sha.len(), 40);
        assert_eq!(pin.patch_id.len(), 40);
        assert_eq!(pin.diff_sha256.len(), 64);
        assert_eq!(pin.additions, 3);
        assert_eq!(pin.deletions, 1);
        for p in [old_p, new_p, edge_p, utf8_p, "blob.bin"] {
            assert!(pin.files.iter().any(|f| f == p), "missing {p}");
            assert_ne!(pin.file_sha256[p], EMPTY_DIFF_SHA256);
        }
        assert!(pin.files.iter().all(|f| !f.contains("=>")));
        assert_eq!(pin.file_count, pin.files.len());
        assert_eq!(pin, compute_pin(td.path(), "main", "HEAD").unwrap());
        let json = pin.to_json();
        assert_eq!(parse_pin_json(&json).unwrap(), pin);
        assert_eq!(parse_pin_json(&json).unwrap().to_json(), json);
    }

    #[test]
    fn compute_pin_empty_range_and_error_cases() {
        let td = TempDir::new("err");
        init_repo(td.path());
        let empty = compute_pin(td.path(), "main", "HEAD").unwrap();
        validate_pin(&empty).unwrap();
        assert_eq!(empty.diff_sha256, EMPTY_DIFF_SHA256);
        assert_eq!(empty.patch_id, "");
        assert_eq!(empty.file_count, 0);
        assert_eq!(empty.additions, 0);
        assert_eq!(empty.deletions, 0);
        assert!(empty.files.is_empty() && empty.file_sha256.is_empty());
        assert_eq!(patch_id_stable(td.path(), b"").unwrap(), "");

        assert!(compute_pin(td.path(), "missing", "HEAD").is_err());
        assert!(compute_pin(td.path(), "-flag", "HEAD").is_err());
        assert!(compute_pin(td.path(), "", "HEAD").is_err());
        let plain = TempDir::new("nogit");
        assert!(compute_pin(plain.path(), "main", "HEAD").is_err());
        assert!(compute_pin(&plain.path().join("nope"), "main", "HEAD").is_err());

        #[cfg(unix)]
        {
            let blob = git_ok(td.path(), &["hash-object", "-w", "--stdin"], Some(b"raw\n"));
            let entry = [format!("100644 blob {blob}\tbad").as_bytes(), b"\xffname\0"].concat();
            let tree = git_ok(td.path(), &["mktree", "-z"], Some(&entry));
            let base = git_ok(td.path(), &["rev-parse", "main"], None);
            let bad_c = git_ok(
                td.path(),
                &["commit-tree", &tree, "-p", &base, "-m", "bad"],
                None,
            );
            let err = compute_pin(td.path(), "main", &bad_c).unwrap_err();
            assert!(err.contains("non-UTF-8"), "unexpected err: {err}");
        }
    }
}
