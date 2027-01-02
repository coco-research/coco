//! PreToolUse runtime budget guard (`AC-19`, strict fail-closed policy enforcement).
#![forbid(unsafe_code)]

use std::collections::BTreeMap;
use std::fs::{self, File, OpenOptions};
use std::io::{self, Read, Write};
use std::path::Path;
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::{SystemTime, UNIX_EPOCH};

use coco_core::json::{
    escape_json_string, parse_json_bytes, stringify_json, JsonValue, MAX_HOOK_JSON_BYTES,
};

use crate::CliOutput;

/// Max permitted `max_minutes` value (24 hours).
pub const MAX_MINUTES: u64 = 1_440;
/// Default consecutive identical call limit when `repeat_limit` is omitted.
pub const DEFAULT_REPEAT_LIMIT: u64 = 3;

const BUDGET: &str = ".coco/run-budget.json";
const COUNTER: &str = ".coco/run-budget.counter";
const USAGE: &str = "usage: coco-skill-tools run-budget [--project-root <dir>]\n";
static SEQ: AtomicU64 = AtomicU64::new(0);
type R<T> = Result<T, String>;
type Obj = BTreeMap<String, JsonValue>;

/// Run `run-budget [--project-root <dir>]` using the current system clock.
pub fn run_cli(args: &[String], stdin: &[u8]) -> CliOutput {
    let (mut root, mut i) = (None, 0);
    while i < args.len() {
        match args[i].as_str() {
            "-h" | "--help" => return out(0, USAGE, String::new()),
            "--project-root" if root.is_none() => match args.get(i + 1) {
                Some(v) => (root, i) = (Some(v.as_str()), i + 2),
                None => return err("missing --project-root"),
            },
            o => return err(&format!("unknown argument: {o}\n{USAGE}")),
        }
    }
    match SystemTime::now().duration_since(UNIX_EPOCH) {
        Ok(d) => evaluate_with_now(Path::new(root.unwrap_or(".")), stdin, d.as_secs()),
        Err(e) => err(&format!("clock error: {e}")),
    }
}

/// Evaluate `.coco/run-budget.json` against a PreToolUse JSON payload at `now`.
pub fn evaluate_with_now(root: &Path, stdin: &[u8], now: u64) -> CliOutput {
    let bm = match read_obj(&root.join(BUDGET)) {
        Ok(None) => return out(0, "", String::new()),
        Ok(Some(m)) => m,
        Err(e) => return err(&format!("invalid {BUDGET}: {e}")),
    };
    let u = |k| u64_opt(&bm, k);
    let (Ok(mins), Ok(calls_cap), Ok(subs_cap), Ok(rl)) = (
        u("max_minutes"),
        u("max_tool_calls"),
        u("max_subagents"),
        u("repeat_limit"),
    ) else {
        return err(&format!("invalid {BUDGET}: caps must be u64"));
    };
    let rep_lim = rl.unwrap_or(DEFAULT_REPEAT_LIMIT);
    if mins.is_some_and(|x| x > MAX_MINUTES) || rep_lim == 0 {
        return err(&format!("invalid {BUDGET}: cap out of range"));
    }
    let (tool, sig) = match parse_call(stdin) {
        Ok(pair) => pair,
        Err(_) => return err("invalid PreToolUse payload"),
    };
    let cp = root.join(COUNTER);
    let (mut c, warn) = read_obj(&cp)
        .and_then(|o| o.map(parse_ctr).transpose())
        .map_or_else(
            |e| {
                (
                    (0, 0, 0, now, String::new()),
                    format!("warning: resetting {COUNTER}: {e}\n"),
                )
            },
            |o| (o.unwrap_or((0, 0, 0, now, String::new())), String::new()),
        );
    let chk = (|| -> R<()> {
        if let Some(m) = mins {
            let lim = m.checked_mul(60).ok_or("max_minutes overflow")?;
            if now.checked_sub(c.3).ok_or("future start")? >= lim {
                return Err(format!("max_minutes reached ({m}m)"));
            }
        }
        c.0 = c.0.checked_add(1).ok_or("tool_calls overflow")?;
        if let Some(cap) = calls_cap.filter(|&cap| c.0 > cap) {
            return Err(format!("max_tool_calls reached ({}/{cap})", c.0 - 1));
        }
        if matches!(tool.as_str(), "Task" | "Agent") {
            c.1 = c.1.checked_add(1).ok_or("subagents overflow")?;
            if let Some(cap) = subs_cap.filter(|&cap| c.1 > cap) {
                return Err(format!("max_subagents reached ({}/{cap})", c.1 - 1));
            }
        }
        c.2 = if c.4 == sig {
            c.2.checked_add(1).ok_or("repeat_count overflow")?
        } else {
            1
        };
        if c.2 >= rep_lim {
            return Err(format!("repeat_limit reached ({}/{rep_lim})", c.2));
        }
        c.4 = sig;
        Ok(())
    })();
    if let Err(m) = chk {
        return out(2, "", format!("{warn}run-budget blocked: {m}\n"));
    }
    match write_counter(&cp, c) {
        Ok(()) => out(0, "", warn),
        Err(e) => out(2, "", format!("{warn}error: {COUNTER}: {e}\n")),
    }
}

