//! Unix process-group signaling, bounded reaping, zombie checks, and interruptible stdio.
#![forbid(unsafe_code)]

use std::path::Path;
use std::process::{Child, Command, ExitStatus};
use std::time::{Duration, Instant};

#[cfg(unix)]
use std::io::{ErrorKind, Read};
#[cfg(unix)]
use std::net::Shutdown;
#[cfg(unix)]
use std::os::fd::OwnedFd;
#[cfg(unix)]
use std::os::unix::net::UnixStream;
#[cfg(unix)]
use std::process::Stdio;
#[cfg(unix)]
use std::sync::atomic::{AtomicBool, Ordering};
#[cfg(unix)]
use std::sync::{mpsc, Arc};
#[cfg(unix)]
use std::thread::{self, JoinHandle};

#[cfg(unix)]
use super::env::{cmd_err, run_quiet_cmd};

/// Maximum duration spent waiting for leader reaping or reader thread cleanup.
pub const CLEANUP_JOIN_TIMEOUT: Duration = Duration::from_millis(500);
/// Default system `kill` binary invoked for process-group signaling on Unix.
#[cfg(unix)]
pub const DEFAULT_KILL_BIN: &str = "/bin/kill";

#[cfg(unix)]
const PIPE_CHUNK_BYTES: usize = 8_192;
#[cfg(unix)]
const KILL_GRACE_PERIOD: Duration = Duration::from_millis(150);
const REAP_POLL_INTERVAL: Duration = Duration::from_millis(10);
#[cfg(all(unix, not(target_os = "linux")))]
const PS_BIN: &str = "/bin/ps";

/// Result sent by a background stdout/stderr reader thread.
#[cfg(unix)]
pub type PipeResult = Result<Vec<u8>, String>;

/// Timed Unix stream read end constructible only via [`make_interruptible_stdio`].
#[cfg(unix)]
#[derive(Debug)]
pub struct InterruptibleReader(UnixStream);

#[cfg(unix)]
impl Read for InterruptibleReader {
    fn read(&mut self, buf: &mut [u8]) -> std::io::Result<usize> {
        self.0.read(buf)
    }
}

/// Tracked reader thread paired with a drop-safe completion channel and shutdown waker.
#[cfg(unix)]
#[derive(Debug)]
pub struct ReaderHandle {
    handle: JoinHandle<()>,
    done: mpsc::Receiver<()>,
    wake: UnixStream,
}

/// Pair of stdout/stderr receivers and their tracked reader handles.
#[cfg(unix)]
pub type ReaderPair = (
    mpsc::Receiver<PipeResult>,
    mpsc::Receiver<PipeResult>,
    Vec<ReaderHandle>,
);

#[cfg(unix)]
struct DoneGuard(mpsc::SyncSender<()>);

#[cfg(unix)]
impl Drop for DoneGuard {
    fn drop(&mut self) {
        let _ = self.0.try_send(());
    }
}

/// Spawn stdout and stderr reader threads; returns already-started handles if the second fails.
#[cfg(unix)]
pub fn spawn_both_readers(
    stdout_pipe: InterruptibleReader,
    stderr_pipe: InterruptibleReader,
    max_bytes: usize,
    overflow: &Arc<AtomicBool>,
    cancel: &Arc<AtomicBool>,
) -> Result<ReaderPair, (String, Vec<ReaderHandle>)> {
    let (out_rx, out_handle) = spawn_reader(
        stdout_pipe,
        max_bytes,
        Arc::clone(overflow),
        Arc::clone(cancel),
        "stdout",
    )
    .map_err(|err| (err, vec![]))?;
    let (err_rx, err_handle) = match spawn_reader(
        stderr_pipe,
        max_bytes,
        Arc::clone(overflow),
        Arc::clone(cancel),
        "stderr",
    ) {
        Ok(pair) => pair,
        Err(err) => return Err((err, vec![out_handle])),
    };
    Ok((out_rx, err_rx, vec![out_handle, err_handle]))
}

