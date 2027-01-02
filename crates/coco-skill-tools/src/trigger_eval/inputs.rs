//! Bounded `O_NOFOLLOW` input loading for skill manifests and eval cases.
#![forbid(unsafe_code)]

use std::ffi::OsStr;
use std::fs::{self, OpenOptions};
use std::io::Read;
use std::path::{Path, PathBuf};

use coco_core::json::MAX_CLI_JSON_BYTES;

use super::sandbox::MAX_SKILL_FILE_BYTES;
use super::stream::{parse_cases_bytes, EvalCase};

const MAX_SLUG_LEN: usize = 128;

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

pub(super) fn normalize_path(path: &Path) -> PathBuf {
    let normalized: PathBuf = path.components().collect();
    if normalized.as_os_str().is_empty() {
        path.to_path_buf()
    } else {
        normalized
    }
}

/// Canonicalized skill directory, `SKILL.md` path, and validated frontmatter slug.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct SkillSpec {
    /// Canonicalized path to the skill's `SKILL.md` file.
    pub source_path: PathBuf,
    /// Canonicalized path to the skill's root directory.
    pub skill_dir: PathBuf,
    /// Validated `name:` slug from YAML frontmatter.
    pub slug: String,
}

/// Inspect a skill directory or `SKILL.md` path without following final symlinks.
pub fn load_skill_spec(skill_path: &Path) -> Result<SkillSpec, String> {
    let normalized = normalize_path(skill_path);
    let meta = fs::symlink_metadata(&normalized)
        .map_err(|err| format!("cannot read --skill path {}: {err}", normalized.display()))?;
    if meta.file_type().is_symlink() {
        return Err(format!(
            "refusing symlink --skill path: {}",
            normalized.display()
        ));
    }
    let (raw_dir, raw_file) = if meta.is_dir() {
        (normalized.clone(), normalized.join("SKILL.md"))
    } else if meta.is_file() {
        if normalized.file_name() != Some(OsStr::new("SKILL.md")) {
            return Err(format!(
                "--skill file must be named SKILL.md, got: {}",
                normalized.display()
            ));
        }
        let parent = normalized
            .parent()
            .filter(|p| !p.as_os_str().is_empty())
            .unwrap_or_else(|| Path::new("."));
        let parent_meta = fs::symlink_metadata(parent)
            .map_err(|err| format!("cannot inspect skill parent {}: {err}", parent.display()))?;
        if parent_meta.file_type().is_symlink() || !parent_meta.is_dir() {
            return Err(format!(
                "skill parent must be a non-symlink dir: {}",
                parent.display()
            ));
        }
        (parent.to_path_buf(), normalized)
    } else {
        return Err(format!(
            "--skill must be a directory or SKILL.md: {}",
            normalized.display()
        ));
    };
    let skill_file_meta = fs::symlink_metadata(&raw_file)
        .map_err(|err| format!("cannot read SKILL.md {}: {err}", raw_file.display()))?;
    if skill_file_meta.file_type().is_symlink() || !skill_file_meta.is_file() {
        return Err(format!(
            "SKILL.md must be a non-symlink regular file: {}",
            raw_file.display()
        ));
    }
    let skill_dir = fs::canonicalize(&raw_dir)
        .map_err(|err| format!("failed to canonicalize {}: {err}", raw_dir.display()))?;
    let skill_file = fs::canonicalize(&raw_file)
        .map_err(|err| format!("failed to canonicalize {}: {err}", raw_file.display()))?;
    if skill_file.parent() != Some(skill_dir.as_path())
        || skill_file.file_name() != Some(OsStr::new("SKILL.md"))
    {
        return Err(format!(
            "SKILL.md escapes skill dir: {}",
            skill_file.display()
        ));
    }
    let bytes = read_regular_nofollow(&skill_file, MAX_SKILL_FILE_BYTES, "SKILL.md")?;
    let text = std::str::from_utf8(&bytes)
        .map_err(|_| format!("SKILL.md is not valid UTF-8: {}", skill_file.display()))?;
    let slug = parse_skill_slug(text)?;
    Ok(SkillSpec {
        source_path: skill_file,
        skill_dir,
        slug,
    })
}

/// Read and strictly parse evaluation cases JSON without following final symlinks.
pub fn load_cases(cases_path: &Path) -> Result<Vec<EvalCase>, String> {
    let normalized = normalize_path(cases_path);
    let bytes = read_regular_nofollow(&normalized, MAX_CLI_JSON_BYTES, "cases JSON")?;
    parse_cases_bytes(&bytes)
}

