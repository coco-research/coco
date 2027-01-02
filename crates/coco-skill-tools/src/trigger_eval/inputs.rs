//! Bounded `O_NOFOLLOW` input loading for skill manifests and eval cases.
#![forbid(unsafe_code)]

use std::ffi::OsStr;
use std::fs::{self, OpenOptions};
use std::io::Read;
use std::path::{Path, PathBuf};

use coco_core::json::MAX_CLI_JSON_BYTES;

#[cfg(unix)]
pub(super) use super::sandbox::unix_nofollow_nonblock;
use super::sandbox::MAX_SKILL_FILE_BYTES;
use super::stream::{parse_cases_bytes, EvalCase};

const MAX_SLUG_LEN: usize = 128;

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

    #[test]
    fn load_skill_spec_and_cases_reject_symlinks_pipes_devices_huge_and_bad_utf8() {
        use std::io::Write;
        use std::sync::atomic::{AtomicU64, Ordering};

        static SEQ: AtomicU64 = AtomicU64::new(0);
        let nanos = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map_or(0, |d| d.as_nanos());
        let root = loop {
            let seq = SEQ.fetch_add(1, Ordering::Relaxed);
            let candidate = std::env::temp_dir().join(format!(
                "coco-inputs-test-{}-{nanos}-{seq}",
                std::process::id()
            ));
            let mut b = fs::DirBuilder::new();
            #[cfg(unix)]
            {
                use std::os::unix::fs::DirBuilderExt;
                b.mode(0o700);
            }
            if b.create(&candidate).is_ok() {
                break candidate;
            }
        };
        struct Guard(PathBuf);
        impl Drop for Guard {
            fn drop(&mut self) {
                let _ = fs::remove_dir_all(&self.0);
            }
        }
        let _guard = Guard(root.clone());

        let skill_dir = root.join("my-skill");
        fs::create_dir(&skill_dir).unwrap();
        let skill_md = skill_dir.join("SKILL.md");
        fs::write(&skill_md, b"---\nname: demo-skill\n---\nbody\n").unwrap();
        let cases_json = root.join("cases.json");
        fs::write(
            &cases_json,
            br#"[{"id":"p1","prompt":"hello","should_fire":true}]"#,
        )
        .unwrap();

        let from_dir = load_skill_spec(&skill_dir).unwrap();
        assert_eq!(from_dir.slug, "demo-skill");
        let from_file = load_skill_spec(&skill_md).unwrap();
        assert_eq!(from_file, from_dir);
        assert_eq!(load_cases(&cases_json).unwrap().len(), 1);

        // Missing, wrong filename, folder named SKILL.md, bad UTF-8, oversized (64 MB sparse).
        assert!(load_skill_spec(&root.join("missing")).is_err());
        assert!(load_cases(&root.join("missing.json")).is_err());
        let wrong_name = root.join("OTHER.md");
        fs::write(&wrong_name, b"---\nname: demo-skill\n---\n").unwrap();
        assert!(load_skill_spec(&wrong_name).is_err());

        let dir_as_skill_md = root.join("dir-holder");
        fs::create_dir(&dir_as_skill_md).unwrap();
        fs::create_dir(dir_as_skill_md.join("SKILL.md")).unwrap();
        assert!(load_skill_spec(&dir_as_skill_md).is_err());
        assert!(load_skill_spec(&dir_as_skill_md.join("SKILL.md")).is_err());

        let bad_utf8_dir = root.join("bad-utf8");
        fs::create_dir(&bad_utf8_dir).unwrap();
        fs::write(bad_utf8_dir.join("SKILL.md"), [0xff, 0xfe, 0x00]).unwrap();
        assert!(load_skill_spec(&bad_utf8_dir)
            .unwrap_err()
            .contains("UTF-8"));
        let bad_cases = root.join("bad.json");
        fs::write(&bad_cases, [0xff, 0xfe]).unwrap();
        assert!(load_cases(&bad_cases).is_err());

        let huge_dir = root.join("huge-skill");
        fs::create_dir(&huge_dir).unwrap();
        let mut huge_file = fs::File::create(huge_dir.join("SKILL.md")).unwrap();
        huge_file.set_len(64 * 1024 * 1024).unwrap();
        huge_file.flush().unwrap();
        assert!(load_skill_spec(&huge_dir).unwrap_err().contains("exceeds"));
        let huge_cases = root.join("huge.json");
        fs::File::create(&huge_cases)
            .unwrap()
            .set_len(64 * 1024 * 1024)
            .unwrap();
        assert!(load_cases(&huge_cases).unwrap_err().contains("exceeds"));

        #[cfg(unix)]
        {
            use std::os::unix::fs::symlink;
            // Symlinked dir: plain, trailing '/', trailing '/.'
            let link_dir = root.join("link-skill");
            symlink(&skill_dir, &link_dir).unwrap();
            assert!(load_skill_spec(&link_dir).is_err());
            assert!(load_skill_spec(Path::new(&format!("{}/", link_dir.display()))).is_err());
            assert!(load_skill_spec(Path::new(&format!("{}/.", link_dir.display()))).is_err());

            // Linked parent when passing SKILL.md directly.
            assert!(load_skill_spec(&link_dir.join("SKILL.md")).is_err());

            // Symlinked SKILL.md inside real dir.
            let sym_md_dir = root.join("sym-md-dir");
            fs::create_dir(&sym_md_dir).unwrap();
            symlink(&skill_md, sym_md_dir.join("SKILL.md")).unwrap();
            assert!(load_skill_spec(&sym_md_dir).is_err());
            assert!(load_skill_spec(&sym_md_dir.join("SKILL.md")).is_err());

            // Symlinked cases.json.
            let link_cases = root.join("link-cases.json");
            symlink(&cases_json, &link_cases).unwrap();
            assert!(load_cases(&link_cases).is_err());

            // Named pipe (FIFO) and /dev/zero must fail immediately without hanging.
            let fifo_dir = root.join("fifo-dir");
            fs::create_dir(&fifo_dir).unwrap();
            let fifo_skill = fifo_dir.join("SKILL.md");
            assert!(std::process::Command::new("/usr/bin/mkfifo")
                .arg(&fifo_skill)
                .status()
                .unwrap()
                .success());
            assert!(load_skill_spec(&fifo_dir).is_err());
            assert!(load_skill_spec(&fifo_skill).is_err());
            assert!(load_cases(&fifo_skill).is_err());

            if Path::new("/dev/zero").exists() {
                assert!(load_skill_spec(Path::new("/dev/zero")).is_err());
                assert!(load_cases(Path::new("/dev/zero")).is_err());
            }
        }
    }
}
