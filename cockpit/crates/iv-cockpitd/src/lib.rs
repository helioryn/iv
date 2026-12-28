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
use iv_cockpit_core::drip::{record as record_drip, ThreadDrip};
use iv_cockpit_core::policy::{is_canonical_mode, normalize_mode_pub, HARD_BLOCKS};
use iv_cockpit_core::{Database, EventLog, PolicyDecision, PolicyEngine, Thread, WorktreeManager};
use rusqlite::params;
use serde::Deserialize;
use serde_json::json;
use std::collections::HashMap;
use std::net::SocketAddr;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use tokio::net::TcpListener;
use tokio::sync::Mutex;

mod launch;
mod sessions;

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
    let codes = launch::LaunchCodes::default();
    let sessions = sessions::Sessions::default_adapter();
    let app = router_with(state.clone(), codes.clone(), sessions.clone());

    let host = "127.0.0.1";
    let addr: SocketAddr = format!("{}:{}", host, state.port).parse().unwrap();
    let listener = TcpListener::bind(addr).await?;
    {
        let db = state.db.lock().await;
        iv_cockpit_core::session::end_stale_sessions(&db.conn)?;
    }
    iv_adapter::process::install_signal_handlers();
    #[cfg(unix)]
    {
        use tokio::signal::unix::{signal, SignalKind};
        let mut usr1 = signal(SignalKind::user_defined1())?;
        let codes = codes.clone();
        let port = state.port;
        tokio::spawn(async move {
            while usr1.recv().await.is_some() {
                codes.print(port);
            }
        });
    }
    codes.print(state.port);
    let shutdown = async move {
        while iv_adapter::process::shutdown_signal().is_none() {
            tokio::time::sleep(std::time::Duration::from_millis(50)).await;
        }
        // Running sessions see the signal and stop their harness groups.
        for _ in 0..200 {
            if sessions.active() == 0 {
                break;
            }
            tokio::time::sleep(std::time::Duration::from_millis(50)).await;
        }
    };
    tokio::select! {
        res = axum::serve(listener, app) => res?,
        () = shutdown => {}
    }
    Ok(())
}

pub fn build_router(state: Arc<AppState>) -> Router {
    router_with(
        state,
        launch::LaunchCodes::default(),
        sessions::Sessions::default_adapter(),
    )
}

fn router_with(
    state: Arc<AppState>,
    codes: launch::LaunchCodes,
    sessions: sessions::Sessions,
) -> Router {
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
        .route("/api/sessions/{id}/stop", post(sessions::stop))
        .route(
            "/api/threads/{id}/sessions",
            get(sessions::current).post(sessions::start),
        )
        .layer(axum::Extension(sessions))
        .layer(middleware::from_fn_with_state(state.clone(), token_check))
        .route(
            "/api/launch",
            post(launch::exchange).layer(axum::Extension(codes)),
        )
        .with_state(state.clone());

    let mut router = api;

    // static files
    if let Some(ui) = ui_dir {
        let svc = tower_http::services::ServeDir::new(ui);
        router = router.fallback_service(svc);
    }

    router
        .layer(middleware::from_fn_with_state(state, origin_check))
        .layer(middleware::from_fn(security_headers))
}

async fn security_headers(req: axum::extract::Request, next: middleware::Next) -> Response {
    use axum::http::{header, HeaderValue};
    let mut res = next.run(req).await;
    let h = res.headers_mut();
    h.insert(
        header::CONTENT_SECURITY_POLICY,
        HeaderValue::from_static(
            "default-src 'self'; connect-src 'self'; img-src 'self' data:; style-src 'self' 'unsafe-inline'; script-src 'self'; object-src 'none'; base-uri 'self'; form-action 'self'; frame-ancestors 'none'",
        ),
    );
    h.insert(header::X_FRAME_OPTIONS, HeaderValue::from_static("DENY"));
    h.insert(
        header::X_CONTENT_TYPE_OPTIONS,
        HeaderValue::from_static("nosniff"),
    );
    h.insert(
        header::REFERRER_POLICY,
        HeaderValue::from_static("no-referrer"),
    );
    res
}

