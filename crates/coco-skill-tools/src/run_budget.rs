//! Locked, fail-closed `run-budget` PreToolUse hook guard (stdlib only).
#![forbid(unsafe_code)]

use std::collections::BTreeMap;
use std::fs::{self, File, OpenOptions};
use std::io::{self, ErrorKind, Read, Write};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::{SystemTime, UNIX_EPOCH};

use coco_core::json::{
    parse_json, JsonError, JsonNumber, JsonValue, MAX_CLI_JSON_BYTES, MAX_HOOK_JSON_BYTES,
};

use crate::CliOutput;

/// Maximum permitted `max_minutes` value (24 hours).
pub const MAX_MINUTES: u64 = 1_440;

/// Minimum permitted `repeat_limit` value (1 would block the very first call).
pub const MIN_REPEAT_LIMIT: u64 = 2;

/// Default consecutive identical call limit when `repeat_limit` is omitted.
pub const DEFAULT_REPEAT_LIMIT: u64 = 3;

const USAGE: &str = "usage: coco-skill-tools run-budget [--project-root <dir>]";
const COCO_DIR_NAME: &str = ".coco";
const CONFIG_RELATIVE_PATH: &str = ".coco/run-budget.json";
const LOCK_RELATIVE_PATH: &str = ".coco/run-budget.lock";
const COUNTER_RELATIVE_PATH: &str = ".coco/run-budget.counter";
const RESET_INSTRUCTION: &str = "remove .coco/run-budget.counter to reset the run budget counter";
const SUBAGENT_TOOL_NAMES: &[&str] = &["Task", "Agent"];
const KNOWN_CONFIG_KEYS: &[&str] = &[
    "max_minutes",
    "max_tool_calls",
    "max_subagents",
    "repeat_limit",
];
const TEMP_FILE_ATTEMPTS: usize = 16;

static TEMP_FILE_SEQUENCE: AtomicU64 = AtomicU64::new(0);

/// Initial hash values defined by FIPS 180-4 for SHA-256.
const SHA256_INITIAL_STATE: [u32; 8] = [
    0x6a09_e667,
    0xbb67_ae85,
    0x3c6e_f372,
    0xa54f_f53a,
    0x510e_527f,
    0x9b05_688c,
    0x1f83_d9ab,
    0x5be0_cd19,
];

/// Round constants defined by FIPS 180-4 for SHA-256.
const SHA256_ROUND_CONSTANTS: [u32; 64] = [
    0x428a_2f98,
    0x7137_4491,
    0xb5c0_fbcf,
    0xe9b5_dba5,
    0x3956_c25b,
    0x59f1_11f1,
    0x923f_82a4,
    0xab1c_5ed5,
    0xd807_aa98,
    0x1283_5b01,
    0x2431_85be,
    0x550c_7dc3,
    0x72be_5d74,
    0x80de_b1fe,
    0x9bdc_06a7,
    0xc19b_f174,
    0xe49b_69c1,
    0xefbe_4786,
    0x0fc1_9dc6,
    0x240c_a1cc,
    0x2de9_2c6f,
    0x4a74_84aa,
    0x5cb0_a9dc,
    0x76f9_88da,
    0x983e_5152,
    0xa831_c66d,
    0xb003_27c8,
    0xbf59_7fc7,
    0xc6e0_0bf3,
    0xd5a7_9147,
    0x06ca_6351,
    0x1429_2967,
    0x27b7_0a85,
    0x2e1b_2138,
    0x4d2c_6dfc,
    0x5338_0d13,
    0x650a_7354,
    0x766a_0abb,
    0x81c2_c92e,
    0x9272_2c85,
    0xa2bf_e8a1,
    0xa81a_664b,
    0xc24b_8b70,
    0xc76c_51a3,
    0xd192_e819,
    0xd699_0624,
    0xf40e_3585,
    0x106a_a070,
    0x19a4_c116,
    0x1e37_6c08,
    0x2748_774c,
    0x34b0_bcb5,
    0x391c_0cb3,
    0x4ed8_aa4a,
    0x5b9c_ca4f,
    0x682e_6ff3,
    0x748f_82ee,
    0x78a5_636f,
    0x84c8_7814,
    0x8cc7_0208,
    0x90be_fffa,
    0xa450_6ceb,
    0xbef9_a3f7,
    0xc671_78f2,
];

