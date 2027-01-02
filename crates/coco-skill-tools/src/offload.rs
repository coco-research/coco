//! Command output offload (`run` and `out`) subcommands (stdlib only).
#![forbid(unsafe_code)]

use std::collections::VecDeque;
use std::fs::{self, File, Metadata, OpenOptions};
use std::io::{self, BufRead, BufReader, BufWriter, ErrorKind, Read, Write};
use std::path::{Path, PathBuf};
use std::process::{Command, ExitStatus, Stdio};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::Mutex;
use std::thread;
use std::time::{SystemTime, UNIX_EPOCH};

use crate::CliOutput;

/// Default directory used to store captured command output logs.
pub const DEFAULT_OUT_DIR: &str = ".coco/out";

/// Default maximum number of lines emitted in a `run` summary.
pub const DEFAULT_SUMMARY_LINES: usize = 60;

/// Maximum permitted value for `--summary-lines`.
pub const MAX_SUMMARY_LINES: usize = 60;

/// Exact line-1 header prefix written to every tool-owned run log.
pub const LOG_HEADER_PREFIX: &str = "# coco-skill-tools:run-log v1 id=";

const LOG_FILE_PREFIX: &str = "coco-run-";
const LOG_FILE_SUFFIX: &str = ".log";
const HEAD_TAIL_LINES: usize = 10;
const IO_CHUNK_BYTES: usize = 64 * 1024;
const MAX_PENDING_LINE_BYTES: usize = 1024 * 1024;
const MAX_SUMMARY_LINE_CAPTURE_BYTES: usize = 1024;
const MAX_SUMMARY_LINE_CHARS: usize = 200;
const MAX_CREATE_ATTEMPTS: u64 = 1024;

const RUN_USAGE: &str =
    "usage: coco-skill-tools run [--out-dir <dir>] [--summary-lines <N>] -- <cmd> [args...]";
const OUT_USAGE: &str =
    "usage: coco-skill-tools out [--out-dir <dir>] <grep [-i] <id> <pat> | lines <id> <from> <to> | list | clean>";

static ID_SEQUENCE: AtomicU64 = AtomicU64::new(0);

/// Validate that a run log identifier contains only ASCII letters, digits, `_`, or `-`.
pub fn is_valid_id(id: &str) -> bool {
    !id.is_empty()
        && id
            .bytes()
            .all(|byte| byte.is_ascii_alphanumeric() || byte == b'_' || byte == b'-')
}

/// Format the exact line-1 header expected for a run log with `id`.
pub fn format_log_header(id: &str) -> String {
    format!("{LOG_HEADER_PREFIX}{id}")
}

/// Execute the `run` subcommand to capture command output into a log file and print a compact summary.
pub fn run_command(args: &[String]) -> CliOutput {
    let parsed = match parse_run_args(args) {
        Ok(parsed) => parsed,
        Err(message) => return CliOutput::error(message),
    };

    if parsed.show_help {
        return CliOutput::ok(format!("{RUN_USAGE}\n"));
    }

    if let Err(message) = ensure_out_dir_for_write(&parsed.out_dir) {
        return CliOutput::error(message);
    }

    let (id, log_path, log_file) = match create_unique_log_file(&parsed.out_dir) {
        Ok(created) => created,
        Err(message) => return CliOutput::error(message),
    };

    let mut writer = BufWriter::new(log_file);
    let header_line = format!("{}\n", format_log_header(&id));
    if let Err(error) = writer
        .write_all(header_line.as_bytes())
        .and_then(|()| writer.flush())
    {
        let _ = fs::remove_file(&log_path);
        return CliOutput::error(format!(
            "failed to write log header to '{}': {error}",
            log_path.display()
        ));
    }

    let (program, program_args) = match parsed.command.split_first() {
        Some(parts) => parts,
        None => {
            let _ = fs::remove_file(&log_path);
            return CliOutput::error(format!("missing command after '--'\n{RUN_USAGE}"));
        }
    };

    let mut child = match Command::new(program)
        .args(program_args)
        .stdin(Stdio::inherit())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
    {
        Ok(child) => child,
        Err(error) => {
            let _ = fs::remove_file(&log_path);
            return CliOutput::error(format!("failed to execute '{program}': {error}"));
        }
    };

    let child_stdout = child.stdout.take();
    let child_stderr = child.stderr.take();
    let recorder = Mutex::new(LogRecorder::new(writer));
    let mut stream_error: Option<String> = None;

    thread::scope(|scope| {
        let stdout_handle = child_stdout.map(|pipe| scope.spawn(|| pump_stream(pipe, &recorder)));
        let stderr_handle = child_stderr.map(|pipe| scope.spawn(|| pump_stream(pipe, &recorder)));

        if let Some(handle) = stdout_handle {
            if let Err(error) = handle
                .join()
                .unwrap_or_else(|_| Err("stdout reader thread panicked".to_owned()))
            {
                stream_error = Some(error);
            }
        }
        if let Some(handle) = stderr_handle {
            if let Err(error) = handle
                .join()
                .unwrap_or_else(|_| Err("stderr reader thread panicked".to_owned()))
            {
                if stream_error.is_none() {
                    stream_error = Some(error);
                }
            }
        }
    });

    let wait_result = child.wait();
    let recorder = recorder
        .into_inner()
        .unwrap_or_else(|poisoned| poisoned.into_inner());

    let metrics = match recorder.finish() {
        Ok(metrics) => metrics,
        Err(error) => {
            return CliOutput::error(format!(
                "failed to finalize log file '{}': {error}",
                log_path.display()
            ));
        }
    };

    if let Some(error) = stream_error {
        return CliOutput::error(format!(
            "failed while capturing command output to '{}': {error}",
            log_path.display()
        ));
    }

    let status = match wait_result {
        Ok(status) => status,
        Err(error) => {
            return CliOutput::error(format!("failed while waiting for '{program}': {error}"));
        }
    };

    let child_exit_code = exit_status_code(status);
    let summary = render_summary(
        &id,
        &log_path,
        child_exit_code,
        &metrics,
        parsed.summary_lines,
    );

    CliOutput {
        exit_code: child_exit_code,
        stdout: summary,
        stderr: String::new(),
    }
}

