//! One-time launch codes that the UI exchanges for the per-launch token.

use crate::AppState;
use axum::{
    extract::State,
    http::{header, StatusCode},
    response::{IntoResponse, Response},
    Extension, Json,
};
use serde::Deserialize;
use serde_json::json;
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

pub const LAUNCH_TTL: Duration = Duration::from_secs(120);

#[derive(Clone, Default)]
pub struct LaunchCodes(Arc<Mutex<Option<(String, Instant)>>>);

impl LaunchCodes {
    /// Issue a new code, replacing any unused one.
    pub fn issue(&self) -> String {
        let code = uuid::Uuid::new_v4().simple().to_string();
        *self.0.lock().unwrap_or_else(|e| e.into_inner()) =
            Some((code.clone(), Instant::now() + LAUNCH_TTL));
        code
    }

    pub fn redeem(&self, code: &str) -> bool {
        let mut slot = self.0.lock().unwrap_or_else(|e| e.into_inner());
        match slot.as_ref() {
            Some((expected, until)) if Instant::now() < *until && expected == code => {
                *slot = None;
                true
            }
            _ => false,
        }
    }

    pub fn print(&self, port: u16) {
        use std::io::Write;
        let code = self.issue();
        let _ = writeln!(
            std::io::stdout(),
            "iv-cockpitd launch: http://127.0.0.1:{port}/#launch={code}"
        );
    }
}

#[derive(Deserialize)]
pub struct ExchangeReq {
    code: String,
}

pub async fn exchange(
    State(state): State<Arc<AppState>>,
    Extension(codes): Extension<LaunchCodes>,
    Json(req): Json<ExchangeReq>,
) -> Response {
    if !codes.redeem(&req.code) {
        return (
            StatusCode::UNAUTHORIZED,
            Json(json!({"ok": false, "error": "launch code is invalid or expired"})),
        )
            .into_response();
    }
    (
        [(header::CACHE_CONTROL, "no-store")],
        Json(json!({"ok": true, "token": state.token})),
    )
        .into_response()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn codes_are_single_use_and_expire() {
        let codes = LaunchCodes::default();
        let a = codes.issue();
        assert!(!codes.redeem("wrong"));
        assert!(codes.redeem(&a));
        assert!(!codes.redeem(&a));
        let b = codes.issue();
        let c = codes.issue();
        assert!(!codes.redeem(&b));
        codes.0.lock().unwrap().as_mut().unwrap().1 = Instant::now();
        assert!(!codes.redeem(&c));
    }
}