/// Parsed configuration loaded from `.coco/run-budget.json`.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct BudgetConfig {
    /// Optional wall-clock duration cap in minutes since the first allowed call.
    pub max_minutes: Option<u64>,
    /// Optional total allowed tool call cap.
    pub max_tool_calls: Option<u64>,
    /// Optional allowed subagent launch cap (`Task` and `Agent`).
    pub max_subagents: Option<u64>,
    /// Consecutive identical call signature threshold that triggers a block.
    pub repeat_limit: u64,
}

/// Persisted state stored in `.coco/run-budget.counter`.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct CounterState {
    /// Number of allowed tool calls recorded so far.
    pub tool_calls: u64,
    /// Number of allowed subagent launches recorded so far.
    pub subagents: u64,
    /// Length of the current run of identical call signatures.
    pub repeat_count: u64,
    /// Unix epoch timestamp in seconds when the counter started.
    pub started_at_unix_secs: u64,
    /// Lowercase SHA-256 hex digest of the previous allowed call signature.
    pub last_signature: String,
}

impl CounterState {
    fn fresh(started_at_unix_secs: u64) -> Self {
        Self {
            tool_calls: 0,
            subagents: 0,
            repeat_count: 0,
            started_at_unix_secs,
            last_signature: String::new(),
        }
    }

    fn to_json(&self) -> Result<String, JsonError> {
        let mut entries = BTreeMap::new();
        entries.insert(
            "last_signature".to_owned(),
            JsonValue::String(self.last_signature.clone()),
        );
        entries.insert(
            "repeat_count".to_owned(),
            JsonValue::Number(JsonNumber::U64(self.repeat_count)),
        );
        entries.insert(
            "started_at_unix_secs".to_owned(),
            JsonValue::Number(JsonNumber::U64(self.started_at_unix_secs)),
        );
        entries.insert(
            "subagents".to_owned(),
            JsonValue::Number(JsonNumber::U64(self.subagents)),
        );
        entries.insert(
            "tool_calls".to_owned(),
            JsonValue::Number(JsonNumber::U64(self.tool_calls)),
        );
        JsonValue::Object(entries).to_json()
    }
}

struct ParsedArgs {
    project_root: Option<PathBuf>,
    show_help: bool,
}

#[derive(Debug)]
struct ToolCallPayload {
    tool_name: String,
    tool_input: JsonValue,
}

struct BudgetPaths {
    coco_dir: PathBuf,
    config_path: PathBuf,
    lock_path: PathBuf,
    counter_path: PathBuf,
}

impl BudgetPaths {
    fn from_root(project_root: &Path) -> Self {
        let coco_dir = project_root.join(COCO_DIR_NAME);
        let config_path = coco_dir.join("run-budget.json");
        let lock_path = coco_dir.join("run-budget.lock");
        let counter_path = coco_dir.join("run-budget.counter");
        Self {
            coco_dir,
            config_path,
            lock_path,
            counter_path,
        }
    }
}

/// Return whether the CLI entry point should read bounded stdin bytes for `args`.
pub fn should_read_stdin(args: &[String]) -> bool {
    let Some((first, rest)) = args.split_first() else {
        return false;
    };
    if first != "run-budget" {
        return false;
    }
    let Ok(parsed) = parse_args(rest) else {
        return false;
    };
    if parsed.show_help {
        return false;
    }
    let project_root = match parsed.project_root {
        Some(path) => path,
        None => match std::env::current_dir() {
            Ok(path) => path,
            Err(_) => return false,
        },
    };
    let paths = BudgetPaths::from_root(&project_root);
    let Ok(dir_meta) = fs::symlink_metadata(&paths.coco_dir) else {
        return false;
    };
    if dir_meta.file_type().is_symlink() || !dir_meta.is_dir() {
        return false;
    }
    let Ok(config_meta) = fs::symlink_metadata(&paths.config_path) else {
        return false;
    };
    !config_meta.file_type().is_symlink() && config_meta.is_file()
}

/// Execute the `run-budget` subcommand against `args` and raw PreToolUse `stdin`.
pub fn run_cli(args: &[String], stdin: &[u8]) -> CliOutput {
    let parsed = match parse_args(args) {
        Ok(parsed) => parsed,
        Err(error) => return CliOutput::error(error),
    };
    if parsed.show_help {
        return CliOutput::ok(USAGE.to_owned());
    }
    let project_root = match parsed.project_root {
        Some(path) => path,
        None => match std::env::current_dir() {
            Ok(path) => path,
            Err(error) => {
                return CliOutput::error(format!("cannot determine current directory: {error}"));
            }
        },
    };
    match enforce_run_budget(&project_root, stdin) {
        Ok(()) => CliOutput::silent_ok(),
        Err(error) => CliOutput::error(error),
    }
}

