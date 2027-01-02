//! Verified `--out-dir` containment and staged artifact writes for trigger evaluations.
//!
//! # Threat model
//!
//! - **Protects against:** other non-root users on the same machine, symlink `--out-dir` targets,
//!   untrusted or group/world-writable intermediate directories, non-regular artifact targets, and
//!   writing artifacts inside the evaluated skill directory.
//! - **Does not protect against:** another process running as the same user that races between
//!   path-based operations (safe Rust under `#![forbid(unsafe_code)]` cannot issue raw `openat` or
//!   `renameat` syscalls, and a same-user process already holds the user's full privileges).
//! - **Ownership and POSIX mode are checked; extended ACLs are not:** only the owner or root can
//!   add an ACL, so a grant to another user is the owner's own decision and is trusted like the
//!   owner's own programs. Do not run this on paths where such grants exist.
//! - **Platform scope:** non-Unix platforms fail closed until equivalent ownership and no-follow
//!   directory checks exist.
//! - **Staging semantics:** both `trigger-results.json` and `trigger-report.md` are written with
//!   mode `0600` and synced to temporary files before either file is renamed into place. Each
//!   rename is atomic; cross-file publication is sequential.
#![forbid(unsafe_code)]

use std::fs::{self, File, OpenOptions};
use std::io::{ErrorKind, Write};
use std::path::{Component, Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};

use super::inputs::normalize_path;
#[cfg(unix)]
use super::inputs::unix_nofollow_nonblock;
use super::report::{REPORT_MD_NAME, RESULTS_JSON_NAME};

const TEMP_FILE_ATTEMPTS: usize = 32;
static TEMP_SEQUENCE: AtomicU64 = AtomicU64::new(0);

/// Validate that `out_dir` has safe ancestors, is not a symlink, and lies outside `canonical_skill_dir`.
pub fn validate_out_dir(out_dir: &Path, canonical_skill_dir: &Path) -> Result<PathBuf, String> {
    if out_dir.as_os_str().is_empty() {
        return Err("--out-dir must not be empty".to_owned());
    }
    let euid = effective_uid()?;
    let skill_id = skill_dir_identity(canonical_skill_dir)?;
    let normalized = normalize_path(out_dir);
    check_existing_out_dir(&normalized, euid)?;
    let resolved_out = resolve_path_for_containment(&normalized, euid, skill_id)?;
    if resolved_out.starts_with(canonical_skill_dir) {
        return Err(format!(
            "--out-dir must not reside inside the skill directory ({})",
            canonical_skill_dir.display()
        ));
    }
    Ok(resolved_out)
}

fn check_existing_out_dir(out_dir: &Path, euid: u32) -> Result<(), String> {
    match fs::symlink_metadata(out_dir) {
        Ok(meta) => {
            if meta.file_type().is_symlink() {
                return Err(format!("refusing symlink --out-dir: {}", out_dir.display()));
            }
            if !meta.is_dir() {
                return Err(format!(
                    "--out-dir must be a directory: {}",
                    out_dir.display()
                ));
            }
            verify_safe_dir_meta(&meta, out_dir, euid, "--out-dir", false)?;
            check_artifact_targets(out_dir)
        }
        Err(err) if err.kind() == ErrorKind::NotFound => Ok(()),
        Err(err) => Err(format!(
            "cannot inspect --out-dir {}: {err}",
            out_dir.display()
        )),
    }
}

fn check_artifact_targets(out_dir: &Path) -> Result<(), String> {
    for name in [RESULTS_JSON_NAME, REPORT_MD_NAME] {
        let artifact = out_dir.join(name);
        match fs::symlink_metadata(&artifact) {
            Ok(file_meta) => {
                if file_meta.file_type().is_symlink() || !file_meta.is_file() {
                    return Err(format!(
                        "refusing non-regular artifact target: {}",
                        artifact.display()
                    ));
                }
            }
            Err(err) if err.kind() == ErrorKind::NotFound => {}
            Err(err) => {
                return Err(format!(
                    "cannot inspect artifact target {}: {err}",
                    artifact.display()
                ));
            }
        }
    }
    Ok(())
}

