//! Shared lifecycle for harness subprocesses: each harness runs in its own process group that
//! ends with its parent, receives forwarded termination signals, and is cleaned up on exit.

use crate::control::SessionControl;
use crate::{AdapterRun, NormalizedEvent};
use anyhow::Result;
use std::io::{BufRead, BufReader, Read};
use std::process::{Child, Command, Stdio};
use std::sync::atomic::{AtomicI32, Ordering};
use std::sync::mpsc::channel;
use std::time::{Duration, Instant};

const STDERR_TAIL: usize = 4096;
const GRACE: Duration = Duration::from_millis(1500);
const TICK: Duration = Duration::from_millis(20);

static SHUTDOWN: AtomicI32 = AtomicI32::new(0);

/// The termination signal this process received, if any.
pub fn shutdown_signal() -> Option<i32> {
    match SHUTDOWN.load(Ordering::SeqCst) {
        0 => None,
        s => Some(s),
    }
}

/// Start the same graceful shutdown that a termination signal starts.
pub fn request_shutdown() {
    #[cfg(unix)]
    let sig = libc::SIGTERM;
    #[cfg(not(unix))]
    let sig = 15;
    let _ = SHUTDOWN.compare_exchange(0, sig, Ordering::SeqCst, Ordering::SeqCst);
}

#[cfg(unix)]
extern "C" fn on_signal(sig: libc::c_int) {
    SHUTDOWN.store(sig, Ordering::SeqCst);
}

/// Catch SIGINT, SIGTERM and SIGHUP so running harness groups are stopped before exiting.
pub fn install_signal_handlers() {
    #[cfg(unix)]
    for sig in [libc::SIGINT, libc::SIGTERM, libc::SIGHUP] {
        // SAFETY: the handler only stores into an atomic.
        unsafe {
            let mut previous: libc::sigaction = std::mem::zeroed();
            libc::sigaction(sig, std::ptr::null(), &mut previous);
            if sig == libc::SIGHUP && previous.sa_sigaction == libc::SIG_IGN {
                continue;
            }
            let mut action: libc::sigaction = std::mem::zeroed();
            action.sa_sigaction = on_signal as extern "C" fn(libc::c_int) as usize;
            action.sa_flags = libc::SA_RESTART;
            libc::sigemptyset(&mut action.sa_mask);
            libc::sigaction(sig, &action, std::ptr::null_mut());
        }
    }
}

#[cfg(unix)]
fn signal_group(pgid: u32, sig: i32) {
    // SAFETY: plain kill(2) on a process group this module created.
    unsafe {
        libc::kill(-(pgid as i32), sig);
    }
}

/// A helper outside the harness group that kills the group once this process is gone.
struct Watchdog {
    child: Child,
}

impl Watchdog {
    #[cfg(unix)]
    fn spawn(pgid: u32) -> Result<Self> {
        use std::os::unix::process::CommandExt;
        // stdin is a pipe whose write end only this process holds, so EOF means the parent died.
        let script = format!("while read _; do :; done; kill -s KILL -- -{pgid} 2>/dev/null");
        let child = Command::new("/bin/sh")
            .args(["-c", &script])
            .stdin(Stdio::piped())
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .process_group(0)
            .spawn()?;
        Ok(Self { child })
    }

    fn dismiss(mut self) {
        let _ = self.child.kill();
        let _ = self.child.wait();
    }
}

/// Whether the child has exited, without reaping it, so its group id cannot be reused.
#[cfg(unix)]
fn exited(child: &Child) -> std::io::Result<bool> {
    // SAFETY: waitid fills the zeroed siginfo for our own child.
    unsafe {
        let mut info: libc::siginfo_t = std::mem::zeroed();
        let rc = libc::waitid(
            libc::P_PID,
            child.id() as libc::id_t,
            &mut info,
            libc::WEXITED | libc::WNOHANG | libc::WNOWAIT,
        );
        if rc != 0 {
            let err = std::io::Error::last_os_error();
            if err.kind() == std::io::ErrorKind::Interrupted {
                return Ok(false);
            }
            return Err(err);
        }
        Ok(info.si_pid() != 0)
    }
}

const PEM_KINDS: [&str; 5] = [
    "rsa private key",
    "ec private key",
    "openssh private key",
    "encrypted private key",
    "private key",
];
const PEM_OVERLAP: usize = 32;