fn parse_args(args: &[String]) -> Result<ParsedArgs, String> {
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
                    return Err(format!("duplicate --project-root argument\n{USAGE}"));
                }
                let Some(value) = args.get(index + 1) else {
                    return Err(format!("missing value for --project-root\n{USAGE}"));
                };
                if value.is_empty() {
                    return Err(format!("--project-root must not be empty\n{USAGE}"));
                }
                project_root = Some(PathBuf::from(value));
                index += 2;
            }
            other => {
                return Err(format!("unknown argument for run-budget: {other}\n{USAGE}"));
            }
        }
    }

    Ok(ParsedArgs {
        project_root,
        show_help: false,
    })
}

fn enforce_run_budget(project_root: &Path, stdin: &[u8]) -> Result<(), String> {
    let paths = BudgetPaths::from_root(project_root);
    if !check_coco_directory_exists(&paths.coco_dir)? {
        return Ok(());
    }
    if !check_regular_file_exists(&paths.config_path, CONFIG_RELATIVE_PATH)? {
        return Ok(());
    }

    let config_bytes = read_bounded_regular_file(
        &paths.config_path,
        CONFIG_RELATIVE_PATH,
        MAX_HOOK_JSON_BYTES,
    )?;
    let config = parse_budget_config(&config_bytes)?;

    let payload = parse_tool_call_payload(stdin)?;
    let signature = call_signature(&payload.tool_name, &payload.tool_input)?;
    let now_unix_secs = current_unix_secs()?;

    let lock_file = open_lock_file(&paths.lock_path)?;
    lock_file
        .lock()
        .map_err(|error| format!("failed to acquire lock on {LOCK_RELATIVE_PATH}: {error}"))?;

    let counter = load_counter(&paths.counter_path, now_unix_secs)?;
    let next_counter = evaluate_budget(
        &config,
        &counter,
        &payload.tool_name,
        &signature,
        now_unix_secs,
    )?;
    write_counter_atomic(&paths.coco_dir, &paths.counter_path, &next_counter)?;

    drop(lock_file);
    Ok(())
}

fn check_coco_directory_exists(coco_dir: &Path) -> Result<bool, String> {
    match fs::symlink_metadata(coco_dir) {
        Ok(metadata) => {
            if metadata.file_type().is_symlink() {
                return Err(format!(
                    "{COCO_DIR_NAME} must not be a symlink; refusing to enforce run budget"
                ));
            }
            if !metadata.is_dir() {
                return Err(format!("{COCO_DIR_NAME} must be a directory"));
            }
            Ok(true)
        }
        Err(error) if error.kind() == ErrorKind::NotFound => Ok(false),
        Err(error) => Err(format!("failed to inspect {COCO_DIR_NAME}: {error}")),
    }
}

fn check_regular_file_exists(path: &Path, display_path: &str) -> Result<bool, String> {
    match fs::symlink_metadata(path) {
        Ok(metadata) => {
            if metadata.file_type().is_symlink() {
                return Err(format!("{display_path} must not be a symlink"));
            }
            if !metadata.is_file() {
                return Err(format!("{display_path} must be a regular file"));
            }
            Ok(true)
        }
        Err(error) if error.kind() == ErrorKind::NotFound => Ok(false),
        Err(error) => Err(format!("failed to inspect {display_path}: {error}")),
    }
}

fn read_bounded_regular_file(
    path: &Path,
    display_path: &str,
    max_bytes: usize,
) -> Result<Vec<u8>, String> {
    let file =
        File::open(path).map_err(|error| format!("failed to open {display_path}: {error}"))?;
    let metadata = file
        .metadata()
        .map_err(|error| format!("failed to inspect {display_path}: {error}"))?;
    if !metadata.is_file() {
        return Err(format!("{display_path} must be a regular file"));
    }
    let max_read_bytes = (max_bytes as u64).saturating_add(1);
    let mut bytes = Vec::new();
    file.take(max_read_bytes)
        .read_to_end(&mut bytes)
        .map_err(|error| format!("failed to read {display_path}: {error}"))?;
    Ok(bytes)
}