/// Execute the `out` subcommand to inspect, list, or safely clean captured run logs.
pub fn out_command(args: &[String]) -> CliOutput {
    let parsed = match parse_out_args(args) {
        Ok(parsed) => parsed,
        Err(message) => return CliOutput::error(message),
    };

    match parsed.action {
        OutAction::Help => CliOutput::ok(format!("{OUT_USAGE}\n")),
        OutAction::Grep {
            id,
            pattern,
            ignore_case,
        } => run_out_grep(&parsed.out_dir, &id, &pattern, ignore_case),
        OutAction::Lines { id, from, to } => run_out_lines(&parsed.out_dir, &id, from, to),
        OutAction::List => run_out_list(&parsed.out_dir),
        OutAction::Clean => run_out_clean(&parsed.out_dir),
    }
}

struct RunArgs {
    out_dir: PathBuf,
    summary_lines: usize,
    command: Vec<String>,
    show_help: bool,
}

struct OutArgs {
    out_dir: PathBuf,
    action: OutAction,
}

enum OutAction {
    Help,
    Grep {
        id: String,
        pattern: String,
        ignore_case: bool,
    },
    Lines {
        id: String,
        from: u64,
        to: u64,
    },
    List,
    Clean,
}

fn parse_run_args(args: &[String]) -> Result<RunArgs, String> {
    let mut out_dir = PathBuf::from(DEFAULT_OUT_DIR);
    let mut summary_lines = DEFAULT_SUMMARY_LINES;
    let mut index = 0usize;

    while index < args.len() {
        let current = args[index].as_str();
        if current == "--" {
            let command = args[index + 1..].to_vec();
            if command.is_empty() {
                return Err(format!("missing command after '--'\n{RUN_USAGE}"));
            }
            return Ok(RunArgs {
                out_dir,
                summary_lines,
                command,
                show_help: false,
            });
        }
        if current == "-h" || current == "--help" {
            return Ok(RunArgs {
                out_dir,
                summary_lines,
                command: Vec::new(),
                show_help: true,
            });
        }
        if let Some(value) = take_option_value(args, &mut index, "--out-dir")? {
            if value.is_empty() {
                return Err(format!("--out-dir must not be empty\n{RUN_USAGE}"));
            }
            out_dir = PathBuf::from(value);
            continue;
        }
        if let Some(value) = take_option_value(args, &mut index, "--summary-lines")? {
            summary_lines = parse_summary_lines(value)?;
            continue;
        }
        return Err(format!("unexpected argument '{current}'\n{RUN_USAGE}"));
    }

    Err(format!(
        "missing '--' separator before command\n{RUN_USAGE}"
    ))
}

fn parse_summary_lines(raw: &str) -> Result<usize, String> {
    let value: usize = raw.parse().map_err(|_| {
        format!("--summary-lines must be an integer in 1..={MAX_SUMMARY_LINES}, got '{raw}'")
    })?;
    if value == 0 || value > MAX_SUMMARY_LINES {
        return Err(format!(
            "--summary-lines must be in 1..={MAX_SUMMARY_LINES}, got {value}"
        ));
    }
    Ok(value)
}

fn parse_out_args(args: &[String]) -> Result<OutArgs, String> {
    let mut out_dir = PathBuf::from(DEFAULT_OUT_DIR);
    let mut index = 0usize;

    while index < args.len() {
        let current = args[index].as_str();
        if current == "-h" || current == "--help" {
            return Ok(OutArgs {
                out_dir,
                action: OutAction::Help,
            });
        }
        if let Some(value) = take_option_value(args, &mut index, "--out-dir")? {
            if value.is_empty() {
                return Err(format!("--out-dir must not be empty\n{OUT_USAGE}"));
            }
            out_dir = PathBuf::from(value);
            continue;
        }
        break;
    }

    let Some(action_name) = args.get(index).map(String::as_str) else {
        return Err(format!("missing out action\n{OUT_USAGE}"));
    };
    let rest = &args[index + 1..];

    let action = match action_name {
        "grep" => parse_grep_args(rest)?,
        "lines" => parse_lines_args(rest)?,
        "list" => {
            if let Some(extra) = rest.first() {
                if extra == "-h" || extra == "--help" {
                    OutAction::Help
                } else {
                    return Err(format!(
                        "unexpected argument '{extra}' for out list\n{OUT_USAGE}"
                    ));
                }
            } else {
                OutAction::List
            }
        }
        "clean" => {
            if let Some(extra) = rest.first() {
                if extra == "-h" || extra == "--help" {
                    OutAction::Help
                } else {
                    return Err(format!(
                        "unexpected argument '{extra}' for out clean\n{OUT_USAGE}"
                    ));
                }
            } else {
                OutAction::Clean
            }
        }
        other => {
            return Err(format!("unknown out action '{other}'\n{OUT_USAGE}"));
        }
    };

    Ok(OutArgs { out_dir, action })
}

