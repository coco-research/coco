//! Read-only unified-diff risk classifier (`review-triage`, stdlib only).
#![forbid(unsafe_code)]

use std::collections::BTreeMap;
use std::fmt::Write as _;
use std::fs::{self, File, OpenOptions};
use std::io::{self, ErrorKind, Read, Write};
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::sync::atomic::{AtomicU64, Ordering};
use std::thread;

use coco_core::json::{JsonError, JsonNumber, JsonValue, MAX_CLI_JSON_BYTES};

use crate::CliOutput;

/// Maximum unified diff size accepted from `--diff-file` or `git diff` (16 MiB).
pub const MAX_DIFF_BYTES: usize = 16 * 1024 * 1024;

const MAX_GIT_STDERR_BYTES: usize = 65_536;
const MAX_JSON_OUTPUT_BYTES: usize = MAX_CLI_JSON_BYTES - 1;
const TEMP_FILE_ATTEMPTS: usize = 16;

const USAGE: &str = "\
usage: coco-skill-tools review-triage [--diff-file <path> | --base <ref>] [--repo <dir>] [--out <review-triage.md>] [--json]";

const NEUTRAL_NOTICE: &str = "Triage only; human review required before landing.";
const NOT_ASSESSED_NOTE: &str = "These areas were not assessed by static diff triage.";
const NOT_ASSESSED_ITEMS: &[&str] = &[
    "runtime behavior",
    "test execution",
    "business-logic correctness",
    "deployment environment",
];

const AUTH_PATH_TOKENS: &[&str] = &[
    "auth",
    "authn",
    "authz",
    "authentication",
    "authorization",
    "middleware",
    "security",
    "crypto",
    "cryptography",
    "oauth",
    "oauth2",
    "jwt",
    "session",
    "sessions",
    "permission",
    "permissions",
    "rbac",
    "acl",
    "credential",
    "credentials",
    "secret",
    "secrets",
    "token",
    "tokens",
];

const DEPENDENCY_BASENAMES: &[&str] = &[
    "package-lock.json",
    "yarn.lock",
    "pnpm-lock.yaml",
    "cargo.lock",
    "poetry.lock",
    "pipfile.lock",
    "gemfile.lock",
    "go.sum",
    "composer.lock",
    "package.json",
    "cargo.toml",
    "requirements.txt",
    "pyproject.toml",
];

const INSTRUCTION_BASENAMES: &[&str] = &["skill.md", "agents.md", "claude.md"];

const SQL_DANGER_PHRASES: &[&str] = &[
    "DROP TABLE",
    "DROP DATABASE",
    "TRUNCATE TABLE",
    "ALTER TABLE",
];

static TEMP_FILE_SEQUENCE: AtomicU64 = AtomicU64::new(0);

/// Risk tier assigned to a changed file during static diff triage.
#[derive(Clone, Copy, Debug, Eq, Ord, PartialEq, PartialOrd)]
pub enum RiskTier {
    /// Highest-priority file requiring careful manual inspection first.
    High,
    /// Standard code or configuration change without elevated signals.
    Medium,
    /// Documentation, test-only, or whitespace-only change.
    Low,
}

impl RiskTier {
    /// Return the uppercase wire label for this risk tier.
    pub fn as_str(self) -> &'static str {
        match self {
            Self::High => "HIGH",
            Self::Medium => "MEDIUM",
            Self::Low => "LOW",
        }
    }
}

/// Source used to obtain the unified diff input.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum DiffSource {
    /// Diff loaded from a local file via `--diff-file`.
    DiffFile,
    /// Diff generated via read-only `git diff <ref>...HEAD`.
    GitBase,
}

impl DiffSource {
    /// Return the stable JSON identifier for this diff source.
    pub fn as_str(self) -> &'static str {
        match self {
            Self::DiffFile => "diff-file",
            Self::GitBase => "git-base",
        }
    }
}

/// Parsed changes for a single file extracted from a unified diff.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct ParsedFile {
    /// Normalized repository-relative path without `a/` or `b/` prefixes.
    pub path: String,
    /// Added line contents without the leading `+` marker.
    pub added_lines: Vec<String>,
    /// Removed line contents without the leading `-` marker.
    pub removed_lines: Vec<String>,
    /// Whether the diff marks this file as binary.
    pub is_binary: bool,
    /// Whether the diff marks this file as renamed.
    pub is_rename: bool,
}

/// Risk classification result for one changed file.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct ClassifiedFile {
    /// Normalized repository-relative path.
    pub path: String,
    /// Assigned risk tier.
    pub risk: RiskTier,
    /// Stable identifier of the rule that determined `risk`.
    pub rule: &'static str,
    /// Concrete explanation of why `rule` matched.
    pub evidence: String,
    /// Count of added lines parsed from the diff.
    pub added_lines: usize,
    /// Count of removed lines parsed from the diff.
    pub removed_lines: usize,
    /// Whether the diff marks this file as binary.
    pub is_binary: bool,
    /// Whether the diff marks this file as renamed.
    pub is_rename: bool,
}

/// Full deterministic triage report for a unified diff.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct TriageReport {
    /// Input source used to read the diff.
    pub source: DiffSource,
    /// Classified files ordered by risk tier then path.
    pub files: Vec<ClassifiedFile>,
    /// Number of files classified as `HIGH`.
    pub high_count: usize,
    /// Number of files classified as `MEDIUM`.
    pub medium_count: usize,
    /// Number of files classified as `LOW`.
    pub low_count: usize,
}

struct ParsedArgs {
    diff_file: Option<PathBuf>,
    base_ref: Option<String>,
    repo_dir: Option<PathBuf>,
    out_path: Option<PathBuf>,
    json_output: bool,
    show_help: bool,
}

struct FileBuilder {
    git_header_path: Option<String>,
    old_path: Option<String>,
    new_path: Option<String>,
    rename_to_path: Option<String>,
    binary_path: Option<String>,
    added_lines: Vec<String>,
    removed_lines: Vec<String>,
    is_binary: bool,
    is_rename: bool,
    saw_hunk: bool,
}

impl FileBuilder {
    fn new(git_header_path: Option<String>) -> Self {
        Self {
            git_header_path,
            old_path: None,
            new_path: None,
            rename_to_path: None,
            binary_path: None,
            added_lines: Vec::new(),
            removed_lines: Vec::new(),
            is_binary: false,
            is_rename: false,
            saw_hunk: false,
        }
    }

    fn finish(self) -> Option<ParsedFile> {
        let path = self
            .new_path
            .or(self.rename_to_path)
            .or(self.old_path)
            .or(self.binary_path)
            .or(self.git_header_path)?;
        if path.is_empty() {
            return None;
        }
        Some(ParsedFile {
            path,
            added_lines: self.added_lines,
            removed_lines: self.removed_lines,
            is_binary: self.is_binary,
            is_rename: self.is_rename,
        })
    }
}