fn open_lock_file(lock_path: &Path) -> Result<File, String> {
    let _ = check_regular_file_exists(lock_path, LOCK_RELATIVE_PATH)?;
    let lock_file = OpenOptions::new()
        .read(true)
        .write(true)
        .create(true)
        .truncate(false)
        .open(lock_path)
        .map_err(|error| format!("failed to open {LOCK_RELATIVE_PATH}: {error}"))?;
    let metadata = lock_file
        .metadata()
        .map_err(|error| format!("failed to inspect {LOCK_RELATIVE_PATH}: {error}"))?;
    if !metadata.is_file() {
        return Err(format!("{LOCK_RELATIVE_PATH} must be a regular file"));
    }
    Ok(lock_file)
}

/// Parse and validate `.coco/run-budget.json` bytes into a [`BudgetConfig`].
pub fn parse_budget_config(bytes: &[u8]) -> Result<BudgetConfig, String> {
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

    let max_minutes = read_optional_u64(object, "max_minutes", CONFIG_RELATIVE_PATH)?;
    if let Some(minutes) = max_minutes {
        if minutes > MAX_MINUTES {
            return Err(format!(
                "invalid {CONFIG_RELATIVE_PATH}: max_minutes ({minutes}) exceeds maximum of {MAX_MINUTES}"
            ));
        }
    }
    let max_tool_calls = read_optional_u64(object, "max_tool_calls", CONFIG_RELATIVE_PATH)?;
    let max_subagents = read_optional_u64(object, "max_subagents", CONFIG_RELATIVE_PATH)?;
    let repeat_limit = read_optional_u64(object, "repeat_limit", CONFIG_RELATIVE_PATH)?
        .unwrap_or(DEFAULT_REPEAT_LIMIT);
    if repeat_limit < MIN_REPEAT_LIMIT {
        return Err(format!(
            "invalid {CONFIG_RELATIVE_PATH}: repeat_limit must be at least {MIN_REPEAT_LIMIT}"
        ));
    }

    Ok(BudgetConfig {
        max_minutes,
        max_tool_calls,
        max_subagents,
        repeat_limit,
    })
}

fn read_optional_u64(
    object: &BTreeMap<String, JsonValue>,
    field_name: &str,
    display_path: &str,
) -> Result<Option<u64>, String> {
    let Some(value) = object.get(field_name) else {
        return Ok(None);
    };
    value.as_u64().map(Some).ok_or_else(|| {
        format!("invalid {display_path}: {field_name} must be an exact non-negative integer")
    })
}

fn read_required_u64(
    object: &BTreeMap<String, JsonValue>,
    field_name: &str,
) -> Result<u64, String> {
    let value = object
        .get(field_name)
        .ok_or_else(|| counter_error(format!("missing required field {field_name}")))?;
    value.as_u64().ok_or_else(|| {
        counter_error(format!(
            "{field_name} must be an exact non-negative integer"
        ))
    })
}

fn counter_error(reason: String) -> String {
    format!("{COUNTER_RELATIVE_PATH} is invalid ({reason}); {RESET_INSTRUCTION}")
}

fn load_counter(counter_path: &Path, now_unix_secs: u64) -> Result<CounterState, String> {
    let exists = match check_regular_file_exists(counter_path, COUNTER_RELATIVE_PATH) {
        Ok(flag) => flag,
        Err(reason) => return Err(counter_error(reason)),
    };
    if !exists {
        return Ok(CounterState::fresh(now_unix_secs));
    }
    let bytes = read_bounded_regular_file(counter_path, COUNTER_RELATIVE_PATH, MAX_HOOK_JSON_BYTES)
        .map_err(counter_error)?;
    parse_counter_bytes(&bytes)
}

fn parse_counter_bytes(bytes: &[u8]) -> Result<CounterState, String> {
    let value =
        parse_json(bytes, MAX_HOOK_JSON_BYTES).map_err(|error| counter_error(error.to_string()))?;
    let object = value
        .as_object()
        .ok_or_else(|| counter_error("root must be a JSON object".to_owned()))?;

    let tool_calls = read_required_u64(object, "tool_calls")?;
    let subagents = read_required_u64(object, "subagents")?;
    let repeat_count = read_required_u64(object, "repeat_count")?;
    let started_at_unix_secs = read_required_u64(object, "started_at_unix_secs")?;
    let last_signature = object
        .get("last_signature")
        .and_then(JsonValue::as_str)
        .ok_or_else(|| counter_error("last_signature must be a string".to_owned()))?
        .to_owned();

    Ok(CounterState {
        tool_calls,
        subagents,
        repeat_count,
        started_at_unix_secs,
        last_signature,
    })
}