fn parse_grep_args(args: &[String]) -> Result<OutAction, String> {
    let mut ignore_case = false;
    let mut index = 0usize;

    while index < args.len() {
        let current = args[index].as_str();
        if current == "-h" || current == "--help" {
            return Ok(OutAction::Help);
        }
        if current == "-i" || current == "--ignore-case" {
            ignore_case = true;
            index += 1;
            continue;
        }
        if current == "--" {
            index += 1;
            break;
        }
        break;
    }

    let remaining = &args[index..];
    if remaining.len() != 2 {
        return Err(format!("out grep expects <id> <pattern>\n{OUT_USAGE}"));
    }

    let id = remaining[0].clone();
    let pattern = remaining[1].clone();
    if pattern.is_empty() {
        return Err("grep pattern must not be empty".to_owned());
    }

    Ok(OutAction::Grep {
        id,
        pattern,
        ignore_case,
    })
}

fn parse_lines_args(args: &[String]) -> Result<OutAction, String> {
    if args.len() == 1 && (args[0] == "-h" || args[0] == "--help") {
        return Ok(OutAction::Help);
    }
    if args.len() != 3 {
        return Err(format!("out lines expects <id> <from> <to>\n{OUT_USAGE}"));
    }

    let id = args[0].clone();
    let from = parse_positive_line_number(&args[1], "from")?;
    let to = parse_positive_line_number(&args[2], "to")?;
    if from > to {
        return Err(format!(
            "invalid line range {from}..={to}: 'from' must be less than or equal to 'to'"
        ));
    }

    Ok(OutAction::Lines { id, from, to })
}

fn parse_positive_line_number(raw: &str, label: &str) -> Result<u64, String> {
    let value: u64 = raw
        .parse()
        .map_err(|_| format!("line bound '{label}' must be a positive integer, got '{raw}'"))?;
    if value == 0 {
        return Err(format!("line bound '{label}' must be >= 1, got 0"));
    }
    Ok(value)
}

fn take_option_value<'a>(
    args: &'a [String],
    index: &mut usize,
    flag: &str,
) -> Result<Option<&'a str>, String> {
    let current = args[*index].as_str();
    if current == flag {
        let Some(value) = args.get(*index + 1) else {
            return Err(format!("missing value for {flag}"));
        };
        *index += 2;
        return Ok(Some(value.as_str()));
    }
    let prefix = format!("{flag}=");
    if let Some(value) = current.strip_prefix(&prefix) {
        *index += 1;
        return Ok(Some(value));
    }
    Ok(None)
}

fn ensure_out_dir_for_write(out_dir: &Path) -> Result<(), String> {
    match fs::symlink_metadata(out_dir) {
        Ok(metadata) => {
            if metadata.file_type().is_symlink() {
                return Err(format!(
                    "refusing symlinked output directory '{}'",
                    out_dir.display()
                ));
            }
            if !metadata.is_dir() {
                return Err(format!(
                    "output path '{}' exists and is not a directory",
                    out_dir.display()
                ));
            }
            Ok(())
        }
        Err(error) if error.kind() == ErrorKind::NotFound => {
            fs::create_dir_all(out_dir).map_err(|create_err| {
                format!(
                    "failed to create output directory '{}': {create_err}",
                    out_dir.display()
                )
            })?;
            let metadata = fs::symlink_metadata(out_dir).map_err(|meta_err| {
                format!(
                    "failed to inspect output directory '{}': {meta_err}",
                    out_dir.display()
                )
            })?;
            if metadata.file_type().is_symlink() || !metadata.is_dir() {
                return Err(format!(
                    "output path '{}' is not a real directory",
                    out_dir.display()
                ));
            }
            set_private_dir_mode(out_dir)
        }
        Err(error) => Err(format!(
            "failed to inspect output directory '{}': {error}",
            out_dir.display()
        )),
    }
}

#[cfg(unix)]
fn set_private_dir_mode(path: &Path) -> Result<(), String> {
    use std::os::unix::fs::PermissionsExt;

    let permissions = fs::Permissions::from_mode(0o700);
    fs::set_permissions(path, permissions).map_err(|error| {
        format!(
            "failed to set mode 0700 on output directory '{}': {error}",
            path.display()
        )
    })
}

#[cfg(not(unix))]
fn set_private_dir_mode(_path: &Path) -> Result<(), String> {
    Ok(())
}

fn validate_existing_out_dir(out_dir: &Path) -> Result<bool, String> {
    match fs::symlink_metadata(out_dir) {
        Ok(metadata) => {
            if metadata.file_type().is_symlink() {
                return Err(format!(
                    "refusing symlinked output directory '{}'",
                    out_dir.display()
                ));
            }
            if !metadata.is_dir() {
                return Err(format!(
                    "output path '{}' exists and is not a directory",
                    out_dir.display()
                ));
            }
            Ok(true)
        }
        Err(error) if error.kind() == ErrorKind::NotFound => Ok(false),
        Err(error) => Err(format!(
            "failed to inspect output directory '{}': {error}",
            out_dir.display()
        )),
    }
}

fn create_unique_log_file(out_dir: &Path) -> Result<(String, PathBuf, File), String> {
    let epoch_secs = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default()
        .as_secs();
    let pid = std::process::id();

    for _ in 0..MAX_CREATE_ATTEMPTS {
        let sequence = ID_SEQUENCE.fetch_add(1, Ordering::Relaxed);
        let id = format!("{epoch_secs}-{pid}-{sequence}");
        if !is_valid_id(&id) {
            return Err(format!("generated invalid run log id '{id}'"));
        }
        let path = out_dir.join(format!("{LOG_FILE_PREFIX}{id}{LOG_FILE_SUFFIX}"));
        let mut options = OpenOptions::new();
        options.write(true).create_new(true);
        #[cfg(unix)]
        {
            use std::os::unix::fs::OpenOptionsExt;
            options.mode(0o600);
        }
        match options.open(&path) {
            Ok(file) => return Ok((id, path, file)),
            Err(error) if error.kind() == ErrorKind::AlreadyExists => continue,
            Err(error) => {
                return Err(format!(
                    "failed to create log file '{}': {error}",
                    path.display()
                ));
            }
        }
    }

    Err(format!(
        "failed to allocate a unique run log file in '{}' after {MAX_CREATE_ATTEMPTS} attempts",
        out_dir.display()
    ))
}

