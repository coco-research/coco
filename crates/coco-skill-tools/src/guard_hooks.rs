//! Fail-closed `guard-config` and `guard-destructive` PreToolUse hooks (stdlib only).
#![forbid(unsafe_code)]

use std::collections::{BTreeMap, VecDeque};
use std::fmt::Write as _;
use std::fs::{self, File};
use std::io::{ErrorKind, Read};
use std::path::{Component, Path, PathBuf};

use coco_core::json::{parse_json, JsonError, JsonValue, MAX_CLI_JSON_BYTES, MAX_HOOK_JSON_BYTES};

use crate::CliOutput;

const CONFIG_USAGE: &str = "usage: coco-skill-tools guard-config [--project-root <dir>]";
const DESTRUCTIVE_USAGE: &str = "usage: coco-skill-tools guard-destructive [--project-root <dir>]";
const COCO_DIR_NAME: &str = ".coco";
const CONFIG_FILE_NAME: &str = "guard.json";
const CONFIG_RELATIVE_PATH: &str = ".coco/guard.json";
const BYPASS_ENV_VAR: &str = "COCO_GUARD_ALLOW";
const KNOWN_CONFIG_KEYS: &[&str] = &["protected_paths", "production_markers"];
const READ_ONLY_TOOLS: &[&str] = &["Read", "Grep", "Glob"];
const EDIT_TOOLS: &[&str] = &["Edit", "Write", "MultiEdit", "NotebookEdit"];
const MAX_SYMLINK_HOPS: usize = 40;
const MAX_SHELL_NESTING: usize = 4;

/// Which guard policy to enforce.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum GuardMode {
    /// Block modifications to configured `protected_paths`.
    Config,
    /// Block destructive shell commands and configured `production_markers`.
    Destructive,
}

impl GuardMode {
    fn name(self) -> &'static str {
        match self {
            Self::Config => "guard-config",
            Self::Destructive => "guard-destructive",
        }
    }

    fn usage(self) -> &'static str {
        match self {
            Self::Config => CONFIG_USAGE,
            Self::Destructive => DESTRUCTIVE_USAGE,
        }
    }
}

/// Normalized relative path entry from `protected_paths` in `.coco/guard.json`.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct ProtectedPath {
    /// Normalized forward-slash relative path without leading `./` or trailing `/`.
    pub normalized: String,
    /// True when the configured entry ended with `/` and must match as a directory prefix.
    pub dir_prefix: bool,
}

/// Parsed configuration loaded from `.coco/guard.json`.
#[derive(Clone, Debug, Default, Eq, PartialEq)]
pub struct GuardConfig {
    /// Relative paths protected from edits and mutating shell commands by `guard-config`.
    pub protected_paths: Vec<ProtectedPath>,
    /// Case-insensitive substrings blocked in shell commands by `guard-destructive`.
    pub production_markers: Vec<String>,
}

struct ParsedArgs {
    project_root: Option<PathBuf>,
    show_help: bool,
}

struct LoadedConfig {
    canonical_root: PathBuf,
    config: GuardConfig,
}

struct ToolCallPayload {
    tool_name: String,
    tool_input: BTreeMap<String, JsonValue>,
}

#[derive(Clone, Debug, Eq, PartialEq)]
enum ShellToken {
    Word(String),
    Redirect,
    Separator,
}

#[derive(Clone, Debug, Eq, PartialEq)]
enum SegmentItem {
    Word(String),
    RedirectTarget(String),
}

struct WorkingDirState {
    current_dir: PathBuf,
    unknown: bool,
}

impl WorkingDirState {
    fn new(canonical_root: &Path) -> Self {
        Self {
            current_dir: canonical_root.to_path_buf(),
            unknown: false,
        }
    }
}

/// Return whether the CLI entry point should read bounded stdin bytes for `args`.
pub fn should_read_stdin(args: &[String]) -> bool {
    let Some((first, rest)) = args.split_first() else {
        return false;
    };
    let mode = match first.as_str() {
        "guard-config" => GuardMode::Config,
        "guard-destructive" => GuardMode::Destructive,
        _ => return false,
    };
    let Ok(parsed) = parse_args(mode, rest) else {
        return false;
    };
    if parsed.show_help || is_bypassed(mode) {
        return false;
    }
    let project_root = match parsed.project_root {
        Some(path) => path,
        None => match std::env::current_dir() {
            Ok(path) => path,
            Err(_) => return false,
        },
    };
    let coco_dir = project_root.join(COCO_DIR_NAME);
    let Ok(dir_meta) = fs::symlink_metadata(&coco_dir) else {
        return false;
    };
    if dir_meta.file_type().is_symlink() || !dir_meta.is_dir() {
        return false;
    }
    let config_path = coco_dir.join(CONFIG_FILE_NAME);
    let Ok(config_meta) = fs::symlink_metadata(&config_path) else {
        return false;
    };
    !config_meta.file_type().is_symlink() && config_meta.is_file()
}

/// Execute the `guard-config` subcommand against `args` and raw PreToolUse `stdin`.
pub fn run_config_cli(args: &[String], stdin: &[u8]) -> CliOutput {
    run_cli(GuardMode::Config, args, stdin)
}

/// Execute the `guard-destructive` subcommand against `args` and raw PreToolUse `stdin`.
pub fn run_destructive_cli(args: &[String], stdin: &[u8]) -> CliOutput {
    run_cli(GuardMode::Destructive, args, stdin)
}

/// Execute the selected guard subcommand against `args` and raw PreToolUse `stdin`.
pub fn run_cli(mode: GuardMode, args: &[String], stdin: &[u8]) -> CliOutput {
    let parsed = match parse_args(mode, args) {
        Ok(parsed) => parsed,
        Err(error) => return CliOutput::error(escape_stderr_text(&error)),
    };
    if parsed.show_help {
        return CliOutput::ok(mode.usage().to_owned());
    }
    if is_bypassed(mode) {
        return CliOutput::silent_ok();
    }
    let project_root = match parsed.project_root {
        Some(path) => path,
        None => match std::env::current_dir() {
            Ok(path) => path,
            Err(error) => {
                return CliOutput::error(escape_stderr_text(&format!(
                    "cannot determine current directory: {error}"
                )));
            }
        },
    };
    match enforce_guard(mode, &project_root, stdin) {
        Ok(()) => CliOutput::silent_ok(),
        Err(error) => CliOutput::error(escape_stderr_text(&error)),
    }
}

/// Return whether `raw_value` of `COCO_GUARD_ALLOW` explicitly bypasses `mode`.
pub fn is_bypass_value(mode: GuardMode, raw_value: &str) -> bool {
    let normalized = raw_value.trim().to_ascii_lowercase();
    match mode {
        GuardMode::Config => normalized == "config" || normalized == "all",
        GuardMode::Destructive => normalized == "destructive" || normalized == "all",
    }
}

fn is_bypassed(mode: GuardMode) -> bool {
    let Some(raw_value) = std::env::var_os(BYPASS_ENV_VAR) else {
        return false;
    };
    let Some(text) = raw_value.to_str() else {
        return false;
    };
    is_bypass_value(mode, text)
}

fn parse_args(mode: GuardMode, args: &[String]) -> Result<ParsedArgs, String> {
    let mut project_root: Option<PathBuf> = None;
    let mut index = 0usize;

    while index < args.len() {
        match args[index].as_str() {
            "-h" | "--help" => {
                return Ok(ParsedArgs {
                    project_root: None,
                    show_help: true,
                });
            }
            "--project-root" => {
                if project_root.is_some() {
                    return Err(format!(
                        "duplicate --project-root argument for {} (run with --help for usage)",
                        mode.name()
                    ));
                }
                let Some(value) = args.get(index + 1) else {
                    return Err(
                        "missing value for --project-root (run with --help for usage)".to_owned(),
                    );
                };
                if value.is_empty() {
                    return Err(
                        "--project-root must not be empty (run with --help for usage)".to_owned(),
                    );
                }
                project_root = Some(PathBuf::from(value));
                index += 2;
            }
            other => {
                return Err(format!(
                    "unknown argument for {}: {other} (run with --help for usage)",
                    mode.name()
                ));
            }
        }
    }

    Ok(ParsedArgs {
        project_root,
        show_help: false,
    })
}