#[cfg(unix)]
fn spawn_reader(
    pipe: InterruptibleReader,
    max_bytes: usize,
    overflow: Arc<AtomicBool>,
    cancel: Arc<AtomicBool>,
    label: &'static str,
) -> Result<(mpsc::Receiver<PipeResult>, ReaderHandle), String> {
    let (tx, rx) = mpsc::channel();
    let (done_tx, done_rx) = mpsc::sync_channel(1);
    let wake = pipe
        .0
        .try_clone()
        .map_err(|err| format!("failed to clone {label} reader for shutdown: {err}"))?;
    let handle = thread::Builder::new()
        .name(format!("coco-{label}"))
        .spawn(move || {
            let _done = DoneGuard(done_tx);
            let mut pipe = pipe;
            let mut buffer = Vec::new();
            let mut chunk = [0u8; PIPE_CHUNK_BYTES];
            loop {
                if cancel.load(Ordering::Acquire) {
                    return;
                }
                match pipe.read(&mut chunk) {
                    Ok(0) if cancel.load(Ordering::Acquire) => return,
                    Ok(0) => return drop(tx.send(Ok(buffer))),
                    Ok(count) if count > max_bytes.saturating_sub(buffer.len()) => {
                        overflow.store(true, Ordering::Release);
                        let _ =
                            tx.send(Err(format!("{label} exceeded limit of {max_bytes} bytes")));
                        return;
                    }
                    Ok(count) => buffer.extend_from_slice(&chunk[..count]),
                    Err(err) if err.kind() == ErrorKind::WouldBlock => {
                        thread::sleep(REAP_POLL_INTERVAL);
                        continue;
                    }
                    Err(err)
                        if matches!(err.kind(), ErrorKind::TimedOut | ErrorKind::Interrupted) =>
                    {
                        continue;
                    }
                    Err(err) => return drop(tx.send(Err(format!("{label} read failed: {err}")))),
                }
            }
        })
        .map_err(|err| format!("failed to spawn {label} reader: {err}"))?;
    Ok((
        rx,
        ReaderHandle {
            handle,
            done: done_rx,
            wake,
        },
    ))
}

/// Non-blocking poll of a pipe reader receiver into `slot`.
#[cfg(unix)]
pub fn poll_reader(rx: &mpsc::Receiver<PipeResult>, slot: &mut Option<PipeResult>, label: &str) {
    if slot.is_some() {
        return;
    }
    match rx.try_recv() {
        Ok(res) => *slot = Some(res),
        Err(mpsc::TryRecvError::Empty) => {}
        Err(mpsc::TryRecvError::Disconnected) => {
            *slot = Some(Err(format!("{label} reader disconnected")));
        }
    }
}

/// Return the first pipe error if overflow or a reader failure has occurred.
///
/// Polls both channels concurrently for up to `200ms` without discarding any `Ok` result.
#[cfg(unix)]
pub fn check_pipe_failure(
    out_res: &mut Option<PipeResult>,
    err_res: &mut Option<PipeResult>,
    out_rx: &mpsc::Receiver<PipeResult>,
    err_rx: &mpsc::Receiver<PipeResult>,
    overflow: &AtomicBool,
) -> Option<Option<String>> {
    poll_reader(out_rx, out_res, "stdout");
    poll_reader(err_rx, err_res, "stderr");
    if !overflow.load(Ordering::Acquire)
        && !matches!(out_res, Some(Err(_)))
        && !matches!(err_res, Some(Err(_)))
    {
        return None;
    }
    let deadline = Instant::now() + Duration::from_millis(200);
    loop {
        poll_reader(out_rx, out_res, "stdout");
        poll_reader(err_rx, err_res, "stderr");
        if let Some(err) = out_res
            .iter()
            .chain(err_res.iter())
            .find_map(|res| res.as_ref().err().cloned())
        {
            return Some(Some(err));
        }
        if (out_res.is_some() && err_res.is_some()) || Instant::now() >= deadline {
            return Some(None);
        }
        let remaining = deadline.saturating_duration_since(Instant::now());
        thread::sleep(REAP_POLL_INTERVAL.min(remaining));
    }
}

