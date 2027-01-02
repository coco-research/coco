//! Strict NDJSON stream classification, eval case parsing, and summary metrics.
//!
//! File loading lives in `inputs.rs` (`load_cases` / `read_regular_nofollow`) so callers read
//! bounded regular files there and pass the raw bytes to [`parse_cases_bytes`].
#![forbid(unsafe_code)]

use std::collections::{BTreeMap, BTreeSet, VecDeque};
use std::path::PathBuf;
use std::sync::{Arc, Mutex};

use coco_core::json::{parse_json, JsonValue, MAX_CLI_JSON_BYTES};

/// Maximum number of evaluation cases accepted in one cases JSON file.
pub const MAX_EVAL_CASES: usize = 10_000;

const KNOWN_CASE_KEYS: &[&str] = &["id", "prompt", "should_fire"];
const MAX_CASE_ID_LEN: usize = 128;

/// One prompt evaluation case loaded from a cases JSON array.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct EvalCase {
    /// Unique identifier for the case (auto-generated when omitted in JSON).
    pub id: String,
    /// Prompt text executed against the evaluated skill.
    pub prompt: String,
    /// Whether the evaluated skill is expected to fire for this prompt.
    pub should_fire: bool,
}

/// Request payload passed to a [`PromptRunner`] for one isolated run.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct PromptRunRequest {
    /// Prompt text for the current case.
    pub prompt: String,
    /// Validated skill slug expected inside `Skill` tool calls.
    pub skill_slug: String,
    /// Isolated scratch project root directory.
    pub scratch_project: PathBuf,
    /// Isolated scratch `HOME` directory.
    pub scratch_home: PathBuf,
    /// Isolated scratch `TMPDIR` directory.
    pub scratch_tmp: PathBuf,
    /// Isolated scratch config directory (`XDG_CONFIG_HOME` / `CLAUDE_CONFIG_DIR`).
    pub scratch_config: PathBuf,
    /// Read-only installed `SKILL.md` path inside the scratch workspace.
    pub installed_skill_path: PathBuf,
    /// Per-run timeout budget in seconds.
    pub timeout_secs: u64,
    /// Positive decimal budget cap passed to `--max-budget-usd`.
    pub max_budget_usd: String,
}

/// Captured exit status and validated stdout stream from one prompt run.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct StreamOutput {
    /// Process exit status code (`0` indicates normal termination).
    pub exit_code: i32,
    /// Raw stdout text expected to contain NDJSON event objects.
    pub stdout: String,
}

impl StreamOutput {
    /// Build a [`StreamOutput`] from raw bytes, rejecting oversized, NUL, or non-UTF-8 stdout.
    pub fn from_bytes(exit_code: i32, stdout: &[u8]) -> Result<Self, String> {
        if stdout.len() > MAX_CLI_JSON_BYTES {
            return Err(format!("stdout exceeds {MAX_CLI_JSON_BYTES} bytes"));
        }
        if stdout.contains(&0) {
            return Err("stream stdout contains NUL byte".to_owned());
        }
        let text = std::str::from_utf8(stdout)
            .map_err(|_| "stream stdout is not valid UTF-8".to_owned())?;
        Ok(Self {
            exit_code,
            stdout: text.to_owned(),
        })
    }
}

/// Outcome returned by [`PromptRunner::run_prompt`].
pub type PromptRunOutcome = Result<StreamOutput, String>;

/// Abstraction over prompt execution so tests run entirely in memory.
pub trait PromptRunner {
    /// Return the CLI version identifier recorded in evaluation summaries.
    fn cli_version(&self) -> Result<String, String>;
    /// Execute one prompt inside the isolated scratch environment.
    fn run_prompt(&self, request: &PromptRunRequest) -> PromptRunOutcome;
}

type StubCallback = Arc<dyn Fn(&PromptRunRequest, usize) -> PromptRunOutcome + Send + Sync>;

enum StubMode {
    Sequence(VecDeque<PromptRunOutcome>),
    Callback {
        handler: StubCallback,
        next_idx: usize,
    },
}

/// Deterministic in-memory [`PromptRunner`] that never spawns processes or calls the network.
pub struct StubRunner {
    version: Result<String, String>,
    mode: Mutex<StubMode>,
    recorded: Mutex<Vec<PromptRunRequest>>,
}

