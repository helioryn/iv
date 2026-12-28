//! Session start over the loopback API.

use crate::AppState;
use axum::{
    extract::{Path as AxumPath, State},
    http::StatusCode,
    response::{IntoResponse, Response},
    Extension, Json,
};
use iv_adapter::Adapter;
use iv_cockpit_core::session::{Session, SessionDb};
use iv_cockpit_core::Database;
use serde::Deserialize;
use serde_json::json;
use std::collections::HashSet;
use std::sync::{Arc, Mutex};

#[derive(Clone)]
pub struct Sessions {
    adapter: Arc<dyn Adapter>,
    active: Arc<Mutex<HashSet<String>>>,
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
    let session = {
        let db = state.db.lock().await;
        let mut active = sessions.active.lock().unwrap_or_else(|e| e.into_inner());
        if active.contains(&thread_id) {
            return error(
                StatusCode::CONFLICT,
                "a session is already running on this thread",
            );
        }
        match Session::create(&db.conn, &thread_id, &req.prompt, sessions.adapter.as_ref()) {
            Ok(s) => {
                active.insert(thread_id.clone());
                s
            }
            Err(e) => {
                let msg = e.to_string();
                let code = if msg == "thread not found" {
                    StatusCode::NOT_FOUND
                } else {
                    StatusCode::BAD_REQUEST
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
        sessions
            .active
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .remove(&session.thread_id);
    });
    (
        StatusCode::ACCEPTED,
        Json(
            json!({"ok": true, "session": {"id": id, "thread_id": thread_id, "status": "running"}}),
        ),
    )
        .into_response()
}