fn next_begin(text: &str, from: usize) -> Option<(usize, &'static str)> {
    PEM_KINDS
        .iter()
        .filter_map(|k| Some((from + text[from..].find(&format!("begin {k}"))?, *k)))
        .min_by_key(|(at, _)| *at)
}

/// Follow private-key blocks through `text` for markers that start before `limit`.
fn pem_state(mut open: Option<&'static str>, text: &str, limit: usize) -> Option<&'static str> {
    let mut from = 0;
    while from < limit {
        match open {
            Some(kind) => {
                let end = format!("end {kind}");
                match text[from..].find(&end) {
                    Some(at) if from + at < limit => {
                        from += at + end.len();
                        open = None;
                    }
                    _ => return open,
                }
            }
            None => match next_begin(text, from) {
                Some((at, kind)) if at < limit => {
                    from = at + "begin ".len() + kind.len();
                    open = Some(kind);
                }
                _ => return open,
            },
        }
    }
    open
}

fn tail_reader(mut r: impl Read) -> String {
    let mut tail: Vec<u8> = Vec::new();
    let mut buf = [0u8; 4096];
    let mut cut = false;
    let mut open = None;
    while let Ok(n) = r.read(&mut buf) {
        if n == 0 {
            break;
        }
        tail.extend(
            buf[..n]
                .iter()
                .filter(|&&b| !((b < 32 && !matches!(b, b'\t' | b'\n' | b'\r')) || b == 127)),
        );
        if tail.len() > STDERR_TAIL * 2 {
            // Cut on a line boundary so no marker is split across it.
            let want = tail.len() - STDERR_TAIL;
            let drop = match tail[..want].iter().rposition(|&b| b == b'\n') {
                Some(i) => i + 1,
                None => want,
            };
            let seen: String = tail[..(drop + PEM_OVERLAP).min(tail.len())]
                .iter()
                .map(|&b| {
                    if b.is_ascii() {
                        b.to_ascii_lowercase() as char
                    } else {
                        '?'
                    }
                })
                .collect();
            open = pem_state(open, &seen, drop);
            tail.drain(..drop);
            cut = true;
        }
    }
    let mut text = String::from_utf8_lossy(&tail).into_owned();
    if !cut {
        return text;
    }
    // Drop anything that may continue a multiline secret whose start was discarded.
    if let Some(kind) = open {
        let end = format!("end {kind}");
        let Some(at) = text.to_ascii_lowercase().find(&end) else {
            return String::new();
        };
        text = text[at + end.len()..].to_string();
    }
    let Some((_, mut rest)) = text.split_once('\n') else {
        return String::new();
    };
    while rest.starts_with([' ', '\t', '\n', '\r']) {
        rest = rest.split_once('\n').map_or("", |(_, t)| t);
    }
    rest.to_string()
}

/// Run `cmd` as a supervised harness, streaming each stdout line through `normalize`.
pub fn run_harness(
    adapter: &str,
    mut cmd: Command,
    control: &SessionControl,
    normalize: impl Fn(&str) -> Vec<NormalizedEvent> + Send + 'static,
) -> Result<AdapterRun> {
    cmd.stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped());
    #[cfg(unix)]
    {
        use std::os::unix::process::CommandExt;
        cmd.process_group(0);
    }
    let mut child = cmd.spawn()?;
    let pid = child.id();
    #[cfg(unix)]
    let watchdog = match Watchdog::spawn(pid) {
        Ok(w) => w,
        Err(e) => {
            signal_group(pid, libc::SIGKILL);
            let _ = child.wait();
            return Err(e);
        }
    };

    let stdout = child.stdout.take().expect("piped stdout");
    let stderr = child.stderr.take().expect("piped stderr");
    let sink = control.clone();
    let (out_tx, out_rx) = channel();
    std::thread::spawn(move || {
        let mut reader = BufReader::new(stdout);
        let mut buf = Vec::new();
        while reader.read_until(b'\n', &mut buf).unwrap_or(0) > 0 {
            let line = String::from_utf8_lossy(&buf);
            let line = line.trim_end_matches(['\n', '\r']);
            if !line.trim().is_empty() {
                for ev in normalize(line) {
                    sink.emit(ev);
                }
            }
            buf.clear();
        }
        let _ = out_tx.send(());
    });
    let (err_tx, err_rx) = channel();
    std::thread::spawn(move || {
        let _ = err_tx.send(tail_reader(stderr));
    });

    let status = supervise(&mut child, control);
    #[cfg(unix)]
    watchdog.dismiss();
    let _ = out_rx.recv_timeout(Duration::from_secs(2));
    if let Ok(tail) = err_rx.recv_timeout(Duration::from_secs(2)) {
        control.set_stderr_tail(tail);
    }
    Ok(AdapterRun {
        external_session_ref: format!("{adapter}-{pid}"),
        events: Vec::new(),
        exit_code: status?.code(),
    })
}