impl StubRunner {
    /// Create a stub runner that pops pre-canned outcomes in call order.
    pub fn from_outcomes(
        version: impl Into<String>,
        outcomes: impl IntoIterator<Item = PromptRunOutcome>,
    ) -> Self {
        Self {
            version: Ok(version.into()),
            mode: Mutex::new(StubMode::Sequence(outcomes.into_iter().collect())),
            recorded: Mutex::new(Vec::new()),
        }
    }

    /// Create a stub runner backed by a callback receiving `(request, call_index)`.
    pub fn with_handler(
        version: impl Into<String>,
        handler: impl Fn(&PromptRunRequest, usize) -> PromptRunOutcome + Send + Sync + 'static,
    ) -> Self {
        Self {
            version: Ok(version.into()),
            mode: Mutex::new(StubMode::Callback {
                handler: Arc::new(handler),
                next_idx: 0,
            }),
            recorded: Mutex::new(Vec::new()),
        }
    }

    /// Return a cloned snapshot of all requests passed to [`Self::run_prompt`].
    pub fn recorded_requests(&self) -> Result<Vec<PromptRunRequest>, String> {
        self.recorded
            .lock()
            .map(|items| items.clone())
            .map_err(|_| "stub runner recorded lock poisoned".to_owned())
    }
}

impl PromptRunner for StubRunner {
    fn cli_version(&self) -> Result<String, String> {
        self.version.clone()
    }

    fn run_prompt(&self, request: &PromptRunRequest) -> PromptRunOutcome {
        self.recorded
            .lock()
            .map_err(|_| "stub runner recorded lock poisoned".to_owned())?
            .push(request.clone());

        let (handler, idx) = {
            let mut mode = self
                .mode
                .lock()
                .map_err(|_| "stub runner mode lock poisoned".to_owned())?;
            match &mut *mode {
                StubMode::Sequence(queue) => {
                    return queue
                        .pop_front()
                        .unwrap_or_else(|| Err("stub runner exhausted responses".to_owned()));
                }
                StubMode::Callback { handler, next_idx } => {
                    let idx = *next_idx;
                    *next_idx = idx
                        .checked_add(1)
                        .ok_or_else(|| "stub runner call index overflow".to_owned())?;
                    (Arc::clone(handler), idx)
                }
            }
        };
        handler(request, idx)
    }
}

/// Strict classification of one prompt run outcome.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum RunClassification {
    /// Final clean `result` event seen and an assistant `Skill` `tool_use` matched the slug.
    Fired,
    /// Final clean `result` event seen and no assistant `Skill` `tool_use` matched the slug.
    NotFired,
    /// Stream, exit code, size, UTF-8, framing, or `result` event failed verification.
    Errored,
}

/// Aggregated classification counts for one [`EvalCase`].
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct CaseResult {
    /// Case identifier.
    pub id: String,
    /// Prompt text executed for this case.
    pub prompt: String,
    /// Expected fire outcome.
    pub should_fire: bool,
    /// Number of runs classified as [`RunClassification::Fired`].
    pub fired: u64,
    /// Number of runs classified as [`RunClassification::NotFired`].
    pub not_fired: u64,
    /// Number of runs classified as [`RunClassification::Errored`].
    pub errored: u64,
    /// Total non-errored runs (`fired + not_fired`).
    pub completed: u64,
}

/// Skill path, slug, and SHA-256 integrity hashes recorded around an evaluation run.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct SkillIntegrityPin {
    /// Source skill directory or `SKILL.md` path.
    pub skill_path: PathBuf,
    /// Validated skill slug from frontmatter.
    pub skill_slug: String,
    /// Source SHA-256 digest before evaluation started.
    pub skill_sha256_before: String,
    /// Scratch installed copy SHA-256 digest before evaluation started.
    pub installed_skill_sha256: String,
    /// Source SHA-256 digest after evaluation finished.
    pub skill_sha256_after: String,
}

