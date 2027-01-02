use crate::config::DesktopConfig;
use crate::loopback::{loopback_origin, pick_loopback_port, require_loopback_host, LOOPBACK_HOST};
use anyhow::{anyhow, bail, Context, Result};
use std::io::{BufRead, BufReader, Read, Write};
use std::net::TcpStream;
use std::process::{Child, ChildStdin, Command, Stdio};
use std::sync::atomic::{AtomicU32, Ordering};
use std::sync::mpsc;
use std::thread;
use std::time::{Duration, Instant};

const START_TIMEOUT: Duration = Duration::from_secs(8);
// Longer than the daemon's own wait for running sessions to stop.
const STOP_TIMEOUT: Duration = Duration::from_secs(12);

static MANAGED_PID: AtomicU32 = AtomicU32::new(0);

pub struct DaemonSession {
    pub port: u16,
    pub token: String,
    pub bind_host: String,
    child: Child,
    stdin: Option<ChildStdin>,
}

impl DaemonSession {
    pub fn start(cfg: &DesktopConfig) -> Result<Self> {
        cfg.validate()?;
        require_loopback_host(&cfg.bind_host)?;
        std::fs::create_dir_all(&cfg.iv_home)
            .with_context(|| format!("create IV_HOME {}", cfg.iv_home.display()))?;

        let port = pick_loopback_port()?;
        let mut cmd = Command::new(&cfg.daemon_bin);
        cmd.arg("--iv-home")
            .arg(&cfg.iv_home)
            .arg("--bind")
            .arg(LOOPBACK_HOST)
            .arg("--port")
            .arg(port.to_string())
            .arg("--ui-dir")
            .arg(&cfg.ui_dir)
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .env("IV_COCKPITD_EXIT_ON_STDIN_CLOSE", "1");
        if let Some(iv) = &cfg.iv_bin {
            cmd.env("IV_BIN", iv);
        }
        set_parent_death_signal(&mut cmd);
        let mut child = cmd
            .spawn()
            .with_context(|| format!("spawn {}", cfg.daemon_bin.display()))?;
        MANAGED_PID.store(child.id(), Ordering::SeqCst);
        let stdin = child.stdin.take();

        let stdout = child
            .stdout
            .take()
            .ok_or_else(|| anyhow!("daemon stdout missing"))?;
        let stderr = child.stderr.take();
        if let Some(err) = stderr {
            thread::spawn(move || {
                let reader = BufReader::new(err);
                for line in reader.lines().map_while(Result::ok) {
                    eprintln!("iv-cockpitd: {line}");
                }
            });
        }

        let token = match read_launch_token(stdout) {
            Ok(token) => token,
            Err(e) => {
                let _ = child.kill();
                let _ = child.wait();
                MANAGED_PID.store(0, Ordering::SeqCst);
                return Err(e);
            }
        };

        let mut session = Self {
            port,
            token,
            bind_host: LOOPBACK_HOST.to_string(),
            child,
            stdin,
        };
        if let Err(e) = session.wait_until_healthy() {
            let _ = session.shutdown();
            return Err(e);
        }
        Ok(session)
    }

    pub fn origin(&self) -> String {
        loopback_origin(self.port)
    }

    pub fn ui_url(&self) -> String {
        format!("{}/", self.origin())
    }

    pub fn wait_until_healthy(&self) -> Result<()> {
        let deadline = Instant::now() + START_TIMEOUT;
        let mut last_err = anyhow!("daemon did not become healthy");
        while Instant::now() < deadline {
            match health_check(self.port, &self.token) {
                Ok(()) => return Ok(()),
                Err(e) => last_err = e,
            }
            thread::sleep(Duration::from_millis(50));
        }
        Err(last_err).context("loopback daemon health check failed")
    }

    pub fn shutdown(&mut self) -> Result<()> {
        // Closing the pipe starts the daemon's graceful shutdown, which stops running sessions.
        self.stdin.take();
        if self.child.try_wait()?.is_some() {
            MANAGED_PID.store(0, Ordering::SeqCst);
            return Ok(());
        }
        terminate_child(&mut self.child)?;
        let deadline = Instant::now() + STOP_TIMEOUT;
        while Instant::now() < deadline {
            if self.child.try_wait()?.is_some() {
                MANAGED_PID.store(0, Ordering::SeqCst);
                return Ok(());
            }
            thread::sleep(Duration::from_millis(40));
        }
        let _ = self.child.kill();
        let _ = self.child.wait();
        MANAGED_PID.store(0, Ordering::SeqCst);
        Ok(())
    }

