//! Secure `0700` scratch workspace and `O_NOFOLLOW` skill tree copier.
//!
//! # Threat model
//!
//! - **Protects against:** other non-root users on the same machine, and symlinks or special
//!   files (FIFOs, devices, sockets) planted inside the source skill directory.
//! - **Does not protect against:** another process running as the same user that races to swap
//!   directories during copy, verification, or cleanup (a same-user process already holds the
//!   user's full privileges).
//! - **Ownership and POSIX mode are checked; extended ACLs are not:** only the owner or root can
//!   add an ACL, so a grant to another user is the owner's own decision and is trusted like the
//!   owner's own programs. Do not run this on paths where such grants exist.
//! - **File mode on copy:** copied files are written with mode `0600` (execute bits are not
//!   preserved or included in the integrity hash).
//!
//! Before allocating a scratch directory, the resolved temporary base directory and all of its
//! ancestors up to `/` are verified to be non-symlink directories that are either private
//! (`mode & 0o022 == 0`) or root-owned with the sticky bit set (`uid == 0 && mode & 0o1000 != 0`),
//! preventing non-root users from renaming or replacing the `0700` scratch directory inside it.
//! Likewise, the source skill root's ancestor chain is checked the same way, and the source skill
//! root and every visited subdirectory inside it must be non-group/world-writable
//! (`mode & 0o022 == 0`), closing cross-user intermediate-directory replacement without `openat`.
#![forbid(unsafe_code)]

use std::fmt::Write as _;
use std::fs::{self, File, OpenOptions};
use std::io::{ErrorKind, Read, Write};
use std::path::{Path, PathBuf};

use crate::run_budget::sha256_hex;

/// Maximum permitted size in bytes for any single file inside a copied skill tree.
pub const MAX_SKILL_FILE_BYTES: usize = 1_048_576;
/// Maximum permitted combined size in bytes across all files in a skill tree.
pub const MAX_SKILL_TOTAL_BYTES: usize = 8 * 1024 * 1024;
/// Maximum permitted directory/file entries inside a skill tree.
pub const MAX_SKILL_ENTRIES: usize = 256;
/// Maximum permitted subdirectory nesting depth inside a skill tree.
pub const MAX_SKILL_DEPTH: usize = 32;

const RANDOM_BYTES_LEN: usize = 16;
const TEMP_DIR_ATTEMPTS: usize = 32;
const MAX_SKILL_NAME_LEN: usize = 128;

// Platform (O_NOFOLLOW, O_NONBLOCK) verified against macOS SDK and libc 0.2.192.
#[cfg(unix)]
pub(super) fn unix_nofollow_nonblock() -> Result<(i32, i32), String> {
    if cfg!(any(
        target_os = "macos",
        target_os = "ios",
        target_os = "freebsd",
        target_os = "openbsd",
        target_os = "netbsd"
    )) {
        Ok((0x0100, 0x0004))
    } else if cfg!(all(
        target_os = "linux",
        any(
            target_arch = "x86_64",
            target_arch = "x86",
            target_arch = "riscv64"
        )
    )) {
        Ok((0x20000, 0x0800))
    } else if cfg!(all(
        target_os = "linux",
        any(target_arch = "aarch64", target_arch = "arm")
    )) {
        Ok((0x8000, 0x0800))
    } else {
        Err("unsupported Unix platform: O_NOFOLLOW/O_NONBLOCK are not defined".to_owned())
    }
}

/// Pre-run integrity hashes for the source and copied skill trees.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct IntegrityPin {
    /// Deterministic SHA-256 hash of the source skill tree before execution.
    pub source_before: String,
    /// Deterministic SHA-256 hash of the scratch skill tree before execution.
    pub scratch_before: String,
}

impl IntegrityPin {
    /// Re-hash both trees and return `(source_after, scratch_after)` if unchanged.
    pub fn verify_after(&self, source: &Path, scratch: &Path) -> Result<(String, String), String> {
        let source_after = verify_pin(source, &self.source_before, "source")?;
        let scratch_after = verify_pin(scratch, &self.scratch_before, "scratch")?;
        Ok((source_after, scratch_after))
    }
}

fn verify_pin(dir: &Path, before: &str, label: &str) -> Result<String, String> {
    let after = walk_skill_tree(dir, None)?;
    if after != before {
        return Err(format!("{label} tree changed ({before} -> {after})"));
    }
    Ok(after)
}

/// Owner-only (`0700`) temporary workspace holding an isolated skill copy.
///
/// All path fields are private so callers cannot redirect `Drop` cleanup.
#[derive(Debug)]
pub struct ScratchWorkspace {
    root: PathBuf,
    tmp_dir: PathBuf,
    config_dir: PathBuf,
    skill_dir: PathBuf,
    canonical_root: PathBuf,
    canonical_skill_dir: PathBuf,
    integrity: IntegrityPin,
}

impl ScratchWorkspace {
    /// Allocate a random `0700` scratch directory and copy `source_skill_dir` safely.
    pub fn create(source_skill_dir: &Path, skill_name: &str) -> Result<Self, String> {
        Self::create_in(None, source_skill_dir, skill_name)
    }