fn enforce_guard(mode: GuardMode, project_root: &Path, stdin: &[u8]) -> Result<(), String> {
    let loaded = load_guard_config(project_root)?;
    let payload = parse_tool_call_payload(stdin)?;

    if READ_ONLY_TOOLS.contains(&payload.tool_name.as_str()) {
        return Ok(());
    }

    match mode {
        GuardMode::Config => enforce_config_guard(&loaded, &payload),
        GuardMode::Destructive => enforce_destructive_guard(&loaded, &payload),
    }
}

fn load_guard_config(project_root: &Path) -> Result<LoadedConfig, String> {
    let root_meta = fs::metadata(project_root).map_err(|error| {
        format!(
            "cannot load {CONFIG_RELATIVE_PATH}: project root {} is unavailable: {error}",
            project_root.display()
        )
    })?;
    if !root_meta.is_dir() {
        return Err(format!(
            "cannot load {CONFIG_RELATIVE_PATH}: project root {} is not a directory",
            project_root.display()
        ));
    }
    let canonical_root = fs::canonicalize(project_root).map_err(|error| {
        format!(
            "cannot load {CONFIG_RELATIVE_PATH}: failed to resolve project root {}: {error}",
            project_root.display()
        )
    })?;

    let coco_dir = project_root.join(COCO_DIR_NAME);
    let dir_meta = fs::symlink_metadata(&coco_dir).map_err(|error| match error.kind() {
        ErrorKind::NotFound => {
            format!("missing {CONFIG_RELATIVE_PATH}: directory {COCO_DIR_NAME} does not exist")
        }
        _ => {
            format!("cannot inspect {COCO_DIR_NAME} while loading {CONFIG_RELATIVE_PATH}: {error}")
        }
    })?;
    if dir_meta.file_type().is_symlink() {
        return Err(format!(
            "{COCO_DIR_NAME} must not be a symlink while loading {CONFIG_RELATIVE_PATH}"
        ));
    }
    if !dir_meta.is_dir() {
        return Err(format!(
            "{COCO_DIR_NAME} must be a directory while loading {CONFIG_RELATIVE_PATH}"
        ));
    }

    let config_path = coco_dir.join(CONFIG_FILE_NAME);
    let config_meta = fs::symlink_metadata(&config_path).map_err(|error| match error.kind() {
        ErrorKind::NotFound => format!("missing {CONFIG_RELATIVE_PATH}"),
        _ => format!("cannot inspect {CONFIG_RELATIVE_PATH}: {error}"),
    })?;
    if config_meta.file_type().is_symlink() {
        return Err(format!("{CONFIG_RELATIVE_PATH} must not be a symlink"));
    }
    if !config_meta.is_file() {
        return Err(format!("{CONFIG_RELATIVE_PATH} must be a regular file"));
    }

    let bytes = read_bounded_regular_file(&config_path, MAX_HOOK_JSON_BYTES)?;
    let config = parse_guard_config(&bytes)?;
    Ok(LoadedConfig {
        canonical_root,
        config,
    })
}

fn read_bounded_regular_file(path: &Path, max_bytes: usize) -> Result<Vec<u8>, String> {
    let file = File::open(path)
        .map_err(|error| format!("failed to open {CONFIG_RELATIVE_PATH}: {error}"))?;
    let metadata = file
        .metadata()
        .map_err(|error| format!("failed to inspect {CONFIG_RELATIVE_PATH}: {error}"))?;
    if !metadata.is_file() {
        return Err(format!("{CONFIG_RELATIVE_PATH} must be a regular file"));
    }
    let max_read_bytes = (max_bytes as u64).saturating_add(1);
    let mut bytes = Vec::new();
    file.take(max_read_bytes)
        .read_to_end(&mut bytes)
        .map_err(|error| format!("failed to read {CONFIG_RELATIVE_PATH}: {error}"))?;
    Ok(bytes)
}

/// Parse and validate `.coco/guard.json` bytes into a [`GuardConfig`].
pub fn parse_guard_config(bytes: &[u8]) -> Result<GuardConfig, String> {
    let value = parse_json(bytes, MAX_HOOK_JSON_BYTES)
        .map_err(|error| format!("invalid {CONFIG_RELATIVE_PATH}: {error}"))?;
    let object = value
        .as_object()
        .ok_or_else(|| format!("invalid {CONFIG_RELATIVE_PATH}: root must be a JSON object"))?;

    for key in object.keys() {
        if !KNOWN_CONFIG_KEYS.contains(&key.as_str()) {
            return Err(format!(
                "invalid {CONFIG_RELATIVE_PATH}: unknown setting \"{key}\""
            ));
        }
    }

    let protected_paths = match object.get("protected_paths") {
        Some(value) => parse_protected_paths(value)?,
        None => Vec::new(),
    };
    let production_markers = match object.get("production_markers") {
        Some(value) => parse_production_markers(value)?,
        None => Vec::new(),
    };

    Ok(GuardConfig {
        protected_paths,
        production_markers,
    })
}

fn parse_protected_paths(value: &JsonValue) -> Result<Vec<ProtectedPath>, String> {
    let items = value.as_array().ok_or_else(|| {
        format!("invalid {CONFIG_RELATIVE_PATH}: protected_paths must be an array of strings")
    })?;
    let mut paths = Vec::with_capacity(items.len());
    for item in items {
        let raw = item.as_str().ok_or_else(|| {
            format!("invalid {CONFIG_RELATIVE_PATH}: protected_paths entries must be strings")
        })?;
        paths.push(validate_protected_path(raw)?);
    }
    Ok(paths)
}

fn validate_protected_path(raw: &str) -> Result<ProtectedPath, String> {
    if raw.is_empty() || raw.trim().is_empty() {
        return Err(format!(
            "invalid {CONFIG_RELATIVE_PATH}: protected_paths entry must not be empty"
        ));
    }
    if contains_control_or_invisible(raw) {
        return Err(format!(
            "invalid {CONFIG_RELATIVE_PATH}: protected_paths entry \"{raw}\" must not contain control or invisible characters"
        ));
    }
    if is_absolute_path_text(raw) {
        return Err(format!(
            "invalid {CONFIG_RELATIVE_PATH}: protected_paths entry \"{raw}\" must be relative"
        ));
    }

    let dir_prefix = raw.ends_with('/') || raw.ends_with('\\');
    let mut segments = Vec::new();
    for segment in raw.split(['/', '\\']) {
        if segment.is_empty() || segment == "." {
            continue;
        }
        if segment == ".." {
            return Err(format!(
                "invalid {CONFIG_RELATIVE_PATH}: protected_paths entry \"{raw}\" must not contain path traversal '..'"
            ));
        }
        segments.push(segment);
    }

    if segments.is_empty() {
        return Err(format!(
            "invalid {CONFIG_RELATIVE_PATH}: protected_paths entry \"{raw}\" must not resolve to '.'"
        ));
    }

    Ok(ProtectedPath {
        normalized: segments.join("/"),
        dir_prefix,
    })
}

fn parse_production_markers(value: &JsonValue) -> Result<Vec<String>, String> {
    let items = value.as_array().ok_or_else(|| {
        format!("invalid {CONFIG_RELATIVE_PATH}: production_markers must be an array of strings")
    })?;
    let mut markers = Vec::with_capacity(items.len());
    for item in items {
        let raw = item.as_str().ok_or_else(|| {
            format!("invalid {CONFIG_RELATIVE_PATH}: production_markers entries must be strings")
        })?;
        let cleaned = strip_invisible_unicode(raw);
        if cleaned.trim().is_empty() {
            return Err(format!(
                "invalid {CONFIG_RELATIVE_PATH}: production_markers entry must not be empty"
            ));
        }
        markers.push(cleaned);
    }
    Ok(markers)
}

fn parse_tool_call_payload(stdin: &[u8]) -> Result<ToolCallPayload, String> {
    let value = parse_json(stdin, MAX_CLI_JSON_BYTES).map_err(|error| match error {
        JsonError::InputTooLarge { .. } => format!("PreToolUse payload too large: {error}"),
        other => format!("invalid PreToolUse payload: {other}"),
    })?;
    let object = value
        .as_object()
        .ok_or_else(|| "invalid PreToolUse payload: root must be a JSON object".to_owned())?;
    let tool_name = object
        .get("tool_name")
        .and_then(JsonValue::as_str)
        .filter(|name| !name.trim().is_empty())
        .ok_or_else(|| {
            "invalid PreToolUse payload: tool_name must be a non-empty string".to_owned()
        })?
        .to_owned();
    if contains_control_or_invisible(&tool_name) {
        return Err(format!(
            "invalid PreToolUse payload: tool_name \"{tool_name}\" must not contain control or invisible characters"
        ));
    }
    let tool_input = object
        .get("tool_input")
        .and_then(JsonValue::as_object)
        .ok_or_else(|| "invalid PreToolUse payload: tool_input must be a JSON object".to_owned())?
        .clone();

    Ok(ToolCallPayload {
        tool_name,
        tool_input,
    })
}

