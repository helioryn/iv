#![cfg(unix)]

use iv_cockpit_core::{Database, EventLog, Project};
use std::fs;
use std::io::{BufRead, BufReader, Read, Write};
use std::net::{TcpListener, TcpStream};
use std::os::unix::fs::PermissionsExt;
use std::path::Path;
use std::process::{Child, Command, Stdio};
use std::sync::Mutex;
use std::time::Duration;

static SERIAL: Mutex<()> = Mutex::new(());

struct Daemon(Child);
impl Drop for Daemon {
    fn drop(&mut self) {
        let _ = self.0.kill();
        let _ = self.0.wait();
    }
}

fn http(port: u16, token: &str, method: &str, path: &str, body: &str) -> String {
    let mut s = TcpStream::connect(("127.0.0.1", port)).unwrap();
    s.set_read_timeout(Some(Duration::from_secs(20))).unwrap();
    write!(
        s,
        "{method} {path} HTTP/1.1\r\nHost: 127.0.0.1\r\nAuthorization: Bearer {token}\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}",
        body.len()
    )
    .unwrap();
    let mut out = String::new();
    s.read_to_string(&mut out).unwrap();
    assert!(out.starts_with("HTTP/1.1 200"), "{out}");
    out.split_once("\r\n\r\n").unwrap().1.to_string()
}

fn setup(root: &Path, iv_body: &str) -> (Daemon, u16, String) {
    let repo = root.join("repo");
    fs::create_dir(&repo).unwrap();
    for args in [
        &["init", "-q", "-b", "main"][..],
        &[
            "-c",
            "user.name=t",
            "-c",
            "user.email=t@t",
            "commit",
            "-q",
            "--allow-empty",
            "-m",
            "init",
        ],
    ] {
        assert!(Command::new("git")
            .arg("-C")
            .arg(&repo)
            .args(args)
            .status()
            .unwrap()
            .success());
    }
    let home = root.join("home");
    let db = Database::open(&home.join("cockpit.sqlite")).unwrap();
    Project::add(&db.conn, "p", repo.to_str().unwrap(), "main").unwrap();
    drop(db);
    let iv = root.join("iv");
    fs::write(&iv, format!("#!/bin/sh\n{iv_body}\n")).unwrap();
    fs::set_permissions(&iv, fs::Permissions::from_mode(0o755)).unwrap();
    let port = TcpListener::bind("127.0.0.1:0")
        .unwrap()
        .local_addr()
        .unwrap()
        .port();
    let mut child = Command::new(env!("CARGO_BIN_EXE_iv-cockpitd"))
        .args([
            "--iv-home",
            home.to_str().unwrap(),
            "--port",
            &port.to_string(),
        ])
        .env("IV_BIN", &iv)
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
    std::thread::spawn(move || lines.for_each(drop));
    let daemon = Daemon(child);
    for _ in 0..100 {
        if TcpStream::connect(("127.0.0.1", port)).is_ok() {
            break;
        }
        std::thread::sleep(Duration::from_millis(20));
    }
    (daemon, port, token)
}

fn create(port: u16, token: &str) -> String {
    let body = http(
        port,
        token,
        "POST",
        "/api/threads",
        r#"{"project":"p","title":"hello"}"#,
    );
    let v: serde_json::Value = serde_json::from_str(&body).unwrap();
    v["thread"]["id"].as_str().unwrap().to_string()
}

fn drip_event(root: &Path, tid: &str) -> serde_json::Value {
    let db = Database::open(&root.join("home/cockpit.sqlite")).unwrap();
    let events = EventLog { conn: &db.conn }.list(tid).unwrap();
    assert_eq!(events.len(), 1);
    serde_json::from_str(&events[0].payload_json).unwrap()
}

#[test]
fn daemon_drips_without_holding_the_db_lock() {
    let _guard = SERIAL.lock().unwrap_or_else(|e| e.into_inner());
    let t = tempfile::tempdir().unwrap();
    let root = t.path().to_path_buf();
    let (started, release) = (root.join("started"), root.join("release"));
    let body = format!(
        r#"for a in "$@"; do case "$a" in --out=*) out="${{a#--out=}}";; esac; done
touch '{s}'
i=0; while [ ! -e '{r}' ] && [ $i -lt 200 ]; do sleep 0.05; i=$((i+1)); done
echo pack > "$out/context-pack.md"; echo '{{}}' > "$out/context-pack.json""#,
        s = started.display(),
        r = release.display()
    );
    let (_d, port, token) = setup(&root, &body);
    let tok = token.clone();
    let pending = std::thread::spawn(move || create(port, &tok));
    while !started.exists() {
        assert!(!pending.is_finished());
        std::thread::sleep(Duration::from_millis(20));
    }
    assert!(http(port, &token, "GET", "/api/threads", "").contains("hello"));
    assert!(!pending.is_finished());
    fs::write(&release, "").unwrap();
    let tid = pending.join().unwrap();
    let ev = drip_event(&root, &tid);
    assert_eq!(ev["kind"], "context.drip");
    assert_eq!(ev["status"], "ok");
}

#[test]
fn daemon_records_drip_failure() {
    let _guard = SERIAL.lock().unwrap_or_else(|e| e.into_inner());
    let t = tempfile::tempdir().unwrap();
    let (_d, port, token) = setup(t.path(), "echo nope >&2; exit 1");
    let tid = create(port, &token);
    let ev = drip_event(t.path(), &tid);
    assert_eq!(ev["kind"], "context.drip");
    assert_eq!(ev["status"], "failed");
    assert!(ev["error"].as_str().unwrap().contains("nope"));
}