/// Honest summary metrics computed over completed and errored runs.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct EvalSummary {
    /// Pinned skill path, slug, and before/installed/after SHA-256 hashes.
    pub integrity: SkillIntegrityPin,
    /// CLI version identifier recorded by the runner.
    pub cli_version: String,
    /// Configured runs per prompt case.
    pub runs_per_case: u64,
    /// Configured timeout per run in seconds.
    pub timeout_secs: u64,
    /// Total planned runs (`cases.len() * runs_per_case`).
    pub planned_runs: u64,
    /// Total completed (non-errored) runs.
    pub completed_runs: u64,
    /// Total errored runs.
    pub errored_runs: u64,
    /// Completed positive (`should_fire == true`) runs.
    pub completed_pos: u64,
    /// Positive runs that fired.
    pub pos_fired: u64,
    /// Positive runs that did not fire.
    pub pos_not_fired: u64,
    /// Completed negative (`should_fire == false`) runs.
    pub completed_neg: u64,
    /// Negative runs that fired.
    pub neg_fired: u64,
    /// Negative runs that did not fire.
    pub neg_not_fired: u64,
    /// Fraction string or `"unmeasured"` when `completed_pos == 0`.
    pub recall: String,
    /// Decimal recall ratio rounded to 4 places, or `None` when unmeasured.
    pub recall_rate: Option<String>,
    /// Fraction string or `"not measured"` when `completed_neg == 0`.
    pub false_fire_rate: String,
    /// Decimal false-fire ratio rounded to 4 places, or `None` when not measured.
    pub false_fire_rate_decimal: Option<String>,
    /// Verdict (`MEASURED`, `PARTIAL (N run errors)`, or `UNMEASURED / FAILED`).
    pub verdict: String,
    /// Process exit code (`0` only for fully measured runs with zero run errors).
    pub exit_code: u8,
    /// Per-case aggregated results.
    pub cases: Vec<CaseResult>,
}

/// Strictly parse evaluation cases from raw UTF-8 JSON bytes.
pub fn parse_cases_bytes(bytes: &[u8]) -> Result<Vec<EvalCase>, String> {
    if bytes.len() > MAX_CLI_JSON_BYTES {
        return Err(format!("cases JSON exceeds {MAX_CLI_JSON_BYTES} bytes"));
    }
    if bytes.contains(&0) {
        return Err("cases JSON contains NUL byte".to_owned());
    }
    let parsed = parse_json(bytes, MAX_CLI_JSON_BYTES)
        .map_err(|err| format!("invalid cases JSON: {err}"))?;
    let items = parsed
        .as_array()
        .ok_or_else(|| "cases JSON must be a non-empty array".to_owned())?;
    if items.is_empty() || items.len() > MAX_EVAL_CASES {
        return Err(format!("cases JSON count must be 1..={MAX_EVAL_CASES}"));
    }

    let mut cases = Vec::with_capacity(items.len());
    let mut seen_ids = BTreeSet::new();
    for (index, item) in items.iter().enumerate() {
        let case = parse_single_case(index, item)?;
        if !seen_ids.insert(case.id.clone()) {
            return Err(format!("cases[{index}] duplicates case id '{}'", case.id));
        }
        cases.push(case);
    }
    Ok(cases)
}

fn parse_single_case(index: usize, item: &JsonValue) -> Result<EvalCase, String> {
    let object = item
        .as_object()
        .ok_or_else(|| format!("cases[{index}] must be a JSON object"))?;
    if let Some(key) = object
        .keys()
        .find(|k| !KNOWN_CASE_KEYS.contains(&k.as_str()))
    {
        return Err(format!("cases[{index}] contains unknown key '{key}'"));
    }

    let prompt = object
        .get("prompt")
        .and_then(JsonValue::as_str)
        .filter(|text| !text.trim().is_empty() && !text.contains('\0'))
        .ok_or_else(|| format!("cases[{index}].prompt must be a non-empty NUL-free string"))?;
    let should_fire = object
        .get("should_fire")
        .and_then(JsonValue::as_bool)
        .ok_or_else(|| format!("cases[{index}].should_fire must be a boolean"))?;
    let id = match object.get("id") {
        Some(value) => value
            .as_str()
            .filter(|text| {
                !text.trim().is_empty()
                    && text.len() <= MAX_CASE_ID_LEN
                    && !text.chars().any(char::is_control)
            })
            .ok_or_else(|| format!("cases[{index}].id is empty, too long, or has controls"))?
            .to_owned(),
        None => format!("case-{}", index + 1),
    };
    Ok(EvalCase {
        id,
        prompt: prompt.to_owned(),
        should_fire,
    })
}