/// Escape terminal control characters and invisible, bidi, or tag Unicode as `<U+XXXX>`.
pub fn escape_stderr_text(text: &str) -> String {
    let mut escaped = String::with_capacity(text.len());
    for character in text.chars() {
        if is_terminal_control(character) || is_invisible_or_bidi_or_tag(character) {
            let _ = write!(escaped, "<U+{:04X}>", character as u32);
        } else {
            escaped.push(character);
        }
    }
    escaped
}

/// Strip invisible, bidi, and tag Unicode characters and join backslash line continuations.
pub fn normalize_command(raw: &str) -> String {
    let stripped = strip_invisible_unicode(raw);
    let mut joined = String::with_capacity(stripped.len());
    let mut chars = stripped.chars().peekable();
    while let Some(character) = chars.next() {
        if character == '\\' {
            if matches!(chars.peek(), Some('\n')) {
                let _ = chars.next();
                continue;
            }
            if matches!(chars.peek(), Some('\r')) {
                let _ = chars.next();
                if matches!(chars.peek(), Some('\n')) {
                    let _ = chars.next();
                }
                continue;
            }
        }
        joined.push(character);
    }
    joined
}

fn strip_invisible_unicode(raw: &str) -> String {
    raw.chars()
        .filter(|character| !is_invisible_or_bidi_or_tag(*character))
        .collect()
}

fn contains_control_or_invisible(text: &str) -> bool {
    text.chars()
        .any(|character| is_terminal_control(character) || is_invisible_or_bidi_or_tag(character))
}

fn is_terminal_control(character: char) -> bool {
    let code = character as u32;
    code <= 0x1F || (0x7F..=0x9F).contains(&code)
}

fn is_invisible_or_bidi_or_tag(character: char) -> bool {
    matches!(
        character,
        '\u{00AD}'
            | '\u{061C}'
            | '\u{180E}'
            | '\u{200B}'..='\u{200F}'
            | '\u{202A}'..='\u{202E}'
            | '\u{2060}'..='\u{2069}'
            | '\u{3164}'
            | '\u{FEFF}'
            | '\u{E0000}'..='\u{E007F}'
            | '\u{E0100}'..='\u{E01EF}'
    )
}

fn is_absolute_path_text(raw: &str) -> bool {
    if raw.starts_with('/') || raw.starts_with('\\') || Path::new(raw).is_absolute() {
        return true;
    }
    let bytes = raw.as_bytes();
    bytes.len() >= 3
        && bytes[0].is_ascii_alphabetic()
        && bytes[1] == b':'
        && (bytes[2] == b'\\' || bytes[2] == b'/')
}

fn normalize_lexical(path: &Path) -> PathBuf {
    let mut normalized = PathBuf::new();
    for component in path.components() {
        match component {
            Component::Prefix(prefix) => normalized.push(prefix.as_os_str()),
            Component::RootDir => normalized.push(component.as_os_str()),
            Component::CurDir => {}
            Component::ParentDir => {
                if matches!(
                    normalized.components().next_back(),
                    Some(Component::Normal(_))
                ) {
                    normalized.pop();
                }
            }
            Component::Normal(segment) => normalized.push(segment),
        }
    }
    if normalized.as_os_str().is_empty() {
        normalized.push(".");
    }
    normalized
}

fn expand_tilde_path(raw: &str) -> Option<PathBuf> {
    let home = std::env::var_os("HOME")?;
    if raw == "~" {
        return Some(PathBuf::from(home));
    }
    if let Some(rest) = raw.strip_prefix("~/") {
        return Some(PathBuf::from(home).join(rest));
    }
    None
}

fn resolve_candidate_paths(base_dir: &Path, raw: &str) -> Result<(PathBuf, PathBuf), String> {
    let expanded = expand_tilde_path(raw);
    let lexical_input = match &expanded {
        Some(path) => path.clone(),
        None if Path::new(raw).is_absolute() => PathBuf::from(raw),
        None => base_dir.join(raw),
    };
    let lexical = normalize_lexical(&lexical_input);

    let (mut current, initial_components): (PathBuf, VecDeque<PathBuf>) = match &expanded {
        Some(path) => (
            PathBuf::new(),
            path.components()
                .map(|component| PathBuf::from(component.as_os_str()))
                .collect(),
        ),
        None if Path::new(raw).is_absolute() => (
            PathBuf::new(),
            Path::new(raw)
                .components()
                .map(|component| PathBuf::from(component.as_os_str()))
                .collect(),
        ),
        None => (
            base_dir.to_path_buf(),
            Path::new(raw)
                .components()
                .map(|component| PathBuf::from(component.as_os_str()))
                .collect(),
        ),
    };

    let mut pending = initial_components;
    let mut symlink_hops = 0usize;
    let mut resolve_symlinks = true;

    while let Some(component_buf) = pending.pop_front() {
        let component_path = component_buf.as_path();
        if component_path == Path::new(".") {
            continue;
        }
        if component_path == Path::new("..") {
            if matches!(current.components().next_back(), Some(Component::Normal(_))) {
                current.pop();
            }
            continue;
        }
        if component_path.is_absolute() {
            current.push(component_path);
            continue;
        }

        current.push(component_path);
        if !resolve_symlinks {
            continue;
        }

        match fs::symlink_metadata(&current) {
            Ok(metadata) if metadata.file_type().is_symlink() => {
                symlink_hops += 1;
                if symlink_hops > MAX_SYMLINK_HOPS {
                    return Err(format!(
                        "symlink loop detected while resolving path \"{raw}\""
                    ));
                }
                let target = fs::read_link(&current).map_err(|error| {
                    format!("failed to read symlink while resolving path \"{raw}\": {error}")
                })?;
                if target.is_absolute() {
                    current.clear();
                } else {
                    current.pop();
                }
                let target_components: Vec<PathBuf> = target
                    .components()
                    .map(|component| PathBuf::from(component.as_os_str()))
                    .collect();
                for part in target_components.into_iter().rev() {
                    pending.push_front(part);
                }
            }
            Ok(_) => {}
            Err(error) if error.kind() == ErrorKind::NotFound => {
                resolve_symlinks = false;
            }
            Err(error) if error.kind() == ErrorKind::NotADirectory => {
                resolve_symlinks = false;
            }
            Err(error) => {
                return Err(format!("failed to resolve path \"{raw}\": {error}"));
            }
        }
    }

    let resolved = normalize_lexical(&current);
    Ok((lexical, resolved))
}

fn enforce_config_guard(loaded: &LoadedConfig, payload: &ToolCallPayload) -> Result<(), String> {
    if EDIT_TOOLS.contains(&payload.tool_name.as_str()) {
        let targets = extract_edit_targets(&payload.tool_name, &payload.tool_input)?;
        for target in targets {
            if let Some(matched) = find_protected_match(loaded, &loaded.canonical_root, &target)? {
                return Err(format!(
                    "blocked by guard-config: {} targets protected path \"{matched}\"",
                    payload.tool_name
                ));
            }
        }
        return Ok(());
    }

    if payload.tool_name == "Bash" {
        let command = required_command(&payload.tool_input)?;
        if loaded.config.protected_paths.is_empty() {
            return Ok(());
        }
        check_bash_config_writes(loaded, command, 0)?;
    }

    Ok(())
}

fn extract_edit_targets(
    tool_name: &str,
    tool_input: &BTreeMap<String, JsonValue>,
) -> Result<Vec<String>, String> {
    let mut targets = Vec::new();
    for field in ["file_path", "path", "notebook_path"] {
        if let Some(value) = tool_input.get(field) {
            let path = value.as_str().ok_or_else(|| {
                format!("invalid PreToolUse payload: {tool_name} field {field} must be a string")
            })?;
            push_checked_target(&mut targets, tool_name, path)?;
        }
    }

    if let Some(edits_value) = tool_input.get("edits") {
        let edits = edits_value.as_array().ok_or_else(|| {
            format!("invalid PreToolUse payload: {tool_name} field edits must be an array")
        })?;
        for edit_item in edits {
            let edit_object = edit_item.as_object().ok_or_else(|| {
                format!(
                    "invalid PreToolUse payload: {tool_name} edits entries must be JSON objects"
                )
            })?;
            for field in ["file_path", "path"] {
                if let Some(value) = edit_object.get(field) {
                    let path = value.as_str().ok_or_else(|| {
                        format!(
                            "invalid PreToolUse payload: {tool_name} edits.{field} must be a string"
                        )
                    })?;
                    push_checked_target(&mut targets, tool_name, path)?;
                }
            }
        }
    }

    if targets.is_empty() {
        return Err(format!(
            "blocked by guard-config: cannot determine target path for {tool_name}"
        ));
    }
    Ok(targets)
}