/// Cancel reader threads, kill the process group, reap boundedly, and join readers boundedly.
#[cfg(unix)]
pub fn cleanup_and_join(
    kill_bin: &Path,
    child: ProcessGroupChild,
    cancel: &AtomicBool,
    readers: Vec<ReaderHandle>,
) -> Result<ExitStatus, String> {
    cancel.store(true, Ordering::Release);
    for reader in &readers {
        let _ = reader.wake.shutdown(Shutdown::Read);
    }
    let kill_res = kill_process_group(kill_bin, child);
    let join_deadline = Instant::now() + CLEANUP_JOIN_TIMEOUT;
    let mut join_err = None;
    for reader in readers {
        let remaining = join_deadline.saturating_duration_since(Instant::now());
        match reader.done.recv_timeout(remaining) {
            Ok(()) | Err(mpsc::RecvTimeoutError::Disconnected) => {
                if reader.handle.join().is_err() && join_err.is_none() {
                    join_err = Some("subprocess reader thread panicked".to_owned());
                }
            }
            Err(mpsc::RecvTimeoutError::Timeout) if join_err.is_none() => {
                join_err = Some("timed out waiting for output reader thread".to_owned());
            }
            Err(mpsc::RecvTimeoutError::Timeout) => {}
        }
    }
    match (kill_res, join_err) {
        (Err(kill_err), j_err) => Err(merge_err(Some(kill_err), j_err).unwrap_or_default()),
        (Ok(_), Some(err)) => Err(err),
        (Ok(status), None) => Ok(status),
    }
}

/// Merge two optional error messages without discarding either.
pub fn merge_err(first: Option<String>, second: Option<String>) -> Option<String> {
    match (first, second) {
        (Some(a), Some(b)) => Some(format!("{a}; {b}")),
        (Some(a), None) => Some(a),
        (None, Some(b)) => Some(b),
        (None, None) => None,
    }
}

/// Create a unidirectional connected Unix stream pair suitable for interruptible child stdio.
///
/// The parent read end uses `read_timeout` so reader threads wake periodically and exit promptly
/// when canceled, even if an escaped descendant still holds the child write end open.
#[cfg(unix)]
pub fn make_interruptible_stdio(
    read_timeout: Duration,
) -> Result<(InterruptibleReader, Stdio), String> {
    if read_timeout.is_zero() {
        return Err("stdio read timeout must be > 0".to_owned());
    }
    let (parent_sock, child_sock) =
        UnixStream::pair().map_err(|err| format!("failed to create stdio socket pair: {err}"))?;
    parent_sock
        .set_read_timeout(Some(read_timeout))
        .map_err(|err| format!("failed to set stdio read timeout: {err}"))?;
    parent_sock
        .shutdown(Shutdown::Write)
        .map_err(|err| format!("failed to close parent stdio write half: {err}"))?;
    Ok((
        InterruptibleReader(parent_sock),
        Stdio::from(OwnedFd::from(child_sock)),
    ))
}

/// Unreaped child spawned as the leader of its own Unix process group.
///
/// Raw `Child` wait methods are intentionally unexposed so callers cannot reap the leader
/// before `kill_process_group` or `cleanup_and_join` consumes it by value.
#[derive(Debug)]
pub struct ProcessGroupChild(Option<Child>);

impl ProcessGroupChild {
    /// Process identifier (also the process-group identifier) of the leader.
    pub fn id(&self) -> u32 {
        self.0.as_ref().map_or(0, Child::id)
    }
}

impl Drop for ProcessGroupChild {
    fn drop(&mut self) {
        if let Some(child) = self.0.take() {
            #[cfg(unix)]
            let _ = kill_process_group(Path::new(DEFAULT_KILL_BIN), Self(Some(child)));
            #[cfg(not(unix))]
            {
                let mut child = child;
                let _ = reap_child_bounded(&mut child, CLEANUP_JOIN_TIMEOUT);
            }
        }
    }
}