#[cfg(unix)]
fn supervise(
    child: &mut Child,
    control: &SessionControl,
) -> std::io::Result<std::process::ExitStatus> {
    let pgid = child.id();
    let mut stopping: Option<Instant> = None;
    let result = loop {
        match exited(child) {
            Ok(true) => break Ok(()),
            Ok(false) => {}
            Err(e) => break Err(e),
        }
        let signal = shutdown_signal();
        if signal.is_some() || control.is_cancelled() {
            match stopping {
                None => {
                    signal_group(pgid, signal.unwrap_or(libc::SIGTERM));
                    stopping = Some(Instant::now());
                }
                Some(at) if at.elapsed() >= GRACE => break Ok(()),
                Some(_) => {}
            }
        }
        std::thread::sleep(TICK);
    };
    // Remove anything left in the group before the leader is reaped.
    signal_group(pgid, libc::SIGKILL);
    let status = child.wait();
    // Give the remaining group members a moment to finish exiting.
    let deadline = Instant::now() + GRACE;
    // SAFETY: signal 0 only checks whether the group still exists.
    while Instant::now() < deadline && unsafe { libc::kill(-(pgid as i32), 0) } == 0 {
        std::thread::sleep(TICK);
    }
    result?;
    status
}

#[cfg(not(unix))]
fn supervise(
    child: &mut Child,
    control: &SessionControl,
) -> std::io::Result<std::process::ExitStatus> {
    loop {
        if let Some(status) = child.try_wait()? {
            return Ok(status);
        }
        if control.is_cancelled() {
            let _ = child.kill();
            return child.wait();
        }
        std::thread::sleep(TICK);
    }
}

/// Whether a process with this pid exists.
pub fn pid_alive(pid: u32) -> bool {
    #[cfg(unix)]
    {
        let Ok(pid) = i32::try_from(pid) else {
            return false;
        };
        if pid <= 0 {
            return false;
        }
        // SAFETY: signal 0 only checks for existence.
        let rc = unsafe { libc::kill(pid, 0) };
        rc == 0 || std::io::Error::last_os_error().raw_os_error() == Some(libc::EPERM)
    }
    #[cfg(not(unix))]
    {
        pid == std::process::id()
    }
}

/// An identifier for this incarnation of `pid`, used to detect pid reuse where available.
pub fn pid_start(pid: u32) -> String {
    #[cfg(target_os = "linux")]
    {
        if let Ok(stat) = std::fs::read_to_string(format!("/proc/{pid}/stat")) {
            if let Some((_, rest)) = stat.rsplit_once(')') {
                return rest.split_whitespace().nth(19).unwrap_or("").to_string();
            }
        }
    }
    let _ = pid;
    String::new()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn body() -> String {
        "MIIEowIBAAKCAQEAsecretsecretsecretsecret\n".repeat(400)
    }

    #[test]
    fn truncated_stderr_drops_orphaned_secret_tails() {
        let pem = format!(
            "-----BEGIN RSA PRIVATE KEY-----\n{}-----END RSA PRIVATE KEY-----\nafter\n",
            body()
        );
        assert_eq!(tail_reader(pem.as_bytes()), "after\n");

        let open = format!("-----BEGIN OPENSSH PRIVATE KEY-----\n{}", body());
        assert_eq!(tail_reader(open.as_bytes()), "");

        let split = format!(
            "{}-----BEGIN PRIVATE KEY-----\n{}-----END PRIVATE KEY-----\nok",
            "x".repeat(STDERR_TAIL - 5),
            body()
        );
        assert_eq!(tail_reader(split.as_bytes()), "ok");

        let yaml = format!("password: |\n{}\nnext line\n", "  hunter2\n".repeat(2000));
        assert_eq!(tail_reader(yaml.as_bytes()), "next line\n");

        assert_eq!(tail_reader("short error\n".as_bytes()), "short error\n");
    }
}