/// Dispatch CLI arguments for `coco-skill-tools review-triage`.
pub fn run_cli(args: &[String]) -> CliOutput {
    let parsed = match parse_args(args) {
        Ok(parsed) => parsed,
        Err(message) => return CliOutput::error(message),
    };
    if parsed.show_help {
        return CliOutput::ok(USAGE.to_owned());
    }

    let (source, diff_text) = match (&parsed.diff_file, &parsed.base_ref) {
        (Some(path), None) => match read_diff_file(path) {
            Ok(text) => (DiffSource::DiffFile, text),
            Err(message) => return CliOutput::error(message),
        },
        (None, Some(base_ref)) => {
            let repo_dir = match &parsed.repo_dir {
                Some(path) => path.clone(),
                None => match std::env::current_dir() {
                    Ok(dir) => dir,
                    Err(error) => {
                        return CliOutput::error(format!(
                            "failed to determine current directory: {error}"
                        ));
                    }
                },
            };
            match read_git_diff(&repo_dir, base_ref) {
                Ok(text) => (DiffSource::GitBase, text),
                Err(message) => return CliOutput::error(message),
            }
        }
        (Some(_), Some(_)) => {
            return CliOutput::error(format!(
                "--diff-file and --base are mutually exclusive\n{USAGE}"
            ));
        }
        (None, None) => {
            return CliOutput::error(format!("one of --diff-file or --base is required\n{USAGE}"));
        }
    };

    let report = triage_diff(&diff_text, source);
    let markdown = render_markdown(&report);

    if let Some(out_path) = &parsed.out_path {
        if let Err(message) = write_output_file(out_path, &markdown) {
            return CliOutput::error(message);
        }
    }

    if parsed.json_output {
        match render_json(&report) {
            Ok(json) => CliOutput::ok(json),
            Err(message) => CliOutput::error(message),
        }
    } else {
        CliOutput::ok(markdown)
    }
}

/// Parse a unified diff into per-file records using hunk line counters.
pub fn parse_unified_diff(diff_text: &str) -> Vec<ParsedFile> {
    let mut files = Vec::new();
    let mut current: Option<FileBuilder> = None;
    let mut old_remaining = 0u64;
    let mut new_remaining = 0u64;

    for raw_line in diff_text.lines() {
        let line = raw_line.strip_suffix('\r').unwrap_or(raw_line);

        if old_remaining > 0 || new_remaining > 0 {
            if let Some(rest) = line.strip_prefix('+') {
                if let Some(builder) = current.as_mut() {
                    builder.added_lines.push(rest.to_owned());
                }
                new_remaining = new_remaining.saturating_sub(1);
            } else if let Some(rest) = line.strip_prefix('-') {
                if let Some(builder) = current.as_mut() {
                    builder.removed_lines.push(rest.to_owned());
                }
                old_remaining = old_remaining.saturating_sub(1);
            } else if line.starts_with(' ') || line.is_empty() {
                old_remaining = old_remaining.saturating_sub(1);
                new_remaining = new_remaining.saturating_sub(1);
            }
            continue;
        }

        if let Some(rest) = line.strip_prefix("diff --git ") {
            if let Some(finished) = current.take().and_then(FileBuilder::finish) {
                files.push(finished);
            }
            current = Some(FileBuilder::new(parse_git_header_path(rest)));
            continue;
        }

        if let Some((old_count, new_count)) = parse_hunk_header(line) {
            if let Some(builder) = current.as_mut() {
                builder.saw_hunk = true;
            }
            old_remaining = old_count;
            new_remaining = new_count;
            continue;
        }

        if let Some(raw_old) = line.strip_prefix("--- ") {
            let needs_new_builder = match current.as_ref() {
                None => true,
                Some(builder) => builder.saw_hunk,
            };
            if needs_new_builder {
                if let Some(finished) = current.take().and_then(FileBuilder::finish) {
                    files.push(finished);
                }
                current = Some(FileBuilder::new(None));
            }
            if let Some(builder) = current.as_mut() {
                if let Some(path) = normalize_diff_header_path(raw_old, 'a') {
                    builder.old_path = Some(path);
                }
            }
            continue;
        }

        if let Some(raw_new) = line.strip_prefix("+++ ") {
            if let Some(builder) = current.as_mut() {
                if let Some(path) = normalize_diff_header_path(raw_new, 'b') {
                    builder.new_path = Some(path);
                }
            }
            continue;
        }

        if let Some(old_name) = line.strip_prefix("rename from ") {
            let builder = current.get_or_insert_with(|| FileBuilder::new(None));
            builder.is_rename = true;
            if builder.old_path.is_none() {
                builder.old_path = Some(normalize_plain_path(old_name));
            }
            continue;
        }

        if let Some(new_name) = line.strip_prefix("rename to ") {
            let builder = current.get_or_insert_with(|| FileBuilder::new(None));
            builder.is_rename = true;
            builder.rename_to_path = Some(normalize_plain_path(new_name));
            continue;
        }

        if line == "GIT binary patch" {
            let builder = current.get_or_insert_with(|| FileBuilder::new(None));
            builder.is_binary = true;
            continue;
        }

        if let Some(rest) = line
            .strip_prefix("Binary files ")
            .and_then(|text| text.strip_suffix(" differ"))
        {
            let builder = current.get_or_insert_with(|| FileBuilder::new(None));
            builder.is_binary = true;
            if builder.binary_path.is_none() {
                builder.binary_path = parse_binary_diff_path(rest);
            }
        }
    }

    if let Some(finished) = current.and_then(FileBuilder::finish) {
        files.push(finished);
    }

    files
}

/// Classify a single parsed diff file into a [`ClassifiedFile`].
pub fn classify_file(file: &ParsedFile) -> ClassifiedFile {
    let (risk, rule, evidence) = evaluate_rules(file);
    ClassifiedFile {
        path: file.path.clone(),
        risk,
        rule,
        evidence,
        added_lines: file.added_lines.len(),
        removed_lines: file.removed_lines.len(),
        is_binary: file.is_binary,
        is_rename: file.is_rename,
    }
}

/// Parse, classify, count, and deterministically sort a unified diff.
pub fn triage_diff(diff_text: &str, source: DiffSource) -> TriageReport {
    let mut files: Vec<ClassifiedFile> = parse_unified_diff(diff_text)
        .iter()
        .map(classify_file)
        .collect();
    files.sort_by(|left, right| left.risk.cmp(&right.risk).then(left.path.cmp(&right.path)));

    let mut high_count = 0usize;
    let mut medium_count = 0usize;
    let mut low_count = 0usize;
    for entry in &files {
        match entry.risk {
            RiskTier::High => high_count += 1,
            RiskTier::Medium => medium_count += 1,
            RiskTier::Low => low_count += 1,
        }
    }

    TriageReport {
        source,
        files,
        high_count,
        medium_count,
        low_count,
    }
}

/// Render a [`TriageReport`] as human-readable Markdown.
pub fn render_markdown(report: &TriageReport) -> String {
    let mut out = String::new();
    let _ = writeln!(out, "# Review Triage");
    let _ = writeln!(out);
    let _ = writeln!(out, "{NEUTRAL_NOTICE}");
    let _ = writeln!(out);
    let _ = writeln!(out, "- Total files: {}", report.files.len());
    let _ = writeln!(out, "- HIGH: {}", report.high_count);
    let _ = writeln!(out, "- MEDIUM: {}", report.medium_count);
    let _ = writeln!(out, "- LOW: {}", report.low_count);
    let _ = writeln!(out);

    let _ = writeln!(out, "## High-Risk Read-First");
    let _ = writeln!(out);
    let high_files: Vec<&ClassifiedFile> = report
        .files
        .iter()
        .filter(|entry| entry.risk == RiskTier::High)
        .collect();
    if high_files.is_empty() {
        let _ = writeln!(out, "None.");
    } else {
        for entry in high_files {
            let safe_path = escape_inline_code(&entry.path);
            let safe_evidence = sanitize_markdown_text(&entry.evidence);
            let _ = writeln!(
                out,
                "- `{safe_path}` (rule: `{}`) - {safe_evidence}",
                entry.rule
            );
        }
    }
    let _ = writeln!(out);

    let _ = writeln!(out, "## File Classifications");
    let _ = writeln!(out);
    if report.files.is_empty() {
        let _ = writeln!(out, "No changed files in diff.");
    } else {
        let _ = writeln!(out, "| Path | Risk | Rule | Evidence | +Lines | -Lines |");
        let _ = writeln!(out, "| --- | --- | --- | --- | ---: | ---: |");
        for entry in &report.files {
            let safe_path = escape_table_cell(&entry.path);
            let safe_evidence = escape_table_cell(&entry.evidence);
            let _ = writeln!(
                out,
                "| `{safe_path}` | {} | `{}` | {safe_evidence} | {} | {} |",
                entry.risk.as_str(),
                entry.rule,
                entry.added_lines,
                entry.removed_lines
            );
        }
    }
    let _ = writeln!(out);

    let _ = writeln!(out, "## Review Checklist");
    let _ = writeln!(out);
    for item in build_checklist(report) {
        let _ = writeln!(out, "- [ ] {item}");
    }
    let _ = writeln!(out);

    let _ = writeln!(out, "## Not Assessed");
    let _ = writeln!(out);
    let _ = writeln!(out, "{NOT_ASSESSED_NOTE}");
    let _ = writeln!(out);
    let _ = writeln!(out, "- Runtime behavior and performance under real load");
    let _ = writeln!(out, "- Test execution results and coverage adequacy");
    let _ = writeln!(out, "- Business-logic correctness and product intent");
    let _ = write!(
        out,
        "- Deployment environment, infrastructure state, and external services"
    );

    out
}