fn pump_stream<R: Read>(mut reader: R, recorder: &Mutex<LogRecorder>) -> Result<(), String> {
    let mut chunk = [0u8; IO_CHUNK_BYTES];
    let mut pending = Vec::new();

    loop {
        let bytes_read = match reader.read(&mut chunk) {
            Ok(count) => count,
            Err(error) if error.kind() == ErrorKind::Interrupted => continue,
            Err(error) => return Err(format!("failed reading child output pipe: {error}")),
        };
        if bytes_read == 0 {
            break;
        }
        pending.extend_from_slice(&chunk[..bytes_read]);

        if let Some(last_newline) = pending.iter().rposition(|&byte| byte == b'\n') {
            flush_recorder_bytes(recorder, &pending[..=last_newline])?;
            pending.drain(..=last_newline);
        } else if pending.len() >= MAX_PENDING_LINE_BYTES {
            flush_recorder_bytes(recorder, &pending)?;
            pending.clear();
        }
    }

    if !pending.is_empty() {
        flush_recorder_bytes(recorder, &pending)?;
    }

    Ok(())
}

fn flush_recorder_bytes(recorder: &Mutex<LogRecorder>, bytes: &[u8]) -> Result<(), String> {
    let mut guard = recorder
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner());
    guard
        .record_bytes(bytes)
        .map_err(|error| format!("failed writing captured output: {error}"))
}

#[derive(Default)]
struct KeywordMatcher {
    window: [u8; 5],
    filled: usize,
    matched: bool,
}

impl KeywordMatcher {
    fn push(&mut self, byte: u8) {
        if self.matched {
            return;
        }
        let lower = byte.to_ascii_lowercase();
        self.window.rotate_left(1);
        self.window[4] = lower;
        if self.filled < 5 {
            self.filled += 1;
        }
        if (self.filled >= 5 && self.window == *b"error")
            || (self.filled >= 4 && self.window[1..5] == *b"fail")
            || (self.filled >= 4 && self.window[1..5] == *b"warn")
        {
            self.matched = true;
        }
    }

    fn take_matched(&mut self) -> bool {
        let matched = self.matched;
        self.window = [0u8; 5];
        self.filled = 0;
        self.matched = false;
        matched
    }
}

struct CapturedMetrics {
    total_bytes: u64,
    total_lines: u64,
    error_fail_warn_count: u64,
    head: Vec<String>,
    tail: VecDeque<String>,
}

struct LogRecorder {
    writer: BufWriter<File>,
    total_bytes: u64,
    total_lines: u64,
    error_fail_warn_count: u64,
    head: Vec<String>,
    tail: VecDeque<String>,
    current_line: Vec<u8>,
    current_line_truncated: bool,
    in_line: bool,
    matcher: KeywordMatcher,
}

impl LogRecorder {
    fn new(writer: BufWriter<File>) -> Self {
        Self {
            writer,
            total_bytes: 0,
            total_lines: 0,
            error_fail_warn_count: 0,
            head: Vec::with_capacity(HEAD_TAIL_LINES),
            tail: VecDeque::with_capacity(HEAD_TAIL_LINES),
            current_line: Vec::new(),
            current_line_truncated: false,
            in_line: false,
            matcher: KeywordMatcher::default(),
        }
    }

    fn record_bytes(&mut self, bytes: &[u8]) -> io::Result<()> {
        self.writer.write_all(bytes)?;
        self.total_bytes = self.total_bytes.saturating_add(bytes.len() as u64);

        for &byte in bytes {
            if byte == b'\n' {
                self.finish_line();
            } else {
                self.in_line = true;
                self.matcher.push(byte);
                if self.current_line.len() < MAX_SUMMARY_LINE_CAPTURE_BYTES {
                    self.current_line.push(byte);
                } else {
                    self.current_line_truncated = true;
                }
            }
        }
        Ok(())
    }

    fn finish_line(&mut self) {
        self.total_lines = self.total_lines.saturating_add(1);
        if self.matcher.take_matched() {
            self.error_fail_warn_count = self.error_fail_warn_count.saturating_add(1);
        }
        let line_text = format_summary_line(&self.current_line, self.current_line_truncated);
        if self.head.len() < HEAD_TAIL_LINES {
            self.head.push(line_text.clone());
        }
        if self.tail.len() == HEAD_TAIL_LINES {
            self.tail.pop_front();
        }
        self.tail.push_back(line_text);

        self.current_line.clear();
        self.current_line_truncated = false;
        self.in_line = false;
    }

    fn finish(mut self) -> io::Result<CapturedMetrics> {
        if self.in_line {
            self.finish_line();
        }
        self.writer.flush()?;
        self.writer.get_ref().sync_all()?;

        Ok(CapturedMetrics {
            total_bytes: self.total_bytes,
            total_lines: self.total_lines,
            error_fail_warn_count: self.error_fail_warn_count,
            head: self.head,
            tail: self.tail,
        })
    }
}