async fn origin_check(
    State(state): State<Arc<AppState>>,
    req: axum::extract::Request,
    next: middleware::Next,
) -> Response {
    if let Some(origin) = req.headers().get("origin") {
        let origin = origin.to_str().unwrap_or("");
        let port = state.port;
        let allowed = origin == format!("http://127.0.0.1:{port}")
            || origin == format!("http://localhost:{port}");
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
    let drip = {
        let db = state.db.lock().await;
        let now = chrono::Utc::now().to_rfc3339();
        let _ = db.conn.execute(
            "INSERT INTO thread (id,project_id,title,status,worktree_path,branch,base_ref,permission_mode,created_at,updated_at) VALUES (?1,?2,?3,'active',?4,?5,?6,'supervised',?7,?7)",
            params![tid, pid, req.title, dest.to_string_lossy().to_string(), branch, base_ref, now],
        );
        ThreadDrip::new(&db.conn, &pid, &dest, &req.title)
    };
    match drip {
        Ok(drip) => {
            let job = drip.clone();
            let result = tokio::task::spawn_blocking(move || job.run())
                .await
                .unwrap_or_else(|_| Err(anyhow::anyhow!("iv drip task failed")));
            let db = state.db.lock().await;
            if let Err(e) = record_drip(&db.conn, &tid, &drip, result) {
                eprintln!(
                    "iv context drip event not recorded: {}",
                    drip.safe_error(&e)
                );
            }
        }
        Err(e) => eprintln!("iv context drip skipped: {e}"),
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
                    let data = json!({"seq":ev.seq,"ts":ev.ts,"type":ev.event_type,"actor":ev.actor,"payload":ev.payload_json,"session_id":ev.session_id});
                    yield Ok(Event::default().data(data.to_string()));
                    last_seq = ev.seq;
                }
            }
            tokio::time::sleep(std::time::Duration::from_millis(500)).await;
        }
    };
    Sse::new(stream).keep_alive(KeepAlive::default())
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
    #[serde(default)]
    confirm: bool,
}

#[derive(Deserialize, Default)]
struct DiffQuery {
    #[serde(default)]
    staged: Option<String>,
    #[serde(default)]
    untracked: Option<String>,
    #[serde(default)]
    path: Option<String>,
}

struct ThreadContext {
    project_id: String,
    worktree_path: String,
    permission_mode: String,
    default_branch: String,
}

fn load_thread_context(db: &rusqlite::Connection, tid: &str) -> Option<ThreadContext> {
    db.query_row(
        "SELECT t.project_id, t.worktree_path, t.permission_mode, p.default_branch FROM thread t JOIN project p ON p.id=t.project_id WHERE t.id=?1",
        [tid],
        |r| {
            Ok(ThreadContext {
                project_id: r.get(0)?,
                worktree_path: r.get(1)?,
                permission_mode: r.get(2)?,
                default_branch: r.get(3)?,
            })
        },
    )
    .ok()
}

fn deny_hard_block(
    conn: &rusqlite::Connection,
    thread_id: &str,
    project_id: &str,
    action: &str,
    mode: &str,
) -> PolicyDecision {
    let pe = PolicyEngine { conn };
    pe.evaluate_with_mode(Some(thread_id), Some(project_id), action, "red", mode)
        .unwrap_or(PolicyDecision {
            id: String::new(),
            allowed: false,
            reason: format!("hard block: {}", action),
            risk_tier: "red".into(),
            mode: mode.to_string(),
        })
}