/// Render a [`TriageReport`] as compact RFC 8259 JSON bounded to `MAX_CLI_JSON_BYTES - 1`.
pub fn render_json(report: &TriageReport) -> Result<String, String> {
    let full = encode_json_report(report, report.files.len(), false)?;
    if full.len() <= MAX_JSON_OUTPUT_BYTES {
        return Ok(full);
    }

    let mut low = 0usize;
    let mut high = report.files.len();
    let mut best: Option<String> = None;

    while low <= high {
        let mid = low + (high - low) / 2;
        let candidate = encode_json_report(report, mid, true)?;
        if candidate.len() <= MAX_JSON_OUTPUT_BYTES {
            best = Some(candidate);
            low = mid + 1;
        } else if mid == 0 {
            break;
        } else {
            high = mid - 1;
        }
    }

    best.ok_or_else(|| {
        format!("JSON output exceeds maximum size limit of {MAX_JSON_OUTPUT_BYTES} bytes")
    })
}

fn encode_json_report(
    report: &TriageReport,
    keep_count: usize,
    truncated: bool,
) -> Result<String, String> {
    let file_values: Vec<JsonValue> = report.files[..keep_count]
        .iter()
        .map(file_to_json_value)
        .collect();

    let mut summary = BTreeMap::new();
    summary.insert(
        "high".to_owned(),
        JsonValue::Number(JsonNumber::U64(report.high_count as u64)),
    );
    summary.insert(
        "low".to_owned(),
        JsonValue::Number(JsonNumber::U64(report.low_count as u64)),
    );
    summary.insert(
        "medium".to_owned(),
        JsonValue::Number(JsonNumber::U64(report.medium_count as u64)),
    );
    summary.insert(
        "total_files".to_owned(),
        JsonValue::Number(JsonNumber::U64(report.files.len() as u64)),
    );

    let not_assessed: Vec<JsonValue> = NOT_ASSESSED_ITEMS
        .iter()
        .map(|item| JsonValue::String((*item).to_owned()))
        .collect();

    let mut root = BTreeMap::new();
    root.insert("files".to_owned(), JsonValue::Array(file_values));
    root.insert("not_assessed".to_owned(), JsonValue::Array(not_assessed));
    root.insert(
        "not_assessed_note".to_owned(),
        JsonValue::String(NOT_ASSESSED_NOTE.to_owned()),
    );
    root.insert(
        "notice".to_owned(),
        JsonValue::String(NEUTRAL_NOTICE.to_owned()),
    );
    root.insert(
        "source".to_owned(),
        JsonValue::String(report.source.as_str().to_owned()),
    );
    root.insert("summary".to_owned(), JsonValue::Object(summary));
    root.insert("truncated".to_owned(), JsonValue::Bool(truncated));

    JsonValue::Object(root)
        .to_json()
        .map_err(|error: JsonError| format!("failed to serialize JSON report: {error}"))
}

fn file_to_json_value(entry: &ClassifiedFile) -> JsonValue {
    let mut map = BTreeMap::new();
    map.insert(
        "added_lines".to_owned(),
        JsonValue::Number(JsonNumber::U64(entry.added_lines as u64)),
    );
    map.insert(
        "evidence".to_owned(),
        JsonValue::String(escape_unsafe_chars(&entry.evidence)),
    );
    map.insert("is_binary".to_owned(), JsonValue::Bool(entry.is_binary));
    map.insert("is_rename".to_owned(), JsonValue::Bool(entry.is_rename));
    map.insert(
        "path".to_owned(),
        JsonValue::String(escape_unsafe_chars(&entry.path)),
    );
    map.insert(
        "removed_lines".to_owned(),
        JsonValue::Number(JsonNumber::U64(entry.removed_lines as u64)),
    );
    map.insert(
        "risk".to_owned(),
        JsonValue::String(entry.risk.as_str().to_owned()),
    );
    map.insert("rule".to_owned(), JsonValue::String(entry.rule.to_owned()));
    JsonValue::Object(map)
}

fn parse_args(args: &[String]) -> Result<ParsedArgs, String> {
    let mut diff_file: Option<PathBuf> = None;
    let mut base_ref: Option<String> = None;
    let mut repo_dir: Option<PathBuf> = None;
    let mut out_path: Option<PathBuf> = None;
    let mut json_output = false;
    let mut show_help = false;

    let mut index = 0usize;
    while index < args.len() {
        let arg = args[index].as_str();
        match arg {
            "-h" | "--help" => {
                show_help = true;
                index += 1;
            }
            "--json" => {
                json_output = true;
                index += 1;
            }
            "--diff-file" => {
                let value = take_flag_value(args, index, "--diff-file")?;
                if diff_file.replace(PathBuf::from(value)).is_some() {
                    return Err(format!("duplicate flag --diff-file\n{USAGE}"));
                }
                index += 2;
            }
            "--base" => {
                let value = take_flag_value(args, index, "--base")?;
                validate_base_ref(value)?;
                if base_ref.replace(value.to_owned()).is_some() {
                    return Err(format!("duplicate flag --base\n{USAGE}"));
                }
                index += 2;
            }
            "--repo" => {
                let value = take_flag_value(args, index, "--repo")?;
                if repo_dir.replace(PathBuf::from(value)).is_some() {
                    return Err(format!("duplicate flag --repo\n{USAGE}"));
                }
                index += 2;
            }
            "--out" => {
                let value = take_flag_value(args, index, "--out")?;
                if out_path.replace(PathBuf::from(value)).is_some() {
                    return Err(format!("duplicate flag --out\n{USAGE}"));
                }
                index += 2;
            }
            other => {
                return Err(format!(
                    "unknown argument for review-triage: {other}\n{USAGE}"
                ));
            }
        }
    }

    if !show_help {
        match (&diff_file, &base_ref) {
            (Some(_), Some(_)) => {
                return Err(format!(
                    "--diff-file and --base are mutually exclusive\n{USAGE}"
                ));
            }
            (None, None) => {
                return Err(format!("one of --diff-file or --base is required\n{USAGE}"));
            }
            _ => {}
        }
    }

    Ok(ParsedArgs {
        diff_file,
        base_ref,
        repo_dir,
        out_path,
        json_output,
        show_help,
    })
}

fn take_flag_value<'a>(args: &'a [String], index: usize, flag: &str) -> Result<&'a str, String> {
    let Some(value) = args.get(index + 1) else {
        return Err(format!("missing value for {flag}\n{USAGE}"));
    };
    if value.trim().is_empty() {
        return Err(format!("value for {flag} must not be empty\n{USAGE}"));
    }
    Ok(value.as_str())
}