fn format_summary_line(raw_bytes: &[u8], capture_truncated: bool) -> String {
    let trimmed = if capture_truncated {
        raw_bytes
    } else {
        raw_bytes.strip_suffix(b"\r").unwrap_or(raw_bytes)
    };
    let lossy = String::from_utf8_lossy(trimmed);
    let mut chars = lossy.chars();
    let mut shortened: String = chars.by_ref().take(MAX_SUMMARY_LINE_CHARS).collect();
    if capture_truncated || chars.next().is_some() {
        shortened.push_str("...");
    }
    shortened
}

fn exit_status_code(status: ExitStatus) -> u8 {
    if let Some(code) = status.code() {
        return code.clamp(0, 255) as u8;
    }
    #[cfg(unix)]
    {
        use std::os::unix::process::ExitStatusExt;
        if let Some(signal) = status.signal() {
            return 128i32.saturating_add(signal).clamp(0, 255) as u8;
        }
    }
    1
}

fn render_summary(
    id: &str,
    log_path: &Path,
    exit_code: u8,
    metrics: &CapturedMetrics,
    max_lines: usize,
) -> String {
    let mut printed_bytes = 0u64;
    for _ in 0..8 {
        let candidate = render_summary_with_printed_bytes(
            id,
            log_path,
            exit_code,
            metrics,
            max_lines,
            printed_bytes,
        );
        let actual_bytes = candidate.len() as u64;
        if actual_bytes == printed_bytes {
            return candidate;
        }
        printed_bytes = actual_bytes;
    }
    render_summary_with_printed_bytes(id, log_path, exit_code, metrics, max_lines, printed_bytes)
}

fn render_summary_with_printed_bytes(
    id: &str,
    log_path: &Path,
    exit_code: u8,
    metrics: &CapturedMetrics,
    max_lines: usize,
    printed_bytes: u64,
) -> String {
    let metadata = [
        format!("id: {id}"),
        format!("exit_code: {exit_code}"),
        format!("total_lines: {}", metrics.total_lines),
        format!("total_bytes: {}", metrics.total_bytes),
        format!("printed_bytes: {printed_bytes}"),
        format!("error_fail_warn_count: {}", metrics.error_fail_warn_count),
        format!("log: {}", log_path.display()),
    ];

    let mut lines = Vec::new();
    let metadata_count = metadata.len().min(max_lines);
    for line in metadata.iter().take(metadata_count) {
        lines.push(line.clone());
    }

    let mut body_budget = max_lines.saturating_sub(lines.len());
    let inspect_lines = if body_budget >= 5 {
        vec![
            format!("inspect: coco-skill-tools out grep {id} <pattern>"),
            format!("inspect: coco-skill-tools out lines {id} <from> <to>"),
        ]
    } else {
        Vec::new()
    };
    body_budget = body_budget.saturating_sub(inspect_lines.len());

    if body_budget > 0 && metrics.total_lines > 0 {
        let output_lines = build_output_excerpt(metrics, body_budget);
        lines.extend(output_lines);
    }

    lines.extend(inspect_lines);
    lines.truncate(max_lines);

    let mut rendered = String::new();
    for line in lines {
        rendered.push_str(&line);
        rendered.push('\n');
    }
    rendered
}

fn build_output_excerpt(metrics: &CapturedMetrics, budget: usize) -> Vec<String> {
    let total = metrics.total_lines;
    let head = &metrics.head;
    let tail = &metrics.tail;

    if total <= (HEAD_TAIL_LINES as u64) * 2 {
        let mut unique_lines = Vec::with_capacity(total as usize);
        unique_lines.extend(head.iter().cloned());
        let overlap = head
            .len()
            .saturating_add(tail.len())
            .saturating_sub(total as usize);
        for line in tail.iter().skip(overlap) {
            unique_lines.push(line.clone());
        }
        return fit_lines_with_omission(&unique_lines, budget);
    }

    if budget >= 23 {
        let omitted = total.saturating_sub((head.len() + tail.len()) as u64);
        let mut out = Vec::with_capacity(23);
        out.push("--- head ---".to_owned());
        out.extend(head.iter().cloned());
        out.push(format_omitted_line(omitted));
        out.push("--- tail ---".to_owned());
        out.extend(tail.iter().cloned());
        return out;
    }

    if budget >= 3 {
        let slots = budget - 1;
        let head_take = slots.div_ceil(2).min(head.len());
        let tail_take = (slots - head_take).min(tail.len());
        let omitted = total.saturating_sub((head_take + tail_take) as u64);
        let mut out = Vec::with_capacity(head_take + 1 + tail_take);
        out.extend(head.iter().take(head_take).cloned());
        out.push(format_omitted_line(omitted));
        let tail_skip = tail.len().saturating_sub(tail_take);
        out.extend(tail.iter().skip(tail_skip).cloned());
        return out;
    }

    if budget == 2 {
        let mut out = Vec::with_capacity(2);
        if let Some(first) = head.first() {
            out.push(first.clone());
        }
        if let Some(last) = tail.back() {
            out.push(last.clone());
        }
        return out;
    }

    vec![format_omitted_line(total)]
}

fn fit_lines_with_omission(lines: &[String], budget: usize) -> Vec<String> {
    if lines.len() <= budget {
        return lines.to_vec();
    }
    if budget >= 3 {
        let slots = budget - 1;
        let head_take = slots.div_ceil(2);
        let tail_take = slots - head_take;
        let omitted = lines.len().saturating_sub(head_take + tail_take) as u64;
        let mut out = Vec::with_capacity(budget);
        out.extend(lines.iter().take(head_take).cloned());
        out.push(format_omitted_line(omitted));
        let tail_skip = lines.len().saturating_sub(tail_take);
        out.extend(lines.iter().skip(tail_skip).cloned());
        return out;
    }
    if budget == 2 {
        return vec![lines[0].clone(), lines[lines.len() - 1].clone()];
    }
    vec![format_omitted_line(lines.len() as u64)]
}