fn authorize_confirmed_action(
    conn: &rusqlite::Connection,
    thread_id: &str,
    project_id: &str,
    action: &str,
    mode: &str,
) -> Result<(bool, String, String), String> {
    let pe = PolicyEngine { conn };
    let decision = pe
        .evaluate_with_mode(Some(thread_id), Some(project_id), action, "amber", mode)
        .map_err(|e| e.to_string())?;
    if HARD_BLOCKS.contains(&action) {
        let _ = pe.record_audit(
            Some(thread_id),
            Some(project_id),
            "user",
            action,
            "denied",
            Some(&decision.reason),
        );
        return Ok((false, decision.reason, decision.id));
    }
    if decision.allowed {
        let _ = pe.record_audit(
            Some(thread_id),
            Some(project_id),
            "user",
            action,
            "allowed",
            None,
        );
        return Ok((true, decision.reason, decision.id));
    }
    // Amber git actions ask; explicit confirmation is the approval.
    match pe.record_approval(
        Some(&decision.id),
        Some(thread_id),
        Some(project_id),
        "user",
        action,
        "amber",
        "user",
        Some("explicit confirmation"),
    ) {
        Ok(_) => {
            let _ = pe.record_audit(
                Some(thread_id),
                Some(project_id),
                "user",
                action,
                "approved",
                Some("explicit confirmation"),
            );
            let log = EventLog { conn };
            let _ = log.append_json(
                thread_id,
                "approval",
                "user",
                json!({"action": action, "decision_id": decision.id}),
            );
            Ok((
                true,
                "approved by explicit confirmation".into(),
                decision.id,
            ))
        }
        Err(e) => Ok((false, e.to_string(), decision.id)),
    }
}