/// Spawn `cmd` in its own Unix process group, consuming `cmd` so child stdio descriptors close.
///
/// Fails closed on non-Unix platforms before spawning.
pub fn spawn_process_group(mut cmd: Command) -> Result<ProcessGroupChild, String> {
    #[cfg(not(unix))]
    {
        let _ = &mut cmd;
        Err("isolated process groups are unsupported on this platform".to_owned())
    }
    #[cfg(unix)]
    {
        use std::os::unix::process::CommandExt;
        cmd.process_group(0);
        cmd.spawn()
            .map(|child| ProcessGroupChild(Some(child)))
            .map_err(|err| format!("spawn failed: {err}"))
    }
}

/// Terminate (if still running) and reap `child` within `timeout` using bounded `try_wait`.
pub fn reap_child_bounded(child: &mut Child, timeout: Duration) -> Result<ExitStatus, String> {
    let mut term_err: Option<String> = None;
    match child.try_wait() {
        Ok(Some(status)) => return Ok(status),
        Ok(None) => {
            if let Err(err) = child.kill() {
                term_err = Some(format!("child.kill failed: {err}"));
            }
        }
        Err(err) => term_err = Some(format!("try_wait failed: {err}")),
    }
    let start = Instant::now();
    loop {
        match child.try_wait() {
            Ok(Some(status)) => {
                return match term_err {
                    Some(err) => Err(err),
                    None => Ok(status),
                };
            }
            Ok(None) => {
                let remaining = timeout.saturating_sub(start.elapsed());
                if remaining.is_zero() {
                    let msg = format!(
                        "timed out reaping subprocess leader after {}ms",
                        timeout.as_millis()
                    );
                    return Err(merge_err(term_err, Some(msg)).unwrap_or_default());
                }
                std::thread::sleep(REAP_POLL_INTERVAL.min(remaining));
            }
            Err(err) => {
                let msg = format!("try_wait failed: {err}");
                return Err(merge_err(term_err, Some(msg)).unwrap_or_default());
            }
        }
    }
}

/// Consume `child`, signal its process group while unreaped, and then reap boundedly.
pub fn kill_process_group(
    kill_bin: &Path,
    mut child: ProcessGroupChild,
) -> Result<ExitStatus, String> {
    let Some(mut inner) = child.0.take() else {
        return Err("process group child already consumed".to_owned());
    };
    let mut kill_err: Option<String> = None;
    #[cfg(unix)]
    {
        let pgid = inner.id();
        let pgid_arg = format!("-{pgid}");
        let default_kill = Path::new(DEFAULT_KILL_BIN);
        match send_kill_signal(kill_bin, "-TERM", pgid, &pgid_arg) {
            Ok(true) => {
                thread::sleep(KILL_GRACE_PERIOD);
                if let Err(err) = send_kill_signal(kill_bin, "-KILL", pgid, &pgid_arg) {
                    let fallback_err = if kill_bin != default_kill {
                        send_kill_signal(default_kill, "-KILL", pgid, &pgid_arg).err()
                    } else {
                        None
                    };
                    kill_err = merge_err(Some(err), fallback_err);
                }
            }
            Ok(false) => {}
            Err(err) => {
                let fallback_err = send_kill_signal(default_kill, "-KILL", pgid, &pgid_arg).err();
                kill_err = merge_err(Some(err), fallback_err);
            }
        }
    }
    let _ = kill_bin;
    let mut reap_res = reap_child_bounded(&mut inner, CLEANUP_JOIN_TIMEOUT);
    if let Err(reap_err) = reap_res {
        let spawn_err = std::thread::Builder::new()
            .name("coco-reaper".to_owned())
            .spawn(move || {
                let _ = inner.wait();
            })
            .err()
            .map(|err| format!("failed to spawn fallback reaper thread: {err}"));
        reap_res = Err(merge_err(Some(reap_err), spawn_err).unwrap_or_default());
    }
    match (kill_err, reap_res) {
        (Some(k_err), Err(r_err)) => Err(format!("{k_err}; {r_err}")),
        (Some(k_err), Ok(_)) => Err(k_err),
        (None, res) => res,
    }
}