    fn create_in(
        temp_base: Option<&Path>,
        source_skill_dir: &Path,
        skill_name: &str,
    ) -> Result<Self, String> {
        validate_skill_name(skill_name)?;
        let mut root_guard = match temp_base {
            Some(base) => create_private_temp_root_in(base, "coco-trigger-eval")?,
            None => create_private_temp_root("coco-trigger-eval")?,
        };
        let root = root_guard.0.clone().unwrap_or_default();
        let (tmp_dir, config_dir) = (root.join("tmp"), root.join("config"));
        let claude_dir = root.join(".claude");
        let skills_root = claude_dir.join("skills");
        let skill_dir = skills_root.join(skill_name);
        for dir in [&tmp_dir, &config_dir, &claude_dir, &skills_root, &skill_dir] {
            create_private_dir(dir)?;
        }

        let canonical_root = canon(&root)?;
        let canonical_skill_dir = canon(&skill_dir)?;
        if !canonical_skill_dir.starts_with(&canonical_root) {
            return Err("scratch skill directory escapes scratch root".to_owned());
        }

        let source_before = walk_skill_tree(source_skill_dir, Some(&skill_dir))?;
        let scratch_before = verify_pin(&skill_dir, &source_before, "copied skill")?;
        let root = root_guard.0.take().unwrap_or_default();
        Ok(Self {
            root,
            tmp_dir,
            config_dir,
            skill_dir,
            canonical_root,
            canonical_skill_dir,
            integrity: IntegrityPin {
                source_before,
                scratch_before,
            },
        })
    }

    /// Root directory used as isolated `HOME` and working directory.
    pub fn root(&self) -> &Path {
        &self.root
    }

    /// Private temporary directory exported via `TMPDIR`.
    pub fn tmp_dir(&self) -> &Path {
        &self.tmp_dir
    }

    /// Private config directory exported via `XDG_CONFIG_HOME` and `CLAUDE_CONFIG_DIR`.
    pub fn config_dir(&self) -> &Path {
        &self.config_dir
    }

    /// Destination directory containing the copied skill tree.
    pub fn skill_dir(&self) -> &Path {
        &self.skill_dir
    }

    /// Integrity hashes recorded immediately after copying the skill tree.
    pub fn integrity(&self) -> &IntegrityPin {
        &self.integrity
    }

    /// Verify scratch directories are not symlinks and still match both pinned hashes.
    pub fn verify_after(&self, source_dir: &Path) -> Result<(String, String), String> {
        self.verify_workspace_location()?;
        self.integrity.verify_after(source_dir, &self.skill_dir)
    }

    fn verify_workspace_location(&self) -> Result<(), String> {
        let euid = effective_uid()?;
        let claude_dir = self.root.join(".claude");
        let skills_root = claude_dir.join("skills");
        for path in [
            &self.root,
            &self.tmp_dir,
            &self.config_dir,
            &claude_dir,
            &skills_root,
            &self.skill_dir,
        ] {
            let meta = stat_nofollow(path, "scratch path")?;
            if meta.file_type().is_symlink() || !meta.is_dir() {
                return Err(format!(
                    "scratch path is a symlink or non-dir: {}",
                    path.display()
                ));
            }
            #[cfg(unix)]
            {
                use std::os::unix::fs::MetadataExt;
                check_trusted_owner(meta.uid(), euid, path, "scratch dir")?;
                let mode = meta.mode() & 0o777;
                if mode != 0o700 {
                    return Err(format!(
                        "scratch dir {} permissions changed to {mode:04o}",
                        path.display()
                    ));
                }
            }
        }
        let _ = euid;
        let canonical_root = canon(&self.root)?;
        let canonical_skill = canon(&self.skill_dir)?;
        if canonical_root != self.canonical_root
            || canonical_skill != self.canonical_skill_dir
            || !canonical_skill.starts_with(&self.canonical_root)
        {
            return Err("scratch skill directory location changed".to_owned());
        }
        Ok(())
    }
}

fn cleanup_created_dir(path: &Path) {
    let meta = match fs::symlink_metadata(path) {
        Ok(meta) => meta,
        Err(err) if err.kind() == ErrorKind::NotFound => return,
        Err(err) => {
            let _ = writeln!(
                std::io::stderr(),
                "warning: cannot stat scratch dir {}: {err}",
                path.display()
            );
            return;
        }
    };
    if meta.file_type().is_symlink() || !meta.is_dir() {
        let _ = writeln!(
            std::io::stderr(),
            "warning: refusing to remove non-directory or symlink scratch path {}",
            path.display()
        );
        return;
    }
    if let Err(err) = fs::remove_dir_all(path) {
        let _ = writeln!(
            std::io::stderr(),
            "warning: failed to remove scratch dir {}: {err}",
            path.display()
        );
    }
}

impl Drop for ScratchWorkspace {
    fn drop(&mut self) {
        cleanup_created_dir(&self.root);
    }
}

#[derive(Debug)]
pub(super) struct TempDirGuard(pub(super) Option<PathBuf>);

impl Drop for TempDirGuard {
    fn drop(&mut self) {
        if let Some(path) = self.0.take() {
            cleanup_created_dir(&path);
        }
    }
}

