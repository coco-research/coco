//! CLI entry point for `coco-skill-tools`.
#![forbid(unsafe_code)]

use std::io::{self, Read};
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

fn main() -> ExitCode {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let stdin_bytes = if coco_skill_tools::run_budget::should_read_stdin(&args)
        || coco_skill_tools::guard_hooks::should_read_stdin(&args)
    {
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
    if !output.stdout.is_empty() {
        println!("{}", output.stdout);
    }
    if !output.stderr.is_empty() {
        eprintln!("error: {}", output.stderr);
    }
    ExitCode::from(output.exit_code)
}