fn push_checked_target(
    targets: &mut Vec<String>,
    tool_name: &str,
    raw_path: &str,
) -> Result<(), String> {
    if raw_path.chars().any(is_terminal_control) {
        return Err(format!(
            "blocked by guard-config: {tool_name} path \"{raw_path}\" contains control characters"
        ));
    }
    let cleaned = strip_invisible_unicode(raw_path);
    if cleaned.trim().is_empty() {
        return Err(format!(
            "blocked by guard-config: {tool_name} target path must not be empty"
        ));
    }
    targets.push(cleaned);
    Ok(())
}

fn find_protected_match(
    loaded: &LoadedConfig,
    base_dir: &Path,
    raw_target: &str,
) -> Result<Option<String>, String> {
    if loaded.config.protected_paths.is_empty() {
        return Ok(None);
    }
    let cleaned = strip_invisible_unicode(raw_target);
    if cleaned.is_empty() || cleaned.contains('\0') {
        return Err(format!(
            "blocked by guard-config: invalid target path \"{raw_target}\""
        ));
    }

    let (target_lexical, target_resolved) = resolve_candidate_paths(base_dir, &cleaned)?;
    for entry in &loaded.config.protected_paths {
        let (entry_lexical, entry_resolved) =
            resolve_candidate_paths(&loaded.canonical_root, &entry.normalized)?;
        let is_dir = entry.dir_prefix
            || fs::metadata(&entry_lexical).is_ok_and(|meta| meta.is_dir())
            || fs::metadata(&entry_resolved).is_ok_and(|meta| meta.is_dir());

        let matched = path_matches_protected(&target_lexical, &entry_lexical, is_dir)
            || path_matches_protected(&target_resolved, &entry_resolved, is_dir)
            || path_matches_protected(&target_resolved, &entry_lexical, is_dir)
            || path_matches_protected(&target_lexical, &entry_resolved, is_dir);
        if matched {
            return Ok(Some(entry.normalized.clone()));
        }
    }
    Ok(None)
}

fn path_matches_protected(target: &Path, protected: &Path, is_dir: bool) -> bool {
    if target == protected {
        return true;
    }
    is_dir && target.starts_with(protected)
}

fn required_command(tool_input: &BTreeMap<String, JsonValue>) -> Result<&str, String> {
    tool_input
        .get("command")
        .and_then(JsonValue::as_str)
        .ok_or_else(|| {
            "invalid PreToolUse payload: Bash tool_input.command must be a string".to_owned()
        })
}

fn check_bash_config_writes(
    loaded: &LoadedConfig,
    raw_command: &str,
    depth: usize,
) -> Result<(), String> {
    if depth > MAX_SHELL_NESTING {
        return Err("blocked by guard-config: nested shell depth limit exceeded".to_owned());
    }
    let normalized = normalize_command(raw_command);
    let tokens = tokenize_command(&normalized);
    let segments = split_segments(&tokens);
    let mut cwd = WorkingDirState::new(&loaded.canonical_root);

    for segment in segments {
        let mut words = Vec::new();
        for item in segment {
            match item {
                SegmentItem::Word(word) => words.push(word),
                SegmentItem::RedirectTarget(target) => {
                    if is_ignored_redirect_target(&target) {
                        continue;
                    }
                    let base = if cwd.unknown {
                        &loaded.canonical_root
                    } else {
                        &cwd.current_dir
                    };
                    if let Some(matched) = find_protected_match(loaded, base, &target)? {
                        return Err(format!(
                            "blocked by guard-config: shell redirection writes to protected path \"{matched}\""
                        ));
                    }
                }
            }
        }

        let Some(command_slice) = strip_command_wrappers(&words) else {
            continue;
        };
        let Some((raw_program, args)) = command_slice.split_first() else {
            continue;
        };
        let program = command_basename(raw_program);

        if update_working_dir(&mut cwd, program, args)? {
            continue;
        }
        if let Some(inner_command) = nested_shell_command(program, args) {
            check_bash_config_writes(loaded, &inner_command, depth + 1)?;
            continue;
        }

        let base = if cwd.unknown {
            &loaded.canonical_root
        } else {
            &cwd.current_dir
        };
        check_command_config_writes(loaded, base, program, args)?;
    }

    Ok(())
}

fn is_ignored_redirect_target(target: &str) -> bool {
    target == "/dev/null" || target.starts_with('&')
}

fn check_command_config_writes(
    loaded: &LoadedConfig,
    base_dir: &Path,
    program: &str,
    args: &[String],
) -> Result<(), String> {
    let candidates: Vec<String> = match program {
        "sed" => collect_sed_inplace_targets(args),
        "perl" => {
            check_inline_script_args(loaded, program, args)?;
            collect_in_place_script_targets(args)
        }
        "ruby" => {
            check_inline_script_args(loaded, program, args)?;
            collect_in_place_script_targets(args)
        }
        "python" | "python3" | "node" | "php" => {
            check_inline_script_args(loaded, program, args)?;
            return Ok(());
        }
        "tee" => collect_positional_args(args, &[]),
        "mv" => collect_target_and_positional_args(args, &["-t", "--target-directory"]),
        "cp" | "install" => collect_copy_destination_targets(args),
        "rm" | "unlink" | "rmdir" | "touch" => collect_positional_args(args, &[]),
        "truncate" => collect_positional_args(args, &["-s", "--size", "-r", "--reference"]),
        "chmod" | "chown" | "chgrp" => collect_metadata_change_targets(args),
        "dd" => collect_dd_targets(args),
        "git" => collect_git_config_targets(args),
        _ => Vec::new(),
    };

    for target in candidates {
        if let Some(matched) = find_protected_match(loaded, base_dir, &target)? {
            return Err(format!(
                "blocked by guard-config: command \"{program}\" modifies protected path \"{matched}\""
            ));
        }
    }
    Ok(())
}

fn collect_sed_inplace_targets(args: &[String]) -> Vec<String> {
    let mut in_place = false;
    let mut positional = Vec::new();
    let mut end_of_options = false;
    let mut index = 0usize;

    while index < args.len() {
        let arg = &args[index];
        if !end_of_options {
            if arg == "--" {
                end_of_options = true;
                index += 1;
                continue;
            }
            if arg == "--in-place" || arg.starts_with("--in-place=") {
                in_place = true;
                index += 1;
                continue;
            }
            if arg == "-e" || arg == "--expression" || arg == "-f" || arg == "--file" {
                index += 2;
                continue;
            }
            if arg.starts_with("-e") || arg.starts_with("-f") {
                index += 1;
                continue;
            }
            if arg.starts_with('-') && !arg.starts_with("--") && arg.len() > 1 {
                if arg[1..].contains('i') {
                    in_place = true;
                    // Skip a separate empty backup-suffix argument (such as `-i ''`).
                    if arg.ends_with('i') && args.get(index + 1).is_some_and(String::is_empty) {
                        index += 2;
                        continue;
                    }
                }
                index += 1;
                continue;
            }
        }
        positional.push(arg.clone());
        index += 1;
    }

    if in_place {
        positional
    } else {
        Vec::new()
    }
}

fn collect_in_place_script_targets(args: &[String]) -> Vec<String> {
    let mut in_place = false;
    let mut positional = Vec::new();
    let mut end_of_options = false;
    let mut index = 0usize;

    while index < args.len() {
        let arg = &args[index];
        if !end_of_options {
            if arg == "--" {
                end_of_options = true;
                index += 1;
                continue;
            }
            if arg == "-e" || arg == "--eval" {
                index += 2;
                continue;
            }
            if arg.starts_with('-') && !arg.starts_with("--") && arg.len() > 1 {
                if arg[1..].contains('i') {
                    in_place = true;
                    // Skip a separate empty backup-suffix argument (such as `-i ''`).
                    if arg.ends_with('i') && args.get(index + 1).is_some_and(String::is_empty) {
                        index += 2;
                        continue;
                    }
                }
                index += 1;
                continue;
            }
        }
        positional.push(arg.clone());
        index += 1;
    }

    if in_place {
        positional
    } else {
        Vec::new()
    }
}