fn read_random_hex_16() -> Result<String, String> {
    #[cfg(unix)]
    {
        let mut bytes = [0u8; RANDOM_BYTES_LEN];
        File::open("/dev/urandom")
            .and_then(|mut file| file.read_exact(&mut bytes))
            .map_err(|err| format!("failed to read /dev/urandom: {err}"))?;
        let mut hex = String::with_capacity(RANDOM_BYTES_LEN * 2);
        for byte in bytes {
            let _ = write!(hex, "{byte:02x}");
        }
        Ok(hex)
    }
    #[cfg(not(unix))]
    Err("secure OS randomness requires Unix /dev/urandom".to_owned())
}

pub(super) fn create_private_temp_root(prefix: &str) -> Result<TempDirGuard, String> {
    create_private_temp_root_in(&std::env::temp_dir(), prefix)
}

fn create_private_temp_root_in(temp_base: &Path, prefix: &str) -> Result<TempDirGuard, String> {
    #[cfg(unix)]
    let _ = unix_nofollow_nonblock()?;
    let mut symlink_budget = 40usize;
    let checked = check_original_path_components(temp_base, "temp dir", &mut symlink_budget)?;
    let base = canon(&checked)?;

    for _ in 0..TEMP_DIR_ATTEMPTS {
        let candidate = base.join(format!("{prefix}-{}", read_random_hex_16()?));
        match make_dir_0700(&candidate) {
            Ok(()) => {
                if let Err(err) = fchmod_dir_0700(&candidate) {
                    let _ = fs::remove_dir(&candidate);
                    return Err(err);
                }
                return Ok(TempDirGuard(Some(candidate)));
            }
            Err(err) if err.kind() == ErrorKind::AlreadyExists => continue,
            Err(err) => return Err(format!("failed to create scratch dir: {err}")),
        }
    }
    Err("failed to allocate unique scratch directory".to_owned())
}

fn canon(path: &Path) -> Result<PathBuf, String> {
    fs::canonicalize(path).map_err(|err| format!("cannot canonicalize {}: {err}", path.display()))
}

fn stat_nofollow(path: &Path, label: &str) -> Result<fs::Metadata, String> {
    fs::symlink_metadata(path)
        .map_err(|err| format!("cannot inspect {label} {}: {err}", path.display()))
}

fn effective_uid() -> Result<u32, String> {
    #[cfg(unix)]
    {
        use std::os::fd::OwnedFd;
        use std::os::unix::fs::MetadataExt;
        use std::os::unix::net::UnixStream;
        let (sock, _peer) =
            UnixStream::pair().map_err(|err| format!("cannot determine effective uid: {err}"))?;
        let meta = File::from(OwnedFd::from(sock))
            .metadata()
            .map_err(|err| format!("cannot inspect effective uid: {err}"))?;
        Ok(meta.uid())
    }
    #[cfg(not(unix))]
    Ok(0)
}

#[cfg(unix)]
fn open_dir_nofollow(path: &Path) -> Result<(File, fs::Metadata), String> {
    use std::os::unix::fs::OpenOptionsExt;
    let (nofollow, nonblock) = unix_nofollow_nonblock()?;
    let dir_file = OpenOptions::new()
        .read(true)
        .custom_flags(nofollow | nonblock)
        .open(path)
        .map_err(|err| format!("nofollow dir open failed for {}: {err}", path.display()))?;
    let meta = dir_file
        .metadata()
        .map_err(|err| format!("fstat failed for {}: {err}", path.display()))?;
    if !meta.is_dir() {
        return Err(format!("not a directory: {}", path.display()));
    }
    Ok((dir_file, meta))
}

#[cfg(unix)]
fn check_trusted_owner(uid: u32, euid: u32, path: &Path, label: &str) -> Result<(), String> {
    if uid != 0 && uid != euid {
        return Err(format!(
            "refusing untrusted owner (uid {uid}) on {label}: {}",
            path.display()
        ));
    }
    Ok(())
}

fn verify_non_replaceable_dir_meta(
    meta: &fs::Metadata,
    path: &Path,
    euid: u32,
    label: &str,
    allow_sticky: bool,
) -> Result<(), String> {
    if meta.file_type().is_symlink() || !meta.is_dir() {
        return Err(format!("{label} is not a directory: {}", path.display()));
    }
    #[cfg(unix)]
    {
        use std::os::unix::fs::MetadataExt;
        // Checks owner and POSIX mode only; extended ACLs require owner/root to add and are
        // trusted like the owner's own programs (see module threat model).
        check_trusted_owner(meta.uid(), euid, path, label)?;
        let mode = meta.mode();
        let sticky_ok = allow_sticky && (mode & 0o1000) != 0 && meta.uid() == 0;
        if (mode & 0o022) != 0 && !sticky_ok {
            return Err(format!(
                "refusing unsafe group/world-writable {label}: {} (remove group/other write permissions, e.g. chmod go-w on this directory)",
                path.display()
            ));
        }
    }
    let _ = (euid, allow_sticky);
    Ok(())
}