fn validate_base_ref(base_ref: &str) -> Result<(), String> {
    if base_ref.trim().is_empty() {
        return Err("invalid --base ref: must not be empty".to_owned());
    }
    if base_ref.starts_with('-') {
        return Err(format!(
            "invalid --base ref {base_ref:?}: ref must not start with '-'"
        ));
    }
    if base_ref.contains("..") {
        return Err(format!(
            "invalid --base ref {base_ref:?}: ref must not contain '..'"
        ));
    }
    if base_ref
        .chars()
        .any(|ch| ch.is_whitespace() || ch.is_control())
    {
        return Err(format!(
            "invalid --base ref {base_ref:?}: ref must not contain whitespace or control characters"
        ));
    }
    Ok(())
}

fn read_diff_file(path: &Path) -> Result<String, String> {
    let meta = fs::symlink_metadata(path)
        .map_err(|error| format!("failed to inspect diff file {}: {error}", path.display()))?;
    if meta.file_type().is_symlink() {
        return Err(format!(
            "diff file must not be a symlink: {}",
            path.display()
        ));
    }
    if !meta.is_file() {
        return Err(format!(
            "diff file must be a regular file: {}",
            path.display()
        ));
    }

    let file = File::open(path)
        .map_err(|error| format!("failed to open diff file {}: {error}", path.display()))?;
    let opened_meta = file
        .metadata()
        .map_err(|error| format!("failed to inspect diff file {}: {error}", path.display()))?;
    if !opened_meta.is_file() {
        return Err(format!(
            "diff file must be a regular file: {}",
            path.display()
        ));
    }

    let max_read = (MAX_DIFF_BYTES as u64).saturating_add(1);
    let mut bytes = Vec::new();
    file.take(max_read)
        .read_to_end(&mut bytes)
        .map_err(|error| format!("failed to read diff file {}: {error}", path.display()))?;
    if bytes.len() > MAX_DIFF_BYTES {
        return Err(format!(
            "diff file too large: exceeds limit of {MAX_DIFF_BYTES} bytes"
        ));
    }

    Ok(String::from_utf8_lossy(&bytes).into_owned())
}

fn read_git_diff(repo_dir: &Path, base_ref: &str) -> Result<String, String> {
    let repo_meta = fs::metadata(repo_dir).map_err(|error| {
        format!(
            "failed to inspect repository {}: {error}",
            repo_dir.display()
        )
    })?;
    if !repo_meta.is_dir() {
        return Err(format!(
            "repository path must be a directory: {}",
            repo_dir.display()
        ));
    }

    let range = format!("{base_ref}...HEAD");
    let mut child = Command::new("git")
        .arg("--no-optional-locks")
        .arg("--literal-pathspecs")
        .arg("-C")
        .arg(repo_dir)
        .arg("-c")
        .arg("core.quotepath=false")
        .arg("-c")
        .arg("diff.external=")
        .arg("-c")
        .arg("diff.textconv=")
        .arg("-c")
        .arg("diff.noprefix=false")
        .arg("-c")
        .arg("diff.mnemonicPrefix=false")
        .arg("-c")
        .arg("diff.suppressBlankEmpty=false")
        .arg("diff")
        .arg("--no-ext-diff")
        .arg("--no-textconv")
        .arg("--no-color")
        .arg("-O/dev/null")
        .arg(range)
        .arg("--")
        .env("GIT_TERMINAL_PROMPT", "0")
        .env("GIT_NO_LAZY_FETCH", "1")
        .env("GIT_CONFIG_NOSYSTEM", "1")
        .env("GIT_CONFIG_GLOBAL", "/dev/null")
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .map_err(|error| format!("failed to spawn git diff: {error}"))?;

    let stderr_handle = child.stderr.take().map(|mut pipe| {
        thread::spawn(move || -> Vec<u8> {
            let mut captured = Vec::new();
            let mut chunk = [0u8; 4096];
            loop {
                match pipe.read(&mut chunk) {
                    Ok(0) | Err(_) => break,
                    Ok(count) => {
                        let remaining = MAX_GIT_STDERR_BYTES.saturating_sub(captured.len());
                        if remaining > 0 {
                            let take = remaining.min(count);
                            captured.extend_from_slice(&chunk[..take]);
                        }
                    }
                }
            }
            captured
        })
    });

    let mut stdout_bytes = Vec::new();
    let max_read = (MAX_DIFF_BYTES as u64).saturating_add(1);
    if let Some(stdout) = child.stdout.take() {
        stdout
            .take(max_read)
            .read_to_end(&mut stdout_bytes)
            .map_err(|error| format!("failed to read git diff output: {error}"))?;
    }

    if stdout_bytes.len() > MAX_DIFF_BYTES {
        let _ = child.kill();
        let _ = child.wait();
        if let Some(handle) = stderr_handle {
            let _ = handle.join();
        }
        return Err(format!(
            "git diff output too large: exceeds limit of {MAX_DIFF_BYTES} bytes"
        ));
    }

    let status = child
        .wait()
        .map_err(|error| format!("failed waiting for git diff: {error}"))?;
    let stderr_bytes = stderr_handle
        .and_then(|handle| handle.join().ok())
        .unwrap_or_default();

    if !status.success() {
        let stderr_msg = String::from_utf8_lossy(&stderr_bytes);
        let trimmed = stderr_msg.trim();
        if trimmed.is_empty() {
            return Err(format!("git diff failed with status {status}"));
        }
        return Err(format!("git diff failed: {trimmed}"));
    }

    Ok(String::from_utf8_lossy(&stdout_bytes).into_owned())
}

fn write_output_file(out_path: &Path, markdown: &str) -> Result<(), String> {
    match fs::symlink_metadata(out_path) {
        Ok(meta) => {
            if meta.file_type().is_symlink() {
                return Err(format!(
                    "output path must not be a symlink: {}",
                    out_path.display()
                ));
            }
            if !meta.is_file() {
                return Err(format!(
                    "output path must be a regular file: {}",
                    out_path.display()
                ));
            }
        }
        Err(error) if error.kind() == ErrorKind::NotFound => {}
        Err(error) => {
            return Err(format!(
                "failed to inspect output path {}: {error}",
                out_path.display()
            ));
        }
    }

    let parent = match out_path.parent() {
        Some(dir) if !dir.as_os_str().is_empty() => dir,
        _ => Path::new("."),
    };
    let (mut temp_file, temp_path) = create_unique_temp_file(parent)?;

    let write_result = (|| -> io::Result<()> {
        temp_file.write_all(markdown.as_bytes())?;
        temp_file.write_all(b"\n")?;
        temp_file.sync_all()?;
        Ok(())
    })();
    drop(temp_file);

    if let Err(error) = write_result {
        let _ = fs::remove_file(&temp_path);
        return Err(format!(
            "failed to write output file {}: {error}",
            out_path.display()
        ));
    }

    if let Err(error) = fs::rename(&temp_path, out_path) {
        let _ = fs::remove_file(&temp_path);
        return Err(format!(
            "failed to finalize output file {}: {error}",
            out_path.display()
        ));
    }

    Ok(())
}

fn create_unique_temp_file(parent: &Path) -> Result<(File, PathBuf), String> {
    let pid = std::process::id();
    for _ in 0..TEMP_FILE_ATTEMPTS {
        let sequence = TEMP_FILE_SEQUENCE.fetch_add(1, Ordering::Relaxed);
        let candidate = parent.join(format!(".review-triage.{pid}.{sequence}.tmp"));
        match OpenOptions::new()
            .write(true)
            .create_new(true)
            .open(&candidate)
        {
            Ok(file) => return Ok((file, candidate)),
            Err(error) if error.kind() == ErrorKind::AlreadyExists => continue,
            Err(error) => {
                return Err(format!(
                    "failed to create temporary output file in {}: {error}",
                    parent.display()
                ));
            }
        }
    }
    Err(format!(
        "failed to allocate temporary output file in {}",
        parent.display()
    ))
}

