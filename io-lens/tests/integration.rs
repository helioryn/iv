use std::io::{BufRead, BufReader};
use std::process::{Command, Stdio};
use std::sync::mpsc;
use std::time::Duration;
use tempfile::TempDir;

#[test]
fn watch_detects_create() {
    let dir = TempDir::new().unwrap();
    let bin = env!("CARGO_BIN_EXE_iv-io-lens");
    let mut child = Command::new(bin)
        .args(["watch", dir.path().to_str().unwrap(), "--json"])
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .spawn()
        .unwrap();

    std::thread::sleep(Duration::from_millis(500));
    std::fs::write(dir.path().join("hello.txt"), "hi").unwrap();

    let stdout = child.stdout.take().unwrap();
    let (tx, rx) = mpsc::channel();
    std::thread::spawn(move || {
        let mut reader = BufReader::new(stdout);
        let mut line = String::new();
        if reader.read_line(&mut line).is_ok() {
            let _ = tx.send(line);
        }
    });

    let out = rx.recv_timeout(Duration::from_secs(5)).expect("timeout waiting for event");
    assert!(out.contains("created"), "expected created event, got: {}", out);
    assert!(out.contains("hello.txt"));

    #[cfg(unix)]
    unsafe {
        libc::kill(child.id() as i32, libc::SIGINT);
    }
    let _ = child.wait();
}

#[test]
fn net_runs() {
    let bin = env!("CARGO_BIN_EXE_iv-io-lens");
    let out = std::process::Command::new(bin)
        .args(["net", "--json"])
        .output()
        .unwrap();
    assert!(out.status.success(), "net failed: {:?}", String::from_utf8_lossy(&out.stderr));
    // JSON lines if any should parse; empty allowed
    let stdout = String::from_utf8_lossy(&out.stdout);
    for line in stdout.lines() {
        let v: serde_json::Value = serde_json::from_str(line).expect("invalid json line");
        assert!(v.get("protocol").is_some());
    }
}

#[test]
fn net_text_runs() {
    let bin = env!("CARGO_BIN_EXE_iv-io-lens");
    let out = std::process::Command::new(bin)
        .args(["net"])
        .output()
        .unwrap();
    assert!(out.status.success());
    let stdout = String::from_utf8_lossy(&out.stdout);
    assert!(stdout.contains("PROTO"));
}

#[test]
fn proc_runs() {
    let bin = env!("CARGO_BIN_EXE_iv-io-lens");
    let out = std::process::Command::new(bin)
        .args(["proc", "--json"])
        .output()
        .unwrap();
    assert!(out.status.success(), "proc failed: {:?}", String::from_utf8_lossy(&out.stderr));
    let stdout = String::from_utf8_lossy(&out.stdout);
    assert!(!stdout.trim().is_empty(), "expected at least one process");
    for line in stdout.lines() {
        let v: serde_json::Value = serde_json::from_str(line).expect("invalid json line");
        assert!(v.get("pid").is_some());
    }
}

#[test]
fn proc_filter_pid() {
    let bin = env!("CARGO_BIN_EXE_iv-io-lens");
    let pid = std::process::id();
    let out = std::process::Command::new(bin)
        .args(["proc", "--pid", &pid.to_string(), "--json"])
        .output()
        .unwrap();
    assert!(out.status.success());
    let stdout = String::from_utf8_lossy(&out.stdout);
    assert!(stdout.contains(&pid.to_string()));
}