#[cfg(unix)]
type DirIdentity = (u64, u64);
#[cfg(not(unix))]
type DirIdentity = ();

fn skill_dir_identity(canonical_skill_dir: &Path) -> Result<DirIdentity, String> {
    #[cfg(unix)]
    {
        use std::os::unix::fs::MetadataExt;
        let meta = fs::metadata(canonical_skill_dir).map_err(|err| {
            format!(
                "cannot inspect skill directory {}: {err}",
                canonical_skill_dir.display()
            )
        })?;
        if !meta.is_dir() {
            return Err(format!(
                "skill path is not a directory: {}",
                canonical_skill_dir.display()
            ));
        }
        Ok((meta.dev(), meta.ino()))
    }
    #[cfg(not(unix))]
    {
        let _ = canonical_skill_dir;
        Err("secure artifact directory validation is unsupported on this platform".to_owned())
    }
}

fn reject_if_skill_identity(
    meta: &fs::Metadata,
    path: &Path,
    skill_id: DirIdentity,
) -> Result<(), String> {
    #[cfg(unix)]
    {
        use std::os::unix::fs::MetadataExt;
        if (meta.dev(), meta.ino()) == skill_id {
            return Err(format!(
                "--out-dir must not reside inside the skill directory ({})",
                path.display()
            ));
        }
    }
    let _ = (meta, path, skill_id);
    Ok(())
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
    Err("secure artifact directory validation is unsupported on this platform".to_owned())
}

fn verify_safe_dir_meta(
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
        let uid = meta.uid();
        if uid != 0 && uid != euid {
            return Err(format!(
                "refusing untrusted owner (uid {uid}) on {label}: {}",
                path.display()
            ));
        }
        let mode = meta.mode();
        let sticky_ok = allow_sticky && (mode & 0o1000) != 0 && uid == 0;
        if (mode & 0o022) != 0 && !sticky_ok {
            return Err(format!(
                "refusing unsafe group/world-writable {label}: {}",
                path.display()
            ));
        }
        Ok(())
    }
    #[cfg(not(unix))]
    {
        let _ = (euid, allow_sticky);
        Err("secure artifact directory validation is unsupported on this platform".to_owned())
    }
}

fn verify_existing_ancestors(
    path: &Path,
    label: &str,
    euid: u32,
    skill_id: DirIdentity,
    remaining_symlinks: &mut usize,
) -> Result<PathBuf, String> {
    let mut cur = PathBuf::new();
    for comp in path.components() {
        match comp {
            Component::CurDir => continue,
            Component::ParentDir => {
                cur.pop();
                continue;
            }
            _ => cur.push(comp),
        }
        let meta = fs::symlink_metadata(&cur)
            .map_err(|err| format!("cannot inspect {label} {}: {err}", cur.display()))?;
        if meta.file_type().is_symlink() {
            if *remaining_symlinks == 0 {
                return Err(format!("too many symlinks resolving {label}"));
            }
            *remaining_symlinks -= 1;
            #[cfg(unix)]
            {
                use std::os::unix::fs::MetadataExt;
                let uid = meta.uid();
                if uid != 0 && uid != euid {
                    return Err(format!(
                        "refusing untrusted symlink owner (uid {uid}) on {label}: {}",
                        cur.display()
                    ));
                }
            }
            let target = fs::read_link(&cur)
                .map_err(|err| format!("cannot read symlink {}: {err}", cur.display()))?;
            let next = if target.is_absolute() {
                target
            } else {
                cur.parent().unwrap_or(Path::new("/")).join(target)
            };
            cur = verify_existing_ancestors(&next, label, euid, skill_id, remaining_symlinks)?;
        } else {
            verify_safe_dir_meta(&meta, &cur, euid, label, true)?;
            reject_if_skill_identity(&meta, &cur, skill_id)?;
        }
    }
    Ok(cur)
}