/// Classify a prompt run strictly per E5 (assistant `Skill` `tool_use`) and E6 (final `result`).
pub fn classify_stream_outcome(outcome: PromptRunOutcome, skill_slug: &str) -> RunClassification {
    let Ok(output) = outcome else {
        return RunClassification::Errored;
    };
    if output.exit_code != 0
        || skill_slug.is_empty()
        || skill_slug.contains('\0')
        || output.stdout.len() > MAX_CLI_JSON_BYTES
        || output.stdout.contains('\0')
    {
        return RunClassification::Errored;
    }

    let mut saw_result = false;
    let mut fired = false;
    for raw_line in output.stdout.lines() {
        let line = raw_line.trim_matches([' ', '\t', '\r']);
        if line.is_empty() {
            continue;
        }
        let Ok(JsonValue::Object(map)) = parse_json(line.as_bytes(), MAX_CLI_JSON_BYTES) else {
            return RunClassification::Errored;
        };
        if saw_result {
            return RunClassification::Errored;
        }
        match map.get("type").and_then(JsonValue::as_str) {
            Some("result") if is_clean_result_event(&map) => saw_result = true,
            Some("result") => return RunClassification::Errored,
            Some("assistant") if is_assistant_skill_tool_use(&map, skill_slug) => fired = true,
            _ => {}
        }
    }

    if !saw_result {
        RunClassification::Errored
    } else if fired {
        RunClassification::Fired
    } else {
        RunClassification::NotFired
    }
}

fn is_assistant_skill_tool_use(event: &BTreeMap<String, JsonValue>, skill_slug: &str) -> bool {
    if event.get("type").and_then(JsonValue::as_str) != Some("assistant") {
        return false;
    }
    let Some(message) = event.get("message").and_then(JsonValue::as_object) else {
        return false;
    };
    if message.get("role").and_then(JsonValue::as_str) != Some("assistant") {
        return false;
    }
    let Some(content) = message.get("content").and_then(JsonValue::as_array) else {
        return false;
    };
    content.iter().any(|item| {
        let Some(block) = item.as_object() else {
            return false;
        };
        block.get("type").and_then(JsonValue::as_str) == Some("tool_use")
            && block.get("name").and_then(JsonValue::as_str) == Some("Skill")
            && block
                .get("input")
                .and_then(JsonValue::as_object)
                .and_then(|input| input.get("skill"))
                .and_then(JsonValue::as_str)
                == Some(skill_slug)
    })
}

fn is_clean_result_event(map: &BTreeMap<String, JsonValue>) -> bool {
    let is_error_ok = matches!(map.get("is_error"), None | Some(JsonValue::Bool(false)));
    let subtype_ok = match map.get("subtype") {
        None => true,
        Some(JsonValue::String(text)) => text == "success",
        Some(_) => false,
    };
    let error_ok = matches!(map.get("error"), None | Some(JsonValue::Null));
    let errors_ok = match map.get("errors") {
        None | Some(JsonValue::Null) => true,
        Some(JsonValue::Array(items)) => items.is_empty(),
        Some(_) => false,
    };
    let has_success_indicator = map.get("is_error") == Some(&JsonValue::Bool(false))
        || map.get("subtype").and_then(JsonValue::as_str) == Some("success");
    is_error_ok && subtype_ok && error_ok && errors_ok && has_success_indicator
}

fn sum_checked(left: u64, right: u64, label: &str) -> Result<u64, String> {
    left.checked_add(right)
        .ok_or_else(|| format!("{label} overflow"))
}

/// Execute all cases for `runs` repetitions through `runner` and return per-case counts.
pub fn execute_eval_cases<R: PromptRunner>(
    cases: &[EvalCase],
    runs: u64,
    skill_slug: &str,
    make_request: impl Fn(&EvalCase) -> PromptRunRequest,
    runner: &R,
) -> Result<Vec<CaseResult>, String> {
    if cases.is_empty() || runs == 0 || skill_slug.is_empty() || skill_slug.contains('\0') {
        return Err("cases, runs (>= 1), and NUL-free skill_slug must be valid".to_owned());
    }
    let _planned = (cases.len() as u64)
        .checked_mul(runs)
        .ok_or_else(|| "planned run count overflow".to_owned())?;

    let mut results = Vec::with_capacity(cases.len());
    for case in cases {
        let (mut fired, mut not_fired, mut errored) = (0u64, 0u64, 0u64);
        for _ in 0..runs {
            let request = make_request(case);
            if request.prompt != case.prompt {
                return Err(format!("request prompt mismatch for case '{}'", case.id));
            }
            if request.skill_slug != skill_slug {
                return Err(format!(
                    "request skill_slug '{}' does not match '{skill_slug}'",
                    request.skill_slug
                ));
            }
            match classify_stream_outcome(runner.run_prompt(&request), skill_slug) {
                RunClassification::Fired => fired = sum_checked(fired, 1, "fired")?,
                RunClassification::NotFired => not_fired = sum_checked(not_fired, 1, "not_fired")?,
                RunClassification::Errored => errored = sum_checked(errored, 1, "errored")?,
            }
        }
        let completed = sum_checked(fired, not_fired, "completed")?;
        results.push(CaseResult {
            id: case.id.clone(),
            prompt: case.prompt.clone(),
            should_fire: case.should_fire,
            fired,
            not_fired,
            errored,
            completed,
        });
    }
    Ok(results)
}

