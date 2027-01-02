//! Locked, fail-closed `run-budget` PreToolUse hook guard (stdlib only).
#![forbid(unsafe_code)]

use std::path::Path;

use coco_core::json::JsonValue;

use crate::CliOutput;

/// Maximum permitted `max_minutes` value (24 hours).
pub const MAX_MINUTES: u64 = 1_440;

/// Default consecutive identical call limit when `repeat_limit` is omitted.
pub const DEFAULT_REPEAT_LIMIT: u64 = 3;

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

/// Return whether the CLI entry point should read bounded stdin bytes for `args`.
pub fn should_read_stdin(args: &[String]) -> bool {
    let Some((first, rest)) = args.split_first() else {
        return false;
    };
    first == "run-budget" && !rest.iter().any(|arg| arg == "-h" || arg == "--help")
}

/// Execute the `run-budget` subcommand against `args` and raw PreToolUse `stdin`.
pub fn run_cli(_args: &[String], _stdin: &[u8]) -> CliOutput {
    CliOutput::silent_ok()
}

/// Parse and validate `.coco/run-budget.json` bytes into a [`BudgetConfig`].
pub fn parse_budget_config(_bytes: &[u8]) -> Result<BudgetConfig, String> {
    Err("run-budget config parser not implemented".to_owned())
}

/// Evaluate one tool call against `config` and `counter` without performing filesystem I/O.
pub fn evaluate_budget(
    _config: &BudgetConfig,
    _counter: &CounterState,
    _tool_name: &str,
    _signature: &str,
    _now_unix_secs: u64,
) -> Result<CounterState, String> {
    Err("run-budget evaluator not implemented".to_owned())
}

/// Compute the lowercase hex SHA-256 digest of `data`.
pub fn sha256_hex(_data: &[u8]) -> String {
    String::new()
}

/// Compute the canonical hashed call signature for a tool name and JSON input value.
pub fn call_signature(_tool_name: &str, _tool_input: &JsonValue) -> Result<String, String> {
    Err("run-budget signature helper not implemented".to_owned())
}

#[allow(dead_code)]
fn _keep_path_import_alive(_path: &Path) {}

#[cfg(test)]
mod tests {
    use super::*;
    use coco_core::json::{parse_json, MAX_CLI_JSON_BYTES};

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
}