fn check_original_path_components(
    path: &Path,
    label: &str,
    remaining: &mut usize,
) -> Result<PathBuf, String> {
    let euid = effective_uid()?;
    let abs = if path.is_absolute() {
        path.to_path_buf()
    } else {
        std::env::current_dir()
            .map_err(|err| format!("cannot read cwd: {err}"))?
            .join(path)
    };
    let mut cur = PathBuf::new();
    for comp in abs.components() {
        match comp {
            std::path::Component::CurDir => continue,
            std::path::Component::ParentDir => {
                cur.pop();
                continue;
            }
            _ => cur.push(comp),
        }
        let meta = stat_nofollow(&cur, label)?;
        if meta.file_type().is_symlink() {
            if *remaining == 0 {
                return Err(format!("too many symlinks resolving {label}"));
            }
            *remaining -= 1;
            #[cfg(unix)]
            {
                use std::os::unix::fs::MetadataExt;
                check_trusted_owner(meta.uid(), euid, &cur, label)?;
            }
            let target = fs::read_link(&cur)
                .map_err(|err| format!("cannot read symlink {}: {err}", cur.display()))?;
            let next = if target.is_absolute() {
                target
            } else {
                cur.parent().unwrap_or(Path::new("/")).join(target)
            };
            cur = check_original_path_components(&next, label, remaining)?;
        } else {
            verify_non_replaceable_dir_meta(&meta, &cur, euid, label, true)?;
        }
    }
    Ok(cur)
}

fn verify_dir_not_shared_writable(path: &Path, euid: u32) -> Result<(), String> {
    #[cfg(unix)]
    {
        let (_dir_file, meta) = open_dir_nofollow(path)?;
        verify_non_replaceable_dir_meta(&meta, path, euid, "skill dir", false)?;
    }
    let _ = (path, euid);
    Ok(())
}

fn make_dir_0700(path: &Path) -> std::io::Result<()> {
    let mut builder = fs::DirBuilder::new();
    #[cfg(unix)]
    {
        use std::os::unix::fs::DirBuilderExt;
        builder.mode(0o700);
    }
    builder.create(path)
}

pub(super) fn create_private_dir(path: &Path) -> Result<(), String> {
    #[cfg(unix)]
    let _ = unix_nofollow_nonblock()?;
    make_dir_0700(path).map_err(|err| format!("mkdir {} failed: {err}", path.display()))?;
    if let Err(err) = fchmod_dir_0700(path) {
        let _ = fs::remove_dir(path);
        return Err(err);
    }
    Ok(())
}

fn fchmod_dir_0700(path: &Path) -> Result<(), String> {
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        let (dir_file, _meta) = open_dir_nofollow(path)?;
        dir_file
            .set_permissions(fs::Permissions::from_mode(0o700))
            .map_err(|err| format!("fchmod 700 failed for {}: {err}", path.display()))?;
    }
    let _ = path;
    Ok(())
}

fn validate_skill_name(skill_name: &str) -> Result<(), String> {
    let bytes = skill_name.as_bytes();
    let valid = !bytes.is_empty()
        && bytes.len() <= MAX_SKILL_NAME_LEN
        && bytes[0].is_ascii_alphanumeric()
        && bytes
            .iter()
            .all(|b| b.is_ascii_alphanumeric() || *b == b'-' || *b == b'_');
    if !valid {
        return Err(format!("invalid skill name '{skill_name}'"));
    }
    Ok(())
}

fn normalize_dir_path(path: &Path) -> PathBuf {
    let normalized: PathBuf = path.components().collect();
    if normalized.as_os_str().is_empty() {
        path.to_path_buf()
    } else {
        normalized
    }
}

struct WalkBudget {
    entries: usize,
    total_bytes: usize,
}

fn walk_skill_tree(source_dir: &Path, dest_dir: Option<&Path>) -> Result<String, String> {
    let normalized = normalize_dir_path(source_dir);
    let meta = stat_nofollow(&normalized, "skill dir")?;
    if meta.file_type().is_symlink() || !meta.is_dir() {
        return Err(format!("skill path is not a dir: {}", normalized.display()));
    }
    let mut symlink_budget = 40usize;
    let checked = check_original_path_components(&normalized, "skill dir", &mut symlink_budget)?;
    let canonical_root = canon(&checked)?;
    let euid = effective_uid()?;
    verify_dir_not_shared_writable(&canonical_root, euid)?;
    if let Some(dest) = dest_dir {
        let canonical_dest = canon(dest)?;
        if canonical_dest.starts_with(&canonical_root)
            || canonical_root.starts_with(&canonical_dest)
        {
            return Err(format!(
                "source and destination skill trees overlap: {} and {}",
                canonical_root.display(),
                canonical_dest.display()
            ));
        }
    }
    let mut manifest = Vec::new();
    let mut budget = WalkBudget {
        entries: 0,
        total_bytes: 0,
    };
    let mut saw_skill_md = false;
    walk_skill_dir(
        &canonical_root,
        &canonical_root,
        dest_dir,
        "",
        0,
        &mut manifest,
        &mut budget,
        &mut saw_skill_md,
        euid,
    )?;
    if !saw_skill_md {
        return Err(format!("missing SKILL.md in {}", canonical_root.display()));
    }
    Ok(sha256_hex(&manifest))
}