async fn api_worktree_status(
    State(state): State<Arc<AppState>>,
    AxumPath(id): AxumPath<String>,
) -> Response {
    let db = state.db.lock().await;
    let ctx = load_thread_context(&db.conn, &id);
    drop(db);
    let ctx = match ctx {
        Some(c) => c,
        None => {
            return (
                StatusCode::NOT_FOUND,
                Json(json!({"ok":false,"error":"thread not found"})),
            )
                .into_response()
        }
    };
    let wt = PathBuf::from(ctx.worktree_path);
    match WorktreeManager::status(&wt) {
        Ok(mut st) => {
            if !ctx.default_branch.is_empty() {
                st.default_branch = ctx.default_branch.clone();
                st.on_default_branch = st.branch == ctx.default_branch;
            }
            (StatusCode::OK, Json(json!({"ok":true,"status":st}))).into_response()
        }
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
    let ctx = match ctx {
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
    let untracked = q.untracked.as_deref() == Some("true") || q.untracked.as_deref() == Some("1");
    let wt = PathBuf::from(ctx.worktree_path);
    let diff_res = if untracked {
        WorktreeManager::diff_untracked(&wt, q.path.as_deref())
    } else {
        WorktreeManager::diff(&wt, staged, q.path.as_deref())
    };
    match diff_res {
        Ok(d) => (StatusCode::OK, Json(json!({"ok":true,"diff":d}))).into_response(),
        Err(e) => (
            StatusCode::INTERNAL_SERVER_ERROR,
            Json(json!({"ok":false,"error":e.to_string()})),
        )
            .into_response(),
    }
}

/// Hold the thread's worktree for a git action, refusing while a session runs there.
fn hold_worktree(
    conn: &rusqlite::Connection,
    id: &str,
    ctx: &ThreadContext,
    action: &str,
) -> Result<Option<iv_cockpit_core::worktree::WorktreeLock>, Box<Response>> {
    let held = iv_cockpit_core::session::end_stale_sessions(conn)
        .and_then(|_| iv_cockpit_core::session::running_on(conn, id))
        .and_then(|running| match running {
            Some(_) => Err(anyhow::anyhow!("a session is running on this thread")),
            None => iv_cockpit_core::worktree::WorktreeLock::acquire(Path::new(&ctx.worktree_path)),
        });
    held.map_err(|e| {
        let msg = iv_adapter::redact_text(&e.to_string());
        let _ = PolicyEngine { conn }.record_audit(
            Some(id),
            Some(&ctx.project_id),
            "user",
            action,
            "denied",
            Some(&msg),
        );
        Box::new((StatusCode::CONFLICT, Json(json!({"ok":false,"error":msg}))).into_response())
    })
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
    let _hold;
    let (wpath, default_branch, allowed, reason, decision_id) = {
        let db = state.db.lock().await;
        let ctx = match load_thread_context(&db.conn, &id) {
            Some(c) => c,
            None => {
                return (
                    StatusCode::NOT_FOUND,
                    Json(json!({"ok":false,"error":"thread not found"})),
                )
                    .into_response()
            }
        };
        _hold = match hold_worktree(&db.conn, &id, &ctx, "commit") {
            Ok(h) => h,
            Err(res) => return *res,
        };
        let wt = PathBuf::from(&ctx.worktree_path);
        if let Ok(branch) = WorktreeManager::current_branch(&wt) {
            if branch == ctx.default_branch {
                let d = deny_hard_block(
                    &db.conn,
                    &id,
                    &ctx.project_id,
                    "commit_default_branch",
                    &ctx.permission_mode,
                );
                return (
                    StatusCode::FORBIDDEN,
                    Json(json!({"ok":false,"error":d.reason,"policy_decision_id":d.id})),
                )
                    .into_response();
            }
        }
        match authorize_confirmed_action(
            &db.conn,
            &id,
            &ctx.project_id,
            "commit",
            &ctx.permission_mode,
        ) {
            Ok((allowed, reason, decision_id)) => (
                ctx.worktree_path,
                ctx.default_branch,
                allowed,
                reason,
                decision_id,
            ),
            Err(e) => {
                return (
                    StatusCode::INTERNAL_SERVER_ERROR,
                    Json(json!({"ok":false,"error":e})),
                )
                    .into_response()
            }
        }
    };
    if !allowed {
        return (
            StatusCode::FORBIDDEN,
            Json(json!({"ok":false,"error":reason,"policy_decision_id":decision_id})),
        )
            .into_response();
    }
    let wt = PathBuf::from(wpath);
    match WorktreeManager::commit_on(&wt, &req.message, Some(&default_branch)) {
        Ok(sha) => {
            let db = state.db.lock().await;
            let log = EventLog { conn: &db.conn };
            let _ = log.append_json(
                &id,
                "commit",
                "user",
                json!({"sha":sha,"message":req.message}),
            );
            (StatusCode::OK, Json(json!({"ok":true,"commit_sha":sha}))).into_response()
        }
        Err(e) => {
            let msg = iv_adapter::redact_text(&e.to_string());
            let status =
                if msg.contains("default branch") || msg.contains("secret") || msg.contains(".iv/")
                {
                    StatusCode::FORBIDDEN
                } else {
                    StatusCode::INTERNAL_SERVER_ERROR
                };
            (status, Json(json!({"ok":false,"error":msg}))).into_response()
        }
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
        if let Some(ctx) = ctx {
            let pe = PolicyEngine { conn: &db.conn };
            let _ = pe.evaluate_with_mode(
                Some(&id),
                Some(&ctx.project_id),
                "force_push",
                "red",
                "supervised",
            );
            let _ = pe.record_audit(
                Some(&id),
                Some(&ctx.project_id),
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
    let _hold;
    let (wpath, default_branch, allowed, reason, decision_id) = {
        let db = state.db.lock().await;
        let ctx = match load_thread_context(&db.conn, &id) {
            Some(c) => c,
            None => {
                return (
                    StatusCode::NOT_FOUND,
                    Json(json!({"ok":false,"error":"thread not found"})),
                )
                    .into_response()
            }
        };
        _hold = match hold_worktree(&db.conn, &id, &ctx, "push") {
            Ok(h) => h,
            Err(res) => return *res,
        };
        match authorize_confirmed_action(
            &db.conn,
            &id,
            &ctx.project_id,
            "push",
            &ctx.permission_mode,
        ) {
            Ok((allowed, reason, decision_id)) => (
                ctx.worktree_path,
                ctx.default_branch,
                allowed,
                reason,
                decision_id,
            ),
            Err(e) => {
                return (
                    StatusCode::INTERNAL_SERVER_ERROR,
                    Json(json!({"ok":false,"error":e})),
                )
                    .into_response()
            }
        }
    };
    if !allowed {
        return (
            StatusCode::FORBIDDEN,
            Json(json!({"ok":false,"error":reason,"policy_decision_id":decision_id})),
        )
            .into_response();
    }
    let wt = PathBuf::from(wpath);
    match WorktreeManager::push_on(
        &wt,
        req.remote.as_deref(),
        req.branch.as_deref(),
        false,
        Some(&default_branch),
    ) {
        Ok(()) => {
            let db = state.db.lock().await;
            let log = EventLog { conn: &db.conn };
            let _ = log.append_json(
                &id,
                "push",
                "user",
                json!({"remote":req.remote,"branch":req.branch}),
            );
            (StatusCode::OK, Json(json!({"ok":true}))).into_response()
        }
        Err(e) => {
            let msg = iv_adapter::redact_text(&e.to_string());
            let status = if msg.contains("force")
                || msg.contains("default branch")
                || msg.contains(".iv/")
            {
                StatusCode::FORBIDDEN
            } else {
                StatusCode::INTERNAL_SERVER_ERROR
            };
            (status, Json(json!({"ok":false,"error":msg}))).into_response()
        }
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
        if let Some(ctx) = ctx {
            let pe = PolicyEngine { conn: &db.conn };
            let detail = pf.error.as_deref().map(iv_adapter::redact_text);
            let _ = pe.record_audit(
                Some(&id),
                Some(&ctx.project_id),
                "user",
                "pr",
                "denied",
                detail.as_deref(),
            );
        }
        let err = pf
            .error
            .clone()
            .map(|e| iv_adapter::redact_text(&e))
            .unwrap_or_else(|| "gh preflight failed".to_string());
        return (
            StatusCode::PRECONDITION_FAILED,
            Json(json!({"ok":false,"error":err,"preflight":pf})),
        )
            .into_response();
    }
    let _hold;
    let (wpath, default_branch, allowed, reason, decision_id) = {
        let db = state.db.lock().await;
        let ctx = match load_thread_context(&db.conn, &id) {
            Some(c) => c,
            None => {
                return (
                    StatusCode::NOT_FOUND,
                    Json(json!({"ok":false,"error":"thread not found"})),
                )
                    .into_response()
            }
        };
        _hold = match hold_worktree(&db.conn, &id, &ctx, "pr") {
            Ok(h) => h,
            Err(res) => return *res,
        };
        match authorize_confirmed_action(&db.conn, &id, &ctx.project_id, "pr", &ctx.permission_mode)
        {
            Ok((allowed, reason, decision_id)) => (
                ctx.worktree_path,
                ctx.default_branch,
                allowed,
                reason,
                decision_id,
            ),
            Err(e) => {
                return (
                    StatusCode::INTERNAL_SERVER_ERROR,
                    Json(json!({"ok":false,"error":e})),
                )
                    .into_response()
            }
        }
    };
    if !allowed {
        return (
            StatusCode::FORBIDDEN,
            Json(json!({"ok":false,"error":reason,"policy_decision_id":decision_id})),
        )
            .into_response();
    }
    let wt = PathBuf::from(wpath);
    match WorktreeManager::create_pr_on(&wt, &req.title, &req.body, Some(&default_branch)) {
        Ok(url) => {
            let db = state.db.lock().await;
            let log = EventLog { conn: &db.conn };
            let _ = log.append_json(&id, "pr", "user", json!({"url":url,"title":req.title}));
            (StatusCode::OK, Json(json!({"ok":true,"pr_url":url}))).into_response()
        }
        Err(e) => (
            StatusCode::INTERNAL_SERVER_ERROR,
            Json(json!({"ok":false,"error": iv_adapter::redact_text(&e.to_string())})),
        )
            .into_response(),
    }
}

async fn api_set_mode(
    State(state): State<Arc<AppState>>,
    AxumPath(id): AxumPath<String>,
    Json(req): Json<ModeReq>,
) -> Response {
    let norm = normalize_mode_pub(&req.mode);
    if !is_canonical_mode(&norm) {
        return (
            StatusCode::BAD_REQUEST,
            Json(json!({"ok":false,"error":"invalid mode"})),
        )
            .into_response();
    }
    if norm == "full_access" && !req.confirm {
        return (
            StatusCode::BAD_REQUEST,
            Json(json!({"ok":false,"error":"full-access confirmation required"})),
        )
            .into_response();
    }
    let db = state.db.lock().await;
    match Thread::set_permission_mode(&db.conn, &id, &norm) {
        Ok(()) => {
            let log = EventLog { conn: &db.conn };
            let _ = log.append_json(&id, "system", "user", json!({"mode":norm}));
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
    let mut pf = WorktreeManager::gh_preflight();
    if let Some(err) = pf.error.as_mut() {
        *err = iv_adapter::redact_text(err);
    }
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