fn format_omitted_line(omitted: u64) -> String {
    if omitted == 1 {
        "... (1 line omitted) ...".to_owned()
    } else {
        format!("... ({omitted} lines omitted) ...")
    }
}

fn parse_log_filename(file_name: &str) -> Option<&str> {
    let id = file_name
        .strip_prefix(LOG_FILE_PREFIX)?
        .strip_suffix(LOG_FILE_SUFFIX)?;
    if is_valid_id(id) {
        Some(id)
    } else {
        None
    }
}

fn strip_line_ending(bytes: &[u8]) -> &[u8] {
    let without_lf = bytes.strip_suffix(b"\n").unwrap_or(bytes);
    without_lf.strip_suffix(b"\r").unwrap_or(without_lf)
}

enum OpenLogError {
    NotFound,
    Unsafe(String),
    Io(String),
}

fn open_verified_regular_file(path: &Path) -> Result<(File, u64), OpenLogError> {
    let link_meta = match fs::symlink_metadata(path) {
        Ok(meta) => meta,
        Err(error) if error.kind() == ErrorKind::NotFound => return Err(OpenLogError::NotFound),
        Err(error) => {
            return Err(OpenLogError::Io(format!(
                "failed to inspect '{}': {error}",
                path.display()
            )));
        }
    };

    if link_meta.file_type().is_symlink() || !link_meta.file_type().is_file() {
        return Err(OpenLogError::Unsafe(format!(
            "refusing non-regular or symlinked log file '{}'",
            path.display()
        )));
    }

    let file = match File::open(path) {
        Ok(file) => file,
        Err(error) if error.kind() == ErrorKind::NotFound => return Err(OpenLogError::NotFound),
        Err(error) => {
            return Err(OpenLogError::Io(format!(
                "failed to open '{}': {error}",
                path.display()
            )));
        }
    };

    let open_meta = file.metadata().map_err(|error| {
        OpenLogError::Io(format!(
            "failed to inspect opened file '{}': {error}",
            path.display()
        ))
    })?;

    if !open_meta.file_type().is_file() || !same_file_identity(&link_meta, &open_meta) {
        return Err(OpenLogError::Unsafe(format!(
            "refusing log file '{}' because it changed while opening",
            path.display()
        )));
    }

    Ok((file, open_meta.len()))
}

#[cfg(unix)]
fn same_file_identity(before: &Metadata, after: &Metadata) -> bool {
    use std::os::unix::fs::MetadataExt;
    before.dev() == after.dev() && before.ino() == after.ino()
}

#[cfg(not(unix))]
fn same_file_identity(_before: &Metadata, _after: &Metadata) -> bool {
    true
}

fn verify_header_line(reader: &mut BufReader<File>, expected_id: &str) -> io::Result<bool> {
    let expected = format_log_header(expected_id);
    let max_read = (expected.len() as u64).saturating_add(3);
    let mut header_bytes = Vec::new();
    let mut limited = reader.take(max_read);
    limited.read_until(b'\n', &mut header_bytes)?;
    Ok(strip_line_ending(&header_bytes) == expected.as_bytes())
}

fn open_verified_log_by_id(out_dir: &Path, id: &str) -> Result<(BufReader<File>, u64), CliOutput> {
    if !is_valid_id(id) {
        return Err(CliOutput::error(format!(
            "invalid run log id '{id}': must match ^[A-Za-z0-9_-]+$"
        )));
    }

    let exists = match validate_existing_out_dir(out_dir) {
        Ok(exists) => exists,
        Err(message) => return Err(CliOutput::error(message)),
    };
    if !exists {
        return Err(CliOutput {
            exit_code: 1,
            stdout: String::new(),
            stderr: format!("run log '{id}' not found in '{}'", out_dir.display()),
        });
    }

    let path = out_dir.join(format!("{LOG_FILE_PREFIX}{id}{LOG_FILE_SUFFIX}"));
    let (file, file_len) = match open_verified_regular_file(&path) {
        Ok(opened) => opened,
        Err(OpenLogError::NotFound) => {
            return Err(CliOutput {
                exit_code: 1,
                stdout: String::new(),
                stderr: format!("run log '{id}' not found in '{}'", out_dir.display()),
            });
        }
        Err(OpenLogError::Unsafe(message)) | Err(OpenLogError::Io(message)) => {
            return Err(CliOutput::error(message));
        }
    };

    let mut reader = BufReader::new(file);
    let header_ok = match verify_header_line(&mut reader, id) {
        Ok(valid) => valid,
        Err(error) => {
            return Err(CliOutput::error(format!(
                "failed to verify header of '{}': {error}",
                path.display()
            )));
        }
    };

    if !header_ok {
        return Err(CliOutput::error(format!(
            "refusing to read run log '{id}': invalid or mismatched header"
        )));
    }

    Ok((reader, file_len))
}

fn run_out_grep(out_dir: &Path, id: &str, pattern: &str, ignore_case: bool) -> CliOutput {
    let (mut reader, _) = match open_verified_log_by_id(out_dir, id) {
        Ok(opened) => opened,
        Err(output) => return output,
    };

    let pattern_lower = if ignore_case {
        pattern.to_lowercase()
    } else {
        String::new()
    };

    let mut line_buf = Vec::new();
    let mut line_no = 0u64;
    let mut output = String::new();

    loop {
        line_buf.clear();
        let bytes_read = match reader.read_until(b'\n', &mut line_buf) {
            Ok(count) => count,
            Err(error) => {
                return CliOutput::error(format!("failed reading run log '{id}': {error}"));
            }
        };
        if bytes_read == 0 {
            break;
        }
        line_no = line_no.saturating_add(1);
        let text = String::from_utf8_lossy(strip_line_ending(&line_buf));
        let matched = if ignore_case {
            text.to_lowercase().contains(&pattern_lower)
        } else {
            text.contains(pattern)
        };
        if matched {
            output.push_str(&format!("{line_no}: {text}\n"));
        }
    }

    if output.is_empty() {
        CliOutput::silent_ok()
    } else {
        CliOutput::ok(output)
    }
}