fn resolve_path_for_containment(
    path: &Path,
    euid: u32,
    skill_id: DirIdentity,
) -> Result<PathBuf, String> {
    let absolute = if path.is_absolute() {
        path.to_path_buf()
    } else {
        std::env::current_dir()
            .map_err(|err| format!("failed to resolve current directory: {err}"))?
            .join(path)
    };
    let mut existing = absolute.as_path();
    let mut suffix_parts = Vec::new();
    loop {
        match fs::symlink_metadata(existing) {
            Ok(_) => break,
            Err(err) if err.kind() == ErrorKind::NotFound => {
                let Some(name) = existing.file_name() else {
                    break;
                };
                suffix_parts.push(name.to_os_string());
                let Some(parent) = existing.parent() else {
                    break;
                };
                existing = parent;
            }
            Err(err) => {
                return Err(format!(
                    "cannot inspect --out-dir ancestor {}: {err}",
                    existing.display()
                ));
            }
        }
    }
    let mut symlink_budget = 40usize;
    let checked_existing = verify_existing_ancestors(
        existing,
        "--out-dir ancestor",
        euid,
        skill_id,
        &mut symlink_budget,
    )?;
    let mut resolved = fs::canonicalize(&checked_existing).map_err(|err| {
        format!(
            "failed to canonicalize path {}: {err}",
            checked_existing.display()
        )
    })?;
    for part in suffix_parts.into_iter().rev() {
        for component in Path::new(&part).components() {
            match component {
                Component::Normal(segment) => resolved.push(segment),
                Component::ParentDir => {
                    resolved.pop();
                }
                Component::CurDir | Component::RootDir | Component::Prefix(_) => {}
            }
        }
    }
    Ok(resolved)
}

#[cfg(unix)]
fn open_dir_nofollow(path: &Path) -> Result<(File, fs::Metadata), String> {
    use std::os::unix::fs::OpenOptionsExt;
    let (nofollow, nonblock) = unix_nofollow_nonblock()?;
    let file = OpenOptions::new()
        .read(true)
        .custom_flags(nofollow | nonblock)
        .open(path)
        .map_err(|err| {
            format!(
                "nofollow open failed for --out-dir {}: {err}",
                path.display()
            )
        })?;
    let meta = file
        .metadata()
        .map_err(|err| format!("fstat failed for --out-dir {}: {err}", path.display()))?;
    if !meta.is_dir() {
        return Err(format!("--out-dir is not a directory: {}", path.display()));
    }
    Ok((file, meta))
}

fn verify_and_prepare_out_dir(
    out_dir: &Path,
    canonical_skill_dir: &Path,
) -> Result<(PathBuf, Option<(File, fs::Metadata)>), String> {
    let resolved = validate_out_dir(out_dir, canonical_skill_dir)?;
    let euid = effective_uid()?;
    let skill_id = skill_dir_identity(canonical_skill_dir)?;
    let mut cur = PathBuf::new();
    for comp in resolved.components() {
        match comp {
            Component::CurDir => continue,
            Component::ParentDir => {
                return Err(format!(
                    "unexpected parent component in resolved --out-dir: {}",
                    resolved.display()
                ));
            }
            _ => cur.push(comp),
        }
        match fs::symlink_metadata(&cur) {
            Ok(meta) => {
                let is_leaf = cur == resolved;
                verify_safe_dir_meta(&meta, &cur, euid, "--out-dir", !is_leaf)?;
                reject_if_skill_identity(&meta, &cur, skill_id)?;
            }
            Err(err) if err.kind() == ErrorKind::NotFound => {
                let mut builder = fs::DirBuilder::new();
                #[cfg(unix)]
                {
                    use std::os::unix::fs::DirBuilderExt;
                    builder.mode(0o700);
                }
                match builder.create(&cur) {
                    Ok(()) => {}
                    Err(create_err) if create_err.kind() == ErrorKind::AlreadyExists => {}
                    Err(create_err) => {
                        return Err(format!(
                            "failed to create --out-dir {}: {create_err}",
                            cur.display()
                        ));
                    }
                }
                let meta = fs::symlink_metadata(&cur)
                    .map_err(|err| format!("cannot inspect --out-dir {}: {err}", cur.display()))?;
                verify_safe_dir_meta(&meta, &cur, euid, "--out-dir", false)?;
                reject_if_skill_identity(&meta, &cur, skill_id)?;
            }
            Err(err) => {
                return Err(format!("cannot inspect --out-dir {}: {err}", cur.display()));
            }
        }
    }
    let canonical_out = fs::canonicalize(&resolved).map_err(|err| {
        format!(
            "failed to canonicalize --out-dir {}: {err}",
            resolved.display()
        )
    })?;
    if canonical_out != resolved {
        return Err(format!(
            "refusing --out-dir with redirected path component: {}",
            resolved.display()
        ));
    }
    if canonical_out.starts_with(canonical_skill_dir) {
        return Err(format!(
            "--out-dir must not reside inside the skill directory ({})",
            canonical_skill_dir.display()
        ));
    }
    #[cfg(unix)]
    let dir_handle = {
        let (handle, meta) = open_dir_nofollow(&canonical_out)?;
        verify_safe_dir_meta(&meta, &canonical_out, euid, "--out-dir", false)?;
        reject_if_skill_identity(&meta, &canonical_out, skill_id)?;
        Some((handle, meta))
    };
    #[cfg(not(unix))]
    let dir_handle: Option<(File, fs::Metadata)> = None;
    check_artifact_targets(&canonical_out)?;
    Ok((canonical_out, dir_handle))
}

