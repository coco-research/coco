//! CLI entry point for `coco-skill-tools`.
#![forbid(unsafe_code)]

use std::io::{self, Read, Write};
use std::process::ExitCode;

fn main() -> ExitCode {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let mut stdin_buf = Vec::new();
    let needs_stdin = args.first().map(String::as_str) == Some("run-budget")
        && !args.iter().any(|a| a == "-h" || a == "--help");
    if needs_stdin {
        let limit = (coco_core::json::MAX_HOOK_JSON_BYTES as u64).saturating_add(1);
        if let Err(err) = io::stdin().take(limit).read_to_end(&mut stdin_buf) {
            eprintln!("error: failed reading stdin: {err}");
            return ExitCode::from(2);
        }
    }
    let out = coco_skill_tools::dispatch(&args, &stdin_buf);
    if !out.stdout.is_empty() {
        let _ = io::stdout().write_all(out.stdout.as_bytes());
    }
    if !out.stderr.is_empty() {
        let _ = io::stderr().write_all(out.stderr.as_bytes());
    }
    ExitCode::from(out.exit_code)
}
