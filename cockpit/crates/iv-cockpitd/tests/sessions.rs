#![cfg(unix)]

use iv_cockpit_core::{Database, EventLog, Project, Thread};
use serde_json::Value;
use std::fs;
use std::io::{BufRead, BufReader, Read, Write};
use std::net::{TcpListener, TcpStream};
use std::os::unix::fs::PermissionsExt;
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Stdio};
use std::sync::Mutex;
use std::time::Duration;

static SERIAL: Mutex<()> = Mutex::new(());

struct Daemon {
    child: Child,
    port: u16,
    token: String,
    launch: String,
    root: PathBuf,
    tid: String,
    out: std::io::Lines<BufReader<std::process::ChildStdout>>,
}

impl Drop for Daemon {
    fn drop(&mut self) {
        let _ = self.child.kill();
        let _ = self.child.wait();
    }
}

fn script(path: &Path, body: &str) {
    fs::write(path, format!("#!/bin/sh\n{body}\n")).unwrap();
    fs::set_permissions(path, fs::Permissions::from_mode(0o755)).unwrap();
}

impl Daemon {
    fn start(root: &Path, harness: &str) -> Self {
        Self::start_with(root, harness, false)
    }

    fn start_with(root: &Path, harness: &str, watch_stdin: bool) -> Self {
        let wt = root.join("wt");
        let bin = root.join("bin");
        let ui = root.join("ui");
        for d in [&wt, &bin, &ui] {
            fs::create_dir(d).unwrap();
        }
        fs::write(ui.join("index.html"), "<html></html>").unwrap();
        script(
            &bin.join("iv"),
            r#"for a in "$@"; do case "$a" in --out=*) out="${a#--out=}";; esac; done
echo PACK > "$out/context-pack.md"; echo '{}' > "$out/context-pack.json""#,
        );
        script(&bin.join("opencode"), harness);
        let home = root.join("home");
        let db = Database::open(&home.join("cockpit.sqlite")).unwrap();
        let p = Project::add(&db.conn, "p", root.to_str().unwrap(), "main").unwrap();
        let t = Thread::create(
            &db.conn,
            &p.id,
            "t",
            Some(wt.to_str().unwrap().into()),
            None,
            None,
        )
        .unwrap();
        let port = TcpListener::bind("127.0.0.1:0")
            .unwrap()
            .local_addr()
            .unwrap()
            .port();
        let mut cmd = Command::new(env!("CARGO_BIN_EXE_iv-cockpitd"));
        if watch_stdin {
            cmd.env("IV_COCKPITD_EXIT_ON_STDIN_CLOSE", "1")
                .stdin(Stdio::piped());
        }
        let mut child = cmd
            .arg("--iv-home")
            .arg(&home)
            .args(["--port", &port.to_string()])
            .arg("--ui-dir")
            .arg(&ui)
            .env("IV_BIN", bin.join("iv"))
            .env(
                "PATH",
                format!("{}:{}", bin.display(), std::env::var("PATH").unwrap()),
            )
            .stdout(Stdio::piped())
            .stderr(Stdio::null())
            .spawn()
            .unwrap();
        let mut lines = BufReader::new(child.stdout.take().unwrap()).lines();
        let token = lines
            .next()
            .unwrap()
            .unwrap()
            .split_whitespace()
            .last()
            .unwrap()
            .to_string();
        let launch = lines
            .by_ref()
            .map(Result::unwrap)
            .find_map(|l| l.strip_prefix("iv-cockpitd launch: ").map(str::to_string))
            .unwrap();
        Daemon {
            child,
            port,
            token,
            launch,
            root: root.to_path_buf(),
            tid: t.id,
            out: lines,
        }
    }