#[allow(clippy::too_many_arguments)]
fn walk_skill_dir(
    source_dir: &Path,
    canonical_root: &Path,
    dest_dir: Option<&Path>,
    rel_prefix: &str,
    depth: usize,
    manifest: &mut Vec<u8>,
    budget: &mut WalkBudget,
    saw_skill_md: &mut bool,
    euid: u32,
) -> Result<(), String> {
    let mut entries = Vec::new();
    for entry in fs::read_dir(source_dir).map_err(|err| format!("read_dir failed: {err}"))? {
        let entry = entry.map_err(|err| format!("dir entry error: {err}"))?;
        budget.entries = budget
            .entries
            .checked_add(1)
            .ok_or("skill entry count overflow")?;
        if budget.entries > MAX_SKILL_ENTRIES {
            return Err(format!("skill tree exceeds {MAX_SKILL_ENTRIES} entries"));
        }
        let raw_name = entry.file_name();
        let name = raw_name.to_str().ok_or("non-UTF-8 skill entry name")?;
        if name.is_empty() || name == "." || name == ".." || name.contains(['/', '\\', '\0']) {
            return Err(format!("unsafe skill entry name '{name}'"));
        }
        entries.push((name.to_owned(), entry.path()));
    }
    entries.sort_by(|left, right| left.0.cmp(&right.0));

    for (name, src_path) in entries {
        let rel = if rel_prefix.is_empty() {
            name.clone()
        } else {
            format!("{rel_prefix}/{name}")
        };
        let entry_meta = stat_nofollow(&src_path, "skill entry")?;
        if entry_meta.file_type().is_symlink() {
            return Err(format!("symlink in skill tree: {}", src_path.display()));
        }
        let next_dest = dest_dir.map(|dir| dir.join(&name));
        if entry_meta.is_dir() {
            if depth >= MAX_SKILL_DEPTH {
                return Err(format!(
                    "skill tree exceeds max depth of {MAX_SKILL_DEPTH}: {}",
                    src_path.display()
                ));
            }
            let canonical_sub = canon(&src_path)?;
            if !canonical_sub.starts_with(canonical_root) {
                return Err(format!("path escapes skill root: {}", src_path.display()));
            }
            verify_dir_not_shared_writable(&canonical_sub, euid)?;
            let _ = writeln!(manifest, "D:{}:{rel}", rel.len());
            if let Some(ref target) = next_dest {
                create_private_dir(target)?;
            }
            walk_skill_dir(
                &canonical_sub,
                canonical_root,
                next_dest.as_deref(),
                &rel,
                depth + 1,
                manifest,
                budget,
                saw_skill_md,
                euid,
            )?;
        } else if entry_meta.is_file() {
            let parent = src_path.parent().ok_or("skill file has no parent dir")?;
            let canonical_parent = canon(parent)?;
            if !canonical_parent.starts_with(canonical_root) {
                return Err(format!("path escapes skill root: {}", parent.display()));
            }
            let remaining = MAX_SKILL_TOTAL_BYTES.saturating_sub(budget.total_bytes);
            let max_bytes = MAX_SKILL_FILE_BYTES.min(remaining);
            let bytes = read_regular_nofollow(&src_path, max_bytes, euid)?;
            budget.total_bytes = budget
                .total_bytes
                .checked_add(bytes.len())
                .ok_or("skill total size overflow")?;
            if budget.total_bytes > MAX_SKILL_TOTAL_BYTES {
                return Err(format!(
                    "skill tree exceeds {MAX_SKILL_TOTAL_BYTES} total bytes"
                ));
            }
            if rel_prefix.is_empty() && name == "SKILL.md" {
                std::str::from_utf8(&bytes).map_err(|_| "SKILL.md is not valid UTF-8")?;
                *saw_skill_md = true;
            }
            if let Some(ref target) = next_dest {
                write_private_nofollow(target, &bytes)?;
            }
            let digest = sha256_hex(&bytes);
            let _ = writeln!(manifest, "F:{}:{rel}:{}:{digest}", rel.len(), bytes.len());
        } else {
            return Err(format!("non-regular entry: {}", src_path.display()));
        }
    }
    Ok(())
}

fn read_regular_nofollow(path: &Path, max_bytes: usize, euid: u32) -> Result<Vec<u8>, String> {
    let mut options = OpenOptions::new();
    options.read(true);
    #[cfg(unix)]
    {
        use std::os::unix::fs::OpenOptionsExt;
        let (nofollow, nonblock) = unix_nofollow_nonblock()?;
        options.custom_flags(nofollow | nonblock);
    }
    let file = options
        .open(path)
        .map_err(|err| format!("nofollow open failed for {}: {err}", path.display()))?;
    let opened_meta = file
        .metadata()
        .map_err(|err| format!("fstat failed for {}: {err}", path.display()))?;
    if !opened_meta.file_type().is_file() {
        return Err(format!("not a regular file: {}", path.display()));
    }
    #[cfg(unix)]
    {
        use std::os::unix::fs::MetadataExt;
        check_trusted_owner(opened_meta.uid(), euid, path, "skill file")?;
        if (opened_meta.mode() & 0o022) != 0 {
            return Err(format!(
                "skill file {} must not be group- or world-writable (mode {:04o}; remove group/other write permissions, e.g. chmod go-w on this file)",
                path.display(),
                opened_meta.mode() & 0o7777
            ));
        }
    }
    let _ = euid;
    let too_big = || format!("file exceeds {max_bytes} bytes: {}", path.display());
    if opened_meta.len() > max_bytes as u64 {
        return Err(too_big());
    }
    let mut bytes = Vec::new();
    let max_read = (max_bytes as u64).saturating_add(1);
    file.take(max_read)
        .read_to_end(&mut bytes)
        .map_err(|err| format!("read failed for {}: {err}", path.display()))?;
    if bytes.len() > max_bytes {
        return Err(too_big());
    }
    Ok(bytes)
}