fn check_inline_script_args(
    loaded: &LoadedConfig,
    program: &str,
    args: &[String],
) -> Result<(), String> {
    let inline_flags: &[&str] = match program {
        "python" | "python3" => &["-c"],
        "node" => &["-e", "--eval"],
        "ruby" | "perl" => &["-e"],
        "php" => &["-r"],
        _ => return Ok(()),
    };

    let mut index = 0usize;
    while index < args.len() {
        let arg = &args[index];
        if arg == "--" {
            break;
        }
        if inline_flags.contains(&arg.as_str()) {
            if let Some(script) = args.get(index + 1) {
                check_inline_script_write(loaded, program, script)?;
            }
            index += 2;
            continue;
        }
        for flag in inline_flags {
            if let Some(prefix) = flag.strip_prefix("--") {
                let eq_prefix = format!("--{prefix}=");
                if let Some(script) = arg.strip_prefix(&eq_prefix) {
                    check_inline_script_write(loaded, program, script)?;
                }
            } else if let Some(script) = arg.strip_prefix(flag) {
                if !script.is_empty() && flag.len() == 2 {
                    check_inline_script_write(loaded, program, script)?;
                }
            }
        }
        index += 1;
    }
    Ok(())
}

fn check_inline_script_write(
    loaded: &LoadedConfig,
    program: &str,
    script: &str,
) -> Result<(), String> {
    let normalized = normalize_command(script).to_ascii_lowercase();
    const WRITE_INDICATORS: &[&str] = &[
        "write",
        "appendfile",
        "unlink",
        "rename",
        "replace",
        "truncate",
        "chmod",
        "chown",
        "shutil.",
        "os.remove",
        "fs.rm",
        "fs.cp",
        "fs.copyfile",
        "'w'",
        "\"w\"",
        "'a'",
        "\"a\"",
        "'wb'",
        "\"wb\"",
        "'ab'",
        "\"ab\"",
        "'r+'",
        "\"r+\"",
        "'w+'",
        "\"w+\"",
    ];
    let has_write = WRITE_INDICATORS
        .iter()
        .any(|indicator| normalized.contains(indicator));
    if !has_write {
        return Ok(());
    }

    for entry in &loaded.config.protected_paths {
        let marker = entry.normalized.to_ascii_lowercase();
        if normalized.contains(&marker) {
            return Err(format!(
                "blocked by guard-config: inline \"{program}\" script writes to protected path \"{}\"",
                entry.normalized
            ));
        }
    }
    Ok(())
}

fn collect_positional_args(args: &[String], value_flags: &[&str]) -> Vec<String> {
    let mut positional = Vec::new();
    let mut end_of_options = false;
    let mut index = 0usize;

    while index < args.len() {
        let arg = &args[index];
        if !end_of_options {
            if arg == "--" {
                end_of_options = true;
                index += 1;
                continue;
            }
            if value_flags.contains(&arg.as_str()) {
                index += 2;
                continue;
            }
            if arg.starts_with('-') && arg != "-" {
                index += 1;
                continue;
            }
        }
        positional.push(arg.clone());
        index += 1;
    }
    positional
}

fn collect_target_and_positional_args(args: &[String], target_flags: &[&str]) -> Vec<String> {
    let mut targets = Vec::new();
    let mut end_of_options = false;
    let mut index = 0usize;

    while index < args.len() {
        let arg = &args[index];
        if !end_of_options {
            if arg == "--" {
                end_of_options = true;
                index += 1;
                continue;
            }
            if target_flags.contains(&arg.as_str()) {
                if let Some(target_dir) = args.get(index + 1) {
                    targets.push(target_dir.clone());
                }
                index += 2;
                continue;
            }
            if let Some(target_dir) = arg.strip_prefix("--target-directory=") {
                targets.push(target_dir.to_owned());
                index += 1;
                continue;
            }
            if arg.starts_with('-') && arg != "-" {
                index += 1;
                continue;
            }
        }
        targets.push(arg.clone());
        index += 1;
    }
    targets
}

fn collect_copy_destination_targets(args: &[String]) -> Vec<String> {
    let mut explicit_targets = Vec::new();
    let mut positional = Vec::new();
    let mut end_of_options = false;
    let mut index = 0usize;

    while index < args.len() {
        let arg = &args[index];
        if !end_of_options {
            if arg == "--" {
                end_of_options = true;
                index += 1;
                continue;
            }
            if arg == "-t" || arg == "--target-directory" {
                if let Some(target_dir) = args.get(index + 1) {
                    explicit_targets.push(target_dir.clone());
                }
                index += 2;
                continue;
            }
            if let Some(target_dir) = arg.strip_prefix("--target-directory=") {
                explicit_targets.push(target_dir.to_owned());
                index += 1;
                continue;
            }
            if arg == "-S" || arg == "--suffix" || arg == "-o" || arg == "-g" || arg == "-m" {
                index += 2;
                continue;
            }
            if arg.starts_with('-') && arg != "-" {
                index += 1;
                continue;
            }
        }
        positional.push(arg.clone());
        index += 1;
    }

    if !explicit_targets.is_empty() {
        return explicit_targets;
    }
    if positional.len() >= 2 {
        return vec![positional.pop().unwrap_or_default()];
    }
    Vec::new()
}

fn collect_metadata_change_targets(args: &[String]) -> Vec<String> {
    let has_reference = args
        .iter()
        .take_while(|arg| arg.as_str() != "--")
        .any(|arg| arg.starts_with("--reference="));
    let positional = collect_positional_args(args, &[]);
    if has_reference || positional.len() < 2 {
        positional
    } else {
        positional[1..].to_vec()
    }
}

fn collect_dd_targets(args: &[String]) -> Vec<String> {
    args.iter()
        .filter_map(|arg| arg.strip_prefix("of=").map(str::to_owned))
        .collect()
}

fn collect_git_config_targets(args: &[String]) -> Vec<String> {
    let Some((subcommand, sub_args)) = git_subcommand_and_args(args) else {
        return Vec::new();
    };
    match subcommand {
        "rm" | "mv" | "restore" => collect_positional_args(sub_args, &["-s", "--source"]),
        "checkout" => {
            if let Some(pos) = sub_args.iter().position(|arg| arg == "--") {
                sub_args[pos + 1..].to_vec()
            } else {
                Vec::new()
            }
        }
        _ => Vec::new(),
    }
}

fn enforce_destructive_guard(
    loaded: &LoadedConfig,
    payload: &ToolCallPayload,
) -> Result<(), String> {
    if payload.tool_name != "Bash" {
        return Ok(());
    }
    let command = required_command(&payload.tool_input)?;
    let normalized = normalize_command(command);

    if let Some(marker) = find_production_marker(&loaded.config.production_markers, &normalized) {
        return Err(format!(
            "blocked by guard-destructive: command matches configured production marker \"{marker}\""
        ));
    }
    if let Some(statement) = find_destructive_sql(&normalized) {
        return Err(format!(
            "blocked by guard-destructive: destructive SQL statement \"{statement}\""
        ));
    }

    check_bash_destructive(&loaded.canonical_root, &normalized, 0)
}

fn check_bash_destructive(
    canonical_root: &Path,
    normalized_command: &str,
    depth: usize,
) -> Result<(), String> {
    if depth > MAX_SHELL_NESTING {
        return Err("blocked by guard-destructive: nested shell depth limit exceeded".to_owned());
    }
    let tokens = tokenize_command(normalized_command);
    let segments = split_segments(&tokens);
    let mut cwd = WorkingDirState::new(canonical_root);

    for segment in segments {
        let words: Vec<String> = segment
            .into_iter()
            .filter_map(|item| match item {
                SegmentItem::Word(word) => Some(word),
                SegmentItem::RedirectTarget(_) => None,
            })
            .collect();

        let Some(command_slice) = strip_command_wrappers(&words) else {
            continue;
        };
        let Some((raw_program, args)) = command_slice.split_first() else {
            continue;
        };
        let program = command_basename(raw_program);

        if update_working_dir(&mut cwd, program, args)? {
            continue;
        }
        if let Some(inner_command) = nested_shell_command(program, args) {
            let inner_normalized = normalize_command(&inner_command);
            if let Some(statement) = find_destructive_sql(&inner_normalized) {
                return Err(format!(
                    "blocked by guard-destructive: destructive SQL statement \"{statement}\""
                ));
            }
            check_bash_destructive(canonical_root, &inner_normalized, depth + 1)?;
            continue;
        }

        match program {
            "rm" => check_rm_command(canonical_root, &cwd, args)?,
            "git" => check_git_command(args)?,
            "kubectl" => check_kubectl_command(args)?,
            "terraform" => check_terraform_command(args)?,
            _ => {}
        }
    }

    Ok(())
}