    fn request(&self, method: &str, path: &str, token: &str, body: &str) -> (u16, String) {
        let mut s = TcpStream::connect(("127.0.0.1", self.port)).unwrap();
        s.set_read_timeout(Some(Duration::from_secs(10))).unwrap();
        write!(s, "{method} {path} HTTP/1.1\r\nHost: 127.0.0.1\r\nAuthorization: Bearer {token}\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}", body.len()).unwrap();
        let mut out = String::new();
        s.read_to_string(&mut out).unwrap();
        let code = out[9..12].parse().unwrap();
        (code, out.split_once("\r\n\r\n").unwrap().1.to_string())
    }

    fn post(&self, path: &str, body: &str) -> (u16, Value) {
        let (code, body) = self.request("POST", path, &self.token, body);
        (code, serde_json::from_str(&body).unwrap())
    }

    fn run(&self) -> String {
        let (code, v) = self.post(
            &format!("/api/threads/{}/sessions", self.tid),
            r#"{"prompt":"go"}"#,
        );
        assert_eq!(code, 202, "{v}");
        v["session"]["id"].as_str().unwrap().to_string()
    }

    fn db(&self) -> Database {
        Database::open(&self.root.join("home/cockpit.sqlite")).unwrap()
    }

    fn wait_for(&self, needle: &str) -> Vec<String> {
        let db = self.db();
        for _ in 0..300 {
            let events: Vec<String> = EventLog { conn: &db.conn }
                .list(&self.tid)
                .unwrap()
                .into_iter()
                .map(|e| format!("{} {}", e.event_type, e.payload_json))
                .collect();
            if events.iter().any(|e| e.contains(needle)) {
                return events;
            }
            std::thread::sleep(Duration::from_millis(30));
        }
        panic!("no event containing {needle}");
    }

    fn status(&self, sid: &str) -> String {
        self.db()
            .conn
            .query_row("SELECT status FROM session WHERE id=?1", [sid], |r| {
                r.get(0)
            })
            .unwrap()
    }
}