fn read_regular_nofollow(path: &Path, max_bytes: usize, label: &str) -> Result<Vec<u8>, String> {
    let mut options = OpenOptions::new();
    options.read(true);
    #[cfg(unix)]
    {
        use std::os::unix::fs::OpenOptionsExt;
        let (nofollow, nonblock) = unix_nofollow_nonblock()?;
        options.custom_flags(nofollow | nonblock);
    }
    #[cfg(windows)]
    {
        use std::os::windows::fs::OpenOptionsExt;
        const FILE_FLAG_OPEN_REPARSE_POINT: u32 = 0x0020_0000;
        options.custom_flags(FILE_FLAG_OPEN_REPARSE_POINT);
    }
    #[cfg(not(any(unix, windows)))]
    {
        return Err(format!(
            "unsupported platform: cannot enforce no-follow open for {label}"
        ));
    }
    let file = options
        .open(path)
        .map_err(|err| format!("failed to open {label} {}: {err}", path.display()))?;
    let meta = file
        .metadata()
        .map_err(|err| format!("failed to inspect {label} {}: {err}", path.display()))?;
    #[cfg(windows)]
    {
        use std::os::windows::fs::MetadataExt;
        const FILE_ATTRIBUTE_REPARSE_POINT: u32 = 0x0400;
        if (meta.file_attributes() & FILE_ATTRIBUTE_REPARSE_POINT) != 0 {
            return Err(format!(
                "{label} must not be a symlink or reparse point: {}",
                path.display()
            ));
        }
    }
    if !meta.file_type().is_file() {
        return Err(format!(
            "{label} must be a regular file: {}",
            path.display()
        ));
    }
    if meta.len() > max_bytes as u64 {
        return Err(format!(
            "{label} exceeds {max_bytes} bytes: {}",
            path.display()
        ));
    }
    let mut bytes = Vec::new();
    file.take((max_bytes as u64).saturating_add(1))
        .read_to_end(&mut bytes)
        .map_err(|err| format!("failed to read {label} {}: {err}", path.display()))?;
    if bytes.len() > max_bytes {
        return Err(format!(
            "{label} exceeds {max_bytes} bytes: {}",
            path.display()
        ));
    }
    Ok(bytes)
}

fn parse_skill_slug(content: &str) -> Result<String, String> {
    let mut lines = content.lines();
    let Some(first) = lines.next() else {
        return Err("SKILL.md is empty; missing YAML frontmatter".to_owned());
    };
    if first.trim_end_matches('\r') != "---" {
        return Err("SKILL.md must start with YAML frontmatter delimiter '---'".to_owned());
    }
    let mut found_closing = false;
    let mut slug: Option<String> = None;
    for raw_line in lines {
        let line = raw_line.trim_end_matches('\r');
        if line == "---" {
            found_closing = true;
            break;
        }
        if let Some(rest) = line.strip_prefix("name:") {
            if !rest.starts_with([' ', '\t']) {
                return Err("SKILL.md frontmatter requires whitespace after 'name:'".to_owned());
            }
            if slug.is_some() {
                return Err("SKILL.md frontmatter contains duplicate 'name:' key".to_owned());
            }
            let trimmed = rest.trim_matches(|ch: char| ch == ' ' || ch == '\t');
            let unquoted = strip_matching_quotes(trimmed);
            validate_skill_slug(unquoted)?;
            slug = Some(unquoted.to_owned());
        }
    }
    if !found_closing {
        return Err("SKILL.md YAML frontmatter is missing closing '---'".to_owned());
    }
    slug.ok_or_else(|| "SKILL.md frontmatter is missing required 'name:' slug".to_owned())
}

fn strip_matching_quotes(value: &str) -> &str {
    let bytes = value.as_bytes();
    if bytes.len() >= 2
        && ((bytes[0] == b'"' && bytes[bytes.len() - 1] == b'"')
            || (bytes[0] == b'\'' && bytes[bytes.len() - 1] == b'\''))
    {
        &value[1..value.len() - 1]
    } else {
        value
    }
}

fn validate_skill_slug(slug: &str) -> Result<(), String> {
    let bytes = slug.as_bytes();
    let valid = !bytes.is_empty()
        && bytes.len() <= MAX_SLUG_LEN
        && (bytes[0].is_ascii_lowercase() || bytes[0].is_ascii_digit())
        && bytes
            .iter()
            .all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || *b == b'-');
    if !valid {
        return Err(format!(
            "invalid SKILL.md frontmatter 'name:' slug '{}'",
            super::report::escape_display_text(slug)
        ));
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_valid_and_rejects_invalid_frontmatter_slugs() {
        assert_eq!(
            parse_skill_slug("---\nname: my-skill-1\n---\nbody").unwrap(),
            "my-skill-1"
        );
        assert_eq!(
            parse_skill_slug("---\r\nname: \"quoted-skill\"\r\n---\r\nbody").unwrap(),
            "quoted-skill"
        );
        for bad in [
            "",
            "name: no-fence\n",
            "---\nname: unclosed\n",
            "---\nname:demo\n---\n",
            "---\nname: a\nname: b\n---\n",
            "---\ndescription: none\n---\n",
            "---\nname: -leading-dash\n---\n",
            "---\nname: Upper\n---\n",
        ] {
            assert!(parse_skill_slug(bad).is_err(), "{bad:?}");
        }
        let ansi_err = parse_skill_slug("---\nname: bad\x1b[31m\n---\n").unwrap_err();
        assert!(!ansi_err.contains('\x1b'), "{ansi_err}");
        assert!(ansi_err.contains("<U+001B>"), "{ansi_err}");
        let long = format!("---\nname: {}\n---\n", "a".repeat(MAX_SLUG_LEN + 1));
        assert!(parse_skill_slug(&long).is_err());
    }
}
