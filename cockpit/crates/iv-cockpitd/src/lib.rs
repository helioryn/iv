use anyhow::Result;
use iv_cockpit_core::{Database, EventLog, Thread, WorktreeManager};
use rusqlite::params;
use serde::Deserialize;
use std::collections::HashMap;
use std::net::SocketAddr;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::net::{TcpListener, TcpStream};

#[derive(Clone)]
pub struct AppState {
    pub db: Arc<tokio::sync::Mutex<Database>>,
    pub token: String,
    pub port: u16,
    pub iv_home: PathBuf,
    pub ui_dir: Option<PathBuf>,
}

pub fn is_loopback_bind(host: &str) -> bool {
    let h = host.trim().trim_matches('[').trim_matches(']');
    if h.eq_ignore_ascii_case("localhost") {
        return true;
    }
    if let Ok(ip) = h.parse::<std::net::IpAddr>() {
        return ip.is_loopback();
    }
    false
}

pub fn generate_token() -> String {
    uuid::Uuid::new_v4().to_string()
}

fn parse_host_port(bind: &str) -> (String, u16) {
    // supports "127.0.0.1:8787" or "127.0.0.1"
    if let Some((h, p)) = bind.rsplit_once(':') {
        if let Ok(port) = p.parse::<u16>() {
            return (h.to_string(), port);
        }
    }
    (bind.to_string(), 8787)
}

pub async fn run_server(state: Arc<AppState>) -> Result<()> {
    let host = "127.0.0.1";
    let addr: SocketAddr = format!("{}:{}", host, state.port).parse().unwrap();
    let listener = TcpListener::bind(addr).await?;
    loop {
        let (stream, _) = listener.accept().await?;
        let st = state.clone();
        tokio::spawn(async move {
            let _ = handle_conn(stream, st).await;
        });
    }
}