#[test]
fn launch_url_and_session_run() {
    let _guard = SERIAL.lock().unwrap_or_else(|e| e.into_inner());
    let t = tempfile::tempdir().unwrap();
    let seen = t.path().join("seen");
    let d = Daemon::start(
        t.path(),
        &format!("printf '%s' \"$2\" > '{}'\necho hello", seen.display()),
    );
    assert!(!d.launch.contains(&d.token));
    let code = d
        .launch
        .strip_prefix(&format!("http://127.0.0.1:{}/#launch=", d.port))
        .unwrap();
    let body = format!(r#"{{"code":"{code}"}}"#);
    let (status, reply) = d.request("POST", "/api/launch", "", &body);
    assert_eq!(status, 200);
    let reply: Value = serde_json::from_str(&reply).unwrap();
    assert_eq!(reply["token"], d.token.as_str());
    assert_eq!(d.request("POST", "/api/launch", "", &body).0, 401);
    let (code, page) = d.request("GET", "/", "", "");
    assert_eq!(code, 200);
    assert!(!page.contains(&d.token));

    let route = format!("/api/threads/{}/sessions", d.tid);
    assert_eq!(
        d.request("POST", &route, "wrong", r#"{"prompt":"x"}"#).0,
        401
    );
    assert_eq!(d.post(&route, r#"{"prompt":" "}"#).0, 400);
    assert_eq!(
        d.post("/api/threads/nope/sessions", r#"{"prompt":"x"}"#).0,
        404
    );

    let sid = d.run();
    let events = d.wait_for("exit ");
    assert!(events[0].contains("session.start"));
    assert!(events[1].contains("context.drip"));
    assert!(events[2].contains("hello"));
    assert!(events[3].contains("\"status\":\"completed\""));
    assert_eq!(d.status(&sid), "completed");
    assert_eq!(d.post(&format!("/api/sessions/{sid}/stop"), "").0, 409);
    assert_eq!(d.status(&sid), "completed");
    assert_eq!(d.post("/api/sessions/unknown/stop", "").0, 404);
    let prompt = fs::read_to_string(seen).unwrap();
    assert!(prompt.contains("PACK") && prompt.ends_with("go"));
}

#[test]
fn stop_ends_a_running_session() {
    let _guard = SERIAL.lock().unwrap_or_else(|e| e.into_inner());
    let t = tempfile::tempdir().unwrap();
    let d = Daemon::start(t.path(), "echo working\nsleep 30");
    let sid = d.run();
    d.wait_for("working");
    let (_, current) = d.request(
        "GET",
        &format!("/api/threads/{}/sessions", d.tid),
        &d.token,
        "",
    );
    assert!(current.contains(&sid));
    assert_eq!(
        d.post(
            &format!("/api/threads/{}/sessions", d.tid),
            r#"{"prompt":"x"}"#
        )
        .0,
        409
    );
    assert_eq!(d.request("GET", "/api/threads", &d.token, "").0, 200);
    assert_eq!(d.post(&format!("/api/sessions/{sid}/stop"), "").0, 200);
    d.wait_for("\"status\":\"stopped\"");
    assert_eq!(d.status(&sid), "stopped");
}

fn signal(pid: u32, sig: &str) {
    assert!(Command::new("kill")
        .args([sig, &pid.to_string()])
        .status()
        .unwrap()
        .success());
}

fn alive(pid: u32) -> bool {
    let out = Command::new("ps")
        .args(["-o", "stat=", "-p", &pid.to_string()])
        .output()
        .unwrap();
    let stat = String::from_utf8_lossy(&out.stdout);
    let stat = stat.trim();
    !stat.is_empty() && !stat.starts_with('Z')
}

fn wait_gone(pid: u32) {
    for _ in 0..200 {
        if !alive(pid) {
            return;
        }
        std::thread::sleep(Duration::from_millis(30));
    }
    panic!("process {pid} is still alive");
}

fn read_pid(path: &Path) -> u32 {
    for _ in 0..300 {
        if let Ok(pid) = fs::read_to_string(path).unwrap_or_default().trim().parse() {
            return pid;
        }
        std::thread::sleep(Duration::from_millis(30));
    }
    panic!("no pid in {}", path.display());
}

fn with_child(pidfile: &Path, rest: &str) -> String {
    format!(
        "sleep 60 &\necho $! > '{}'\necho working\n{rest}",
        pidfile.display()
    )
}

#[test]
fn new_launch_code_on_sigusr1() {
    let _guard = SERIAL.lock().unwrap_or_else(|e| e.into_inner());
    let t = tempfile::tempdir().unwrap();
    let mut d = Daemon::start(t.path(), "true");
    signal(d.child.id(), "-USR1");
    let next = d.out.next().unwrap().unwrap();
    let code = next.split_once("#launch=").unwrap().1;
    let body = format!(r#"{{"code":"{code}"}}"#);
    assert_eq!(d.request("POST", "/api/launch", "", &body).0, 200);
}

#[test]
fn headers_origin_and_query_token() {
    let _guard = SERIAL.lock().unwrap_or_else(|e| e.into_inner());
    let t = tempfile::tempdir().unwrap();
    let d = Daemon::start(t.path(), "true");
    let raw = |origin: &str| {
        let mut s = TcpStream::connect(("127.0.0.1", d.port)).unwrap();
        write!(
            s,
            "GET / HTTP/1.1\r\nHost: 127.0.0.1\r\nOrigin: {origin}\r\nConnection: close\r\n\r\n"
        )
        .unwrap();
        let mut out = String::new();
        s.read_to_string(&mut out).unwrap();
        out.to_lowercase()
    };
    let ok = raw(&format!("http://127.0.0.1:{}", d.port));
    assert!(ok.starts_with("http/1.1 200"));
    assert!(ok.contains("frame-ancestors 'none'"));
    assert!(ok.contains("x-frame-options: deny"));
    assert!(raw("http://127.0.0.1:1").starts_with("http/1.1 403"));
    assert_eq!(
        d.request("GET", &format!("/api/health?token={}", d.token), "", "")
            .0,
        401
    );
}

#[test]
fn leftover_children_end_with_the_harness() {
    let _guard = SERIAL.lock().unwrap_or_else(|e| e.into_inner());
    let t = tempfile::tempdir().unwrap();
    let pidfile = t.path().join("pid");
    let d = Daemon::start(t.path(), &with_child(&pidfile, "exit 0"));
    d.run();
    d.wait_for("\"status\":\"completed\"");
    wait_gone(read_pid(&pidfile));
}

#[test]
fn daemon_termination_ends_the_harness_group() {
    let _guard = SERIAL.lock().unwrap_or_else(|e| e.into_inner());
    for sig in ["-TERM", "-INT", "-KILL"] {
        let t = tempfile::tempdir().unwrap();
        let pidfile = t.path().join("pid");
        let mut d = Daemon::start(t.path(), &with_child(&pidfile, "wait"));
        let sid = d.run();
        d.wait_for("working");
        let child = read_pid(&pidfile);
        signal(d.child.id(), sig);
        d.child.wait().unwrap();
        wait_gone(child);
        if sig == "-KILL" {
            assert_eq!(d.status(&sid), "running");
            let db = d.db();
            assert_eq!(
                iv_cockpit_core::session::end_stale_sessions(&db.conn).unwrap(),
                1
            );
            assert_eq!(d.status(&sid), "interrupted");
        } else {
            assert_eq!(d.status(&sid), "stopped");
        }
    }
}

#[test]
fn startup_ends_stale_sessions_and_keeps_live_ones() {
    let _guard = SERIAL.lock().unwrap_or_else(|e| e.into_inner());
    let t = tempfile::tempdir().unwrap();
    let mut d = Daemon::start(t.path(), "true");
    d.child.kill().unwrap();
    d.child.wait().unwrap();
    let db = d.db();
    let pid = std::process::id();
    db.conn
        .execute_batch(&format!(
            "INSERT INTO session (id,thread_id,adapter_id,status,started_at) VALUES ('stale','{0}','x','running','t'),('live','{0}','x','running','t');
             INSERT INTO session_owner (session_id,pid,pid_start) VALUES ('stale',{1},'gone'),('live',{1},'{2}');",
            d.tid,
            pid,
            iv_adapter::process::pid_start(pid)
        ))
        .unwrap();
    let mut child = Command::new(env!("CARGO_BIN_EXE_iv-cockpitd"))
        .arg("--iv-home")
        .arg(t.path().join("home"))
        .args(["--port", &d.port.to_string()])
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .spawn()
        .unwrap();
    let mut lines = BufReader::new(child.stdout.take().unwrap()).lines();
    lines
        .by_ref()
        .find(|l| l.as_ref().unwrap().contains("launch:"))
        .unwrap()
        .unwrap();
    child.kill().unwrap();
    child.wait().unwrap();
    assert_eq!(d.status("stale"), "interrupted");
    assert_eq!(d.status("live"), "running");
}

#[test]
fn nonzero_exit_fails_with_redacted_stderr() {
    let _guard = SERIAL.lock().unwrap_or_else(|e| e.into_inner());
    let t = tempfile::tempdir().unwrap();
    let d = Daemon::start(
        t.path(),
        "echo 'boom in /home/alice/project' >&2\necho 'password=hunter2hunter2' >&2\nexit 3",
    );
    let sid = d.run();
    let events = d.wait_for("exit ");
    let exit = events.last().unwrap();
    assert_eq!(d.status(&sid), "failed");
    assert!(exit.contains("\"code\":3"), "{exit}");
    assert!(exit.contains("boom"), "{exit}");
    assert!(
        !exit.contains("alice") && !exit.contains("hunter2"),
        "{exit}"
    );
}

#[test]
fn long_prompt_is_rejected_and_stop_cancels_the_drip() {
    let _guard = SERIAL.lock().unwrap_or_else(|e| e.into_inner());
    let t = tempfile::tempdir().unwrap();
    let d = Daemon::start(t.path(), "echo harness-ran");
    let long = format!(r#"{{"prompt":"{}"}}"#, "a".repeat(40 * 1024));
    let (code, v) = d.post(&format!("/api/threads/{}/sessions", d.tid), &long);
    assert_eq!(code, 400);
    assert!(v["error"].as_str().unwrap().contains("longer"));

    let pidfile = t.path().join("drip");
    script(
        &t.path().join("bin/iv"),
        &format!("echo $$ > '{}'\nexec sleep 30", pidfile.display()),
    );
    let sid = d.run();
    let drip = read_pid(&pidfile);
    assert_eq!(d.post(&format!("/api/sessions/{sid}/stop"), "").0, 200);
    let events = d.wait_for("\"status\":\"stopped\"");
    assert!(!events.iter().any(|e| e.contains("harness-ran")));
    wait_gone(drip);
}

#[test]
fn database_error_during_a_run_fails_the_session() {
    let _guard = SERIAL.lock().unwrap_or_else(|e| e.into_inner());
    let t = tempfile::tempdir().unwrap();
    let pidfile = t.path().join("pid");
    let d = Daemon::start(
        t.path(),
        &with_child(&pidfile, "sleep 0.5\necho later\nwait"),
    );
    let sid = d.run();
    d.wait_for("working");
    d.db()
        .conn
        .execute_batch(
            "CREATE TRIGGER no_events BEFORE INSERT ON event BEGIN SELECT RAISE(ABORT, 'no'); END;",
        )
        .unwrap();
    for _ in 0..200 {
        if d.status(&sid) != "running" {
            break;
        }
        std::thread::sleep(Duration::from_millis(30));
    }
    assert_eq!(d.status(&sid), "failed");
    wait_gone(read_pid(&pidfile));
}

#[test]
fn stopping_session_holds_the_thread_until_the_harness_exits() {
    let _guard = SERIAL.lock().unwrap_or_else(|e| e.into_inner());
    let t = tempfile::tempdir().unwrap();
    let pidfile = t.path().join("pid");
    let d = Daemon::start(
        t.path(),
        &format!(
            "trap '' TERM\n{}",
            with_child(&pidfile, "while :; do sleep 1; done")
        ),
    );
    let sid = d.run();
    d.wait_for("working");
    let child = read_pid(&pidfile);
    assert_eq!(d.post(&format!("/api/sessions/{sid}/stop"), "").0, 200);
    assert_eq!(d.status(&sid), "stopping");
    let route = format!("/api/threads/{}/sessions", d.tid);
    assert_eq!(d.post(&route, r#"{"prompt":"x"}"#).0, 409);
    d.wait_for("\"status\":\"stopped\"");
    assert!(!alive(child));
    assert_eq!(d.status(&sid), "stopped");
    let next = d.run();
    assert_eq!(d.post(&format!("/api/sessions/{next}/stop"), "").0, 200);
}

#[test]
fn long_stderr_does_not_leak_a_cut_private_key() {
    let _guard = SERIAL.lock().unwrap_or_else(|e| e.into_inner());
    let t = tempfile::tempdir().unwrap();
    let d = Daemon::start(
        t.path(),
        "printf 'x\\001BEGIN RSA PRIVATE KEY-----\\n' >&2
i=0
while [ $i -lt 400 ]; do echo 'MIIEowIBAAKCAQEAkeymaterialkeymaterial' >&2; i=$((i+1)); done
echo '-----END RSA PRIVATE KEY-----' >&2
echo 'final error' >&2
exit 1",
    );
    d.run();
    let events = d.wait_for("exit ");
    let exit = events.last().unwrap();
    assert!(exit.contains("final error"), "{exit}");
    assert!(!exit.contains("keymaterial"), "{exit}");
}

#[test]
fn git_actions_wait_for_a_running_session() {
    let _guard = SERIAL.lock().unwrap_or_else(|e| e.into_inner());
    let t = tempfile::tempdir().unwrap();
    let d = Daemon::start(t.path(), "echo working\nsleep 30");
    let sid = d.run();
    d.wait_for("working");
    let (code, v) = d.post(
        &format!("/api/threads/{}/commit", d.tid),
        r#"{"message":"m","confirm":true}"#,
    );
    assert_eq!(code, 409, "{v}");
    let (code, v) = d.post(
        &format!("/api/threads/{}/push", d.tid),
        r#"{"confirm":true}"#,
    );
    assert_eq!(code, 409, "{v}");
    assert_eq!(d.post(&format!("/api/sessions/{sid}/stop"), "").0, 200);
    d.wait_for("\"status\":\"stopped\"");
}

#[test]
fn institution_routes_require_token_and_own_origin() {
    let _guard = SERIAL.lock().unwrap_or_else(|e| e.into_inner());
    let t = tempfile::tempdir().unwrap();
    let d = Daemon::start(t.path(), "true");
    for (method, path) in [
        ("GET", "/api/projects"),
        ("POST", "/api/projects"),
        ("GET", "/api/roles"),
        ("GET", "/api/live"),
        ("GET", "/api/live/events"),
        ("GET", "/api/threads/x/replay"),
        ("GET", "/api/threads/x/worktree/status"),
        ("GET", "/api/threads/x/worktree/diff"),
        ("POST", "/api/threads/x/commit"),
        ("POST", "/api/threads/x/push"),
        ("POST", "/api/threads/x/pr"),
        ("POST", "/api/threads/x/mode"),
        ("POST", "/api/threads/x/role"),
        ("POST", "/api/threads/x/review/start"),
        ("POST", "/api/threads/x/review"),
        ("POST", "/api/threads/x/checks"),
        ("GET", "/api/threads/x/merge-readiness"),
        ("POST", "/api/threads/x/merge"),
        ("GET", "/api/tasks"),
        ("POST", "/api/tasks/x"),
        ("GET", "/api/decisions"),
        ("GET", "/api/approvals"),
        ("POST", "/api/approvals/x/decide"),
        ("GET", "/api/receipts"),
        ("POST", "/api/records/rebuild"),
        ("GET", "/api/gh/preflight"),
    ] {
        // Unauthenticated checks can be rejected before a request body is read;
        // send an empty body so the early response cannot race a TCP reset.
        assert_eq!(d.request(method, path, "", "").0, 401, "{method} {path}");
        let mut s = TcpStream::connect(("127.0.0.1", d.port)).unwrap();
        write!(s, "{method} {path} HTTP/1.1\r\nHost: 127.0.0.1\r\nOrigin: http://127.0.0.1:1\r\nAuthorization: Bearer {}\r\nContent-Length: 0\r\nConnection: close\r\n\r\n", d.token).unwrap();
        let mut out = String::new();
        s.read_to_string(&mut out).unwrap();
        assert!(out.starts_with("HTTP/1.1 403"), "{method} {path}");
    }
    let q = format!("/api/live/events?token={}", d.token);
    assert_eq!(d.request("GET", &q, "", "").0, 401);
}

#[test]
fn closing_stdin_shuts_the_daemon_down_gracefully() {
    let _guard = SERIAL.lock().unwrap_or_else(|e| e.into_inner());
    let t = tempfile::tempdir().unwrap();
    let pidfile = t.path().join("pid");
    let mut d = Daemon::start_with(t.path(), &with_child(&pidfile, "wait"), true);
    let sid = d.run();
    d.wait_for("working");
    let child = read_pid(&pidfile);
    drop(d.child.stdin.take());
    assert!(d.child.wait().unwrap().success());
    wait_gone(child);
    assert_eq!(d.status(&sid), "stopped");
}