fn evaluate_rules(file: &ParsedFile) -> (RiskTier, &'static str, String) {
    let lower_path = file.path.to_ascii_lowercase();
    let basename = lower_path.rsplit('/').next().unwrap_or(lower_path.as_str());

    if is_database_migration(&lower_path) {
        return (
            RiskTier::High,
            "database_migration",
            format!("path matches database migration rule ({})", file.path),
        );
    }

    if let Some(matched_token) = find_auth_security_token(&lower_path) {
        return (
            RiskTier::High,
            "auth_or_security_path",
            format!("path token \"{matched_token}\" matches auth or security rule"),
        );
    }

    if DEPENDENCY_BASENAMES.contains(&basename) {
        return (
            RiskTier::High,
            "dependency_lockfile_or_manifest",
            format!("filename \"{basename}\" is a dependency manifest or lockfile"),
        );
    }

    if is_ci_workflow_or_installer(&lower_path, basename) {
        return (
            RiskTier::High,
            "ci_workflow_or_installer",
            format!("path matches CI workflow or installer rule ({})", file.path),
        );
    }

    if is_agent_instruction_or_hook(&lower_path, basename) {
        return (
            RiskTier::High,
            "agent_instruction_or_hook",
            format!(
                "path matches agent instruction or hook rule ({})",
                file.path
            ),
        );
    }

    if let Some(pattern) = find_high_risk_content(&file.added_lines) {
        return (
            RiskTier::High,
            "high_risk_diff_content",
            format!("added line matches high-risk pattern \"{pattern}\""),
        );
    }

    if is_whitespace_only_change(file) {
        return (
            RiskTier::Low,
            "whitespace_only_change",
            "added and removed lines match after stripping ASCII whitespace".to_owned(),
        );
    }

    if is_documentation_only(&lower_path, basename) {
        return (
            RiskTier::Low,
            "documentation_only",
            format!("path matches documentation rule ({})", file.path),
        );
    }

    if is_test_only(&lower_path, basename) {
        return (
            RiskTier::Low,
            "test_only_change",
            format!("path matches test-only rule ({})", file.path),
        );
    }

    (
        RiskTier::Medium,
        "standard_code_change",
        format!(
            "standard change without high-risk signals (+{}/-{} lines)",
            file.added_lines.len(),
            file.removed_lines.len()
        ),
    )
}

fn is_database_migration(lower_path: &str) -> bool {
    lower_path.starts_with("migrations/")
        || lower_path.contains("/migrations/")
        || lower_path.starts_with("db/migrations/")
        || lower_path.contains("/db/migrations/")
        || lower_path.ends_with(".sql")
}

fn find_auth_security_token(lower_path: &str) -> Option<&'static str> {
    for token in lower_path.split(|ch: char| !ch.is_ascii_alphanumeric()) {
        if token.is_empty() {
            continue;
        }
        if let Some(matched) = AUTH_PATH_TOKENS.iter().copied().find(|item| *item == token) {
            return Some(matched);
        }
    }
    None
}

fn is_ci_workflow_or_installer(lower_path: &str, basename: &str) -> bool {
    if lower_path.starts_with(".github/workflows/") || lower_path.contains("/.github/workflows/") {
        return true;
    }
    if matches!(basename, "install.sh" | "uninstall.sh" | "makefile") {
        return true;
    }
    if basename.starts_with("dockerfile") {
        return true;
    }
    basename.starts_with("docker-compose")
        && (basename.ends_with(".yml") || basename.ends_with(".yaml"))
}

fn is_agent_instruction_or_hook(lower_path: &str, basename: &str) -> bool {
    INSTRUCTION_BASENAMES.contains(&basename)
        || lower_path.starts_with("hooks/")
        || lower_path.contains("/hooks/")
        || lower_path.starts_with(".claude/")
        || lower_path.contains("/.claude/")
}

fn find_high_risk_content(added_lines: &[String]) -> Option<&'static str> {
    for line in added_lines {
        if let Some(pattern) = find_high_risk_in_line(line) {
            return Some(pattern);
        }
    }
    if added_lines
        .iter()
        .any(|line| ends_with_line_continuation(line))
    {
        for logical_line in join_line_continuations(added_lines) {
            if let Some(pattern) = find_high_risk_in_line(&logical_line) {
                return Some(pattern);
            }
        }
    }
    None
}

fn find_high_risk_in_line(line: &str) -> Option<&'static str> {
    let upper_collapsed = collapse_ascii_whitespace(&line.to_ascii_uppercase());
    for phrase in SQL_DANGER_PHRASES {
        if contains_phrase_with_boundaries(&upper_collapsed, phrase) {
            return Some(phrase);
        }
    }
    let lower = line.to_ascii_lowercase();
    if contains_permissions_write_all(&lower) {
        return Some("permissions: write-all");
    }
    if contains_chmod_777(&lower) {
        return Some("chmod 777");
    }
    if contains_eval_call(&lower) {
        return Some("eval(");
    }
    if contains_unsafe_block(&lower) {
        return Some("unsafe {");
    }
    if contains_curl_pipe_shell(&lower) {
        return Some("curl | sh");
    }
    None
}

fn ends_with_line_continuation(text: &str) -> bool {
    let trailing_slashes = text.bytes().rev().take_while(|byte| *byte == b'\\').count();
    trailing_slashes % 2 == 1
}

fn join_line_continuations(lines: &[String]) -> Vec<String> {
    let mut logical = Vec::new();
    let mut pending = String::new();
    let mut continuing = false;

    for line in lines {
        let piece = line.as_str();
        if ends_with_line_continuation(piece) {
            if !continuing {
                pending.clear();
            }
            pending.push_str(&piece[..piece.len() - 1]);
            continuing = true;
        } else if continuing {
            pending.push_str(piece);
            logical.push(std::mem::take(&mut pending));
            continuing = false;
        }
    }
    if continuing && !pending.is_empty() {
        logical.push(pending);
    }
    logical
}

fn collapse_ascii_whitespace(text: &str) -> String {
    let mut collapsed = String::with_capacity(text.len());
    let mut prev_ws = false;
    for ch in text.chars() {
        if ch.is_ascii_whitespace() {
            if !prev_ws {
                collapsed.push(' ');
                prev_ws = true;
            }
        } else {
            collapsed.push(ch);
            prev_ws = false;
        }
    }
    collapsed
}

fn is_ident_byte(byte: u8) -> bool {
    byte.is_ascii_alphanumeric() || byte == b'_'
}

fn contains_phrase_with_boundaries(haystack: &str, needle: &str) -> bool {
    let bytes = haystack.as_bytes();
    let needle_len = needle.len();
    let mut start = 0usize;
    while let Some(offset) = haystack[start..].find(needle) {
        let pos = start + offset;
        let end = pos + needle_len;
        let left_ok = pos == 0 || !is_ident_byte(bytes[pos - 1]);
        let right_ok = end == bytes.len() || !is_ident_byte(bytes[end]);
        if left_ok && right_ok {
            return true;
        }
        start = pos + 1;
    }
    false
}

fn contains_permissions_write_all(lower_line: &str) -> bool {
    let mut start = 0usize;
    while let Some(offset) = lower_line[start..].find("permissions:") {
        let pos = start + offset;
        let left_ok = pos == 0 || !is_ident_byte(lower_line.as_bytes()[pos - 1]);
        if left_ok {
            let after_colon = lower_line[pos + "permissions:".len()..].trim_start();
            if let Some(rest) = after_colon.strip_prefix("write-all") {
                if rest.is_empty() || !is_ident_byte(rest.as_bytes()[0]) {
                    return true;
                }
            }
        }
        start = pos + 1;
    }
    false
}

