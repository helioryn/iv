use anyhow::Result;
use async_stream::stream;
use axum::{
    extract::{Path as AxumPath, Query, State},
    http::StatusCode,
    middleware,
    response::{
        sse::{Event, KeepAlive, Sse},
        IntoResponse, Response,
    },
    routing::{get, post},
    Json, Router,
};
use futures::Stream;
use iv_cockpit_core::{Database, EventLog, PolicyEngine, Thread, WorktreeManager};
use rusqlite::params;
use serde::Deserialize;
use serde_json::json;
use std::collections::HashMap;
use std::net::SocketAddr;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use tokio::net::TcpListener;
use tokio::sync::Mutex;

#[derive(Clone)]
pub struct AppState {
    pub db: Arc<Mutex<Database>>,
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

pub async fn run_server(state: Arc<AppState>) -> Result<()> {
    let app = build_router(state.clone());

    let host = "127.0.0.1";
    let addr: SocketAddr = format!("{}:{}", host, state.port).parse().unwrap();
    let listener = TcpListener::bind(addr).await?;
    axum::serve(listener, app).await?;
    Ok(())
}

pub fn build_router(state: Arc<AppState>) -> Router {
    let ui_dir = state.ui_dir.clone();

    let api = Router::new()
        .route("/api/health", get(api_health))
        .route(
            "/api/threads",
            get(api_threads_list).post(api_threads_create),
        )
        .route("/api/threads/{id}/events", get(api_thread_events_sse))
        .route(
            "/api/threads/{id}/worktree/status",
            get(api_worktree_status),
        )
        .route("/api/threads/{id}/worktree/diff", get(api_worktree_diff))
        .route("/api/threads/{id}/commit", post(api_commit))
        .route("/api/threads/{id}/push", post(api_push))
        .route("/api/threads/{id}/pr", post(api_pr))
        .route("/api/threads/{id}/mode", post(api_set_mode))
        .route("/api/gh/preflight", get(api_gh_preflight))
        .route("/api/sessions/{id}/stop", post(api_session_stop))
        .layer(middleware::from_fn_with_state(state.clone(), token_check))
        .with_state(state.clone());

    let mut router = api;

    // static files
    if let Some(ui) = ui_dir {
        let svc = tower_http::services::ServeDir::new(ui);
        router = router.fallback_service(svc);
    }

    router.layer(middleware::from_fn(origin_check))
}

async fn origin_check(req: axum::extract::Request, next: middleware::Next) -> Response {
    if let Some(origin) = req.headers().get("origin") {
        let origin = origin.to_str().unwrap_or("");
        // allow any loopback origin
        let allowed = origin.starts_with("http://127.0.0.1:")
            || origin.starts_with("http://localhost:")
            || origin == "http://127.0.0.1"
            || origin == "http://localhost";
        if !allowed {
            return (StatusCode::FORBIDDEN, "bad origin").into_response();
        }
    }
    next.run(req).await
}

async fn token_check(
    State(state): State<Arc<AppState>>,
    req: axum::extract::Request,
    next: middleware::Next,
) -> Response {
    let path = req.uri().path().to_string();
    if path.starts_with("/api") {
        let token_ok = check_token_request(&req, &state.token);
        if !token_ok {
            return (
                StatusCode::UNAUTHORIZED,
                Json(json!({"ok":false,"error":"missing or invalid token"})),
            )
                .into_response();
        }
    }
    next.run(req).await
}

fn check_token_request(req: &axum::extract::Request, expected: &str) -> bool {
    // headers
    if let Some(auth) = req.headers().get("authorization") {
        if let Ok(s) = auth.to_str() {
            if let Some(tok) = s.strip_prefix("Bearer ") {
                if tok == expected {
                    return true;
                }
            }
        }
    }
    if let Some(t) = req.headers().get("x-cockpit-token") {
        if let Ok(s) = t.to_str() {
            if s == expected {
                return true;
            }
        }
    }
    // query
    if let Some(q) = req.uri().query() {
        for pair in q.split('&') {
            if let Some((k, v)) = pair.split_once('=') {
                if k == "token" && url_decode(v) == expected {
                    return true;
                }
            }
        }
    }
    false
}

async fn api_health() -> Json<serde_json::Value> {
    Json(json!({"ok":true}))
}

async fn api_threads_list(
    State(state): State<Arc<AppState>>,
    Query(q): Query<HashMap<String, String>>,
) -> Json<serde_json::Value> {
    let project_filter = q.get("project").cloned();
    let db = state.db.lock().await;
    let threads = if let Some(p) = project_filter {
        let pid = find_project_id(&db.conn, &p).ok();
        Thread::list(&db.conn, pid.as_deref()).unwrap_or_default()
    } else {
        Thread::list(&db.conn, None).unwrap_or_default()
    };
    drop(db);
    let arr: Vec<_> = threads
        .iter()
        .map(|t| {
            json!({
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
    Json(json!({"ok":true,"threads":arr}))
}

#[derive(Deserialize)]
struct CreateThreadReq {
    project: String,
    title: String,
    base: Option<String>,
}

async fn api_threads_create(
    State(state): State<Arc<AppState>>,
    Json(req): Json<CreateThreadReq>,
) -> Response {
    let (pid, ppath, dbranch) = {
        let db = state.db.lock().await;
        match find_project_row(&db.conn, &req.project) {
            Some(r) => r,
            None => {
                return (
                    StatusCode::BAD_REQUEST,
                    Json(json!({"ok":false,"error":"project not found"})),
                )
                    .into_response()
            }
        }
    };
    let base_ref = req.base.clone().unwrap_or(dbranch.clone());
    let tid = uuid::Uuid::new_v4().to_string();
    let h = state.iv_home.clone();
    let dest = h.join("worktrees").join(&pid).join(&tid);
    let branch = format!("iv/{}-{}", tid, slug(&req.title));
    if let Err(e) = WorktreeManager::create(Path::new(&ppath), &dest, &branch, &base_ref) {
        return (
            StatusCode::INTERNAL_SERVER_ERROR,
            Json(json!({"ok":false,"error": e.to_string()})),
        )
            .into_response();
    }
    {
        let db = state.db.lock().await;
        let now = chrono::Utc::now().to_rfc3339();
        let _ = db.conn.execute(
            "INSERT INTO thread (id,project_id,title,status,worktree_path,branch,base_ref,permission_mode,created_at,updated_at) VALUES (?1,?2,?3,'active',?4,?5,?6,'supervised',?7,?7)",
            params![tid, pid, req.title, dest.to_string_lossy().to_string(), branch, base_ref, now],
        );
    }
    let resp = json!({"ok":true,"thread":{"id":tid,"title":req.title}});
    (StatusCode::OK, Json(resp)).into_response()
}

async fn api_thread_events_sse(
    State(state): State<Arc<AppState>>,
    AxumPath(id): AxumPath<String>,
) -> Sse<impl Stream<Item = Result<Event, std::convert::Infallible>>> {
    let state = state.clone();
    let stream = stream! {
        let mut last_seq: u64 = 0;
        loop {
            let evs = {
                let db = state.db.lock().await;
                let log = EventLog { conn: &db.conn };
                log.list(&id).unwrap_or_default()
            };
            for ev in evs {
                if ev.seq > last_seq {
                    let data = json!({"seq":ev.seq,"ts":ev.ts,"type":ev.event_type,"actor":ev.actor,"payload":ev.payload_json});
                    yield Ok(Event::default().data(data.to_string()));
                    last_seq = ev.seq;
                }
            }
            tokio::time::sleep(std::time::Duration::from_millis(500)).await;
        }
    };
    Sse::new(stream).keep_alive(KeepAlive::default())
}

async fn api_session_stop(
    State(state): State<Arc<AppState>>,
    AxumPath(id): AxumPath<String>,
) -> Json<serde_json::Value> {
    let db = state.db.lock().await;
    let _ = db.conn.execute(
        "UPDATE session SET status='stopped', ended_at=?1 WHERE id=?2",
        params![chrono::Utc::now().to_rfc3339(), id],
    );
    drop(db);
    Json(json!({"ok":true}))
}

#[derive(Deserialize)]
struct CommitReq {
    message: String,
    #[serde(default)]
    confirm: bool,
}

#[derive(Deserialize)]
struct PushReq {
    #[serde(default)]
    remote: Option<String>,
    #[serde(default)]
    branch: Option<String>,
    #[serde(default)]
    force: bool,
    #[serde(default)]
    confirm: bool,
}

#[derive(Deserialize)]
struct PrReq {
    title: String,
    #[serde(default)]
    body: String,
    #[serde(default)]
    confirm: bool,
}

#[derive(Deserialize)]
struct ModeReq {
    mode: String,
}

#[derive(Deserialize, Default)]
struct DiffQuery {
    #[serde(default)]
    staged: Option<String>,
    #[serde(default)]
    path: Option<String>,
}

fn load_thread_context(
    db: &rusqlite::Connection,
    tid: &str,
) -> Option<(String, String, String, String, String)> {
    // returns (project_id, worktree_path, branch, permission_mode, project_path)
    db.query_row(
        "SELECT t.project_id, t.worktree_path, t.branch, t.permission_mode, p.path FROM thread t JOIN project p ON p.id=t.project_id WHERE t.id=?1",
        [tid],
        |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?, r.get(4)?)),
    ).ok()
}

async fn api_worktree_status(
    State(state): State<Arc<AppState>>,
    AxumPath(id): AxumPath<String>,
) -> Response {
    let db = state.db.lock().await;
    let ctx = load_thread_context(&db.conn, &id);
    drop(db);
    let (_pid, wpath, _branch, _mode, _ppath) = match ctx {
        Some(c) => c,
        None => {
            return (
                StatusCode::NOT_FOUND,
                Json(json!({"ok":false,"error":"thread not found"})),
            )
                .into_response()
        }
    };
    let wt = PathBuf::from(wpath);
    match WorktreeManager::status(&wt) {
        Ok(st) => (StatusCode::OK, Json(json!({"ok":true,"status":st}))).into_response(),
        Err(e) => (
            StatusCode::INTERNAL_SERVER_ERROR,
            Json(json!({"ok":false,"error":e.to_string()})),
        )
            .into_response(),
    }
}

async fn api_worktree_diff(
    State(state): State<Arc<AppState>>,
    AxumPath(id): AxumPath<String>,
    Query(q): Query<DiffQuery>,
) -> Response {
    let db = state.db.lock().await;
    let ctx = load_thread_context(&db.conn, &id);
    drop(db);
    let (_pid, wpath, _branch, _mode, _ppath) = match ctx {
        Some(c) => c,
        None => {
            return (
                StatusCode::NOT_FOUND,
                Json(json!({"ok":false,"error":"thread not found"})),
            )
                .into_response()
        }
    };
    let staged = q.staged.as_deref() == Some("true") || q.staged.as_deref() == Some("1");
    let wt = PathBuf::from(wpath);
    match WorktreeManager::diff(&wt, staged, q.path.as_deref()) {
        Ok(d) => (StatusCode::OK, Json(json!({"ok":true,"diff":d}))).into_response(),
        Err(e) => (
            StatusCode::INTERNAL_SERVER_ERROR,
            Json(json!({"ok":false,"error":e.to_string()})),
        )
            .into_response(),
    }
}

async fn api_commit(
    State(state): State<Arc<AppState>>,
    AxumPath(id): AxumPath<String>,
    Json(req): Json<CommitReq>,
) -> Response {
    if !req.confirm {
        return (
            StatusCode::BAD_REQUEST,
            Json(json!({"ok":false,"error":"confirmation required"})),
        )
            .into_response();
    }
    // Load thread context + policy decision without holding locks across awaits.
    let (_pid, wpath, _mode, allowed, reason, decision_id) = {
        let db = state.db.lock().await;
        let ctx = load_thread_context(&db.conn, &id);
        let (pid, wpath, _branch, mode, _ppath) = match ctx {
            Some(c) => c,
            None => {
                return (
                    StatusCode::NOT_FOUND,
                    Json(json!({"ok":false,"error":"thread not found"})),
                )
                    .into_response()
            }
        };
        let pe = PolicyEngine { conn: &db.conn };
        let decision = pe
            .evaluate_with_mode(Some(&id), Some(&pid), "commit", "amber", &mode)
            .unwrap_or_else(|_| iv_cockpit_core::PolicyDecision {
                id: String::new(),
                allowed: false,
                reason: "policy error".into(),
                risk_tier: "amber".into(),
                mode: mode.clone(),
            });
        let _ = pe.record_audit(
            Some(&id),
            Some(&pid),
            "user",
            "commit",
            if decision.allowed {
                "allowed"
            } else {
                "denied"
            },
            None,
        );
        let allowed = decision.allowed;
        let reason = decision.reason.clone();
        let decision_id = decision.id.clone();
        (pid, wpath, mode, allowed, reason, decision_id)
    };
    if !allowed {
        return (
            StatusCode::FORBIDDEN,
            Json(json!({"ok":false,"error":reason,"policy_decision_id":decision_id})),
        )
            .into_response();
    }
    let wt = PathBuf::from(wpath);
    match WorktreeManager::commit(&wt, &req.message) {
        Ok(sha) => {
            let db = state.db.lock().await;
            let _ = db.conn.execute(
                "INSERT INTO event (id,thread_id,session_id,seq,ts,event_type,actor,payload_json) VALUES (?1,?2,NULL,(SELECT COALESCE(MAX(seq),0)+1 FROM event WHERE thread_id=?2),?3,'commit','user',?4)",
                rusqlite::params![uuid::Uuid::new_v4().to_string(), id, chrono::Utc::now().to_rfc3339(), json!({"sha":sha,"message":req.message}).to_string()],
            );
            (StatusCode::OK, Json(json!({"ok":true,"commit_sha":sha}))).into_response()
        }
        Err(e) => (
            StatusCode::INTERNAL_SERVER_ERROR,
            Json(json!({"ok":false,"error":e.to_string()})),
        )
            .into_response(),
    }
}

async fn api_push(
    State(state): State<Arc<AppState>>,
    AxumPath(id): AxumPath<String>,
    Json(req): Json<PushReq>,
) -> Response {
    if !req.confirm {
        return (
            StatusCode::BAD_REQUEST,
            Json(json!({"ok":false,"error":"confirmation required"})),
        )
            .into_response();
    }
    if req.force {
        let db = state.db.lock().await;
        let ctx = load_thread_context(&db.conn, &id);
        if let Some((pid, _, _, _, _)) = ctx {
            let pe = PolicyEngine { conn: &db.conn };
            let _ = pe.evaluate_with_mode(Some(&id), Some(&pid), "force_push", "red", "supervised");
            let _ = pe.record_audit(
                Some(&id),
                Some(&pid),
                "user",
                "push",
                "denied",
                Some("force push blocked"),
            );
        }
        return (
            StatusCode::FORBIDDEN,
            Json(json!({"ok":false,"error":"force push is blocked"})),
        )
            .into_response();
    }
    let (_pid, wpath, _mode, allowed, reason, decision_id) = {
        let db = state.db.lock().await;
        let ctx = load_thread_context(&db.conn, &id);
        let (pid, wpath, _branch, mode, _ppath) = match ctx {
            Some(c) => c,
            None => {
                return (
                    StatusCode::NOT_FOUND,
                    Json(json!({"ok":false,"error":"thread not found"})),
                )
                    .into_response()
            }
        };
        let pe = PolicyEngine { conn: &db.conn };
        let decision = pe
            .evaluate_with_mode(Some(&id), Some(&pid), "push", "amber", &mode)
            .unwrap_or_else(|_| iv_cockpit_core::PolicyDecision {
                id: String::new(),
                allowed: false,
                reason: "policy error".into(),
                risk_tier: "amber".into(),
                mode: mode.clone(),
            });
        let _ = pe.record_audit(
            Some(&id),
            Some(&pid),
            "user",
            "push",
            if decision.allowed {
                "allowed"
            } else {
                "denied"
            },
            None,
        );
        let allowed = decision.allowed;
        let reason = decision.reason.clone();
        let decision_id = decision.id.clone();
        (pid, wpath, mode, allowed, reason, decision_id)
    };
    if !allowed {
        return (
            StatusCode::FORBIDDEN,
            Json(json!({"ok":false,"error":reason,"policy_decision_id":decision_id})),
        )
            .into_response();
    }
    let wt = PathBuf::from(wpath);
    match WorktreeManager::push(&wt, req.remote.as_deref(), req.branch.as_deref(), false) {
        Ok(()) => {
            let db = state.db.lock().await;
            let _ = db.conn.execute(
                "INSERT INTO event (id,thread_id,session_id,seq,ts,event_type,actor,payload_json) VALUES (?1,?2,NULL,(SELECT COALESCE(MAX(seq),0)+1 FROM event WHERE thread_id=?2),?3,'push','user',?4)",
                rusqlite::params![uuid::Uuid::new_v4().to_string(), id, chrono::Utc::now().to_rfc3339(), json!({"remote":req.remote,"branch":req.branch}).to_string()],
            );
            (StatusCode::OK, Json(json!({"ok":true}))).into_response()
        }
        Err(e) => (
            StatusCode::INTERNAL_SERVER_ERROR,
            Json(json!({"ok":false,"error":e.to_string()})),
        )
            .into_response(),
    }
}

async fn api_pr(
    State(state): State<Arc<AppState>>,
    AxumPath(id): AxumPath<String>,
    Json(req): Json<PrReq>,
) -> Response {
    if !req.confirm {
        return (
            StatusCode::BAD_REQUEST,
            Json(json!({"ok":false,"error":"confirmation required"})),
        )
            .into_response();
    }
    // gh preflight first
    let pf = WorktreeManager::gh_preflight();
    if !pf.available || !pf.authenticated {
        let db = state.db.lock().await;
        let ctx = load_thread_context(&db.conn, &id);
        if let Some((pid, _, _, _, _)) = ctx {
            let pe = PolicyEngine { conn: &db.conn };
            let _ = pe.record_audit(
                Some(&id),
                Some(&pid),
                "user",
                "pr",
                "denied",
                pf.error.as_deref(),
            );
        }
        let err = pf
            .error
            .clone()
            .unwrap_or_else(|| "gh preflight failed".to_string());
        return (
            StatusCode::PRECONDITION_FAILED,
            Json(json!({"ok":false,"error":err,"preflight":pf})),
        )
            .into_response();
    }
    let (_pid, wpath, _mode, allowed, reason, decision_id) = {
        let db = state.db.lock().await;
        let ctx = load_thread_context(&db.conn, &id);
        let (pid, wpath, _branch, mode, _ppath) = match ctx {
            Some(c) => c,
            None => {
                return (
                    StatusCode::NOT_FOUND,
                    Json(json!({"ok":false,"error":"thread not found"})),
                )
                    .into_response()
            }
        };
        let pe = PolicyEngine { conn: &db.conn };
        let decision = pe
            .evaluate_with_mode(Some(&id), Some(&pid), "pr", "amber", &mode)
            .unwrap_or_else(|_| iv_cockpit_core::PolicyDecision {
                id: String::new(),
                allowed: false,
                reason: "policy error".into(),
                risk_tier: "amber".into(),
                mode: mode.clone(),
            });
        let _ = pe.record_audit(
            Some(&id),
            Some(&pid),
            "user",
            "pr",
            if decision.allowed {
                "allowed"
            } else {
                "denied"
            },
            None,
        );
        let allowed = decision.allowed;
        let reason = decision.reason.clone();
        let decision_id = decision.id.clone();
        (pid, wpath, mode, allowed, reason, decision_id)
    };
    if !allowed {
        return (
            StatusCode::FORBIDDEN,
            Json(json!({"ok":false,"error":reason,"policy_decision_id":decision_id})),
        )
            .into_response();
    }
    let wt = PathBuf::from(wpath);
    match WorktreeManager::create_pr(&wt, &req.title, &req.body) {
        Ok(url) => {
            let db = state.db.lock().await;
            let _ = db.conn.execute(
                "INSERT INTO event (id,thread_id,session_id,seq,ts,event_type,actor,payload_json) VALUES (?1,?2,NULL,(SELECT COALESCE(MAX(seq),0)+1 FROM event WHERE thread_id=?2),?3,'pr','user',?4)",
                rusqlite::params![uuid::Uuid::new_v4().to_string(), id, chrono::Utc::now().to_rfc3339(), json!({"url":url,"title":req.title}).to_string()],
            );
            (StatusCode::OK, Json(json!({"ok":true,"pr_url":url}))).into_response()
        }
        Err(e) => (
            StatusCode::INTERNAL_SERVER_ERROR,
            Json(json!({"ok":false,"error":e.to_string()})),
        )
            .into_response(),
    }
}

async fn api_set_mode(
    State(state): State<Arc<AppState>>,
    AxumPath(id): AxumPath<String>,
    Json(req): Json<ModeReq>,
) -> Response {
    // validate mode
    let norm = iv_cockpit_core::policy::normalize_mode_pub(&req.mode);
    // Actually call normalize via PolicyEngine? We'll just validate by from_str on PermissionMode.
    let valid = matches!(
        norm.as_str(),
        "supervised" | "auto_edit" | "plan_only" | "full_access"
    );
    if !valid {
        return (
            StatusCode::BAD_REQUEST,
            Json(json!({"ok":false,"error":"invalid mode"})),
        )
            .into_response();
    }
    let db = state.db.lock().await;
    match Thread::set_permission_mode(&db.conn, &id, &norm) {
        Ok(()) => {
            let _ = db.conn.execute(
                "INSERT INTO event (id,thread_id,session_id,seq,ts,event_type,actor,payload_json) VALUES (?1,?2,NULL,(SELECT COALESCE(MAX(seq),0)+1 FROM event WHERE thread_id=?2),?3,'system','user',?4)",
                rusqlite::params![uuid::Uuid::new_v4().to_string(), id, chrono::Utc::now().to_rfc3339(), json!({"mode":norm}).to_string()],
            );
            (StatusCode::OK, Json(json!({"ok":true,"mode":norm}))).into_response()
        }
        Err(e) => (
            StatusCode::INTERNAL_SERVER_ERROR,
            Json(json!({"ok":false,"error":e.to_string()})),
        )
            .into_response(),
    }
}

async fn api_gh_preflight(State(_state): State<Arc<AppState>>) -> Json<serde_json::Value> {
    let pf = WorktreeManager::gh_preflight();
    Json(json!({"ok": pf.available && pf.authenticated, "preflight": pf}))
}

// helpers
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

fn url_decode(s: &str) -> String {
    s.replace("%20", " ")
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