fn check_rm_command(
    canonical_root: &Path,
    cwd: &WorkingDirState,
    args: &[String],
) -> Result<(), String> {
    let mut has_recursive = false;
    let mut has_force = false;
    let mut targets = Vec::new();
    let mut end_of_options = false;

    for arg in args {
        if !end_of_options {
            if arg == "--" {
                end_of_options = true;
                continue;
            }
            if arg == "--recursive" {
                has_recursive = true;
                continue;
            }
            if arg == "--force" {
                has_force = true;
                continue;
            }
            if arg.starts_with('-') && !arg.starts_with("--") && arg.len() > 1 {
                for flag in arg[1..].chars() {
                    if flag == 'r' || flag == 'R' {
                        has_recursive = true;
                    } else if flag == 'f' {
                        has_force = true;
                    }
                }
                continue;
            }
        }
        targets.push(arg.as_str());
    }

    if !(has_recursive && has_force) {
        return Ok(());
    }

    for target in targets {
        if is_destructive_rm_target(canonical_root, cwd, target)? {
            return Err(format!(
                "blocked by guard-destructive: recursive forced rm targets \"{target}\" outside project root"
            ));
        }
    }
    Ok(())
}

fn is_destructive_rm_target(
    canonical_root: &Path,
    cwd: &WorkingDirState,
    raw_target: &str,
) -> Result<bool, String> {
    let target = raw_target.trim();
    if target.is_empty() {
        return Ok(false);
    }
    if contains_home_variable(target) || contains_unresolvable_expansion(target) {
        return Ok(true);
    }
    if target == "~" || target.starts_with("~/") || is_named_tilde_prefix(target) {
        return Ok(true);
    }

    let stripped_glob = strip_trailing_glob_suffix(target);
    if stripped_glob == "/" || stripped_glob == ".." || stripped_glob.is_empty() {
        return Ok(true);
    }
    if cwd.unknown && !Path::new(stripped_glob).is_absolute() {
        return Ok(true);
    }

    let (lexical, resolved) = resolve_candidate_paths(&cwd.current_dir, stripped_glob)?;
    let lexical_safe = is_strictly_inside_root(&lexical, canonical_root);
    let resolved_safe = is_strictly_inside_root(&resolved, canonical_root);
    Ok(!(lexical_safe && resolved_safe))
}

fn contains_home_variable(target: &str) -> bool {
    if target.contains("${HOME}") || target.contains("${HOME:") || target.contains("${HOME/") {
        return true;
    }
    let mut rest = target;
    while let Some(pos) = rest.find("$HOME") {
        let after = &rest[pos + 5..];
        let boundary_ok = match after.chars().next() {
            None => true,
            Some(ch) => !(ch.is_ascii_alphanumeric() || ch == '_'),
        };
        if boundary_ok {
            return true;
        }
        rest = after;
    }
    false
}

fn contains_unresolvable_expansion(target: &str) -> bool {
    target.contains('$') || target.contains('`')
}

fn is_named_tilde_prefix(target: &str) -> bool {
    target.starts_with('~')
}

fn strip_trailing_glob_suffix(target: &str) -> &str {
    let mut current = target;
    loop {
        if let Some(prefix) = current.strip_suffix("/**") {
            current = if prefix.is_empty() { "/" } else { prefix };
        } else if let Some(prefix) = current.strip_suffix("/*") {
            current = if prefix.is_empty() { "/" } else { prefix };
        } else if current.len() > 1 && current.ends_with('/') {
            current = &current[..current.len() - 1];
        } else {
            break;
        }
    }
    current
}

fn is_strictly_inside_root(candidate: &Path, canonical_root: &Path) -> bool {
    candidate.starts_with(canonical_root) && candidate != canonical_root
}

fn check_git_command(args: &[String]) -> Result<(), String> {
    let Some((subcommand, sub_args)) = git_subcommand_and_args(args) else {
        return Ok(());
    };
    match subcommand {
        "push" => {
            for arg in sub_args {
                if arg == "--" {
                    break;
                }
                if arg == "--force" || arg == "--force=true" {
                    return Err("blocked by guard-destructive: git push --force".to_owned());
                }
                if arg.starts_with('-') && !arg.starts_with("--") && arg[1..].contains('f') {
                    return Err("blocked by guard-destructive: git push -f".to_owned());
                }
            }
        }
        "reset" => {
            for arg in sub_args {
                if arg == "--" {
                    break;
                }
                if arg == "--hard" {
                    return Err("blocked by guard-destructive: git reset --hard".to_owned());
                }
            }
        }
        "clean" => {
            let mut has_force = false;
            let mut has_dir = false;
            for arg in sub_args {
                if arg == "--" {
                    break;
                }
                if arg == "--force" {
                    has_force = true;
                    continue;
                }
                if arg.starts_with('-') && !arg.starts_with("--") && arg.len() > 1 {
                    if arg[1..].contains('f') {
                        has_force = true;
                    }
                    if arg[1..].contains('d') {
                        has_dir = true;
                    }
                }
            }
            if has_force && has_dir {
                return Err("blocked by guard-destructive: git clean -fd".to_owned());
            }
        }
        _ => {}
    }
    Ok(())
}

fn git_subcommand_and_args(args: &[String]) -> Option<(&str, &[String])> {
    const VALUE_FLAGS: &[&str] = &[
        "-C",
        "-c",
        "--git-dir",
        "--work-tree",
        "--namespace",
        "--super-prefix",
        "--exec-path",
        "--config-env",
    ];
    let mut index = 0usize;
    while index < args.len() {
        let arg = args[index].as_str();
        if VALUE_FLAGS.contains(&arg) {
            index += 2;
            continue;
        }
        if arg.starts_with('-') {
            index += 1;
            continue;
        }
        return Some((arg, &args[index + 1..]));
    }
    None
}

fn check_kubectl_command(args: &[String]) -> Result<(), String> {
    const VALUE_FLAGS: &[&str] = &[
        "-n",
        "--namespace",
        "--context",
        "--kubeconfig",
        "--cluster",
        "--user",
        "-s",
        "--server",
        "--as",
        "--as-group",
        "--as-uid",
        "--cache-dir",
        "--certificate-authority",
        "--client-certificate",
        "--client-key",
        "--request-timeout",
        "--token",
        "--v",
        "--vmodule",
    ];
    let mut index = 0usize;
    while index < args.len() {
        let arg = args[index].as_str();
        if VALUE_FLAGS.contains(&arg) {
            index += 2;
            continue;
        }
        if arg.starts_with('-') {
            index += 1;
            continue;
        }
        if arg == "delete" {
            return Err("blocked by guard-destructive: kubectl delete".to_owned());
        }
        return Ok(());
    }
    Ok(())
}

fn check_terraform_command(args: &[String]) -> Result<(), String> {
    let mut index = 0usize;
    while index < args.len() {
        let arg = args[index].as_str();
        if arg == "-chdir" {
            index += 2;
            continue;
        }
        if arg.starts_with('-') {
            index += 1;
            continue;
        }
        if arg == "destroy" {
            return Err("blocked by guard-destructive: terraform destroy".to_owned());
        }
        if arg == "apply" && args[index + 1..].iter().any(|item| item == "-destroy") {
            return Err("blocked by guard-destructive: terraform apply -destroy".to_owned());
        }
        return Ok(());
    }
    Ok(())
}

fn find_production_marker<'a>(markers: &'a [String], normalized: &str) -> Option<&'a str> {
    if markers.is_empty() {
        return None;
    }
    let lowered = normalized.to_ascii_lowercase();
    for marker in markers {
        if lowered.contains(&marker.to_ascii_lowercase()) {
            return Some(marker.as_str());
        }
    }
    None
}