fn verify_out_dir_unchanged(
    canonical_out: &Path,
    canonical_skill_dir: &Path,
    dir_handle: &Option<(File, fs::Metadata)>,
) -> Result<(), String> {
    let rechecked = fs::canonicalize(canonical_out).map_err(|err| {
        format!(
            "failed to re-verify --out-dir {}: {err}",
            canonical_out.display()
        )
    })?;
    if rechecked != canonical_out || rechecked.starts_with(canonical_skill_dir) {
        return Err(format!(
            "refusing --out-dir whose location changed before write: {}",
            canonical_out.display()
        ));
    }
    #[cfg(unix)]
    if let Some((_handle, expected_meta)) = dir_handle {
        use std::os::unix::fs::MetadataExt;
        let current = fs::symlink_metadata(canonical_out).map_err(|err| {
            format!(
                "cannot re-inspect --out-dir {}: {err}",
                canonical_out.display()
            )
        })?;
        if current.file_type().is_symlink()
            || !current.is_dir()
            || current.dev() != expected_meta.dev()
            || current.ino() != expected_meta.ino()
        {
            return Err(format!(
                "refusing --out-dir replaced during artifact staging: {}",
                canonical_out.display()
            ));
        }
    }
    let _ = dir_handle;
    check_artifact_targets(canonical_out)
}

/// Stage and sync both artifacts inside verified `out_dir`, then rename each into place.
pub fn write_artifacts(
    out_dir: &Path,
    canonical_skill_dir: &Path,
    json_text: &str,
    report_text: &str,
) -> Result<(), String> {
    let (canonical_out, dir_handle) = verify_and_prepare_out_dir(out_dir, canonical_skill_dir)?;
    let json_target = canonical_out.join(RESULTS_JSON_NAME);
    let md_target = canonical_out.join(REPORT_MD_NAME);

    let json_tmp = stage_temp_file(&canonical_out, RESULTS_JSON_NAME, json_text.as_bytes())?;
    let md_tmp = match stage_temp_file(&canonical_out, REPORT_MD_NAME, report_text.as_bytes()) {
        Ok(path) => path,
        Err(err) => {
            let _ = fs::remove_file(&json_tmp);
            return Err(err);
        }
    };

    if let Err(err) = verify_out_dir_unchanged(&canonical_out, canonical_skill_dir, &dir_handle) {
        let _ = fs::remove_file(&json_tmp);
        let _ = fs::remove_file(&md_tmp);
        return Err(err);
    }
    if let Err(err) = fs::rename(&json_tmp, &json_target) {
        let _ = fs::remove_file(&json_tmp);
        let _ = fs::remove_file(&md_tmp);
        return Err(format!(
            "failed to move artifact into {}: {err}",
            json_target.display()
        ));
    }
    if let Err(err) = fs::rename(&md_tmp, &md_target) {
        let _ = fs::remove_file(&md_tmp);
        return Err(format!(
            "failed to move artifact into {}: {err}",
            md_target.display()
        ));
    }
    Ok(())
}

