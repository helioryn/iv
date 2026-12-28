//! Session start over the loopback API.

use crate::AppState;
use axum::{
    extract::{Path as AxumPath, State},
    http::StatusCode,
    response::{IntoResponse, Response},
    Extension, Json,
};
use iv_adapter::Adapter;
use iv_cockpit_core::session::{self, Session, SessionDb, StopResult};
use iv_cockpit_core::Database;
use serde::Deserialize;
use serde_json::json;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::Arc;

#[derive(Clone)]
pub struct Sessions {
    adapter: Arc<dyn Adapter>,
    active: Arc<AtomicUsize>,
}

impl Sessions {
    pub fn new(adapter: Arc<dyn Adapter>) -> Self {
        Self {
            adapter,
            active: Arc::default(),
        }
    }

    pub fn default_adapter() -> Self {
        Self::new(Arc::new(iv_adapter_opencode::OpenCodeAdapter::new(
            "opencode",
        )))
    }

    pub fn active(&self) -> usize {
        self.active.load(Ordering::SeqCst)
    }
}

struct BlockingDb(Arc<tokio::sync::Mutex<Database>>);

impl SessionDb for BlockingDb {
    fn with_conn<R>(&self, f: impl FnOnce(&rusqlite::Connection) -> R) -> R {
        f(&self.0.blocking_lock().conn)
    }
}

#[derive(Deserialize)]
pub struct StartReq {
    prompt: String,
}

fn error(code: StatusCode, msg: &str) -> Response {
    (code, Json(json!({"ok": false, "error": msg}))).into_response()
}

pub async fn start(
    State(state): State<Arc<AppState>>,
    Extension(sessions): Extension<Sessions>,
    AxumPath(thread_id): AxumPath<String>,
    Json(req): Json<StartReq>,
) -> Response {
    sessions.active.fetch_add(1, Ordering::SeqCst);
    if iv_adapter::process::shutdown_signal().is_some() {
        sessions.active.fetch_sub(1, Ordering::SeqCst);
        return error(StatusCode::SERVICE_UNAVAILABLE, "daemon is shutting down");
    }
    let session = {
        let db = state.db.lock().await;
        match Session::create(&db.conn, &thread_id, &req.prompt, sessions.adapter.as_ref()) {
            Ok(s) => s,
            Err(e) => {
                sessions.active.fetch_sub(1, Ordering::SeqCst);
                let msg = e.to_string();
                let code = match msg.as_str() {
                    "thread not found" => StatusCode::NOT_FOUND,
                    "a session is already running on this thread" => StatusCode::CONFLICT,
                    _ => StatusCode::BAD_REQUEST,
                };
                return error(code, &msg);
            }
        }
    };
    let id = session.id.clone();
    let db = BlockingDb(state.db.clone());
    tokio::task::spawn_blocking(move || {
        if session.run(&db, sessions.adapter.as_ref()).is_err() {
            eprintln!("iv session {} could not be recorded", session.id);
        }
        sessions.active.fetch_sub(1, Ordering::SeqCst);
    });
    (
        StatusCode::ACCEPTED,
        Json(
            json!({"ok": true, "session": {"id": id, "thread_id": thread_id, "status": "running"}}),
        ),
    )
        .into_response()
}

pub async fn current(
    State(state): State<Arc<AppState>>,
    AxumPath(thread_id): AxumPath<String>,
) -> Response {
    let db = state.db.lock().await;
    let _ = session::end_stale_sessions(&db.conn);
    match session::running_on(&db.conn, &thread_id) {
        Ok(id) => Json(json!({"ok": true, "running": id})).into_response(),
        Err(_) => error(StatusCode::INTERNAL_SERVER_ERROR, "database error"),
    }
}

pub async fn stop(State(state): State<Arc<AppState>>, AxumPath(id): AxumPath<String>) -> Response {
    let db = state.db.lock().await;
    match session::stop(&db.conn, &id) {
        Ok(StopResult::Stopped) => Json(json!({"ok": true})).into_response(),
        Ok(StopResult::AlreadyEnded(status)) => error(
            StatusCode::CONFLICT,
            &format!("session already ended ({status})"),
        ),
        Ok(StopResult::NotFound) => error(StatusCode::NOT_FOUND, "session not found"),
        Err(_) => error(StatusCode::INTERNAL_SERVER_ERROR, "database error"),
    }
}