async fn handle_conn(mut stream: TcpStream, state: Arc<AppState>) -> Result<()> {
    // read request headers
    let mut buf = Vec::new();
    let mut tmp = [0u8; 1024];
    // read until double CRLF
    loop {
        let n = stream.read(&mut tmp).await?;
        if n == 0 {
            break;
        }
        buf.extend_from_slice(&tmp[..n]);
        if buf.windows(4).any(|w| w == b"\r\n\r\n") || buf.windows(2).any(|w| w == b"\n\n") {
            break;
        }
        if buf.len() > 64 * 1024 {
            break;
        }
    }
    if buf.is_empty() {
        return Ok(());
    }
    let header_end = find_header_end(&buf).unwrap_or(buf.len());
    let head = String::from_utf8_lossy(&buf[..header_end]).to_string();
    let mut lines = head.lines();
    let request_line = lines.next().unwrap_or("").to_string();
    let mut parts = request_line.split_whitespace();
    let method = parts.next().unwrap_or("GET").to_string();
    let raw_path = parts.next().unwrap_or("/").to_string();
    let (path, query) = split_path_query(&raw_path);

    let mut headers: HashMap<String, String> = HashMap::new();
    for l in lines {
        if l.is_empty() {
            break;
        }
        if let Some((k, v)) = l.split_once(':') {
            headers.insert(k.trim().to_lowercase(), v.trim().to_string());
        }
    }
    // body
    let content_len: usize = headers
        .get("content-length")
        .and_then(|v| v.parse().ok())
        .unwrap_or(0);
    let mut body = Vec::new();
    // body may already be in buf after header_end
    // skip the blank line separator (2 or 4 bytes)
    let sep_len = if buf[header_end..].starts_with(b"\r\n\r\n") {
        4
    } else if buf[header_end..].starts_with(b"\n\n") || buf[header_end..].starts_with(b"\r\n") {
        2
    } else {
        0
    };
    let start = header_end + sep_len;
    if start < buf.len() {
        body.extend_from_slice(&buf[start..]);
    }
    while body.len() < content_len {
        let mut t = [0u8; 1024];
        let n = stream.read(&mut t).await?;
        if n == 0 {
            break;
        }
        body.extend_from_slice(&t[..n]);
    }
    let body_str = String::from_utf8_lossy(&body).to_string();

    // origin check
    if let Some(origin) = headers.get("origin") {
        let allowed = [
            format!("http://127.0.0.1:{}", state.port),
            format!("http://localhost:{}", state.port),
        ];
        if !allowed.iter().any(|a| a == origin) {
            send_response(
                &mut stream,
                403,
                "application/json",
                r#"{"ok":false,"error":"bad origin"}"#,
            )
            .await?;
            return Ok(());
        }
    }

    // token check for /api
    if path.starts_with("/api/") || path == "/api" {
        let token_ok = check_token(&headers, &query, &state.token);
        if !token_ok {
            send_response(
                &mut stream,
                401,
                "application/json",
                r#"{"ok":false,"error":"missing or invalid token"}"#,
            )
            .await?;
            return Ok(());
        }
    }

    // routing
    if path == "/api/health" {
        send_response(&mut stream, 200, "application/json", r#"{"ok":true}"#).await?;
        return Ok(());
    }

    if path == "/api/threads" {
        if method == "GET" {
            let project_filter = query_param(&query, "project");
            let json = {
                let db = state.db.lock().await;
                let threads = if let Some(p) = project_filter {
                    let pid = find_project_id(&db.conn, &p).ok();
                    Thread::list(&db.conn, pid.as_deref()).unwrap_or_default()
                } else {
                    Thread::list(&db.conn, None).unwrap_or_default()
                };
                serde_json::to_string(&threads_to_json(&threads)).unwrap_or_default()
            };
            send_response(&mut stream, 200, "application/json", &json).await?;
            return Ok(());
        }
        if method == "POST" {
            #[derive(Deserialize)]
            struct Req {
                project: String,
                title: String,
                base: Option<String>,
            }
            let req: Req = serde_json::from_str(&body_str).unwrap_or(Req {
                project: String::new(),
                title: String::new(),
                base: None,
            });
            // find project
            let (pid, ppath, dbranch) = {
                let db = state.db.lock().await;
                find_project_row(&db.conn, &req.project).unwrap()
            };
            let base_ref = req.base.clone().unwrap_or(dbranch.clone());
            let tid = uuid::Uuid::new_v4().to_string();
            let h = state.iv_home.clone();
            let dest = h.join("worktrees").join(&pid).join(&tid);
            let branch = format!("iv/{}-{}", tid, slug(&req.title));
            if let Err(e) = WorktreeManager::create(Path::new(&ppath), &dest, &branch, &base_ref) {
                send_response(
                    &mut stream,
                    500,
                    "application/json",
                    &format!(r#"{{"ok":false,"error":"{}"}}"#, e),
                )
                .await?;
                return Ok(());
            }
            {
                let db = state.db.lock().await;
                let now = chrono::Utc::now().to_rfc3339();
                let _ = db.conn.execute(
                    "INSERT INTO thread (id,project_id,title,status,worktree_path,branch,base_ref,permission_mode,created_at,updated_at) VALUES (?1,?2,?3,'active',?4,?5,?6,'supervised',?7,?7)",
                    params![tid, pid, req.title, dest.to_string_lossy().to_string(), branch, base_ref, now],
                );
            }
            let resp = serde_json::json!({"ok":true,"thread":{"id":tid,"title":req.title}});
            send_response(&mut stream, 200, "application/json", &resp.to_string()).await?;
            return Ok(());
        }
    }

    // events list
    if path.starts_with("/api/threads/") && path.ends_with("/events") {
        let tid = path
            .trim_start_matches("/api/threads/")
            .trim_end_matches("/events")
            .trim_matches('/');
        if method == "GET" {
            let json = {
                let db = state.db.lock().await;
                let log = EventLog { conn: &db.conn };
                let evs = log.list(tid).unwrap_or_default();
                serde_json::to_string(&events_to_json(&evs)).unwrap_or_default()
            };
            send_response(&mut stream, 200, "application/json", &json).await?;
            return Ok(());
        }
    }

    // SSE stream
    if path.starts_with("/api/threads/") && path.ends_with("/events/stream") {
        let tid = path
            .trim_start_matches("/api/threads/")
            .trim_end_matches("/events/stream")
            .trim_matches('/')
            .to_string();
        // send SSE headers
        let headers = "HTTP/1.1 200 OK\r\nContent-Type: text/event-stream\r\nCache-Control: no-cache\r\nConnection: keep-alive\r\nAccess-Control-Allow-Origin: *\r\n\r\n";
        stream.write_all(headers.as_bytes()).await?;
        // stream events, poll
        let mut last_seq: u64 = 0;
        loop {
            let evs = {
                let db = state.db.lock().await;
                let log = EventLog { conn: &db.conn };
                log.list(&tid).unwrap_or_default()
            };
            for ev in evs {
                if ev.seq > last_seq {
                    let data = serde_json::json!({"seq":ev.seq,"ts":ev.ts,"type":ev.event_type,"actor":ev.actor,"payload":ev.payload_json});
                    let msg = format!("data: {}\n\n", data);
                    if stream.write_all(msg.as_bytes()).await.is_err() {
                        return Ok(());
                    }
                    let _ = stream.flush().await;
                    last_seq = ev.seq;
                }
            }
            tokio::time::sleep(std::time::Duration::from_millis(500)).await;
        }
    }

    // session stop
    if path.starts_with("/api/sessions/") && path.ends_with("/stop") && method == "POST" {
        let sid = path
            .trim_start_matches("/api/sessions/")
            .trim_end_matches("/stop")
            .trim_matches('/')
            .to_string();
        {
            let db = state.db.lock().await;
            let _ = db.conn.execute(
                "UPDATE session SET status='stopped', ended_at=?1 WHERE id=?2",
                params![chrono::Utc::now().to_rfc3339(), sid],
            );
        }
        send_response(&mut stream, 200, "application/json", r#"{"ok":true}"#).await?;
        return Ok(());
    }

    // static files
    if let Some(ui) = &state.ui_dir {
        let rel = if path == "/" {
            "index.html"
        } else {
            path.trim_start_matches('/')
        };
        let file_path = ui.join(rel);
        if file_path.is_file() {
            let bytes = std::fs::read(&file_path).unwrap_or_default();
            let mime = mime_for(rel);
            if rel == "index.html" {
                let mut text = String::from_utf8_lossy(&bytes).to_string();
                let token_script = format!(
                    "<script>window.__IV_TOKEN__={};</script>",
                    serde_json::to_string(&state.token).unwrap_or_default()
                );
                if let Some(i) = text.find("</head>") {
                    text.insert_str(i, &token_script);
                } else {
                    text.push_str(&token_script);
                }
                send_response_bytes(
                    &mut stream,
                    200,
                    "text/html; charset=utf-8",
                    text.as_bytes(),
                )
                .await?;
            } else {
                send_response_bytes(&mut stream, 200, mime, &bytes).await?;
            }
            return Ok(());
        }
        // SPA fallback
        let index = ui.join("index.html");
        if index.is_file() {
            let mut text =
                String::from_utf8_lossy(&std::fs::read(&index).unwrap_or_default()).to_string();
            let token_script = format!(
                "<script>window.__IV_TOKEN__={};</script>",
                serde_json::to_string(&state.token).unwrap_or_default()
            );
            if let Some(i) = text.find("</head>") {
                text.insert_str(i, &token_script);
            }
            send_response_bytes(
                &mut stream,
                200,
                "text/html; charset=utf-8",
                text.as_bytes(),
            )
            .await?;
            return Ok(());
        }
    }

    send_response(
        &mut stream,
        404,
        "application/json",
        r#"{"ok":false,"error":"not found"}"#,
    )
    .await?;
    Ok(())
}

fn find_header_end(buf: &[u8]) -> Option<usize> {
    if let Some(i) = buf.windows(4).position(|w| w == b"\r\n\r\n") {
        return Some(i);
    }
    if let Some(i) = buf.windows(2).position(|w| w == b"\n\n") {
        return Some(i);
    }
    None
}

fn split_path_query(raw: &str) -> (String, String) {
    if let Some((p, q)) = raw.split_once('?') {
        (p.to_string(), q.to_string())
    } else {
        (raw.to_string(), String::new())
    }
}

fn query_param(query: &str, key: &str) -> Option<String> {
    for pair in query.split('&') {
        if let Some((k, v)) = pair.split_once('=') {
            if k == key {
                return Some(url_decode(v));
            }
        }
    }
    None
}

fn url_decode(s: &str) -> String {
    // minimal
    s.replace("%20", " ")
}

fn check_token(headers: &HashMap<String, String>, query: &str, expected: &str) -> bool {
    if let Some(auth) = headers.get("authorization") {
        if let Some(tok) = auth.strip_prefix("Bearer ") {
            if tok == expected {
                return true;
            }
        }
    }
    if let Some(t) = headers.get("x-cockpit-token") {
        if t == expected {
            return true;
        }
    }
    if let Some(t) = query_param(query, "token") {
        if t == expected {
            return true;
        }
    }
    false
}

fn find_project_id(conn: &rusqlite::Connection, key: &str) -> Result<String> {
    let mut stmt = conn.prepare("SELECT id FROM project WHERE id=?1 OR name=?1")?;
    let id: String = stmt.query_row([key], |r| r.get(0))?;
    Ok(id)
}

fn find_project_row(conn: &rusqlite::Connection, key: &str) -> Option<(String, String, String)> {
    conn.query_row(
        "SELECT id, path, default_branch FROM project WHERE id=?1 OR name=?1",
        [key],
        |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)),
    )
    .ok()
}

fn threads_to_json(threads: &[Thread]) -> serde_json::Value {
    let arr: Vec<_> = threads
        .iter()
        .map(|t| {
            serde_json::json!({
                "id": t.id,
                "project_id": t.project_id,
                "title": t.title,
                "status": t.status,
                "worktree_path": t.worktree_path,
                "branch": t.branch,
                "base_ref": t.base_ref,
                "permission_mode": t.permission_mode,
            })
        })
        .collect();
    serde_json::json!({"ok":true,"threads":arr})
}

fn events_to_json(events: &[iv_cockpit_core::Event]) -> serde_json::Value {
    let arr: Vec<_> = events
        .iter()
        .map(|e| {
            serde_json::json!({
                "id": e.id,
                "thread_id": e.thread_id,
                "session_id": e.session_id,
                "seq": e.seq,
                "ts": e.ts,
                "type": e.event_type,
                "actor": e.actor,
                "payload": e.payload_json,
            })
        })
        .collect();
    serde_json::json!({"ok":true,"events":arr})
}

fn slug(s: &str) -> String {
    s.chars()
        .map(|c| {
            if c.is_alphanumeric() {
                c.to_ascii_lowercase()
            } else {
                '-'
            }
        })
        .collect::<String>()
        .trim_matches('-')
        .to_string()
}

async fn send_response(
    stream: &mut TcpStream,
    status: u16,
    content_type: &str,
    body: &str,
) -> Result<()> {
    send_response_bytes(stream, status, content_type, body.as_bytes()).await
}

async fn send_response_bytes(
    stream: &mut TcpStream,
    status: u16,
    content_type: &str,
    body: &[u8],
) -> Result<()> {
    let status_text = match status {
        200 => "OK",
        201 => "Created",
        400 => "Bad Request",
        401 => "Unauthorized",
        403 => "Forbidden",
        404 => "Not Found",
        500 => "Internal Server Error",
        _ => "OK",
    };
    let header = format!(
        "HTTP/1.1 {} {}\r\nContent-Type: {}\r\nContent-Length: {}\r\nConnection: close\r\n\r\n",
        status,
        status_text,
        content_type,
        body.len()
    );
    stream.write_all(header.as_bytes()).await?;
    stream.write_all(body).await?;
    stream.flush().await?;
    Ok(())
}

fn mime_for(path: &str) -> &'static str {
    if path.ends_with(".js") {
        "application/javascript"
    } else if path.ends_with(".css") {
        "text/css"
    } else if path.ends_with(".html") {
        "text/html; charset=utf-8"
    } else if path.ends_with(".svg") {
        "image/svg+xml"
    } else if path.ends_with(".png") {
        "image/png"
    } else if path.ends_with(".json") || path.ends_with(".map") {
        "application/json"
    } else {
        "application/octet-stream"
    }
}

// keep parse_host_port used? suppress unused
#[allow(dead_code)]
pub fn _parse_host_port(bind: &str) -> (String, u16) {
    parse_host_port(bind)
}

#[cfg(test)]
mod tests {
    use super::is_loopback_bind;
    #[test]
    fn loopback_allowed() {
        assert!(is_loopback_bind("127.0.0.1"));
        assert!(is_loopback_bind("localhost"));
        assert!(is_loopback_bind("::1"));
    }
    #[test]
    fn non_loopback_rejected() {
        assert!(!is_loopback_bind("0.0.0.0"));
        assert!(!is_loopback_bind("192.168.1.2"));
        assert!(!is_loopback_bind("example.com"));
    }
}