    pub fn exit_status(&mut self) -> Option<std::process::ExitStatus> {
        self.child.try_wait().ok().flatten()
    }

    pub fn pid(&self) -> u32 {
        self.child.id()
    }
}

impl Drop for DaemonSession {
    fn drop(&mut self) {
        let _ = self.shutdown();
    }
}

fn read_launch_token(stdout: impl Read + Send + 'static) -> Result<String> {
    let (tx, rx) = mpsc::channel();
    thread::spawn(move || {
        let reader = BufReader::new(stdout);
        let mut sent = false;
        for line in reader.lines().map_while(Result::ok) {
            if !sent {
                if let Some(token) = parse_token_line(&line) {
                    let _ = tx.send(Ok(token));
                    sent = true;
                    continue;
                }
            }
            // Drain remaining stdout so the child pipe cannot fill. Never print the token.
            if !line.contains("token:") && !line.contains("#launch=") {
                eprintln!("iv-cockpitd: {line}");
            }
        }
        if !sent {
            let _ = tx.send(Err(anyhow!("daemon exited before printing a launch token")));
        }
    });
    rx.recv_timeout(START_TIMEOUT)
        .map_err(|_| anyhow!("timed out waiting for daemon launch token"))?
}

pub fn parse_token_line(line: &str) -> Option<String> {
    let trimmed = line.trim();
    let rest = trimmed.strip_prefix("iv-cockpitd token:")?;
    let token = rest.trim();
    if token.is_empty() {
        None
    } else {
        Some(token.to_string())
    }
}

fn health_check(port: u16, token: &str) -> Result<()> {
    let mut stream = TcpStream::connect((LOOPBACK_HOST, port))?;
    stream.set_read_timeout(Some(Duration::from_millis(400)))?;
    stream.set_write_timeout(Some(Duration::from_millis(400)))?;
    let req = format!(
        "GET /api/health HTTP/1.1\r\nHost: {LOOPBACK_HOST}\r\nX-Cockpit-Token: {token}\r\nConnection: close\r\n\r\n"
    );
    stream.write_all(req.as_bytes())?;
    let mut resp = String::new();
    stream.read_to_string(&mut resp)?;
    if resp.contains("200") && resp.contains("\"ok\":true") {
        Ok(())
    } else {
        bail!("unexpected health response")
    }
}

pub fn kill_managed_child() {
    let pid = MANAGED_PID.swap(0, Ordering::SeqCst);
    if pid == 0 {
        return;
    }
    #[cfg(unix)]
    unsafe {
        libc::kill(pid as i32, libc::SIGTERM);
    }
    #[cfg(not(unix))]
    {
        let _ = pid;
    }
}

fn set_parent_death_signal(cmd: &mut Command) {
    // If the desktop host exits abruptly, the kernel still SIGTERMs the daemon.
    #[cfg(target_os = "linux")]
    {
        use std::os::unix::process::CommandExt;
        unsafe {
            cmd.pre_exec(|| {
                let parent = libc::getppid();
                if libc::prctl(libc::PR_SET_PDEATHSIG, libc::SIGTERM) != 0 {
                    return Err(std::io::Error::last_os_error());
                }
                if libc::getppid() != parent {
                    libc::raise(libc::SIGTERM);
                }
                Ok(())
            });
        }
    }
    #[cfg(not(target_os = "linux"))]
    {
        let _ = cmd;
    }
}

fn terminate_child(child: &mut Child) -> Result<()> {
    #[cfg(unix)]
    {
        let pid = child.id() as i32;
        unsafe {
            libc::kill(pid, libc::SIGTERM);
        }
        Ok(())
    }
    #[cfg(not(unix))]
    {
        // The closed stdin pipe already asked for a graceful shutdown.
        let _ = child;
        Ok(())
    }
}

pub fn process_is_running(pid: u32) -> bool {
    #[cfg(unix)]
    {
        unsafe { libc::kill(pid as i32, 0) == 0 }
    }
    #[cfg(not(unix))]
    {
        let _ = pid;
        false
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_launch_token() {
        assert_eq!(
            parse_token_line("iv-cockpitd token: abc-123").as_deref(),
            Some("abc-123")
        );
        assert!(parse_token_line("iv-cockpitd listening on http://127.0.0.1:1").is_none());
    }
}