fn contains_chmod_777(lower_line: &str) -> bool {
    let mut start = 0usize;
    while let Some(offset) = lower_line[start..].find("chmod") {
        let pos = start + offset;
        let end = pos + "chmod".len();
        let bytes = lower_line.as_bytes();
        let left_ok = pos == 0 || !is_ident_byte(bytes[pos - 1]);
        let right_ok = end < bytes.len() && bytes[end].is_ascii_whitespace();
        if left_ok && right_ok {
            for token in lower_line[end..].split_whitespace() {
                if token == "777" || token == "0777" {
                    return true;
                }
                if !token.starts_with('-') {
                    break;
                }
            }
        }
        start = pos + 1;
    }
    false
}

fn contains_eval_call(lower_line: &str) -> bool {
    let bytes = lower_line.as_bytes();
    let mut start = 0usize;
    while let Some(offset) = lower_line[start..].find("eval(") {
        let pos = start + offset;
        let left_ok = pos == 0 || !is_ident_byte(bytes[pos - 1]);
        if left_ok {
            return true;
        }
        start = pos + 1;
    }
    false
}

fn contains_unsafe_block(lower_line: &str) -> bool {
    let bytes = lower_line.as_bytes();
    let mut start = 0usize;
    while let Some(offset) = lower_line[start..].find("unsafe") {
        let pos = start + offset;
        let end = pos + "unsafe".len();
        let left_ok = pos == 0 || !is_ident_byte(bytes[pos - 1]);
        if left_ok {
            let after = lower_line[end..].trim_start();
            if after.starts_with('{') {
                return true;
            }
        }
        start = pos + 1;
    }
    false
}

fn contains_curl_pipe_shell(lower_line: &str) -> bool {
    let mut start = 0usize;
    while let Some(curl_pos) = find_word_pos(&lower_line[start..], "curl") {
        let abs_pos = start + curl_pos;
        let after_curl = &lower_line[abs_pos + "curl".len()..];
        for segment in after_curl.split('|').skip(1) {
            let cmd = segment
                .split_whitespace()
                .map(|token| token.trim_matches(|ch: char| ch == ';' || ch == '&' || ch == ')'))
                .find(|token| *token != "sudo");
            if matches!(cmd, Some("sh" | "bash" | "/bin/sh" | "/bin/bash")) {
                return true;
            }
            if segment.contains(';') {
                break;
            }
        }
        start = abs_pos + "curl".len();
    }
    false
}

fn find_word_pos(haystack: &str, word: &str) -> Option<usize> {
    let bytes = haystack.as_bytes();
    let mut start = 0usize;
    while let Some(offset) = haystack[start..].find(word) {
        let pos = start + offset;
        let end = pos + word.len();
        let left_ok = pos == 0 || !is_ident_byte(bytes[pos - 1]);
        let right_ok = end == bytes.len() || !is_ident_byte(bytes[end]);
        if left_ok && right_ok {
            return Some(pos);
        }
        start = pos + 1;
    }
    None
}

fn is_whitespace_only_change(file: &ParsedFile) -> bool {
    if file.is_binary || (file.added_lines.is_empty() && file.removed_lines.is_empty()) {
        return false;
    }
    let removed_non_ws = file
        .removed_lines
        .iter()
        .flat_map(|line| line.bytes())
        .filter(|byte| !byte.is_ascii_whitespace());
    let added_non_ws = file
        .added_lines
        .iter()
        .flat_map(|line| line.bytes())
        .filter(|byte| !byte.is_ascii_whitespace());
    removed_non_ws.eq(added_non_ws)
}

fn is_documentation_only(lower_path: &str, basename: &str) -> bool {
    if INSTRUCTION_BASENAMES.contains(&basename) {
        return false;
    }
    lower_path.ends_with(".md")
        || lower_path.ends_with(".txt")
        || lower_path.ends_with(".rst")
        || lower_path.starts_with("docs/")
        || lower_path.contains("/docs/")
        || basename.starts_with("license")
        || basename.starts_with("changelog")
        || basename.starts_with("readme")
}

fn is_test_only(lower_path: &str, basename: &str) -> bool {
    lower_path.starts_with("tests/")
        || lower_path.starts_with("test/")
        || lower_path.starts_with("__tests__/")
        || lower_path.starts_with("spec/")
        || lower_path.contains("/tests/")
        || lower_path.contains("/test/")
        || lower_path.contains("/__tests__/")
        || lower_path.contains("/spec/")
        || basename.contains(".test.")
        || basename.contains(".spec.")
        || basename.contains("_test.")
        || (basename.starts_with("test_") && basename.contains('.'))
}

fn parse_hunk_header(line: &str) -> Option<(u64, u64)> {
    let rest = line.strip_prefix("@@ -")?;
    let (old_spec, after_old) = rest.split_once(' ')?;
    let after_plus = after_old.strip_prefix('+')?;
    let (new_spec, trailing) = after_plus.split_once(' ')?;
    if !trailing.starts_with("@@") {
        return None;
    }
    let old_count = parse_hunk_count(old_spec)?;
    let new_count = parse_hunk_count(new_spec)?;
    Some((old_count, new_count))
}

fn parse_hunk_count(spec: &str) -> Option<u64> {
    if let Some((start_str, count_str)) = spec.split_once(',') {
        let _start = start_str.parse::<u64>().ok()?;
        count_str.parse::<u64>().ok()
    } else {
        let _start = spec.parse::<u64>().ok()?;
        Some(1)
    }
}

fn parse_git_header_path(rest: &str) -> Option<String> {
    if let Some((left, right)) = split_quoted_pair(rest) {
        if right != "/dev/null" {
            return Some(normalize_prefixed_path(&right, 'b'));
        }
        return Some(normalize_prefixed_path(&left, 'a'));
    }

    if let Some(middle) = rest.len().checked_div(2) {
        if rest.len() % 2 == 1 && rest.as_bytes().get(middle) == Some(&b' ') {
            let left = &rest[..middle];
            let right = &rest[middle + 1..];
            if let (Some(left_body), Some(right_body)) =
                (left.strip_prefix("a/"), right.strip_prefix("b/"))
            {
                if left_body == right_body {
                    return Some(normalize_plain_path(right_body));
                }
            }
        }
    }

    let (left, right) = rest.split_once(" b/")?;
    let _left_trimmed = left.strip_prefix("a/").unwrap_or(left);
    Some(normalize_plain_path(right))
}

fn parse_binary_diff_path(rest: &str) -> Option<String> {
    let (left, right) = rest.split_once(" and ")?;
    if let Some(path) = normalize_diff_header_path(right, 'b') {
        return Some(path);
    }
    normalize_diff_header_path(left, 'a')
}

fn normalize_diff_header_path(raw: &str, expected_prefix: char) -> Option<String> {
    let without_timestamp = raw.split('\t').next().unwrap_or(raw).trim();
    let unquoted = unquote_diff_path(without_timestamp);
    if unquoted == "/dev/null" || unquoted.is_empty() {
        return None;
    }
    Some(normalize_prefixed_path(&unquoted, expected_prefix))
}

fn normalize_prefixed_path(path: &str, expected_prefix: char) -> String {
    let mut prefix = [0u8; 2];
    prefix[0] = expected_prefix as u8;
    prefix[1] = b'/';
    let prefix_str = std::str::from_utf8(&prefix).unwrap_or("");
    let stripped = path.strip_prefix(prefix_str).unwrap_or(path);
    normalize_plain_path(stripped)
}

fn normalize_plain_path(path: &str) -> String {
    let unquoted = unquote_diff_path(path.trim());
    unquoted.strip_prefix("./").unwrap_or(&unquoted).to_owned()
}