fn stage_temp_file(parent: &Path, file_name: &str, bytes: &[u8]) -> Result<PathBuf, String> {
    let target = parent.join(file_name);
    if let Ok(meta) = fs::symlink_metadata(&target) {
        if meta.file_type().is_symlink() || !meta.is_file() {
            return Err(format!(
                "refusing to overwrite non-regular file: {}",
                target.display()
            ));
        }
    }
    let pid = std::process::id();

    for _ in 0..TEMP_FILE_ATTEMPTS {
        let seq = TEMP_SEQUENCE.fetch_add(1, Ordering::Relaxed);
        let temp_path = parent.join(format!(".{file_name}.{pid}.{seq}.tmp"));
        let mut options = OpenOptions::new();
        options.write(true).create_new(true);
        #[cfg(unix)]
        {
            use std::os::unix::fs::OpenOptionsExt;
            let (nofollow, _nonblock) = unix_nofollow_nonblock()?;
            options.custom_flags(nofollow).mode(0o600);
        }
        let mut file = match options.open(&temp_path) {
            Ok(file) => file,
            Err(err) if err.kind() == ErrorKind::AlreadyExists => continue,
            Err(err) => {
                return Err(format!(
                    "failed to create temp artifact {}: {err}",
                    temp_path.display()
                ));
            }
        };
        let write_result = file.write_all(bytes).and_then(|()| {
            #[cfg(unix)]
            {
                use std::os::unix::fs::PermissionsExt;
                file.set_permissions(fs::Permissions::from_mode(0o600))?;
            }
            file.sync_all()
        });
        drop(file);
        if let Err(err) = write_result {
            let _ = fs::remove_file(&temp_path);
            return Err(format!(
                "failed to write temp artifact {}: {err}",
                temp_path.display()
            ));
        }
        return Ok(temp_path);
    }
    Err(format!(
        "failed to allocate unique temp file for {}",
        target.display()
    ))
}

#[cfg(test)]
pub(in crate::trigger_eval) mod tests {
    use super::*;
    use std::sync::atomic::AtomicUsize;

    static SEQ: AtomicUsize = AtomicUsize::new(0);

    pub(in crate::trigger_eval) struct TestDir(pub(in crate::trigger_eval) PathBuf);

    impl TestDir {
        pub(in crate::trigger_eval) fn new(label: &str) -> Self {
            let nanos = std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .map_or(0, |d| d.as_nanos());
            for _ in 0..32 {
                let seq = SEQ.fetch_add(1, Ordering::Relaxed);
                let path = std::env::temp_dir().join(format!(
                    "coco-s3-{label}-{}-{nanos}-{seq}",
                    std::process::id()
                ));
                let mut builder = fs::DirBuilder::new();
                #[cfg(unix)]
                {
                    use std::os::unix::fs::DirBuilderExt;
                    builder.mode(0o700);
                }
                match builder.create(&path) {
                    Ok(()) => return Self(path),
                    Err(err) if err.kind() == ErrorKind::AlreadyExists => continue,
                    Err(err) => panic!("failed to create test dir {}: {err}", path.display()),
                }
            }
            panic!("failed to allocate unique test dir for {label}");
        }
    }

    impl Drop for TestDir {
        fn drop(&mut self) {
            let _ = fs::remove_dir_all(&self.0);
        }
    }

    pub(in crate::trigger_eval) fn create_private_dir(path: &Path) {
        let mut builder = fs::DirBuilder::new();
        #[cfg(unix)]
        {
            use std::os::unix::fs::DirBuilderExt;
            builder.mode(0o700);
        }
        builder.create(path).unwrap();
    }

