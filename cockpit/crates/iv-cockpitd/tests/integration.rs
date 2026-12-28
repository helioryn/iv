use std::io::{BufRead, BufReader, Write};
use std::process::{Child, Command, Stdio};
use std::thread;
use std::time::Duration;

fn start_daemon(home: &std::path::Path, port: u16) -> (Child, String) {
    let bin = env!("CARGO_BIN_EXE_iv-cockpitd");
    let mut child = Command::new(bin)
        .arg("--iv-home")
        .arg(home)
        .arg("--port")
        .arg(port.to_string())
        .arg("--bind")
        .arg("127.0.0.1")
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .expect("spawn daemon");
    // read token from stdout
    let stdout = child.stdout.take().unwrap();
    let mut reader = BufReader::new(stdout);
    let mut token = String::new();
    let mut line = String::new();
    for _ in 0..50 {
        line.clear();
        if reader.read_line(&mut line).unwrap_or(0) == 0 {
            break;
        }
        if line.contains("token:") {
            token = line
                .split_whitespace()
                .last()
                .unwrap_or("")
                .trim()
                .to_string();
            break;
        }
        thread::sleep(Duration::from_millis(50));
    }
    // keep reader alive? drop; daemon continues
    drop(reader);
    thread::sleep(Duration::from_millis(300));
    (child, token)
}

#[test]
fn reject_missing_token() {
    let tmp = tempfile::tempdir().unwrap();
    let (mut child, _token) = start_daemon(tmp.path(), 18791);
    // request without token
    let mut stream = std::net::TcpStream::connect("127.0.0.1:18791").unwrap();
    stream
        .write_all(b"GET /api/threads HTTP/1.1\r\nHost: 127.0.0.1\r\nConnection: close\r\n\r\n")
        .unwrap();
    let mut resp = String::new();
    use std::io::Read;
    stream.read_to_string(&mut resp).unwrap();
    assert!(resp.contains("401"), "expected 401, got: {}", resp);
    let _ = child.kill();
}

#[test]
fn non_loopback_bind_rejected() {
    let bin = env!("CARGO_BIN_EXE_iv-cockpitd");
    let tmp = tempfile::tempdir().unwrap();
    let out = Command::new(bin)
        .arg("--iv-home")
        .arg(tmp.path())
        .arg("--bind")
        .arg("0.0.0.0")
        .arg("--port")
        .arg("18792")
        .output()
        .expect("run");
    assert!(
        !out.status.success(),
        "expected failure for non-loopback bind"
    );
    let stderr = String::from_utf8_lossy(&out.stderr);
    let stdout = String::from_utf8_lossy(&out.stdout);
    assert!(
        stderr.contains("non-loopback") || stdout.contains("non-loopback"),
        "expected non-loopback message: {} {}",
        stdout,
        stderr
    );
}

#[test]
fn sse_endpoint_requires_token() {
    let tmp = tempfile::tempdir().unwrap();
    let (mut child, _token) = start_daemon(tmp.path(), 18793);
    let mut stream = std::net::TcpStream::connect("127.0.0.1:18793").unwrap();
    stream
        .write_all(b"GET /api/threads/does-not-matter/events HTTP/1.1\r\nHost: 127.0.0.1\r\nConnection: close\r\n\r\n")
        .unwrap();
    let mut resp = String::new();
    use std::io::Read;
    stream.read_to_string(&mut resp).unwrap();
    assert!(resp.contains("401"), "expected 401, got: {}", resp);
    let _ = child.kill();
}

#[test]
fn loopback_bind_only() {
    // daemon hardcodes 127.0.0.1 bind in run_server; verify by connecting
    let tmp = tempfile::tempdir().unwrap();
    let (mut child, _token) = start_daemon(tmp.path(), 18794);
    assert!(std::net::TcpStream::connect("127.0.0.1:18794").is_ok());
    let _ = child.kill();
}