#[cfg(unix)]
fn send_kill_signal(
    kill_bin: &Path,
    signal_flag: &str,
    pgid: u32,
    pgid_arg: &str,
) -> Result<bool, String> {
    let output = run_quiet_cmd(kill_bin, &[signal_flag, "--", pgid_arg])?;
    if output.status.success() {
        return Ok(true);
    }
    let stderr = String::from_utf8_lossy(&output.stderr);
    if stderr.contains("No such process") {
        return Ok(false);
    }
    if stderr.contains("Operation not permitted") && !group_has_live_members(pgid)? {
        return Ok(false);
    }
    Err(cmd_err(
        &format!("{} {signal_flag} -- {pgid_arg}", kill_bin.display()),
        &output,
    ))
}

/// Extract `(state, pgrp)` from a Linux `/proc/<pid>/stat` line (handling `)` inside `<comm>`).
#[cfg(any(test, target_os = "linux"))]
pub fn parse_proc_stat(stat: &str) -> Option<(char, u32)> {
    let after_comm = stat.rsplit_once(')')?.1;
    let mut fields = after_comm.split_ascii_whitespace();
    let state = fields.next()?.chars().next()?;
    let _ppid = fields.next()?;
    let pgrp = fields.next()?.parse::<u32>().ok()?;
    Some((state, pgrp))
}

/// Return `true` if `pid` is currently a zombie process without reaping it.
#[cfg(target_os = "linux")]
pub fn is_child_zombie(pid: u32) -> Result<bool, String> {
    let bytes = std::fs::read(format!("/proc/{pid}/stat"))
        .map_err(|err| format!("cannot inspect /proc/{pid}/stat: {err}"))?;
    let text = String::from_utf8_lossy(&bytes);
    let (state, _) = parse_proc_stat(&text).ok_or_else(|| format!("malformed /proc/{pid}/stat"))?;
    Ok(state == 'Z')
}

/// Return `true` if `pid` is currently a zombie process without reaping it.
#[cfg(all(unix, not(target_os = "linux")))]
pub fn is_child_zombie(pid: u32) -> Result<bool, String> {
    let output = run_quiet_cmd(Path::new(PS_BIN), &["-o", "state=", "-p", &pid.to_string()])?;
    if !output.status.success() {
        return Err(cmd_err(&format!("{PS_BIN} -p {pid}"), &output));
    }
    Ok(String::from_utf8_lossy(&output.stdout)
        .trim()
        .starts_with('Z'))
}

/// Return `true` if process group `pgid` has at least one non-zombie member.
#[cfg(target_os = "linux")]
pub fn group_has_live_members(pgid: u32) -> Result<bool, String> {
    let entries = std::fs::read_dir("/proc")
        .map_err(|err| format!("cannot read /proc to inspect pgid {pgid}: {err}"))?;
    for entry in entries {
        let entry = match entry {
            Ok(entry) => entry,
            Err(err) if err.kind() == ErrorKind::NotFound => continue,
            Err(err) => return Err(format!("cannot iterate /proc for pgid {pgid}: {err}")),
        };
        let name = entry.file_name();
        if !name
            .to_str()
            .is_some_and(|s| s.bytes().all(|b| b.is_ascii_digit()))
        {
            continue;
        }
        let stat_path = entry.path().join("stat");
        let bytes = match std::fs::read(&stat_path) {
            Ok(bytes) => bytes,
            Err(err) if err.kind() == ErrorKind::NotFound || err.raw_os_error() == Some(3) => {
                continue;
            }
            Err(err) => {
                return Err(format!(
                    "cannot read {} for pgid {pgid}: {err}",
                    stat_path.display()
                ));
            }
        };
        let text = String::from_utf8_lossy(&bytes);
        if parse_proc_stat(&text).is_some_and(|(state, pgrp)| pgrp == pgid && state != 'Z') {
            return Ok(true);
        }
    }
    Ok(false)
}

