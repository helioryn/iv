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
        let mut child = Command::new(env!("CARGO_BIN_EXE_iv-cockpitd"))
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
    assert_eq!(
        d.launch,
        format!("http://127.0.0.1:{}/#token={}", d.port, d.token)
    );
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