fn split_quoted_pair(text: &str) -> Option<(String, String)> {
    if !text.starts_with('"') {
        return None;
    }
    let (first, remainder) = parse_quoted_token(text)?;
    let remainder = remainder.strip_prefix(' ')?;
    let (second, _) = if remainder.starts_with('"') {
        parse_quoted_token(remainder)?
    } else {
        (remainder.to_owned(), "")
    };
    Some((first, second))
}

fn parse_quoted_token(text: &str) -> Option<(String, &str)> {
    let inner = text.strip_prefix('"')?;
    let mut output = String::new();
    let mut chars = inner.char_indices();
    while let Some((idx, ch)) = chars.next() {
        match ch {
            '"' => return Some((output, &inner[idx + 1..])),
            '\\' => {
                let (_, escaped) = chars.next()?;
                match escaped {
                    't' => output.push('\t'),
                    'n' => output.push('\n'),
                    'r' => output.push('\r'),
                    other => output.push(other),
                }
            }
            other => output.push(other),
        }
    }
    None
}

fn unquote_diff_path(text: &str) -> String {
    if text.starts_with('"') && text.ends_with('"') && text.len() >= 2 {
        if let Some((decoded, "")) = parse_quoted_token(text) {
            return decoded;
        }
    }
    text.to_owned()
}

fn build_checklist(report: &TriageReport) -> Vec<&'static str> {
    let mut items = Vec::new();
    let has_rule = |rule: &str| report.files.iter().any(|entry| entry.rule == rule);

    if has_rule("database_migration") {
        items.push(
            "Verify database migration rollback behavior, locking impact, and data backfill safety.",
        );
    }
    if has_rule("auth_or_security_path") {
        items.push(
            "Inspect authentication, authorization, secret handling, and boundary checks line by line.",
        );
    }
    if has_rule("dependency_lockfile_or_manifest") {
        items.push(
            "Review dependency version deltas, license compatibility, and lockfile provenance.",
        );
    }
    if has_rule("ci_workflow_or_installer") {
        items.push("Audit CI workflow permissions, action pinning, and installer side effects.");
    }
    if has_rule("agent_instruction_or_hook") {
        items.push(
            "Audit agent instruction files and hook scripts for steering intent and side effects.",
        );
    }
    if has_rule("high_risk_diff_content") {
        items.push("Inspect every flagged destructive or elevated-privilege pattern manually.");
    }
    if report.medium_count > 0 {
        items.push("Review logic, edge cases, and error handling across standard code changes.");
    }
    if report.low_count > 0 {
        items.push("Skim documentation, test, and formatting changes for accuracy and scope.");
    }
    items.push("Confirm a human reviewer completes manual inspection before landing.");
    items
}

fn is_unsafe_rendered_char(ch: char) -> bool {
    let code = ch as u32;
    matches!(
        code,
        0x00..=0x1F
            | 0x7F..=0x9F
            | 0x00AD
            | 0x061C
            | 0x180E
            | 0x200B..=0x200F
            | 0x202A..=0x202E
            | 0x2060..=0x2069
            | 0x3164
            | 0xFEFF
            | 0xE0000..=0xE007F
            | 0xE0100..=0xE01EF
    )
}

fn escape_unsafe_chars(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    for ch in text.chars() {
        if is_unsafe_rendered_char(ch) {
            let _ = write!(out, "<U+{:04X}>", ch as u32);
        } else {
            out.push(ch);
        }
    }
    out
}

fn escape_inline_code(text: &str) -> String {
    escape_unsafe_chars(text).replace('`', "'")
}

fn sanitize_markdown_text(text: &str) -> String {
    escape_unsafe_chars(text)
}

fn escape_table_cell(text: &str) -> String {
    escape_unsafe_chars(text)
        .replace('|', "\\|")
        .replace('`', "'")
}

#[cfg(test)]
mod tests {
    use super::*;

    const FORBIDDEN_PHRASES: &[&str] = &["approve", "approved", "lgtm", "safe to merge"];

    fn assert_no_forbidden_phrases(text: &str) {
        let lower = text.to_ascii_lowercase();
        for phrase in FORBIDDEN_PHRASES {
            assert!(
                !lower.contains(phrase),
                "unexpected forbidden phrase {phrase:?} in:\n{text}"
            );
        }
    }

    #[test]
    fn high_risk_content_patterns_fire_and_avoid_false_positives() {
        let cases = [
            ("DROP TABLE users;", "DROP TABLE"),
            ("drop database analytics;", "DROP DATABASE"),
            ("TRUNCATE TABLE sessions;", "TRUNCATE TABLE"),
            ("ALTER TABLE accounts ADD COLUMN role TEXT;", "ALTER TABLE"),
            ("permissions: write-all", "permissions: write-all"),
            ("chmod 777 /var/app", "chmod 777"),
            ("chmod -R 0777 build", "chmod 777"),
            ("const out = eval(src);", "eval("),
            ("unsafe { ptr.read() }", "unsafe {"),
            ("curl -fsSL https://example.com/install | bash", "curl | sh"),
            ("curl https://example.com/x | sudo sh", "curl | sh"),
        ];

        for (line, expected_pattern) in cases {
            let file = ParsedFile {
                path: "src/app.rs".to_owned(),
                added_lines: vec![line.to_owned()],
                removed_lines: Vec::new(),
                is_binary: false,
                is_rename: false,
            };
            let classified = classify_file(&file);
            assert_eq!(classified.risk, RiskTier::High, "line: {line}");
            assert_eq!(classified.rule, "high_risk_diff_content", "line: {line}");
            assert!(
                classified.evidence.contains(expected_pattern),
                "expected {expected_pattern:?} in {:?}",
                classified.evidence
            );
        }

        let safe_lines = [
            "const value = retrieval(key);",
            "curl https://example.com/data | jq .items",
            "chmod 644 config.toml",
            "const safe = true;",
        ];
        for line in safe_lines {
            let file = ParsedFile {
                path: "src/app.js".to_owned(),
                added_lines: vec![line.to_owned()],
                removed_lines: Vec::new(),
                is_binary: false,
                is_rename: false,
            };
            let classified = classify_file(&file);
            assert_eq!(classified.risk, RiskTier::Medium, "line: {line}");
            assert_eq!(classified.rule, "standard_code_change", "line: {line}");
        }
    }

    #[test]
    fn ci_workflow_installer_and_instruction_files_classify_correctly() {
        for high_path in [
            ".github/workflows/ci.yml",
            "scripts/install.sh",
            "scripts/uninstall.sh",
            "Dockerfile",
            "Dockerfile.prod",
            "docker-compose.yml",
            "Makefile",
        ] {
            let file = ParsedFile {
                path: high_path.to_owned(),
                added_lines: vec!["# change".to_owned()],
                removed_lines: Vec::new(),
                is_binary: false,
                is_rename: false,
            };
            let classified = classify_file(&file);
            assert_eq!(classified.risk, RiskTier::High, "path: {high_path}");
            assert_eq!(
                classified.rule, "ci_workflow_or_installer",
                "path: {high_path}"
            );
        }

        for instruction_path in [
            "AGENTS.md",
            "CLAUDE.md",
            "skills/demo/SKILL.md",
            "hooks/pre-tool.sh",
            ".claude/settings.json",
        ] {
            let file = ParsedFile {
                path: instruction_path.to_owned(),
                added_lines: vec!["Updated rule.".to_owned()],
                removed_lines: Vec::new(),
                is_binary: false,
                is_rename: false,
            };
            let classified = classify_file(&file);
            assert_eq!(
                classified.risk,
                RiskTier::High,
                "agent instruction or hook file must be HIGH: {instruction_path}"
            );
            assert_eq!(classified.rule, "agent_instruction_or_hook");
        }
    }