fn write_counter_atomic(
    coco_dir: &Path,
    counter_path: &Path,
    state: &CounterState,
) -> Result<(), String> {
    let encoded = state
        .to_json()
        .map_err(|error| format!("failed to encode {COUNTER_RELATIVE_PATH}: {error}"))?;
    let (mut temp_file, temp_path) = create_unique_temp_file(coco_dir)?;

    let write_result = (|| -> io::Result<()> {
        temp_file.write_all(encoded.as_bytes())?;
        temp_file.sync_all()?;
        Ok(())
    })();

    drop(temp_file);

    if let Err(error) = write_result {
        let _ = fs::remove_file(&temp_path);
        return Err(format!(
            "failed to write temporary counter file for {COUNTER_RELATIVE_PATH}: {error}"
        ));
    }

    if let Err(error) = fs::rename(&temp_path, counter_path) {
        let _ = fs::remove_file(&temp_path);
        return Err(format!(
            "failed to replace {COUNTER_RELATIVE_PATH}: {error}"
        ));
    }

    Ok(())
}

fn create_unique_temp_file(coco_dir: &Path) -> Result<(File, PathBuf), String> {
    let process_id = std::process::id();
    for _ in 0..TEMP_FILE_ATTEMPTS {
        let sequence = TEMP_FILE_SEQUENCE.fetch_add(1, Ordering::Relaxed);
        let temp_path = coco_dir.join(format!("run-budget.counter.{process_id}.{sequence}.tmp"));
        match OpenOptions::new()
            .write(true)
            .create_new(true)
            .open(&temp_path)
        {
            Ok(file) => return Ok((file, temp_path)),
            Err(error) if error.kind() == ErrorKind::AlreadyExists => continue,
            Err(error) => {
                return Err(format!(
                    "failed to create temporary counter file in {COCO_DIR_NAME}: {error}"
                ));
            }
        }
    }
    Err(format!(
        "failed to allocate unique temporary counter file in {COCO_DIR_NAME}"
    ))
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
    let tool_input = object.get("tool_input").cloned().unwrap_or(JsonValue::Null);

    Ok(ToolCallPayload {
        tool_name,
        tool_input,
    })
}

fn current_unix_secs() -> Result<u64, String> {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|duration| duration.as_secs())
        .map_err(|error| format!("system clock precedes Unix epoch: {error}"))
}

/// Evaluate one tool call against `config` and `counter` without performing filesystem I/O.
pub fn evaluate_budget(
    config: &BudgetConfig,
    counter: &CounterState,
    tool_name: &str,
    signature: &str,
    now_unix_secs: u64,
) -> Result<CounterState, String> {
    if let Some(limit_minutes) = config.max_minutes {
        if now_unix_secs < counter.started_at_unix_secs {
            return Err(counter_error(
                "system clock moved backwards relative to started_at_unix_secs".to_owned(),
            ));
        }
        let elapsed_secs = now_unix_secs - counter.started_at_unix_secs;
        let limit_secs = limit_minutes
            .checked_mul(60)
            .ok_or_else(|| format!("invalid {CONFIG_RELATIVE_PATH}: max_minutes overflow"))?;
        if elapsed_secs >= limit_secs {
            return Err(format!(
                "run budget exceeded: max_minutes ({limit_minutes}) reached after {elapsed_secs}s"
            ));
        }
    }

    let next_tool_calls = counter
        .tool_calls
        .checked_add(1)
        .ok_or_else(|| counter_error("tool_calls overflow".to_owned()))?;
    if let Some(limit_tool_calls) = config.max_tool_calls {
        if next_tool_calls > limit_tool_calls {
            return Err(format!(
                "run budget exceeded: max_tool_calls ({limit_tool_calls}) reached"
            ));
        }
    }

    let is_subagent = SUBAGENT_TOOL_NAMES.contains(&tool_name);
    let next_subagents = if is_subagent {
        counter
            .subagents
            .checked_add(1)
            .ok_or_else(|| counter_error("subagents overflow".to_owned()))?
    } else {
        counter.subagents
    };
    if let Some(limit_subagents) = config.max_subagents {
        if is_subagent && next_subagents > limit_subagents {
            return Err(format!(
                "run budget exceeded: max_subagents ({limit_subagents}) reached"
            ));
        }
    }

    let next_repeat_count = if counter.last_signature == signature {
        counter
            .repeat_count
            .checked_add(1)
            .ok_or_else(|| counter_error("repeat_count overflow".to_owned()))?
    } else {
        1
    };
    if next_repeat_count >= config.repeat_limit {
        return Err(format!(
            "run budget exceeded: repeat_limit ({}) reached for tool {tool_name}",
            config.repeat_limit
        ));
    }

    Ok(CounterState {
        tool_calls: next_tool_calls,
        subagents: next_subagents,
        repeat_count: next_repeat_count,
        started_at_unix_secs: counter.started_at_unix_secs,
        last_signature: signature.to_owned(),
    })
}

