//! Minimal sanitized environment, executable path resolution, and quiet command helpers.
#![forbid(unsafe_code)]

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::process::{Command, Output, Stdio};

/// Default `PATH` assigned when the parent environment lacks a non-empty value.
pub const DEFAULT_PATH_ENV: &str = "/usr/bin:/bin";
/// Default `LANG` assigned when the parent environment lacks a non-empty value.
pub const DEFAULT_LANG_ENV: &str = "C.UTF-8";

const ALLOWED_AUTH_ENV_VARS: &[&str] = &[
    "ANTHROPIC_API_KEY",
    "ANTHROPIC_AUTH_TOKEN",
    "CLAUDE_CODE_OAUTH_TOKEN",
];

/// Specification for constructing the minimal environment of an isolated subprocess.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct SanitizedEnvSpec<'a> {
    /// Scratch directory assigned to `HOME`.
    pub scratch_home: &'a Path,
    /// Scratch directory assigned to `TMPDIR`.
    pub scratch_tmp: &'a Path,
    /// Scratch directory assigned to `XDG_CONFIG_HOME` and `CLAUDE_CONFIG_DIR`.
    pub scratch_config: &'a Path,
    /// Optional single sign-in variable name copied from `parent_env` if present.
    pub auth_env_var: Option<&'a str>,
}

/// Build the minimal allow-listed environment map for isolated command execution.
pub fn build_sanitized_env(
    spec: &SanitizedEnvSpec<'_>,
    parent_env: &BTreeMap<String, String>,
) -> Result<BTreeMap<String, String>, String> {
    let home = clean_env_path(spec.scratch_home, "HOME")?;
    let tmp = clean_env_path(spec.scratch_tmp, "TMPDIR")?;
    let config = clean_env_path(spec.scratch_config, "CLAUDE_CONFIG_DIR")?;
    let path_val = pick_clean_env(parent_env, "PATH", DEFAULT_PATH_ENV)?;
    if std::env::split_paths(&path_val).any(|entry| !entry.is_absolute()) {
        return Err("PATH entries must be absolute and non-empty".to_owned());
    }
    let lang_val = pick_clean_env(parent_env, "LANG", DEFAULT_LANG_ENV)?;
    let mut env = BTreeMap::from([
        ("PATH".to_owned(), path_val),
        ("HOME".to_owned(), home),
        ("TMPDIR".to_owned(), tmp),
        ("LANG".to_owned(), lang_val),
        ("XDG_CONFIG_HOME".to_owned(), config.clone()),
        ("CLAUDE_CONFIG_DIR".to_owned(), config),
    ]);
    if let Some(auth_name) = spec.auth_env_var {
        if !ALLOWED_AUTH_ENV_VARS.contains(&auth_name) {
            return Err(format!("disallowed auth env variable '{auth_name}'"));
        }
        if let Some(val) = parent_env.get(auth_name).filter(|v| !v.is_empty()) {
            env.insert(auth_name.to_owned(), check_no_nul(val, auth_name)?);
        }
    }
    Ok(env)
}

/// Reject strings containing NUL bytes and return an owned copy.
pub fn check_no_nul(value: &str, label: &str) -> Result<String, String> {
    if value.contains('\0') {
        return Err(format!("{label} value contains NUL byte"));
    }
    Ok(value.to_owned())
}

/// Resolve relative executable paths containing directory components against caller `cwd`.
///
/// Bare command names (such as `claude`) are returned unchanged so `PATH` lookup still works.
pub fn resolve_executable_path(bin: &Path) -> Result<PathBuf, String> {
    if bin.as_os_str().is_empty() {
        return Err("command binary must not be empty".to_owned());
    }
    if bin.is_relative() && bin.components().count() > 1 {
        let cwd = std::env::current_dir()
            .map_err(|err| format!("cannot read current dir for '{}': {err}", bin.display()))?;
        return Ok(cwd.join(bin));
    }
    Ok(bin.to_path_buf())
}

/// Run a trusted helper command with a cleared environment and captured stdout/stderr.
pub fn run_quiet_cmd(bin: &Path, args: &[&str]) -> Result<Output, String> {
    let exe = bin.display();
    Command::new(bin)
        .env_clear()
        .args(args)
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .output()
        .map_err(|err| format!("failed to execute {exe} {}: {err}", args.join(" ")))
}