fn find_destructive_sql(normalized: &str) -> Option<&'static str> {
    let bytes = normalized.as_bytes();
    let mut index = 0usize;

    while index < bytes.len() {
        if !is_sql_word_char(bytes[index]) {
            index += 1;
            continue;
        }
        let word_start = index;
        while index < bytes.len() && is_sql_word_char(bytes[index]) {
            index += 1;
        }
        let word = &normalized[word_start..index];
        if word.eq_ignore_ascii_case("truncate") {
            return Some("TRUNCATE");
        }
        if word.eq_ignore_ascii_case("drop") {
            let next_start = skip_sql_whitespace_and_comments(bytes, index);
            if next_start > index && next_start < bytes.len() && is_sql_word_char(bytes[next_start])
            {
                let mut next_end = next_start;
                while next_end < bytes.len() && is_sql_word_char(bytes[next_end]) {
                    next_end += 1;
                }
                let next_word = &normalized[next_start..next_end];
                if next_word.eq_ignore_ascii_case("table") {
                    return Some("DROP TABLE");
                }
                if next_word.eq_ignore_ascii_case("database") {
                    return Some("DROP DATABASE");
                }
            }
        }
    }

    None
}

fn is_sql_word_char(byte: u8) -> bool {
    byte.is_ascii_alphanumeric() || byte == b'_'
}

fn skip_sql_whitespace_and_comments(bytes: &[u8], mut index: usize) -> usize {
    while index < bytes.len() {
        if bytes[index].is_ascii_whitespace() {
            index += 1;
            continue;
        }
        if index + 1 < bytes.len() && bytes[index] == b'/' && bytes[index + 1] == b'*' {
            index += 2;
            while index + 1 < bytes.len() && !(bytes[index] == b'*' && bytes[index + 1] == b'/') {
                index += 1;
            }
            index = (index + 2).min(bytes.len());
            continue;
        }
        break;
    }
    index
}

fn tokenize_command(command: &str) -> Vec<ShellToken> {
    let mut tokens = Vec::new();
    let mut chars = command.chars().peekable();
    let mut current = String::new();
    let mut has_word = false;
    let mut all_unquoted_digits = true;

    while let Some(character) = chars.next() {
        match character {
            ' ' | '\t' | '\r' => {
                flush_word(&mut tokens, &mut current, &mut has_word);
                all_unquoted_digits = true;
            }
            '\n' | ';' | '(' | ')' | '`' => {
                flush_word(&mut tokens, &mut current, &mut has_word);
                tokens.push(ShellToken::Separator);
                all_unquoted_digits = true;
            }
            '|' => {
                flush_word(&mut tokens, &mut current, &mut has_word);
                if matches!(chars.peek(), Some('|')) {
                    let _ = chars.next();
                }
                tokens.push(ShellToken::Separator);
                all_unquoted_digits = true;
            }
            '&' => {
                flush_word(&mut tokens, &mut current, &mut has_word);
                if matches!(chars.peek(), Some('&')) {
                    let _ = chars.next();
                    tokens.push(ShellToken::Separator);
                } else if matches!(chars.peek(), Some('>')) {
                    let _ = chars.next();
                    if matches!(chars.peek(), Some('>')) {
                        let _ = chars.next();
                    }
                    tokens.push(ShellToken::Redirect);
                } else {
                    tokens.push(ShellToken::Separator);
                }
                all_unquoted_digits = true;
            }
            '>' => {
                if has_word && all_unquoted_digits {
                    current.clear();
                    has_word = false;
                } else {
                    flush_word(&mut tokens, &mut current, &mut has_word);
                }
                if matches!(chars.peek(), Some('>' | '|')) {
                    let _ = chars.next();
                }
                tokens.push(ShellToken::Redirect);
                if matches!(chars.peek(), Some('&')) {
                    let mut dup_target = String::new();
                    if let Some(amp) = chars.next() {
                        dup_target.push(amp);
                    }
                    while let Some(next_ch) = chars.peek() {
                        if next_ch.is_ascii_alphanumeric() || matches!(next_ch, '-' | '_') {
                            dup_target.push(*next_ch);
                            let _ = chars.next();
                        } else {
                            break;
                        }
                    }
                    tokens.push(ShellToken::Word(dup_target));
                }
                all_unquoted_digits = true;
            }
            '<' => {
                flush_word(&mut tokens, &mut current, &mut has_word);
                if matches!(chars.peek(), Some('>')) {
                    let _ = chars.next();
                    tokens.push(ShellToken::Redirect);
                } else if matches!(chars.peek(), Some('<')) {
                    let _ = chars.next();
                }
                all_unquoted_digits = true;
            }
            '\'' => {
                has_word = true;
                all_unquoted_digits = false;
                for quoted in chars.by_ref() {
                    if quoted == '\'' {
                        break;
                    }
                    current.push(quoted);
                }
            }
            '"' => {
                has_word = true;
                all_unquoted_digits = false;
                while let Some(quoted) = chars.next() {
                    if quoted == '"' {
                        break;
                    }
                    if quoted == '\\' {
                        if let Some(escaped) = chars.next() {
                            if matches!(escaped, '"' | '\\' | '$' | '`') {
                                current.push(escaped);
                            } else {
                                current.push('\\');
                                current.push(escaped);
                            }
                        }
                    } else {
                        current.push(quoted);
                    }
                }
            }
            '\\' => {
                has_word = true;
                all_unquoted_digits = false;
                if let Some(escaped) = chars.next() {
                    current.push(escaped);
                }
            }
            other => {
                if !other.is_ascii_digit() {
                    all_unquoted_digits = false;
                }
                has_word = true;
                current.push(other);
            }
        }
    }

    flush_word(&mut tokens, &mut current, &mut has_word);
    tokens
}

fn flush_word(tokens: &mut Vec<ShellToken>, current: &mut String, has_word: &mut bool) {
    if *has_word {
        tokens.push(ShellToken::Word(std::mem::take(current)));
        *has_word = false;
    }
}

fn split_segments(tokens: &[ShellToken]) -> Vec<Vec<SegmentItem>> {
    let mut segments = Vec::new();
    let mut current = Vec::new();
    let mut index = 0usize;

    while index < tokens.len() {
        match &tokens[index] {
            ShellToken::Separator => {
                if !current.is_empty() {
                    segments.push(std::mem::take(&mut current));
                }
                index += 1;
            }
            ShellToken::Redirect => {
                if let Some(ShellToken::Word(target)) = tokens.get(index + 1) {
                    current.push(SegmentItem::RedirectTarget(target.clone()));
                    index += 2;
                } else {
                    index += 1;
                }
            }
            ShellToken::Word(word) => {
                current.push(SegmentItem::Word(word.clone()));
                index += 1;
            }
        }
    }
    if !current.is_empty() {
        segments.push(current);
    }
    segments
}

fn strip_command_wrappers(words: &[String]) -> Option<&[String]> {
    let mut rest = words;
    loop {
        while let Some(first) = rest.first() {
            if is_env_assignment(first) {
                rest = &rest[1..];
            } else {
                break;
            }
        }
        let Some(first) = rest.first() else {
            return Some(rest);
        };
        let basename = command_basename(first);
        match basename {
            "sudo" => {
                rest = skip_sudo_wrapper(&rest[1..]);
            }
            "env" => {
                rest = skip_env_wrapper(&rest[1..]);
            }
            "doas" => {
                rest =
                    skip_value_flags_wrapper(&rest[1..], &["-u", "-C"], &["-L", "-n", "-s", "--"]);
            }
            "nice" => {
                rest = skip_value_flags_wrapper(&rest[1..], &["-n", "--adjustment"], &["--"]);
            }
            "exec" => {
                rest = skip_value_flags_wrapper(&rest[1..], &["-a"], &["-c", "-l", "--"]);
            }
            "nohup" | "time" | "builtin" => {
                rest = &rest[1..];
                if rest.first().is_some_and(|arg| arg == "--") {
                    rest = &rest[1..];
                }
            }
            "command" => {
                let mut next = &rest[1..];
                while let Some(arg) = next.first() {
                    if arg == "-v" || arg == "-V" {
                        return None;
                    }
                    if arg == "-p" {
                        next = &next[1..];
                        continue;
                    }
                    if arg == "--" {
                        next = &next[1..];
                    }
                    break;
                }
                rest = next;
            }
            _ => return Some(rest),
        }
    }
}