/// Compute the canonical hashed call signature for a tool name and JSON input value.
pub fn call_signature(tool_name: &str, tool_input: &JsonValue) -> Result<String, String> {
    let canonical_input = tool_input
        .to_json()
        .map_err(|error| format!("invalid PreToolUse payload: {error}"))?;
    let mut canonical_bytes = Vec::with_capacity(tool_name.len() + 1 + canonical_input.len());
    canonical_bytes.extend_from_slice(tool_name.as_bytes());
    canonical_bytes.push(0);
    canonical_bytes.extend_from_slice(canonical_input.as_bytes());
    Ok(sha256_hex(&canonical_bytes))
}

/// Compute the lowercase hex SHA-256 digest of `data`.
pub fn sha256_hex(data: &[u8]) -> String {
    let digest = sha256_digest(data);
    let mut hex = String::with_capacity(digest.len() * 2);
    const HEX_DIGITS: &[u8; 16] = b"0123456789abcdef";
    for byte in digest {
        hex.push(HEX_DIGITS[usize::from(byte >> 4)] as char);
        hex.push(HEX_DIGITS[usize::from(byte & 0x0f)] as char);
    }
    hex
}

fn sha256_digest(data: &[u8]) -> [u8; 32] {
    let mut state = SHA256_INITIAL_STATE;
    let bit_length = (data.len() as u64).wrapping_mul(8);

    let (blocks, remainder) = data.as_chunks::<64>();
    for block in blocks {
        compress_sha256_block(&mut state, block);
    }

    let mut padded = [0u8; 128];
    padded[..remainder.len()].copy_from_slice(remainder);
    padded[remainder.len()] = 0x80;

    let total_padded_len = if remainder.len() < 56 { 64 } else { 128 };
    let length_offset = total_padded_len - 8;
    padded[length_offset..total_padded_len].copy_from_slice(&bit_length.to_be_bytes());

    let (padded_blocks, _padded_remainder) = padded[..total_padded_len].as_chunks::<64>();
    for block in padded_blocks {
        compress_sha256_block(&mut state, block);
    }

    let mut digest = [0u8; 32];
    for (slot, word) in digest.as_chunks_mut::<4>().0.iter_mut().zip(state.iter()) {
        slot.copy_from_slice(&word.to_be_bytes());
    }
    digest
}