fn run_out_lines(out_dir: &Path, id: &str, from: u64, to: u64) -> CliOutput {
    let (mut reader, _) = match open_verified_log_by_id(out_dir, id) {
        Ok(opened) => opened,
        Err(output) => return output,
    };

    let mut line_buf = Vec::new();
    let mut line_no = 0u64;
    let mut output = String::new();

    loop {
        line_buf.clear();
        let bytes_read = match reader.read_until(b'\n', &mut line_buf) {
            Ok(count) => count,
            Err(error) => {
                return CliOutput::error(format!("failed reading run log '{id}': {error}"));
            }
        };
        if bytes_read == 0 {
            break;
        }
        line_no = line_no.saturating_add(1);
        if line_no >= from && line_no <= to {
            let text = String::from_utf8_lossy(strip_line_ending(&line_buf));
            output.push_str(&format!("{line_no}: {text}\n"));
        }
        if line_no == to {
            break;
        }
    }

    if from > line_no {
        return CliOutput {
            exit_code: 1,
            stdout: String::new(),
            stderr: format!(
                "line range {from}..={to} is out of range for run log '{id}' (total_lines: {line_no})"
            ),
        };
    }

    CliOutput::ok(output)
}

fn run_out_list(out_dir: &Path) -> CliOutput {
    let exists = match validate_existing_out_dir(out_dir) {
        Ok(exists) => exists,
        Err(message) => return CliOutput::error(message),
    };
    if !exists {
        return CliOutput::silent_ok();
    }

    let entries = match fs::read_dir(out_dir) {
        Ok(entries) => entries,
        Err(error) => {
            return CliOutput::error(format!(
                "failed to read output directory '{}': {error}",
                out_dir.display()
            ));
        }
    };

    let mut verified_logs: Vec<(String, u64)> = Vec::new();

    for entry_result in entries {
        let Ok(entry) = entry_result else {
            continue;
        };
        let os_name = entry.file_name();
        let Some(file_name) = os_name.to_str() else {
            continue;
        };
        let Some(id) = parse_log_filename(file_name) else {
            continue;
        };
        let path = entry.path();
        let Ok((file, file_len)) = open_verified_regular_file(&path) else {
            continue;
        };
        let mut reader = BufReader::new(file);
        if verify_header_line(&mut reader, id).unwrap_or(false) {
            verified_logs.push((id.to_owned(), file_len));
        }
    }

    verified_logs.sort_by(|left, right| left.0.cmp(&right.0));

    let mut output = String::new();
    for (id, file_len) in verified_logs {
        output.push_str(&format!("{id}\t{file_len} bytes\n"));
    }

    if output.is_empty() {
        CliOutput::silent_ok()
    } else {
        CliOutput::ok(output)
    }
}