fn write_private_nofollow(path: &Path, bytes: &[u8]) -> Result<(), String> {
    let mut options = OpenOptions::new();
    options.write(true).create_new(true);
    #[cfg(unix)]
    {
        use std::os::unix::fs::OpenOptionsExt;
        let (nofollow, _nonblock) = unix_nofollow_nonblock()?;
        options.custom_flags(nofollow).mode(0o600);
    }
    let mut file = options
        .open(path)
        .map_err(|err| format!("nofollow create failed for {}: {err}", path.display()))?;
    file.write_all(bytes)
        .map_err(|err| format!("copy failed for {}: {err}", path.display()))?;
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        file.set_permissions(fs::Permissions::from_mode(0o600))
            .map_err(|err| format!("fchmod 600 failed for {}: {err}", path.display()))?;
    }
    file.sync_all()
        .map_err(|err| format!("sync failed for {}: {err}", path.display()))
}

#[cfg(all(test, unix))]
mod tests {
    use super::*;
    use std::sync::atomic::{AtomicUsize, Ordering};

    static TEST_SEQ: AtomicUsize = AtomicUsize::new(0);

    struct TestDir(PathBuf);

    impl TestDir {
        fn new(label: &str) -> Self {
            let seq = TEST_SEQ.fetch_add(1, Ordering::Relaxed);
            let pid = std::process::id();
            let path = std::env::temp_dir().join(format!("coco-s1a-test-{label}-{pid}-{seq}"));
            create_private_dir(&path).unwrap();
            Self(path)
        }
    }

    impl Drop for TestDir {
        fn drop(&mut self) {
            cleanup_created_dir(&self.0);
        }
    }

    fn write_private_file(path: &Path, content: &[u8]) {
        let _ = fs::remove_file(path);
        write_private_nofollow(path, content).unwrap();
    }

    fn make_skill(root: &Path, name: &str, content: &[u8]) -> PathBuf {
        let dir = root.join(name);
        create_private_dir(&dir).unwrap();
        write_private_file(&dir.join("SKILL.md"), content);
        dir
    }

    fn chmod(path: &Path, mode: u32) {
        use std::os::unix::fs::PermissionsExt;
        fs::set_permissions(path, fs::Permissions::from_mode(mode)).unwrap();
    }

    fn mode_bits(path: &Path) -> u32 {
        use std::os::unix::fs::PermissionsExt;
        fs::symlink_metadata(path).unwrap().permissions().mode() & 0o777
    }

    fn err_has<T: std::fmt::Debug>(res: Result<T, String>, needle: &str) {
        let err = res.unwrap_err();
        assert!(err.contains(needle), "expected {needle:?} in {err:?}");
    }

    fn require_supported_unix() -> bool {
        if unix_nofollow_nonblock().is_err() {
            let err = ScratchWorkspace::create(Path::new("."), "demo").unwrap_err();
            assert!(err.contains("unsupported Unix platform"), "{err}");
            return false;
        }
        true
    }