/// Format a non-zero helper command status with its lossy-decoded trimmed stderr.
pub fn cmd_err(label: &str, output: &Output) -> String {
    format!(
        "{label} failed ({}): {}",
        output.status,
        String::from_utf8_lossy(&output.stderr).trim()
    )
}

fn clean_env_path(path: &Path, label: &str) -> Result<String, String> {
    let text = path
        .to_str()
        .filter(|text| !text.is_empty())
        .ok_or_else(|| format!("{label} path must be non-empty UTF-8"))?;
    if !path.is_absolute() {
        return Err(format!("{label} path must be absolute"));
    }
    check_no_nul(text, label)
}

fn pick_clean_env(
    env: &BTreeMap<String, String>,
    key: &str,
    default: &str,
) -> Result<String, String> {
    let value = env
        .get(key)
        .filter(|val| !val.is_empty())
        .map_or(default, String::as_str);
    check_no_nul(value, key)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn sanitized_env_strips_secrets_isolates_paths_and_rejects_bad_inputs() {
        let parent = BTreeMap::from([
            ("PATH".to_owned(), "/custom/bin:/usr/bin".to_owned()),
            ("LANG".to_owned(), "en_US.UTF-8".to_owned()),
            ("SECRET_TOKEN_XYZ".to_owned(), "do-not-leak".to_owned()),
            ("ANTHROPIC_API_KEY".to_owned(), "key-placeholder".to_owned()),
            ("HOME".to_owned(), "/real/home".to_owned()),
        ]);
        let spec = SanitizedEnvSpec {
            scratch_home: Path::new("/tmp/s/home"),
            scratch_tmp: Path::new("/tmp/s/tmp"),
            scratch_config: Path::new("/tmp/s/config"),
            auth_env_var: Some("ANTHROPIC_API_KEY"),
        };
        let env = build_sanitized_env(&spec, &parent).unwrap();
        assert_eq!(env.len(), 7);
        assert!(!env.contains_key("SECRET_TOKEN_XYZ"));
        assert_eq!(env["HOME"], "/tmp/s/home");
        assert_eq!(env["TMPDIR"], "/tmp/s/tmp");
        assert_eq!(env["XDG_CONFIG_HOME"], "/tmp/s/config");
        assert_eq!(env["CLAUDE_CONFIG_DIR"], "/tmp/s/config");
        assert_eq!(env["ANTHROPIC_API_KEY"], "key-placeholder");

        let fallback = build_sanitized_env(&spec, &BTreeMap::new()).unwrap();
        assert_eq!(fallback.len(), 6);
        assert_eq!(fallback["PATH"], DEFAULT_PATH_ENV);
        assert_eq!(fallback["LANG"], DEFAULT_LANG_ENV);

        let bad_auth = [
            "",
            "BASH_ENV",
            "NODE_OPTIONS",
            "PYTHONSTARTUP",
            "ANTHROPIC_*",
            "HOME",
            "PATH",
            "LD_PRELOAD",
            "DYLD_INSERT_LIBRARIES",
        ];
        for bad in bad_auth {
            let bad_spec = SanitizedEnvSpec {
                auth_env_var: Some(bad),
                ..spec.clone()
            };
            assert!(build_sanitized_env(&bad_spec, &parent).is_err(), "{bad}");
        }

        let nul_parent = BTreeMap::from([("ANTHROPIC_API_KEY".to_owned(), "a\0b".to_owned())]);
        assert!(build_sanitized_env(&spec, &nul_parent)
            .unwrap_err()
            .contains("NUL"));
        let nul_path = Path::new("/tmp/a\0b");
        let nul_spec = SanitizedEnvSpec {
            scratch_home: nul_path,
            ..spec.clone()
        };
        assert!(build_sanitized_env(&nul_spec, &BTreeMap::new())
            .unwrap_err()
            .contains("NUL"));

        for bad_path in [":/usr/bin", "/usr/bin:", "./bin:/usr/bin", ".:/usr/bin"] {
            let bad_parent = BTreeMap::from([("PATH".to_owned(), bad_path.to_owned())]);
            assert!(
                build_sanitized_env(&spec, &bad_parent)
                    .unwrap_err()
                    .contains("PATH entries must be absolute"),
                "{bad_path}"
            );
        }

        let rel_config = SanitizedEnvSpec {
            scratch_config: Path::new("relative/config"),
            ..spec.clone()
        };
        assert!(build_sanitized_env(&rel_config, &BTreeMap::new())
            .unwrap_err()
            .contains("absolute"));
        let rel_home = SanitizedEnvSpec {
            scratch_home: Path::new("relative/home"),
            ..spec.clone()
        };
        assert!(build_sanitized_env(&rel_home, &BTreeMap::new())
            .unwrap_err()
            .contains("absolute"));

        #[cfg(unix)]
        {
            use std::ffi::OsStr;
            use std::os::unix::ffi::OsStrExt;
            let bad_utf8 = Path::new(OsStr::from_bytes(b"\xff\xfe"));
            let bad_spec = SanitizedEnvSpec {
                scratch_home: bad_utf8,
                ..spec
            };
            assert!(build_sanitized_env(&bad_spec, &BTreeMap::new())
                .unwrap_err()
                .contains("UTF-8"));
        }
    }

    #[test]
    fn resolve_executable_path_handles_bare_relative_absolute_and_empty() {
        assert!(resolve_executable_path(Path::new("")).is_err());
        let bare = Path::new("claude");
        assert_eq!(resolve_executable_path(bare).unwrap(), bare);
        let abs = Path::new("/usr/bin/env");
        assert_eq!(resolve_executable_path(abs).unwrap(), abs);

        let cwd = std::env::current_dir().unwrap();
        assert_eq!(
            resolve_executable_path(Path::new("./bin/claude")).unwrap(),
            cwd.join("./bin/claude")
        );
        assert_eq!(
            resolve_executable_path(Path::new("tools/claude")).unwrap(),
            cwd.join("tools/claude")
        );
    }

    #[cfg(unix)]
    #[test]
    fn run_quiet_cmd_and_cmd_err_handle_bad_bytes_huge_input_missing_and_killed() {
        use std::fs;
        use std::io::ErrorKind;
        use std::os::unix::fs::PermissionsExt;
        use std::sync::atomic::{AtomicU64, Ordering};
        static NEXT_ID: AtomicU64 = AtomicU64::new(0);
        struct Guard(PathBuf);
        impl Drop for Guard {
            fn drop(&mut self) {
                let _ = fs::remove_dir_all(&self.0);
            }
        }
        let dir = loop {
            let seq = NEXT_ID.fetch_add(1, Ordering::Relaxed);
            let path =
                std::env::temp_dir().join(format!("coco-env-test-{}-{seq}", std::process::id()));
            match fs::create_dir(&path) {
                Ok(()) => break Guard(path),
                Err(err) if err.kind() == ErrorKind::AlreadyExists => continue,
                Err(err) => panic!("failed to create test dir {}: {err}", path.display()),
            }
        };

        let make_script = |name: &str, body: &str| {
            let path = dir.0.join(name);
            fs::write(&path, body).unwrap();
            fs::set_permissions(&path, fs::Permissions::from_mode(0o700)).unwrap();
            path
        };

        let missing = dir.0.join("missing-dir").join("no-such-bin");
        assert!(run_quiet_cmd(&missing, &[])
            .unwrap_err()
            .contains("failed to execute"));

        let bad_bytes = make_script(
            "bad-bytes",
            "#!/bin/sh\nprintf '\\377\\376'\nprintf '\\377err\\n' >&2\nexit 7\n",
        );
        let out = run_quiet_cmd(&bad_bytes, &[]).unwrap();
        assert_eq!(out.status.code(), Some(7));
        assert_eq!(out.stdout, [0xff, 0xfe]);
        assert!(cmd_err("bad-bytes", &out).contains("bad-bytes failed"));

        let huge = make_script("huge", "#!/bin/sh\n/usr/bin/head -c 65536 /dev/zero\n");
        let huge_out = run_quiet_cmd(&huge, &[]).unwrap();
        assert!(huge_out.status.success());
        assert_eq!(huge_out.stdout.len(), 65_536);

        let killed = make_script("killed", "#!/bin/sh\n/bin/kill -TERM $$\n");
        let killed_out = run_quiet_cmd(&killed, &[]).unwrap();
        assert!(!killed_out.status.success());
        assert!(cmd_err("killed", &killed_out).contains("killed failed"));

        let env_check = make_script("env-check", "#!/bin/sh\n/usr/bin/env\n");
        let env_out = run_quiet_cmd(&env_check, &[]).unwrap();
        assert!(env_out.status.success());
        let env_text = String::from_utf8_lossy(&env_out.stdout);
        assert!(!env_text.contains("HOME=") && !env_text.contains("PATH="));
    }
}