fn skip_sudo_wrapper(args: &[String]) -> &[String] {
    const VALUE_FLAGS: &[&str] = &[
        "-u",
        "--user",
        "-g",
        "--group",
        "-h",
        "--host",
        "-p",
        "--prompt",
        "-r",
        "--role",
        "-t",
        "--type",
        "-C",
        "--close-from",
        "-D",
        "--chdir",
        "-R",
        "--chroot",
        "-T",
        "--command-timeout",
        "-U",
        "--other-user",
    ];
    let mut index = 0usize;
    while index < args.len() {
        let arg = args[index].as_str();
        if arg == "--" {
            return &args[index + 1..];
        }
        if VALUE_FLAGS.contains(&arg) {
            index += 2;
            continue;
        }
        if arg.starts_with('-') {
            index += 1;
            continue;
        }
        return &args[index..];
    }
    &[]
}

fn skip_env_wrapper(args: &[String]) -> &[String] {
    const VALUE_FLAGS: &[&str] = &["-u", "--unset", "-C", "--chdir", "-S", "--split-string"];
    let mut index = 0usize;
    while index < args.len() {
        let arg = args[index].as_str();
        if arg == "--" {
            return &args[index + 1..];
        }
        if VALUE_FLAGS.contains(&arg) {
            index += 2;
            continue;
        }
        if arg.starts_with('-') || is_env_assignment(arg) {
            index += 1;
            continue;
        }
        return &args[index..];
    }
    &[]
}

fn skip_value_flags_wrapper<'a>(
    args: &'a [String],
    value_flags: &[&str],
    bool_flags: &[&str],
) -> &'a [String] {
    let mut index = 0usize;
    while index < args.len() {
        let arg = args[index].as_str();
        if arg == "--" {
            return &args[index + 1..];
        }
        if value_flags.contains(&arg) {
            index += 2;
            continue;
        }
        if bool_flags.contains(&arg) || arg.starts_with('-') {
            index += 1;
            continue;
        }
        return &args[index..];
    }
    &[]
}

fn is_env_assignment(word: &str) -> bool {
    let Some((name, _value)) = word.split_once('=') else {
        return false;
    };
    let mut chars = name.chars();
    let Some(first) = chars.next() else {
        return false;
    };
    (first.is_ascii_alphabetic() || first == '_')
        && chars.all(|character| character.is_ascii_alphanumeric() || character == '_')
}

fn command_basename(program: &str) -> &str {
    program.rsplit('/').next().unwrap_or(program)
}

fn update_working_dir(
    cwd: &mut WorkingDirState,
    program: &str,
    args: &[String],
) -> Result<bool, String> {
    if program != "cd" && program != "pushd" {
        return Ok(false);
    }
    let destination = args
        .iter()
        .find(|arg| arg.as_str() != "--" && arg.as_str() != "-L" && arg.as_str() != "-P")
        .map(String::as_str)
        .unwrap_or("~");
    if contains_home_variable(destination) || contains_unresolvable_expansion(destination) {
        cwd.unknown = true;
        return Ok(true);
    }
    if destination == "-"
        || (destination.starts_with('~') && expand_tilde_path(destination).is_none())
    {
        cwd.unknown = true;
        return Ok(true);
    }
    let (_lexical, resolved) = resolve_candidate_paths(&cwd.current_dir, destination)?;
    cwd.current_dir = resolved;
    cwd.unknown = false;
    Ok(true)
}

fn nested_shell_command(program: &str, args: &[String]) -> Option<String> {
    if program == "eval" {
        return (!args.is_empty()).then(|| args.join(" "));
    }
    if !matches!(program, "sh" | "bash" | "zsh" | "dash" | "ksh" | "ash") {
        return None;
    }
    let mut index = 0usize;
    while index < args.len() {
        let arg = args[index].as_str();
        if arg == "--" {
            break;
        }
        if arg == "-c" || (arg.starts_with('-') && !arg.starts_with("--") && arg[1..].contains('c'))
        {
            return args.get(index + 1).cloned();
        }
        index += 1;
    }
    None
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn bypass_values_are_scoped_and_case_insensitive() {
        assert!(is_bypass_value(GuardMode::Config, "config"));
        assert!(is_bypass_value(GuardMode::Config, "  CONFIG "));
        assert!(is_bypass_value(GuardMode::Config, "All"));
        assert!(!is_bypass_value(GuardMode::Config, "destructive"));
        assert!(!is_bypass_value(GuardMode::Config, ""));
        assert!(is_bypass_value(GuardMode::Destructive, "destructive"));
        assert!(is_bypass_value(GuardMode::Destructive, "all"));
        assert!(!is_bypass_value(GuardMode::Destructive, "config"));
        assert!(!is_bypass_value(GuardMode::Destructive, "config,all"));
    }

    #[test]
    fn stderr_escaping_replaces_control_and_invisible_unicode() {
        let raw = "a\u{0000}\u{001b}[31m\u{007f}\u{0085}\u{009f}\u{00ad}\u{061c}\u{180e}\u{200b}\u{200f}\u{202a}\u{202e}\u{2060}\u{2069}\u{3164}\u{feff}\u{e0001}\u{e0100}z";
        let escaped = escape_stderr_text(raw);
        assert_eq!(
            escaped,
            "a<U+0000><U+001B>[31m<U+007F><U+0085><U+009F><U+00AD><U+061C><U+180E><U+200B><U+200F><U+202A><U+202E><U+2060><U+2069><U+3164><U+FEFF><U+E0001><U+E0100>z"
        );
    }

    #[test]
    fn normalize_command_strips_hidden_chars_and_joins_line_continuations() {
        assert_eq!(normalize_command("s\u{200b}ed -i"), "sed -i");
        assert_eq!(
            normalize_command("git \\\n reset --hard"),
            "git  reset --hard"
        );
        assert_eq!(
            normalize_command("git \\\r\n push -\u{2060}f"),
            "git  push -f"
        );
        assert_eq!(normalize_command("\u{feff}\u{e0041}rm -rf /"), "rm -rf /");
    }

    #[test]
    fn parse_guard_config_validates_keys_and_entries() {
        let defaults = parse_guard_config(b"{}").unwrap();
        assert!(defaults.protected_paths.is_empty());
        assert!(defaults.production_markers.is_empty());

        let parsed = parse_guard_config(
            br#"{"protected_paths":["./.eslintrc.json",".github/workflows/"],"production_markers":["prod-cluster"]}"#,
        )
        .unwrap();
        assert_eq!(
            parsed.protected_paths,
            vec![
                ProtectedPath {
                    normalized: ".eslintrc.json".to_owned(),
                    dir_prefix: false,
                },
                ProtectedPath {
                    normalized: ".github/workflows".to_owned(),
                    dir_prefix: true,
                },
            ]
        );
        assert_eq!(parsed.production_markers, vec!["prod-cluster".to_owned()]);

        for invalid in [
            &b"[]"[..],
            br#"{"protected_path":["a"]}"#,
            br#"{"protected_paths":"a"}"#,
            br#"{"protected_paths":[""]}"#,
            br#"{"protected_paths":["../secret"]}"#,
            br#"{"protected_paths":["a/../b"]}"#,
            br#"{"protected_paths":["/etc/passwd"]}"#,
            br#"{"protected_paths":[123]}"#,
            br#"{"production_markers":[""]}"#,
            br#"{"production_markers":["\u200b"]}"#,
            br#"{"production_markers":[42]}"#,
        ] {
            assert!(
                parse_guard_config(invalid).is_err(),
                "expected config to fail: {}",
                String::from_utf8_lossy(invalid)
            );
        }
    }

    #[test]
    fn tokenizer_splits_redirections_and_quotes_cleanly() {
        let tokens = tokenize_command("echo x>>.eslintrc.json 2>&1 && 's''ed' -i a.txt");
        assert_eq!(
            tokens,
            vec![
                ShellToken::Word("echo".to_owned()),
                ShellToken::Word("x".to_owned()),
                ShellToken::Redirect,
                ShellToken::Word(".eslintrc.json".to_owned()),
                ShellToken::Redirect,
                ShellToken::Word("&1".to_owned()),
                ShellToken::Separator,
                ShellToken::Word("sed".to_owned()),
                ShellToken::Word("-i".to_owned()),
                ShellToken::Word("a.txt".to_owned()),
            ]
        );
    }

    #[test]
    fn sql_detector_respects_word_boundaries_and_comments() {
        assert_eq!(
            find_destructive_sql("psql -c 'drop/**/table users'"),
            Some("DROP TABLE")
        );
        assert_eq!(find_destructive_sql("TRUNCATE logs"), Some("TRUNCATE"));
        assert_eq!(
            find_destructive_sql("DROP DATABASE prod"),
            Some("DROP DATABASE")
        );
        assert_eq!(find_destructive_sql("echo drop_table truncated"), None);
    }
}