fn run_out_clean(out_dir: &Path) -> CliOutput {
    let exists = match validate_existing_out_dir(out_dir) {
        Ok(exists) => exists,
        Err(message) => return CliOutput::error(message),
    };
    if !exists {
        return CliOutput::ok("removed: 0, skipped: 0\n".to_owned());
    }

    let entries = match fs::read_dir(out_dir) {
        Ok(entries) => entries,
        Err(error) => {
            return CliOutput::error(format!(
                "failed to read output directory '{}': {error}",
                out_dir.display()
            ));
        }
    };

    let mut paths: Vec<PathBuf> = Vec::new();
    let mut skipped = 0u64;
    for entry_result in entries {
        match entry_result {
            Ok(entry) => paths.push(entry.path()),
            Err(_) => skipped = skipped.saturating_add(1),
        }
    }
    paths.sort();

    let mut removed = 0u64;
    for path in paths {
        let Some(file_name) = path.file_name().and_then(|name| name.to_str()) else {
            skipped = skipped.saturating_add(1);
            continue;
        };
        let Some(id) = parse_log_filename(file_name) else {
            skipped = skipped.saturating_add(1);
            continue;
        };
        let Ok((file, _)) = open_verified_regular_file(&path) else {
            skipped = skipped.saturating_add(1);
            continue;
        };
        let mut reader = BufReader::new(file);
        let is_owned = verify_header_line(&mut reader, id).unwrap_or(false);
        drop(reader);

        if !is_owned {
            skipped = skipped.saturating_add(1);
            continue;
        }

        if let Err(error) = fs::remove_file(&path) {
            return CliOutput::error(format!(
                "failed to remove verified log file '{}': {error}",
                path.display()
            ));
        }
        removed = removed.saturating_add(1);
    }

    CliOutput::ok(format!("removed: {removed}, skipped: {skipped}\n"))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn owned(items: &[&str]) -> Vec<String> {
        items.iter().map(|item| (*item).to_owned()).collect()
    }

    #[test]
    fn id_validation_accepts_safe_ids_and_rejects_traversal() {
        assert!(is_valid_id("1700000000-42-0"));
        assert!(is_valid_id("abc_DEF-123"));

        for invalid in [
            "",
            ".",
            "..",
            "../escape",
            "nested/id",
            "nested\\id",
            ".hidden",
            "has space",
            "with.dot",
            "nul\0byte",
            "unicode-\u{00e9}",
        ] {
            assert!(!is_valid_id(invalid), "expected invalid id: {invalid:?}");
        }
    }

    #[test]
    fn format_log_header_matches_exact_contract() {
        assert_eq!(
            format_log_header("1700000000-9-1"),
            "# coco-skill-tools:run-log v1 id=1700000000-9-1"
        );
    }

    #[test]
    fn log_filename_parser_accepts_only_valid_ids() {
        assert_eq!(parse_log_filename("coco-run-abc-123.log"), Some("abc-123"));
        assert_eq!(parse_log_filename("coco-run-.log"), None);
        assert_eq!(parse_log_filename("coco-run-a.b.log"), None);
        assert_eq!(parse_log_filename("notes.log"), None);
    }

    #[test]
    fn keyword_matcher_detects_case_insensitive_terms_across_long_lines() {
        let mut matcher = KeywordMatcher::default();
        for byte in "x".repeat(20_000).bytes() {
            matcher.push(byte);
        }
        for byte in b"errErRoR" {
            matcher.push(*byte);
        }
        assert!(matcher.take_matched());

        for byte in b"fafAIL" {
            matcher.push(*byte);
        }
        assert!(matcher.take_matched());

        for byte in b"Warn" {
            matcher.push(*byte);
        }
        assert!(matcher.take_matched());

        for byte in b"all clear status ok" {
            matcher.push(*byte);
        }
        assert!(!matcher.take_matched());
    }

    #[test]
    fn summary_renderer_respects_line_cap_and_exact_printed_bytes() {
        for total_lines in [0u64, 1, 5, 10, 15, 20, 21, 5000] {
            let mut head = Vec::new();
            let mut tail = VecDeque::new();
            for index in 1..=total_lines {
                let line = format!("line-{index}");
                if head.len() < HEAD_TAIL_LINES {
                    head.push(line.clone());
                }
                if tail.len() == HEAD_TAIL_LINES {
                    tail.pop_front();
                }
                tail.push_back(line);
            }
            let metrics = CapturedMetrics {
                total_bytes: total_lines * 8,
                total_lines,
                error_fail_warn_count: 0,
                head,
                tail,
            };

            for max_lines in [1usize, 5, 7, 10, 15, 20, 23, 30, 60] {
                let rendered = render_summary(
                    "test-1",
                    Path::new(".coco/out/coco-run-test-1.log"),
                    0,
                    &metrics,
                    max_lines,
                );
                assert!(
                    rendered.lines().count() <= max_lines,
                    "total_lines={total_lines} max_lines={max_lines} exceeded:\n{rendered}"
                );
                if max_lines >= 5 {
                    let reported = rendered
                        .lines()
                        .find_map(|line| line.strip_prefix("printed_bytes: "))
                        .expect("printed_bytes must be present");
                    assert_eq!(reported, rendered.len().to_string());
                }
                if max_lines == 60 && total_lines == 15 {
                    assert_eq!(
                        rendered.matches("line-10").count(),
                        1,
                        "lines must not be duplicated when total_lines <= 20:\n{rendered}"
                    );
                }
                if max_lines == 60 && total_lines == 20 {
                    assert!(!rendered.contains("omitted"));
                }
                if max_lines == 60 && total_lines == 21 {
                    assert!(rendered.contains("1 line omitted"));
                }
            }
        }
    }

    #[test]
    fn cli_parsers_reject_invalid_options_and_ranges() {
        assert!(parse_run_args(&owned(&["--", "echo", "ok"])).is_ok());
        assert!(parse_run_args(&owned(&["--out-dir", "", "--", "echo"])).is_err());
        assert!(parse_run_args(&owned(&["--summary-lines", "0", "--", "echo"])).is_err());
        assert!(parse_run_args(&owned(&["--summary-lines", "61", "--", "echo"])).is_err());
        assert!(parse_run_args(&owned(&["echo", "ok"])).is_err());
        assert!(parse_out_args(&owned(&["lines", "id1", "0", "2"])).is_err());
        assert!(parse_out_args(&owned(&["lines", "id1", "5", "2"])).is_err());
        assert!(parse_out_args(&owned(&["grep", "id1", ""])).is_err());
        assert!(parse_out_args(&owned(&["list", "extra"])).is_err());
        assert!(parse_out_args(&owned(&["clean", "extra"])).is_err());
    }

    #[test]
    fn header_verification_enforces_exact_match_and_crlf_only() {
        let dir =
            std::env::temp_dir().join(format!("coco-offload-header-unit-{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).unwrap();

        let cases = [
            ("ok-lf", format!("{LOG_HEADER_PREFIX}ok-lf\nbody\n"), true),
            (
                "ok-crlf",
                format!("{LOG_HEADER_PREFIX}ok-crlf\r\nbody\n"),
                true,
            ),
            ("wrong-id", format!("{LOG_HEADER_PREFIX}other\n"), false),
            ("extra", format!("{LOG_HEADER_PREFIX}extra x\n"), false),
            (
                "double-cr",
                format!("{LOG_HEADER_PREFIX}double-cr\r\r\n"),
                false,
            ),
            ("missing", "plain log line\n".to_owned(), false),
            (
                "bad-ver",
                "# coco-skill-tools:run-log v2 id=bad-ver\n".to_owned(),
                false,
            ),
        ];

        for (id, contents, expected) in cases {
            let path = dir.join(format!("coco-run-{id}.log"));
            fs::write(&path, contents).unwrap();
            let file = File::open(&path).unwrap();
            let mut reader = BufReader::new(file);
            assert_eq!(
                verify_header_line(&mut reader, id).unwrap(),
                expected,
                "case {id}"
            );
        }

        let _ = fs::remove_dir_all(&dir);
    }
}