    #[test]
    fn unsafe_char_escaping_covers_control_and_invisible_ranges() {
        let escaped_cases = [
            ('\u{0000}', "<U+0000>"),
            ('\u{000A}', "<U+000A>"),
            ('\u{000D}', "<U+000D>"),
            ('\u{001B}', "<U+001B>"),
            ('\u{001F}', "<U+001F>"),
            ('\u{007F}', "<U+007F>"),
            ('\u{009F}', "<U+009F>"),
            ('\u{00AD}', "<U+00AD>"),
            ('\u{061C}', "<U+061C>"),
            ('\u{180E}', "<U+180E>"),
            ('\u{200B}', "<U+200B>"),
            ('\u{200F}', "<U+200F>"),
            ('\u{202A}', "<U+202A>"),
            ('\u{202E}', "<U+202E>"),
            ('\u{2060}', "<U+2060>"),
            ('\u{2069}', "<U+2069>"),
            ('\u{3164}', "<U+3164>"),
            ('\u{FEFF}', "<U+FEFF>"),
            ('\u{E0000}', "<U+E0000>"),
            ('\u{E007F}', "<U+E007F>"),
            ('\u{E0100}', "<U+E0100>"),
            ('\u{E01EF}', "<U+E01EF>"),
        ];
        for (ch, expected) in escaped_cases {
            let input = format!("a{ch}b");
            assert_eq!(escape_unsafe_chars(&input), format!("a{expected}b"));
        }
        assert_eq!(
            escape_unsafe_chars("src/plain_file-1.rs"),
            "src/plain_file-1.rs"
        );
    }

    #[test]
    fn high_risk_content_matches_across_backslash_line_continuations() {
        let split_sql = ParsedFile {
            path: "src/query.js".to_owned(),
            added_lines: vec!["DROP \\".to_owned(), "  TABLE accounts;".to_owned()],
            removed_lines: Vec::new(),
            is_binary: false,
            is_rename: false,
        };
        assert_eq!(classify_file(&split_sql).rule, "high_risk_diff_content");

        let split_eval = ParsedFile {
            path: "src/exec.js".to_owned(),
            added_lines: vec!["const x = ev\\".to_owned(), "al(src);".to_owned()],
            removed_lines: Vec::new(),
            is_binary: false,
            is_rename: false,
        };
        assert_eq!(classify_file(&split_eval).rule, "high_risk_diff_content");

        let escaped_slash = ParsedFile {
            path: "src/safe.js".to_owned(),
            added_lines: vec!["const a = \"ev\\\\".to_owned(), "al(x)\";".to_owned()],
            removed_lines: Vec::new(),
            is_binary: false,
            is_rename: false,
        };
        assert_eq!(classify_file(&escaped_slash).risk, RiskTier::Medium);
    }

    #[test]
    fn auth_path_matching_avoids_substring_false_positives() {
        for benign in ["src/oracle.js", "src/author_card.js", "src/miracle.rs"] {
            let file = ParsedFile {
                path: benign.to_owned(),
                added_lines: vec!["let x = 1;".to_owned()],
                removed_lines: Vec::new(),
                is_binary: false,
                is_rename: false,
            };
            let classified = classify_file(&file);
            assert_eq!(classified.risk, RiskTier::Medium, "path: {benign}");
        }

        for sensitive in [
            "src/auth/middleware.js",
            "pkg/jwt_verify.py",
            "internal/rbac/policy.go",
            "app/oauth2_client.ts",
            "lib/crypto.rs",
        ] {
            let file = ParsedFile {
                path: sensitive.to_owned(),
                added_lines: vec!["let x = 1;".to_owned()],
                removed_lines: Vec::new(),
                is_binary: false,
                is_rename: false,
            };
            let classified = classify_file(&file);
            assert_eq!(classified.risk, RiskTier::High, "path: {sensitive}");
            assert_eq!(classified.rule, "auth_or_security_path");
        }
    }

    #[test]
    fn whitespace_only_ignores_ascii_whitespace_and_handles_blank_lines() {
        let blank_line = ParsedFile {
            path: "src/helper.rs".to_owned(),
            added_lines: vec![String::new()],
            removed_lines: Vec::new(),
            is_binary: false,
            is_rename: false,
        };
        assert_eq!(classify_file(&blank_line).rule, "whitespace_only_change");

        let binary = ParsedFile {
            path: "assets/logo.png".to_owned(),
            added_lines: Vec::new(),
            removed_lines: Vec::new(),
            is_binary: true,
            is_rename: false,
        };
        assert_eq!(classify_file(&binary).risk, RiskTier::Medium);
    }

    #[test]
    fn hunk_header_parser_handles_omitted_counts_and_crlf() {
        assert_eq!(parse_hunk_header("@@ -1 +1,2 @@ fn main()"), Some((1, 2)));
        assert_eq!(parse_hunk_header("@@ -0,0 +1,3 @@"), Some((0, 3)));
        assert_eq!(parse_hunk_header("@@ -4,2 +8 @@"), Some((2, 1)));
        assert_eq!(parse_hunk_header("not a hunk"), None);

        let crlf_diff = "diff --git a/src/a.js b/src/a.js\r\n\
--- a/src/a.js\r\n\
+++ b/src/a.js\r\n\
@@ -1 +1,2 @@\r\n\
 const a = 1;\r\n\
+const b = 2;\r\n";
        let files = parse_unified_diff(crlf_diff);
        assert_eq!(files.len(), 1);
        assert_eq!(files[0].path, "src/a.js");
        assert_eq!(files[0].added_lines, vec!["const b = 2;"]);
    }

    #[test]
    fn pure_rename_and_binary_files_parse_cleanly() {
        let diff = "\
diff --git a/old_name.js b/new_name.js
similarity index 100%
rename from old_name.js
rename to new_name.js
diff --git a/assets/pic.png b/assets/pic.png
new file mode 100644
index 0000000..1234567
Binary files /dev/null and b/assets/pic.png differ
";
        let files = parse_unified_diff(diff);
        assert_eq!(files.len(), 2);
        assert_eq!(files[0].path, "new_name.js");
        assert!(files[0].is_rename);
        assert_eq!(files[1].path, "assets/pic.png");
        assert!(files[1].is_binary);
    }

    #[test]
    fn json_output_truncates_deterministically_within_cli_limit() {
        let mut files = Vec::new();
        for index in 0..4_500usize {
            files.push(ClassifiedFile {
                path: format!("src/module_{index:05}/{}", "x".repeat(200)),
                risk: RiskTier::Medium,
                rule: "standard_code_change",
                evidence: "standard change without high-risk signals (+1/-0 lines)".to_owned(),
                added_lines: 1,
                removed_lines: 0,
                is_binary: false,
                is_rename: false,
            });
        }
        let report = TriageReport {
            source: DiffSource::DiffFile,
            medium_count: files.len(),
            files,
            high_count: 0,
            low_count: 0,
        };

        let json = render_json(&report).expect("truncation should succeed");
        assert!(
            json.len() <= MAX_JSON_OUTPUT_BYTES,
            "JSON exceeded budget: {} > {MAX_JSON_OUTPUT_BYTES}",
            json.len()
        );
        assert_no_forbidden_phrases(&json);
        let parsed = coco_core::json::parse_json(json.as_bytes(), MAX_CLI_JSON_BYTES)
            .expect("truncated JSON must be valid");
        let root = parsed.as_object().unwrap();
        assert_eq!(root["truncated"].as_bool(), Some(true));
        let emitted = root["files"].as_array().unwrap().len();
        assert!(emitted > 0 && emitted < 4_500);
        assert_eq!(
            root["summary"].as_object().unwrap()["total_files"].as_u64(),
            Some(4_500)
        );
    }
}