    pub(in crate::trigger_eval) fn write_private_file(path: &Path, bytes: &[u8]) {
        let mut opts = OpenOptions::new();
        opts.write(true).create(true).truncate(true);
        #[cfg(unix)]
        {
            use std::os::unix::fs::OpenOptionsExt;
            opts.mode(0o600);
        }
        let mut file = opts.open(path).unwrap();
        file.write_all(bytes).unwrap();
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            file.set_permissions(fs::Permissions::from_mode(0o600))
                .unwrap();
        }
    }

    #[test]
    fn validates_out_dir_rechecks_containment_and_stages_both_artifacts() {
        let fixture = TestDir::new("out");
        let skill_dir = fixture.0.join("skill");
        create_private_dir(&skill_dir);
        let canonical_skill = fs::canonicalize(&skill_dir).unwrap();

        assert!(validate_out_dir(&skill_dir, &canonical_skill).is_err());
        assert!(validate_out_dir(&skill_dir.join("nested/out"), &canonical_skill).is_err());
        assert!(validate_out_dir(Path::new(""), &canonical_skill).is_err());

        let file_out = fixture.0.join("regular-file");
        write_private_file(&file_out, b"x");
        assert!(validate_out_dir(&file_out, &canonical_skill).is_err());

        #[cfg(unix)]
        {
            // Sticky world-writable root directory (/tmp or /private/tmp) is rejected as leaf.
            if let Ok(canon_tmp) = fs::canonicalize("/tmp") {
                assert!(validate_out_dir(&canon_tmp, &canonical_skill)
                    .unwrap_err()
                    .contains("group/world-writable"));
            }

            let real_out = fixture.0.join("real-out");
            create_private_dir(&real_out);
            let link_out = fixture.0.join("link-out");
            std::os::unix::fs::symlink(&real_out, &link_out).unwrap();
            assert!(validate_out_dir(&link_out, &canonical_skill)
                .unwrap_err()
                .contains("symlink"));
            let trailing_link = PathBuf::from(format!("{}/", link_out.display()));
            assert!(validate_out_dir(&trailing_link, &canonical_skill)
                .unwrap_err()
                .contains("symlink"));

            // Redirected intermediate symlink pointing into skill_dir is blocked by write_artifacts.
            let mid_link = fixture.0.join("mid-link");
            std::os::unix::fs::symlink(&skill_dir, &mid_link).unwrap();
            let redirected = mid_link.join("nested-out");
            assert!(write_artifacts(&redirected, &canonical_skill, "{}", "md")
                .unwrap_err()
                .contains("skill directory"));
            assert!(!skill_dir.join("nested-out").exists());

            // Non-regular markdown target blocks BOTH files so existing JSON is untouched.
            write_private_file(&real_out.join(RESULTS_JSON_NAME), b"original-json");
            let md_sym = real_out.join(REPORT_MD_NAME);
            std::os::unix::fs::symlink(fixture.0.join("regular-file"), &md_sym).unwrap();
            assert!(
                write_artifacts(&real_out, &canonical_skill, "new-json", "md")
                    .unwrap_err()
                    .contains("non-regular")
            );
            assert_eq!(
                fs::read_to_string(real_out.join(RESULTS_JSON_NAME)).unwrap(),
                "original-json"
            );
        }

        let clean_out = fixture.0.join("reports/nested");
        validate_out_dir(&clean_out, &canonical_skill).unwrap();
        write_artifacts(&clean_out, &canonical_skill, r#"{"ok":true}"#, "# report\n").unwrap();
        assert_eq!(
            fs::read_to_string(clean_out.join(RESULTS_JSON_NAME)).unwrap(),
            r#"{"ok":true}"#
        );
        assert_eq!(
            fs::read_to_string(clean_out.join(REPORT_MD_NAME)).unwrap(),
            "# report\n"
        );
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            let mode = fs::symlink_metadata(clean_out.join(RESULTS_JSON_NAME))
                .unwrap()
                .permissions()
                .mode()
                & 0o777;
            assert_eq!(mode, 0o600);
        }
    }
}