fn compress_sha256_block(state: &mut [u32; 8], block: &[u8; 64]) {
    let mut schedule = [0u32; 64];
    for (word_index, chunk) in block.as_chunks::<4>().0.iter().enumerate() {
        schedule[word_index] = u32::from_be_bytes(*chunk);
    }
    for word_index in 16..64 {
        let prev_fifteen = schedule[word_index - 15];
        let prev_two = schedule[word_index - 2];
        let small_sigma_zero =
            prev_fifteen.rotate_right(7) ^ prev_fifteen.rotate_right(18) ^ (prev_fifteen >> 3);
        let small_sigma_one =
            prev_two.rotate_right(17) ^ prev_two.rotate_right(19) ^ (prev_two >> 10);
        schedule[word_index] = schedule[word_index - 16]
            .wrapping_add(small_sigma_zero)
            .wrapping_add(schedule[word_index - 7])
            .wrapping_add(small_sigma_one);
    }

    let mut reg_a = state[0];
    let mut reg_b = state[1];
    let mut reg_c = state[2];
    let mut reg_d = state[3];
    let mut reg_e = state[4];
    let mut reg_f = state[5];
    let mut reg_g = state[6];
    let mut reg_h = state[7];

    for round_index in 0..64 {
        let big_sigma_one = reg_e.rotate_right(6) ^ reg_e.rotate_right(11) ^ reg_e.rotate_right(25);
        let choice = (reg_e & reg_f) ^ ((!reg_e) & reg_g);
        let temp_one = reg_h
            .wrapping_add(big_sigma_one)
            .wrapping_add(choice)
            .wrapping_add(SHA256_ROUND_CONSTANTS[round_index])
            .wrapping_add(schedule[round_index]);
        let big_sigma_zero =
            reg_a.rotate_right(2) ^ reg_a.rotate_right(13) ^ reg_a.rotate_right(22);
        let majority = (reg_a & reg_b) ^ (reg_a & reg_c) ^ (reg_b & reg_c);
        let temp_two = big_sigma_zero.wrapping_add(majority);

        reg_h = reg_g;
        reg_g = reg_f;
        reg_f = reg_e;
        reg_e = reg_d.wrapping_add(temp_one);
        reg_d = reg_c;
        reg_c = reg_b;
        reg_b = reg_a;
        reg_a = temp_one.wrapping_add(temp_two);
    }

    state[0] = state[0].wrapping_add(reg_a);
    state[1] = state[1].wrapping_add(reg_b);
    state[2] = state[2].wrapping_add(reg_c);
    state[3] = state[3].wrapping_add(reg_d);
    state[4] = state[4].wrapping_add(reg_e);
    state[5] = state[5].wrapping_add(reg_f);
    state[6] = state[6].wrapping_add(reg_g);
    state[7] = state[7].wrapping_add(reg_h);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn sha256_matches_nist_test_vectors() {
        assert_eq!(
            sha256_hex(b""),
            "e3b0c44298fc1c149afbf4c8996fb92427ae41e4649b934ca495991b7852b855"
        );
        assert_eq!(
            sha256_hex(b"abc"),
            "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad"
        );
        assert_eq!(
            sha256_hex(b"abcdbcdecdefdefgefghfghighijhijkijkljklmklmnlmnomnopnopq"),
            "248d6a61d20638b8e5c026930c3e6039a33ce45964ff2167f6ecedd419db06c1"
        );
    }

    #[test]
    fn canonical_signature_is_key_order_independent_and_fixed_width() {
        let first = parse_json(br#"{"b":2,"a":1}"#, MAX_CLI_JSON_BYTES).unwrap();
        let second = parse_json(br#"{"a":1,"b":2}"#, MAX_CLI_JSON_BYTES).unwrap();
        let first_sig = call_signature("Write", &first).unwrap();
        let second_sig = call_signature("Write", &second).unwrap();
        assert_eq!(first_sig.len(), 64);
        assert_eq!(first_sig, second_sig);

        let other_tool = call_signature("Read", &first).unwrap();
        assert_ne!(first_sig, other_tool);
    }

    #[test]
    fn config_parser_validates_bounds_and_exact_integers() {
        let parsed = parse_budget_config(br#"{"max_minutes":60,"max_tool_calls":10}"#).unwrap();
        assert_eq!(
            parsed,
            BudgetConfig {
                max_minutes: Some(60),
                max_tool_calls: Some(10),
                max_subagents: None,
                repeat_limit: DEFAULT_REPEAT_LIMIT,
            }
        );

        let invalid_cases: &[&[u8]] = &[
            br#"[]"#,
            br#"{"max_minutes":1441}"#,
            br#"{"max_minutes":-1}"#,
            br#"{"max_minutes":1.5}"#,
            br#"{"max_tool_calls":1.0}"#,
            br#"{"max_subagents":"2"}"#,
            br#"{"repeat_limit":0}"#,
            br#"{"repeat_limit":1}"#,
            br#"{"max_tool_call":5}"#,
            br#"{"max_tool_calls":null}"#,
            br#"{bad json"#,
        ];
        for raw in invalid_cases {
            assert!(
                parse_budget_config(raw).is_err(),
                "expected invalid config to fail: {}",
                String::from_utf8_lossy(raw)
            );
        }

        let unknown_err =
            parse_budget_config(br#"{"max_tool_call":5}"#).expect_err("unknown key must fail");
        assert!(
            unknown_err.contains("max_tool_call"),
            "error should name unknown key: {unknown_err}"
        );

        let repeat_one_err =
            parse_budget_config(br#"{"repeat_limit":1}"#).expect_err("repeat_limit 1 must fail");
        assert!(
            repeat_one_err.contains("at least 2"),
            "error should state minimum 2: {repeat_one_err}"
        );
    }

    #[test]
    fn evaluator_enforces_minutes_tool_calls_subagents_and_repeats() {
        let config = BudgetConfig {
            max_minutes: Some(2),
            max_tool_calls: Some(5),
            max_subagents: Some(1),
            repeat_limit: 2,
        };
        let initial = CounterState {
            tool_calls: 0,
            subagents: 0,
            repeat_count: 0,
            started_at_unix_secs: 1_000,
            last_signature: String::new(),
        };

        let after_first = evaluate_budget(&config, &initial, "Task", "sig-a", 1_010).unwrap();
        assert_eq!(after_first.tool_calls, 1);
        assert_eq!(after_first.subagents, 1);
        assert_eq!(after_first.repeat_count, 1);
        assert_eq!(after_first.last_signature, "sig-a");

        let subagent_err = evaluate_budget(&config, &after_first, "Agent", "sig-b", 1_020)
            .expect_err("second subagent must be blocked");
        assert!(subagent_err.contains("max_subagents"));

        let repeat_err = evaluate_budget(&config, &after_first, "Read", "sig-a", 1_020)
            .expect_err("identical call hitting repeat_limit must be blocked");
        assert!(repeat_err.contains("repeat_limit"));

        let minutes_err = evaluate_budget(&config, &after_first, "Read", "sig-c", 1_120)
            .expect_err("elapsed time reaching max_minutes must be blocked");
        assert!(minutes_err.contains("max_minutes"));

        let clock_err = evaluate_budget(&config, &after_first, "Read", "sig-c", 999)
            .expect_err("clock regression must fail closed");
        assert!(clock_err.contains("clock"));
    }

    #[test]
    fn evaluator_checks_tool_call_cap_and_repeat_reset() {
        let config = BudgetConfig {
            max_minutes: None,
            max_tool_calls: Some(2),
            max_subagents: None,
            repeat_limit: 3,
        };
        let initial = CounterState {
            tool_calls: 0,
            subagents: 0,
            repeat_count: 0,
            started_at_unix_secs: 500,
            last_signature: String::new(),
        };
        let after_one = evaluate_budget(&config, &initial, "Read", "sig-a", 501).unwrap();
        let after_two = evaluate_budget(&config, &after_one, "Read", "sig-a", 502).unwrap();
        assert_eq!(after_two.repeat_count, 2);
        let cap_err = evaluate_budget(&config, &after_two, "Read", "sig-b", 503)
            .expect_err("third tool call must be blocked");
        assert!(cap_err.contains("max_tool_calls"));
    }

    #[test]
    fn counter_round_trips_and_rejects_corruption() {
        let original = CounterState {
            tool_calls: 4,
            subagents: 2,
            repeat_count: 1,
            started_at_unix_secs: 1_700_000_000,
            last_signature: sha256_hex(b"sample"),
        };
        let encoded = original.to_json().expect("counter should serialize");
        let parsed = parse_counter_bytes(encoded.as_bytes()).expect("counter should parse back");
        assert_eq!(parsed, original);

        let corrupted_samples: &[&[u8]] = &[
            b"corrupt",
            b"[]",
            br#"{"tool_calls":1}"#,
            br#"{"tool_calls":1.0,"subagents":0,"repeat_count":0,"started_at_unix_secs":1,"last_signature":""}"#,
            br#"{"tool_calls":1,"subagents":0,"repeat_count":0,"started_at_unix_secs":1,"last_signature":42}"#,
        ];
        for sample in corrupted_samples {
            let error = parse_counter_bytes(sample).expect_err("corrupt counter must fail");
            assert!(error.contains(COUNTER_RELATIVE_PATH));
            assert!(error.contains("remove"));
            assert!(error.contains("reset"));
        }
    }

    #[test]
    fn payload_parser_defaults_tool_input_and_surfaces_size_limit() {
        let parsed = parse_tool_call_payload(br#"{"tool_name":"Read"}"#).unwrap();
        assert_eq!(parsed.tool_name, "Read");
        assert_eq!(parsed.tool_input, JsonValue::Null);

        assert!(parse_tool_call_payload(br#"{"tool_name":"   "}"#).is_err());
        assert!(parse_tool_call_payload(br#"{"tool_input":{}}"#).is_err());

        let oversized = vec![b' '; MAX_CLI_JSON_BYTES + 1];
        let error = parse_tool_call_payload(&oversized).expect_err("oversized payload must fail");
        assert!(error.contains("too large"));
        assert!(error.contains("1048577"));
        assert!(error.contains("1048576"));
    }
}
