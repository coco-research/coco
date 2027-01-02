//! CLI entry point for `coco-skill-tools`.
#![forbid(unsafe_code)]

use std::io::{self, Read, Write};
use std::process::ExitCode;

fn read_bounded_stdin() -> io::Result<Vec<u8>> {
    let max_read_bytes = (coco_core::json::MAX_CLI_JSON_BYTES as u64).saturating_add(1);
    let mut buffer = Vec::new();
    io::stdin()
        .lock()
        .take(max_read_bytes)
        .read_to_end(&mut buffer)?;
    Ok(buffer)
}

fn write_stream(mut stream: impl Write, prefix: &[u8], text: &str) {
    if text.is_empty() {
        return;
    }
    if !prefix.is_empty() {
        let _ = stream.write_all(prefix);
    }
    let _ = stream.write_all(text.as_bytes());
    if !text.ends_with('\n') {
        let _ = stream.write_all(b"\n");
    }
    let _ = stream.flush();
}

fn main() -> ExitCode {
    let mut raw_args = std::env::args();
    let program_name = raw_args.next().unwrap_or_default();
    let mut args: Vec<String> = Vec::new();
    if let Some(subcommand) = coco_skill_tools::alias_subcommand(&program_name) {
        args.push(subcommand.to_owned());
    }
    args.extend(raw_args);

    let stdin_bytes = if coco_skill_tools::run_budget::should_read_stdin(&args) {
        match read_bounded_stdin() {
            Ok(bytes) => bytes,
            Err(error) => {
                eprintln!("error: failed to read PreToolUse payload from stdin: {error}");
                return ExitCode::from(2);
            }
        }
    } else {
        Vec::new()
    };

    let output = coco_skill_tools::dispatch(&args, &stdin_bytes);
    write_stream(io::stdout().lock(), b"", &output.stdout);
    write_stream(io::stderr().lock(), b"error: ", &output.stderr);
    ExitCode::from(output.exit_code)
}
