use std::io::{BufRead, BufReader, Write};
use std::process::{Child, Command, Stdio};
use std::thread;
use std::time::Duration;

fn free_port() -> u16 {
    std::net::TcpListener::bind("127.0.0.1:0")
        .unwrap()
        .local_addr()
        .unwrap()
        .port()
}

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
        }
        if line.contains("launch:") {
            break;
        }
        thread::sleep(Duration::from_millis(50));
    }
    // Keep draining stdout so a later daemon print cannot SIGPIPE the child.
    thread::spawn(move || {
        let mut line = String::new();
        while reader.read_line(&mut line).unwrap_or(0) > 0 {
            line.clear();
        }
    });
    (child, token)
}

#[test]
fn reject_missing_token() {
    let tmp = tempfile::tempdir().unwrap();
    let port = free_port();
    let (mut child, _token) = start_daemon(tmp.path(), port);
    // request without token
    let mut stream = std::net::TcpStream::connect(("127.0.0.1", port)).unwrap();
    stream
        .write_all(b"GET /api/threads HTTP/1.1\r\nHost: 127.0.0.1\r\nConnection: close\r\n\r\n")
        .unwrap();
    let mut resp = String::new();
    use std::io::Read;
    stream.read_to_string(&mut resp).unwrap();
    assert!(resp.contains("401"), "expected 401, got: {}", resp);
    let _ = child.kill();
    let _ = child.wait();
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
fn loopback_bind_only() {
    let tmp = tempfile::tempdir().unwrap();
    let port = free_port();
    let (mut child, token) = start_daemon(tmp.path(), port);
    // daemon should be reachable on loopback
    let mut stream = std::net::TcpStream::connect(("127.0.0.1", port)).unwrap();
    stream
        .write_all(format!("GET /api/health HTTP/1.1\r\nHost: 127.0.0.1\r\nX-Cockpit-Token: {}\r\nConnection: close\r\n\r\n", token.trim()).as_bytes())
        .unwrap();
    let mut resp = String::new();
    use std::io::Read;
    stream.read_to_string(&mut resp).unwrap();
    assert!(
        resp.contains("200"),
        "expected 200 on loopback, got: {}",
        resp
    );
    let _ = child.kill();
    let _ = child.wait();
}

#[test]
fn origin_and_csp_are_enforced() {
    let tmp = tempfile::tempdir().unwrap();
    let port = free_port();
    let (mut child, token) = start_daemon(tmp.path(), port);
    let mut stream = std::net::TcpStream::connect(("127.0.0.1", port)).unwrap();
    stream
        .write_all(
            format!(
                "GET /api/health HTTP/1.1\r\nHost: 127.0.0.1\r\nOrigin: https://evil.example\r\nX-Cockpit-Token: {}\r\nConnection: close\r\n\r\n",
                token.trim()
            )
            .as_bytes(),
        )
        .unwrap();
    let mut resp = String::new();
    use std::io::Read;
    stream.read_to_string(&mut resp).unwrap();
    assert!(
        resp.contains("403"),
        "expected bad origin 403, got: {}",
        resp
    );

    let mut stream = std::net::TcpStream::connect(("127.0.0.1", port)).unwrap();
    stream
        .write_all(
            format!(
                "GET /api/health HTTP/1.1\r\nHost: 127.0.0.1\r\nOrigin: http://127.0.0.1:{port}\r\nX-Cockpit-Token: {}\r\nConnection: close\r\n\r\n",
                token.trim()
            )
            .as_bytes(),
        )
        .unwrap();
    let mut resp = String::new();
    stream.read_to_string(&mut resp).unwrap();
    assert!(
        resp.contains("200"),
        "expected matching origin 200, got: {}",
        resp
    );
    assert!(
        resp.to_ascii_lowercase()
            .contains("content-security-policy:"),
        "expected CSP header, got: {}",
        resp
    );

    let mut stream = std::net::TcpStream::connect(("127.0.0.1", port)).unwrap();
    stream
        .write_all(
            format!(
                "GET /api/health HTTP/1.1\r\nHost: 127.0.0.1\r\nOrigin: http://127.0.0.1:9\r\nX-Cockpit-Token: {}\r\nConnection: close\r\n\r\n",
                token.trim()
            )
            .as_bytes(),
        )
        .unwrap();
    let mut resp = String::new();
    stream.read_to_string(&mut resp).unwrap();
    assert!(
        resp.contains("403"),
        "expected other loopback port origin 403, got: {}",
        resp
    );
    let _ = child.kill();
    let _ = child.wait();
}

fn http_json(port: u16, token: &str, method: &str, path: &str, body: Option<&str>) -> String {
    let mut stream = std::net::TcpStream::connect(format!("127.0.0.1:{}", port)).unwrap();
    let payload = body.unwrap_or("");
    let req = format!(
        "{method} {path} HTTP/1.1\r\nHost: 127.0.0.1\r\nX-Cockpit-Token: {token}\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{payload}",
        payload.len()
    );
    stream.write_all(req.as_bytes()).unwrap();
    let mut resp = String::new();
    use std::io::Read;
    stream.read_to_string(&mut resp).unwrap();
    resp
}

#[test]
fn institution_roles_and_merge_gate() {
    let tmp = tempfile::tempdir().unwrap();
    let port = free_port();
    let (mut child, token) = start_daemon(tmp.path(), port);
    let roles = http_json(port, token.trim(), "GET", "/api/roles", None);
    assert!(roles.contains("200"), "roles: {}", roles);
    assert!(roles.contains("reviewer"), "roles body: {}", roles);
    assert!(roles.contains("master"), "roles body: {}", roles);

    let live = http_json(port, token.trim(), "GET", "/api/live", None);
    assert!(live.contains("200"), "live: {}", live);
    assert!(live.contains("roster"), "live body: {}", live);

    let ready = http_json(
        port,
        token.trim(),
        "GET",
        "/api/threads/missing/merge-readiness",
        None,
    );
    assert!(
        ready.contains("404") || ready.contains("ok\":false"),
        "merge readiness: {}",
        ready
    );

    let merge = http_json(
        port,
        token.trim(),
        "POST",
        "/api/threads/missing/merge",
        Some("{\"confirm\":true,\"role\":\"master\"}"),
    );
    assert!(
        merge.contains("403") || merge.contains("ok\":false"),
        "merge should be blocked: {}",
        merge
    );
    let _ = child.kill();
    let _ = child.wait();
}