    #[test]
    fn scratch_workspace_cleans_up_on_success_error_and_panic_keeping_sibling() {
        if !require_supported_unix() {
            return;
        }
        let fixture = TestDir::new("ws-lifecycle");
        let temp_base = fixture.0.join("tmp-base");
        create_private_dir(&temp_base).unwrap();
        let sibling = temp_base.join("existing-sibling");
        create_private_dir(&sibling).unwrap();
        let sibling_file = sibling.join("keep.txt");
        write_private_file(&sibling_file, b"untouched");

        let src = make_skill(&fixture.0, "demo-skill", b"---\nname: demo-skill\n---\n");
        create_private_dir(&src.join("notes")).unwrap();
        write_private_file(&src.join("notes/ref.txt"), b"reference");

        let ws1 = ScratchWorkspace::create_in(Some(&temp_base), &src, "demo-skill").unwrap();
        let ws2 = ScratchWorkspace::create_in(Some(&temp_base), &src, "demo-skill").unwrap();
        assert!(ws1.root().is_absolute());
        let root_name = ws1.root().file_name().unwrap().to_string_lossy();
        let hex1 = root_name.rsplit('-').next().unwrap();
        assert!(hex1.len() == 32 && hex1.bytes().all(|b| b.is_ascii_hexdigit()));
        assert_ne!(ws1.root(), ws2.root());
        for dir in [ws1.root(), ws1.tmp_dir(), ws1.config_dir(), ws1.skill_dir()] {
            assert_eq!(mode_bits(dir), 0o700, "{}", dir.display());
        }
        assert_eq!(mode_bits(&ws1.skill_dir().join("SKILL.md")), 0o600);
        assert_eq!(mode_bits(&ws1.skill_dir().join("notes/ref.txt")), 0o600);

        let pin = ws1.integrity();
        assert_eq!(pin.source_before, pin.scratch_before);
        assert_eq!(pin.source_before.len(), 64);
        assert!(ws1.skill_dir().ends_with(".claude/skills/demo-skill"));
        let (src_after, scratch_after) = ws1.verify_after(&src).unwrap();
        assert_eq!(src_after, pin.source_before);
        assert_eq!(scratch_after, pin.scratch_before);

        write_private_file(&ws1.skill_dir().join("notes/ref.txt"), b"tampered");
        assert!(ws1.verify_after(&src).unwrap_err().contains("scratch"));

        let root_ok = ws1.root().to_path_buf();
        drop(ws1);
        assert!(!root_ok.exists(), "scratch dir remained after drop");

        let root_panic = ws2.root().to_path_buf();
        let caught = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
            let _moved = ws2;
            panic!("simulated panic");
        }));
        assert!(caught.is_err());
        assert!(!root_panic.exists(), "scratch dir remained after panic");

        let bad_utf8 = make_skill(&fixture.0, "bad-utf8", &[0xff, 0xfe, 0x00, 0x80]);
        err_has(
            ScratchWorkspace::create_in(Some(&temp_base), &bad_utf8, "bad-utf8"),
            "UTF-8",
        );

        let remaining: Vec<String> = fs::read_dir(&temp_base)
            .unwrap()
            .map(|entry| entry.unwrap().file_name().to_string_lossy().into_owned())
            .collect();
        assert_eq!(remaining, vec!["existing-sibling"]);
        assert_eq!(fs::read(&sibling_file).unwrap(), b"untouched");
    }

    #[test]
    fn scratch_workspace_refuses_symlinks_fifo_bad_inputs_and_world_writable_base() {
        if !require_supported_unix() {
            return;
        }
        use std::os::unix::fs::MetadataExt;
        use std::process::Command;
        let fixture = TestDir::new("ws-reject");
        let assert_reject = |src: &Path, name: &str, needle: &str| {
            err_has(ScratchWorkspace::create(src, name), needle);
        };
        let assert_swap_rejected = |ws: &ScratchWorkspace, target: &Path, src: &Path| {
            let backup = target.with_extension("orig-test");
            fs::rename(target, &backup).unwrap();
            std::os::unix::fs::symlink(&fixture.0, target).unwrap();
            let err = ws.verify_after(src).unwrap_err();
            fs::remove_file(target).unwrap();
            fs::rename(&backup, target).unwrap();
            assert!(err.contains("symlink"), "{err}");
        };

        let bad_base = fixture.0.join("world-writable");
        create_private_dir(&bad_base).unwrap();
        chmod(&bad_base, 0o777);
        let priv_in_shared = bad_base.join("priv");
        create_private_dir(&priv_in_shared).unwrap();
        for dir in [&bad_base, &priv_in_shared] {
            err_has(
                create_private_temp_root_in(dir, "test"),
                "group/world-writable",
            );
        }

        assert!(ScratchWorkspace::create(&fixture.0.join("missing"), "demo").is_err());
        let valid = make_skill(&fixture.0, "valid", b"---\nname: demo\n---\n");
        for bad_name in ["", ".", "..", "../escape", "a/b", "-flag", ".hidden"] {
            assert!(ScratchWorkspace::create(&valid, bad_name).is_err());
        }

        let huge = make_skill(&fixture.0, "huge", b"---\nname: huge\n---\n");
        write_private_file(&huge.join("big.bin"), &vec![b'x'; MAX_SKILL_FILE_BYTES + 1]);
        assert_reject(&huge, "huge", "exceeds");

        let many = make_skill(&fixture.0, "many", b"---\nname: many\n---\n");
        for idx in 0..MAX_SKILL_ENTRIES {
            write_private_file(&many.join(format!("f-{idx}.txt")), b"x");
        }
        assert_reject(&many, "many", &format!("{MAX_SKILL_ENTRIES} entries"));

        let total = make_skill(&fixture.0, "total", b"---\nname: total\n---\n");
        let chunk = vec![b'a'; 1_000_000];
        for idx in 0..9 {
            write_private_file(&total.join(format!("part-{idx}.bin")), &chunk);
        }
        assert_reject(&total, "total", "exceeds");

        let sym = make_skill(&fixture.0, "sym", b"---\nname: sym\n---\n");
        std::os::unix::fs::symlink(valid.join("SKILL.md"), sym.join("link.md")).unwrap();
        assert_reject(&sym, "sym", "symlink");

        let dir_link = fixture.0.join("dir-link");
        std::os::unix::fs::symlink(&valid, &dir_link).unwrap();
        let trailing = PathBuf::from(format!("{}/", dir_link.display()));
        assert_reject(&trailing, "demo", "not a dir");

        let ws = ScratchWorkspace::create(&valid, "demo").unwrap();
        assert_swap_rejected(&ws, &ws.root().join(".claude/skills"), &valid);
        assert_swap_rejected(&ws, ws.tmp_dir(), &valid);
        chmod(ws.config_dir(), 0o755);
        let mode_err = ws.verify_after(&valid).unwrap_err();
        chmod(ws.config_dir(), 0o700);
        assert!(mode_err.contains("permissions"), "{mode_err}");

        let writable_skill = make_skill(&fixture.0, "writable-sub", b"---\nname: w\n---\n");
        let writable_sub = writable_skill.join("sub");
        create_private_dir(&writable_sub).unwrap();
        chmod(&writable_sub, 0o777);
        assert_reject(&writable_skill, "writable-sub", "group/world-writable");

        let parent_link = fixture.0.join("parent-link");
        std::os::unix::fs::symlink(&fixture.0, &parent_link).unwrap();
        let mut budget = 40usize;
        assert!(check_original_path_components(
            &parent_link.join("valid"),
            "skill dir",
            &mut budget
        )
        .is_ok());

        let bomb = fixture.0.join("bomb");
        create_private_dir(&bomb).unwrap();
        std::os::unix::fs::symlink(".", bomb.join("s0")).unwrap();
        for level in 1..=7 {
            let prev = format!("s{}", level - 1);
            std::os::unix::fs::symlink(format!("{prev}/{prev}"), bomb.join(format!("s{level}")))
                .unwrap();
        }
        let mut bomb_budget = 40usize;
        err_has(
            check_original_path_components(&bomb.join("s7"), "temp dir", &mut bomb_budget),
            "too many symlinks",
        );
        let ws_via_parent = ScratchWorkspace::create(&parent_link.join("valid"), "demo").unwrap();
        assert_eq!(ws_via_parent.integrity(), ws.integrity());

        let nested_dest = valid.join("nested-dest");
        create_private_dir(&nested_dest).unwrap();
        err_has(walk_skill_tree(&valid, Some(&nested_dest)), "overlap");

        let fifo_skill = make_skill(&fixture.0, "fifo", b"---\nname: fifo\n---\n");
        let fifo = fifo_skill.join("pipe.fifo");
        assert!(Command::new("/usr/bin/mkfifo")
            .arg(&fifo)
            .status()
            .unwrap()
            .success());
        assert_reject(&fifo_skill, "fifo", "non-regular");

        let euid = effective_uid().unwrap();
        assert_eq!(euid, fs::symlink_metadata(&fixture.0).unwrap().uid());
        assert!(check_trusted_owner(0, euid, &fixture.0, "dir").is_ok());
        assert!(check_trusted_owner(euid, euid, &fixture.0, "dir").is_ok());
        assert!(check_trusted_owner(euid.wrapping_add(1), euid, &parent_link, "dir").is_err());

        for bad_mode in [0o664, 0o666] {
            let wm = make_skill(&fixture.0, &format!("wm-{bad_mode:o}"), b"---\n");
            chmod(&wm.join("SKILL.md"), bad_mode);
            assert_reject(&wm, "wm", "group- or world-writable");
        }

        let exec_only = fixture.0.join("exec-only");
        create_private_dir(&exec_only).unwrap();
        let inner = make_skill(&exec_only, "inner", b"---\nname: inner\n---\n");
        chmod(&exec_only, 0o100);
        let exec_res = ScratchWorkspace::create(&inner, "inner");
        chmod(&exec_only, 0o700);
        assert!(exec_res.is_ok(), "{exec_res:?}");

        let link = sym.join("link.md");
        err_has(read_regular_nofollow(&fifo, 1024, euid), "not a regular");
        err_has(read_regular_nofollow(&link, 1024, euid), "nofollow open");
        err_has(write_private_nofollow(&link, b"no"), "nofollow create");
    }

    #[test]
    fn d1_depth_limit_accepts_32_refuses_33_and_d2_suggests_chmod() {
        let fixture = TestDir::new("d1-depth");
        let base = fixture.0.join("tmp-base");
        create_private_dir(&base).unwrap();

        let make_nested = |name: &str, levels: usize| -> PathBuf {
            let root = make_skill(&fixture.0, name, b"---\nname: deep\n---\n");
            let mut cur = root.clone();
            for i in 0..levels {
                cur = cur.join(format!("d{i}"));
                create_private_dir(&cur).unwrap();
            }
            write_private_file(&cur.join("leaf.txt"), b"ok");
            root
        };

        let ok32 = make_nested("deep32", 32);
        let ws32 =
            ScratchWorkspace::create_in(Some(&base), &ok32, "deep").expect("32 levels accepted");
        ws32.verify_after(&ok32).unwrap();
        drop(ws32);
        assert_eq!(fs::read_dir(&base).unwrap().count(), 0);

        let bad33 = make_nested("deep33", 33);
        err_has(
            ScratchWorkspace::create_in(Some(&base), &bad33, "deep"),
            "max depth",
        );
        assert_eq!(
            fs::read_dir(&base).unwrap().count(),
            0,
            "failed 33-level create must leave no scratch dir behind"
        );

        #[cfg(unix)]
        {
            let wm = make_skill(&fixture.0, "d2-wm", b"---\nname: wm\n---\n");
            chmod(&wm.join("SKILL.md"), 0o664);
            err_has(
                ScratchWorkspace::create_in(Some(&base), &wm, "wm"),
                "chmod go-w",
            );
            chmod(&wm.join("SKILL.md"), 0o600);
            chmod(&wm, 0o775);
            err_has(
                ScratchWorkspace::create_in(Some(&base), &wm, "wm"),
                "chmod go-w",
            );
            chmod(&wm, 0o700);
        }
    }
}