/// Return `true` if process group `pgid` has at least one non-zombie member.
#[cfg(all(unix, not(target_os = "linux")))]
pub fn group_has_live_members(pgid: u32) -> Result<bool, String> {
    let output = run_quiet_cmd(
        Path::new(PS_BIN),
        &["-o", "state=", "-g", &pgid.to_string()],
    )?;
    if !output.status.success() {
        if output.status.code() == Some(1) && output.stdout.is_empty() && output.stderr.is_empty() {
            return Ok(false);
        }
        return Err(cmd_err(&format!("{PS_BIN} -g {pgid}"), &output));
    }
    Ok(String::from_utf8_lossy(&output.stdout)
        .lines()
        .map(str::trim)
        .any(|line| !line.is_empty() && !line.starts_with('Z')))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parse_proc_stat_and_merge_err_handle_edge_cases() {
        assert_eq!(
            parse_proc_stat("42 (my ) proc) Z 1 42 42 0"),
            Some(('Z', 42))
        );
        assert_eq!(parse_proc_stat("43 (sleep) S 42 42 42 0"), Some(('S', 42)));
        let lossy = String::from_utf8_lossy(b"44 (bad\xffname) Z 1 44 44 0");
        assert_eq!(parse_proc_stat(&lossy), Some(('Z', 44)));
        assert_eq!(parse_proc_stat("malformed"), None);

        assert_eq!(merge_err(None, None), None);
        assert_eq!(merge_err(Some("a".to_owned()), None).as_deref(), Some("a"));
        assert_eq!(merge_err(None, Some("b".to_owned())).as_deref(), Some("b"));
        assert_eq!(
            merge_err(Some("a".to_owned()), Some("b".to_owned())).as_deref(),
            Some("a; b")
        );
    }

    #[cfg(unix)]
    #[test]
    fn interruptible_stdio_cancels_promptly_and_kill_group_preserves_errors() {
        use std::io::{ErrorKind, Read};
        use std::os::unix::process::CommandExt;
        use std::process::Command;
        use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
        use std::sync::Arc;

        // check_pipe_failure polls channels before the guard even when overflow is false.
        let (out_tx, out_rx) = mpsc::channel();
        let (err_tx, err_rx) = mpsc::channel();
        out_tx.send(Ok(b"stdout-ok".to_vec())).unwrap();
        err_tx.send(Err("io boom".to_owned())).unwrap();
        let (mut out_res, mut err_res) = (None, None);
        let overflow = AtomicBool::new(false);
        let start_chk = Instant::now();
        let found = check_pipe_failure(&mut out_res, &mut err_res, &out_rx, &err_rx, &overflow);
        assert!(start_chk.elapsed() < Duration::from_secs(5));
        assert_eq!(found, Some(Some("io boom".to_owned())));
        assert_eq!(out_res, Some(Ok(b"stdout-ok".to_vec())));

        let (mut parent_sock, child_stdio) =
            make_interruptible_stdio(Duration::from_millis(20)).unwrap();
        let mut cmd = Command::new("/bin/sh");
        cmd.args(["-c", "exec sleep 300"])
            .stdin(Stdio::null())
            .stdout(child_stdio)
            .stderr(Stdio::null())
            .process_group(0);
        let mut child = cmd.spawn().unwrap();
        drop(cmd);

        let cancel = Arc::new(AtomicBool::new(false));
        let flag = Arc::clone(&cancel);
        let timeouts = Arc::new(AtomicUsize::new(0));
        let timeouts_seen = Arc::clone(&timeouts);
        let handle = thread::spawn(move || {
            let mut buf = [0u8; 64];
            loop {
                if flag.load(Ordering::Acquire) {
                    return;
                }
                match parent_sock.read(&mut buf) {
                    Ok(0) => return,
                    Ok(_) => continue,
                    Err(err)
                        if matches!(err.kind(), ErrorKind::WouldBlock | ErrorKind::TimedOut) =>
                    {
                        timeouts_seen.fetch_add(1, Ordering::Release);
                        thread::sleep(REAP_POLL_INTERVAL);
                        continue;
                    }
                    Err(err) if err.kind() == ErrorKind::Interrupted => continue,
                    Err(_) => return,
                }
            }
        });

        let wait_to = Instant::now() + Duration::from_secs(60);
        while timeouts.load(Ordering::Acquire) == 0 && Instant::now() < wait_to {
            thread::sleep(Duration::from_millis(5));
        }
        assert!(
            timeouts.load(Ordering::Acquire) >= 1,
            "reader never reached read timeout"
        );
        let start = Instant::now();
        cancel.store(true, Ordering::Release);
        handle.join().unwrap();
        assert!(
            start.elapsed() < Duration::from_secs(60),
            "reader join took too long"
        );
        let status = reap_child_bounded(&mut child, Duration::from_secs(60)).unwrap();
        assert!(!status.success());

        // Zombie leader with missing kill binary preserves error and still reaps zombie.
        let mut z1 = Command::new("/bin/sh");
        z1.args(["-c", "exit 0"])
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::null());
        let z1_child = spawn_process_group(z1).unwrap();
        let wait_deadline = Instant::now() + Duration::from_secs(60);
        while !is_child_zombie(z1_child.id()).unwrap() && Instant::now() < wait_deadline {
            thread::sleep(Duration::from_millis(10));
        }
        let err = kill_process_group(Path::new("/nonexistent/kill-bin"), z1_child).unwrap_err();
        assert!(err.contains("failed to execute"), "{err}");

        // Real /bin/kill on a solo zombie leader succeeds cleanly (XNU EPERM handled).
        let mut z2 = Command::new("/bin/sh");
        z2.args(["-c", "exit 0"])
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::null());
        let z2_child = spawn_process_group(z2).unwrap();
        let wait_deadline = Instant::now() + Duration::from_secs(60);
        while !is_child_zombie(z2_child.id()).unwrap() && Instant::now() < wait_deadline {
            thread::sleep(Duration::from_millis(10));
        }
        let status = kill_process_group(Path::new(DEFAULT_KILL_BIN), z2_child).unwrap();
        assert_eq!(status.code(), Some(0));

        // Dropping ProcessGroupChild without explicit kill terminates descendants too.
        let (mut drop_sock, drop_stdio) =
            make_interruptible_stdio(Duration::from_millis(100)).unwrap();
        let mut drop_cmd = Command::new("/bin/sh");
        drop_cmd
            .args(["-c", "sleep 300 >/dev/null 2>&1 & echo ready; sleep 300"])
            .stdin(Stdio::null())
            .stdout(drop_stdio)
            .stderr(Stdio::null());
        let drop_child = spawn_process_group(drop_cmd).unwrap();
        let drop_pgid = drop_child.id();
        let mut ready_buf = [0u8; 32];
        let mut ready_str = String::new();
        let read_deadline = Instant::now() + Duration::from_secs(60);
        while !ready_str.contains("ready") && Instant::now() < read_deadline {
            if let Ok(n) = drop_sock.read(&mut ready_buf) {
                if n == 0 {
                    break;
                }
                ready_str.push_str(&String::from_utf8_lossy(&ready_buf[..n]));
            }
        }
        assert!(ready_str.contains("ready"), "child did not start");
        drop(drop_child);
        let gone_deadline = Instant::now() + Duration::from_secs(60);
        while group_has_live_members(drop_pgid).unwrap_or(false) && Instant::now() < gone_deadline {
            thread::sleep(Duration::from_millis(15));
        }
        assert!(
            !group_has_live_members(drop_pgid).unwrap(),
            "Drop left descendants running in pgid {drop_pgid}"
        );

        // reap_child_bounded handles Duration::MAX without saturating into an immediate timeout.
        let mut max_cmd = Command::new("/bin/sh");
        max_cmd
            .args(["-c", "exit 0"])
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::null());
        let mut max_child = max_cmd.spawn().unwrap();
        let max_status = reap_child_bounded(&mut max_child, Duration::MAX).unwrap();
        assert!(max_status.code().is_none() || max_status.success());
    }
}