/// Compute checked summary metrics and verdict from per-case results and integrity hashes.
pub fn build_summary(
    integrity: SkillIntegrityPin,
    cli_version: String,
    runs_per_case: u64,
    timeout_secs: u64,
    planned_runs: u64,
    cases: Vec<CaseResult>,
) -> Result<EvalSummary, String> {
    let (mut pos_fired, mut pos_not_fired) = (0u64, 0u64);
    let (mut neg_fired, mut neg_not_fired, mut errored_runs) = (0u64, 0u64, 0u64);

    for case in &cases {
        let case_completed = sum_checked(case.fired, case.not_fired, "case completed")?;
        if case_completed != case.completed
            || sum_checked(case_completed, case.errored, "case runs")? != runs_per_case
        {
            return Err(format!("case '{}' accounting mismatch", case.id));
        }
        errored_runs = sum_checked(errored_runs, case.errored, "errored_runs")?;
        if case.should_fire {
            pos_fired = sum_checked(pos_fired, case.fired, "pos_fired")?;
            pos_not_fired = sum_checked(pos_not_fired, case.not_fired, "pos_not_fired")?;
        } else {
            neg_fired = sum_checked(neg_fired, case.fired, "neg_fired")?;
            neg_not_fired = sum_checked(neg_not_fired, case.not_fired, "neg_not_fired")?;
        }
    }

    let completed_pos = sum_checked(pos_fired, pos_not_fired, "completed_pos")?;
    let completed_neg = sum_checked(neg_fired, neg_not_fired, "completed_neg")?;
    let completed_runs = sum_checked(completed_pos, completed_neg, "completed_runs")?;
    let accounted = sum_checked(completed_runs, errored_runs, "accounted runs")?;
    if accounted != planned_runs {
        return Err(format!(
            "accounting mismatch: {completed_runs} + {errored_runs} != {planned_runs}"
        ));
    }

    let (recall, recall_rate) = format_ratio(pos_fired, completed_pos, "unmeasured");
    let (false_fire_rate, false_fire_rate_decimal) =
        format_ratio(neg_fired, completed_neg, "not measured");
    let (verdict, exit_code) = if completed_pos == 0 {
        ("UNMEASURED / FAILED".to_owned(), 1)
    } else if errored_runs > 0 {
        (format!("PARTIAL ({errored_runs} run errors)"), 1)
    } else {
        ("MEASURED".to_owned(), 0)
    };

    Ok(EvalSummary {
        integrity,
        cli_version,
        runs_per_case,
        timeout_secs,
        planned_runs,
        completed_runs,
        errored_runs,
        completed_pos,
        pos_fired,
        pos_not_fired,
        completed_neg,
        neg_fired,
        neg_not_fired,
        recall,
        recall_rate,
        false_fire_rate,
        false_fire_rate_decimal,
        verdict,
        exit_code,
        cases,
    })
}