fn out(exit_code: u8, s: &str, stderr: String) -> CliOutput {
    CliOutput {
        exit_code,
        stdout: s.into(),
        stderr,
    }
}
fn err(m: &str) -> CliOutput {
    out(2, "", format!("error: {m}\n"))
}
fn se<E: std::fmt::Display>(e: E) -> String {
    e.to_string()
}

fn read_obj(path: &Path) -> R<Option<Obj>> {
    match fs::symlink_metadata(path) {
        Ok(m) if !m.file_type().is_file() => return Err("not a regular file".into()),
        Ok(_) => {}
        Err(e) if e.kind() == io::ErrorKind::NotFound => return Ok(None),
        Err(e) => return Err(se(e)),
    }
    let (mut buf, lim) = (Vec::new(), (MAX_HOOK_JSON_BYTES as u64) + 1);
    let f = File::open(path).map_err(se)?;
    f.take(lim).read_to_end(&mut buf).map_err(se)?;
    if buf.len() > MAX_HOOK_JSON_BYTES {
        return Err("exceeds 65536 bytes".into());
    }
    let v = parse_json_bytes(&buf, MAX_HOOK_JSON_BYTES).map_err(se)?;
    v.as_object()
        .cloned()
        .map(Some)
        .ok_or_else(|| "expected object".into())
}

fn u64_opt(m: &Obj, k: &str) -> R<Option<u64>> {
    let f = |v: &JsonValue| v.as_u64().ok_or_else(|| format!("{k} must be u64"));
    m.get(k).map(f).transpose()
}

fn parse_ctr(m: Obj) -> R<(u64, u64, u64, u64, String)> {
    let r = |k| u64_opt(&m, k)?.ok_or_else(|| format!("missing {k}"));
    let s = m
        .get("last_call_sig")
        .map(|x| x.as_str().ok_or("sig"))
        .transpose()?;
    let (tc, sa) = (r("tool_calls")?, r("subagents")?);
    let (rc, st) = (r("repeat_count")?, r("started_at_unix_secs")?);
    Ok((tc, sa, rc, st, s.unwrap_or("").into()))
}

fn parse_call(stdin: &[u8]) -> R<(String, String)> {
    let v = parse_json_bytes(stdin, MAX_HOOK_JSON_BYTES).map_err(se)?;
    let m = v.as_object().ok_or("expected object")?;
    let t = m.get("tool_name").and_then(JsonValue::as_str);
    let t = t.filter(|s| !s.is_empty()).ok_or("tool")?;
    let inp = stringify_json(m.get("tool_input").unwrap_or(&JsonValue::Null)).map_err(se)?;
    let enc = format!(
        "{{\"tool_input\":{inp},\"tool_name\":\"{}\"}}",
        escape_json_string(t)
    );
    let (mut h1, mut h2) = (0xcbf2_9ce4_8422_2325u64, 0x8422_2325_cbf2_9ce4u64);
    for (a, b) in enc.bytes().zip(enc.bytes().rev()) {
        h1 = (h1 ^ u64::from(a)).wrapping_mul(0x0100_0000_01b3);
        h2 = (h2 ^ u64::from(b)).wrapping_mul(0x0100_0000_01b3);
    }
    Ok((t.into(), format!("{:x}:{h1:016x}{h2:016x}", enc.len())))
}

fn write_counter(path: &Path, c: (u64, u64, u64, u64, String)) -> R<()> {
    let p = path.parent().ok_or("no parent")?;
    fs::create_dir_all(p).map_err(se)?;
    let (pid, seq) = (std::process::id(), SEQ.fetch_add(1, Ordering::Relaxed));
    let tmp = p.join(format!("run-budget.counter.tmp.{pid}.{seq}"));
    let body = format!(
        "{{\"last_call_sig\":\"{}\",\"repeat_count\":{},\"started_at_unix_secs\":{},\"subagents\":{},\"tool_calls\":{}}}",
        escape_json_string(&c.4), c.2, c.3, c.1, c.0
    );
    let mut o = OpenOptions::new();
    let mut f = o.write(true).create_new(true).open(&tmp).map_err(se)?;
    let w = f.write_all(body.as_bytes()).and_then(|()| f.sync_all());
    drop(f);
    let res = w
        .map_err(se)
        .and_then(|()| fs::rename(&tmp, path).map_err(se));
    if res.is_err() {
        let _ = fs::remove_file(&tmp);
    }
    res
}