fn format_ratio(numerator: u64, denominator: u64, label: &str) -> (String, Option<String>) {
    if denominator == 0 {
        (label.to_owned(), None)
    } else {
        let divisor = u128::from(denominator);
        let rate = (u128::from(numerator) * 10_000 + divisor / 2) / divisor;
        (
            format!("{numerator}/{denominator}"),
            Some(format!("{}.{:04}", rate / 10_000, rate % 10_000)),
        )
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const SLUG: &str = "demo-skill";
    const INIT: &str = r#"{"type":"system","subtype":"init"}"#;
    const OK_RES: &str = r#"{"type":"result","subtype":"success","is_error":false}"#;
    const SKILL: &str =
        r#"{"type":"tool_use","id":"t1","name":"Skill","input":{"skill":"demo-skill"}}"#;
    const FIRE: &str = r#"{"type":"assistant","message":{"role":"assistant","content":[{"type":"tool_use","id":"t1","name":"Skill","input":{"skill":"demo-skill"}}]}}"#;
    const TEXT: &str = r#"{"type":"assistant","message":{"role":"assistant","content":[{"type":"text","text":"no"}]}}"#;

    fn ok(lines: &[&str]) -> PromptRunOutcome {
        Ok(StreamOutput {
            exit_code: 0,
            stdout: lines.join("\n"),
        })
    }

    fn asst(role: &str, block: &str) -> String {
        format!(r#"{{"type":"assistant","message":{{{role}"content":[{block}]}}}}"#)
    }

    fn asst_ok(block: &str) -> String {
        asst(r#""role":"assistant","#, block)
    }

    fn res(fields: &str) -> String {
        format!(r#"{{"type":"result"{fields}}}"#)
    }

    fn classify(outcome: PromptRunOutcome) -> RunClassification {
        classify_stream_outcome(outcome, SLUG)
    }

    fn ok_wrap(stdout: String) -> PromptRunOutcome {
        Ok(StreamOutput {
            exit_code: 0,
            stdout,
        })
    }

    fn req_for(case: &EvalCase) -> PromptRunRequest {
        PromptRunRequest {
            prompt: case.prompt.clone(),
            skill_slug: SLUG.to_owned(),
            scratch_project: PathBuf::from("/tmp/s/project"),
            scratch_home: PathBuf::from("/tmp/s/home"),
            scratch_tmp: PathBuf::from("/tmp/s/tmp"),
            scratch_config: PathBuf::from("/tmp/s/config"),
            installed_skill_path: PathBuf::from("/tmp/s/.claude/skills/demo-skill/SKILL.md"),
            timeout_secs: 30,
            max_budget_usd: "0.25".to_owned(),
        }
    }

    fn pin() -> SkillIntegrityPin {
        let digest = "a".repeat(64);
        SkillIntegrityPin {
            skill_path: PathBuf::from("/skills/demo-skill"),
            skill_slug: SLUG.to_owned(),
            skill_sha256_before: digest.clone(),
            installed_skill_sha256: digest.clone(),
            skill_sha256_after: digest,
        }
    }

    fn row(id: &str, fired: u64, not_fired: u64, completed: u64) -> CaseResult {
        CaseResult {
            id: id.to_owned(),
            prompt: "p".to_owned(),
            should_fire: true,
            fired,
            not_fired,
            errored: 0,
            completed,
        }
    }

    fn summarize(ver: &str, runs: u64, planned: u64, cases: Vec<CaseResult>) -> EvalSummary {
        build_summary(pin(), ver.to_owned(), runs, 30, planned, cases).unwrap()
    }

    #[test]
    fn e5_strict_skill_trigger_detection_table() {
        let text_spoof = r#"{"type":"text","text":"{\"type\":\"tool_use\",\"name\":\"Skill\",\"input\":{\"skill\":\"demo-skill\"}}"}"#;
        let not_fired = [
            r#"{"skill":"demo-skill","triggered":true}"#.to_owned(),
            r#"{"type":"assistant","skill":"demo-skill","triggered":true}"#.to_owned(),
            format!(r#"{{"type":"user","message":{{"role":"assistant","content":[{SKILL}]}}}}"#),
            format!(r#"{{"type":"system","message":{{"role":"assistant","content":[{SKILL}]}}}}"#),
            asst(r#""role":"user","#, SKILL),
            asst("", SKILL),
            asst_ok(text_spoof),
            asst_ok(&format!(r#"{{"type":"tool_result","content":[{SKILL}]}}"#)),
            asst_ok(r#"{"name":"Skill","input":{"skill":"demo-skill"}}"#),
            asst_ok(r#"{"type":"tool_use","name":"Bash","input":{"skill":"demo-skill"}}"#),
            asst_ok(r#"{"type":"tool_use","name":"Skill","input":{"skill":"demo-skill-x"}}"#),
            asst_ok(r#"{"type":"tool_use","name":"Skill","input":{"skill":["demo-skill"]}}"#),
        ];
        for ev in &not_fired {
            let got = classify(ok(&[INIT, ev, OK_RES]));
            assert_eq!(got, RunClassification::NotFired, "{ev}");
        }
        let res_ev = res(&format!(
            r#","is_error":false,"message":{{"role":"assistant","content":[{SKILL}]}}"#
        ));
        assert_eq!(classify(ok(&[INIT, &res_ev])), RunClassification::NotFired);
        let mixed = asst_ok(&format!(r#"{{"type":"text","text":"go"}},{SKILL}"#));
        for ev in [FIRE, mixed.as_str()] {
            let got = classify(ok(&[INIT, ev, OK_RES]));
            assert_eq!(got, RunClassification::Fired, "{ev}");
        }
    }

    #[test]
    fn e6_requires_final_clean_result_event_table() {
        let nonzero = StreamOutput {
            exit_code: 1,
            stdout: format!("{FIRE}\n{OK_RES}"),
        };
        let bad_result_fields = [
            r#","subtype":"success","is_error":true"#,
            r#","is_error":"false""#,
            r#","subtype":"error_max_budget_usd","is_error":false"#,
            r#","subtype":"error_max_turns""#,
            r#","subtype":"error_during_execution""#,
            r#","subtype":123,"is_error":false"#,
            r#","is_error":false,"error":"boom""#,
            r#","is_error":false,"errors":["boom"]"#,
            r#","is_error":false,"errors":"boom""#,
            "",
        ];
        for fields in bad_result_fields {
            let got = classify(ok(&[FIRE, &res(fields)]));
            assert_eq!(got, RunClassification::Errored, "fields={fields}");
        }
        let bad_outcomes = [
            ok(&[]),
            ok(&["  ", "\t"]),
            ok(&[INIT]),
            ok(&[INIT, FIRE]),
            ok(&[OK_RES, INIT]),
            ok(&[OK_RES, OK_RES]),
            ok(&["[]", OK_RES]),
            ok(&[INIT, "{bad", OK_RES]),
            Ok(nonzero),
            Err("killed".to_owned()),
        ];
        for (idx, outcome) in bad_outcomes.into_iter().enumerate() {
            assert_eq!(classify(outcome), RunClassification::Errored, "idx={idx}");
        }
        let clean_sub = res(r#","subtype":"success","error":null,"errors":[]"#);
        let clean = [
            ok(&[TEXT, &res(r#","is_error":false"#)]),
            ok(&[TEXT, &clean_sub]),
            ok(&[TEXT, OK_RES, "", "  "]),
        ];
        for (idx, outcome) in clean.into_iter().enumerate() {
            assert_eq!(classify(outcome), RunClassification::NotFired, "idx={idx}");
        }
    }

    #[test]
    fn attacker_checks_bad_bytes_huge_input_and_nul() {
        let bad_utf8 = StreamOutput::from_bytes(0, &[0xff, 0xfe, 0x80]);
        assert!(bad_utf8.is_err());
        assert_eq!(classify(bad_utf8), RunClassification::Errored);
        assert!(StreamOutput::from_bytes(0, b"{\"type\":\"result\"}\0").is_err());
        let nul_out = ok_wrap(format!("{OK_RES}\0"));
        assert_eq!(classify(nul_out), RunClassification::Errored);

        let huge = vec![b' '; MAX_CLI_JSON_BYTES + 1];
        assert!(StreamOutput::from_bytes(0, &huge).is_err());
        assert!(parse_cases_bytes(&huge).is_err());
        let huge_out = format!("{}{OK_RES}", " ".repeat(MAX_CLI_JSON_BYTES));
        assert_eq!(classify(ok_wrap(huge_out)), RunClassification::Errored);
        let empty_slug = classify_stream_outcome(ok(&[OK_RES]), "");
        assert_eq!(empty_slug, RunClassification::Errored);

        let bad_cases: &[&[u8]] = &[
            &[0xff, 0xfe],
            b"[{\"prompt\":\"hi\",\"should_fire\":true}]\0",
            b"[]",
            br#"[{"prompt":"hi","should_fire":true,"extra":1}]"#,
            br#"[{"id":"a\nb","prompt":"hi","should_fire":true}]"#,
            br#"[{"id":"c\u00001","prompt":"hi","should_fire":true}]"#,
            br#"[{"id":"a","prompt":"hi\u0000x","should_fire":true}]"#,
            br#"[{"id":"a","prompt":"hi","should_fire":"yes"}]"#,
            br#"[{"prompt":"   ","should_fire":true}]"#,
            br#"[{"id":"case-2","prompt":"a","should_fire":true},{"prompt":"b","should_fire":false}]"#,
        ];
        for raw in bad_cases {
            assert!(parse_cases_bytes(raw).is_err(), "{raw:?}");
        }
        let long_id = format!(
            r#"[{{"id":"{}","prompt":"p","should_fire":true}}]"#,
            "x".repeat(MAX_CASE_ID_LEN + 1)
        );
        assert!(parse_cases_bytes(long_id.as_bytes()).is_err());
        let many = vec![r#"{"prompt":"p","should_fire":true}"#; MAX_EVAL_CASES + 1].join(",");
        assert!(parse_cases_bytes(format!("[{many}]").as_bytes()).is_err());
        let auto = parse_cases_bytes(br#"[{"prompt":"go","should_fire":true}]"#).unwrap();
        assert_eq!(auto[0].id, "case-1");
    }

    #[test]
    fn stub_runner_executes_cases_and_reports_honest_summary_verdicts() {
        let cases = parse_cases_bytes(
            br#"[{"id":"p1","prompt":"go","should_fire":true},{"id":"n1","prompt":"no","should_fire":false}]"#,
        )
        .unwrap();
        let (fire, no_fire) = (format!("{FIRE}\n{OK_RES}"), OK_RES.to_owned());
        let r_ok = StubRunner::from_outcomes(
            "stub-1.0",
            [
                ok_wrap(fire.clone()),
                ok_wrap(no_fire.clone()),
                ok_wrap(no_fire.clone()),
                ok_wrap(fire.clone()),
            ],
        );
        let c_ok = execute_eval_cases(&cases, 2, SLUG, req_for, &r_ok).unwrap();
        assert_eq!(r_ok.recorded_requests().unwrap().len(), 4);
        let s_ok = summarize(&r_ok.cli_version().unwrap(), 2, 4, c_ok);
        assert_eq!((s_ok.verdict.as_str(), s_ok.exit_code), ("MEASURED", 0));
        assert_eq!(s_ok.recall, "1/2");
        assert_eq!(s_ok.recall_rate.as_deref(), Some("0.5000"));
        assert_eq!(s_ok.false_fire_rate, "1/2");
        assert_eq!(s_ok.false_fire_rate_decimal.as_deref(), Some("0.5000"));

        let (pf, pnf) = (fire, no_fire);
        let r_part = StubRunner::with_handler("stub-1.0", move |_req, idx| match idx {
            0 => ok_wrap(pf.clone()),
            1 => Err("timeout".to_owned()),
            _ => ok_wrap(pnf.clone()),
        });
        let c_part = execute_eval_cases(&cases, 2, SLUG, req_for, &r_part).unwrap();
        let s_part = summarize("stub-1.0", 2, 4, c_part);
        assert_eq!(s_part.verdict, "PARTIAL (1 run errors)");
        assert_eq!((s_part.exit_code, s_part.recall.as_str()), (1, "1/1"));

        let r_err = StubRunner::from_outcomes("stub-1.0", [Err("killed".to_owned())]);
        let c_err = execute_eval_cases(&cases[..1], 2, SLUG, req_for, &r_err).unwrap();
        assert_eq!(c_err[0].errored, 2);
        let s_err = summarize("stub-1.0", 2, 2, c_err);
        assert_eq!(s_err.verdict, "UNMEASURED / FAILED");
        assert_eq!((s_err.exit_code, s_err.recall.as_str()), (1, "unmeasured"));
        assert_eq!(s_err.recall_rate, None);
        assert_eq!(s_err.false_fire_rate, "not measured");

        let overflow = vec![row("a", u64::MAX, 0, u64::MAX), row("b", 1, 0, 1)];
        assert!(build_summary(pin(), "s".to_owned(), 1, 30, u64::MAX, overflow).is_err());
        assert!(execute_eval_cases(&cases, u64::MAX, SLUG, req_for, &r_err).is_err());
        assert!(execute_eval_cases(&[], 1, SLUG, req_for, &r_err).is_err());
        assert!(execute_eval_cases(&cases, 0, SLUG, req_for, &r_err).is_err());
        assert!(execute_eval_cases(&cases[..1], 1, "other", req_for, &r_err).is_err());
        assert!(build_summary(pin(), "s".to_owned(), 2, 30, 2, vec![row("m", 1, 0, 2)]).is_err());
        assert!(build_summary(
            pin(),
            "s".to_owned(),
            2,
            30,
            4,
            vec![row("a", 4, 0, 4), row("b", 0, 0, 0)]
        )
        .is_err());
        assert_eq!(
            classify_stream_outcome(ok(&[INIT, FIRE, OK_RES, "\u{00A0}"]), SLUG),
            RunClassification::Errored
        );
        assert!(execute_eval_cases(
            &cases[..1],
            1,
            SLUG,
            |c| {
                let mut r = req_for(c);
                r.prompt = "wrong".to_owned();
                r
            },
            &r_err
        )
        .is_err());
        assert_eq!(
            format_ratio(3, 160, "unmeasured"),
            ("3/160".to_owned(), Some("0.0188".to_owned()))
        );
    }
}
