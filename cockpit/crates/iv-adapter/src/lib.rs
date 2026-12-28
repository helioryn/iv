use chrono::{DateTime, Utc};
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum EventType {
    UserMessage,
    AssistantMessage,
    ToolCall,
    ToolResult,
    PermissionRequest,
    PolicyDecision,
    Approval,
    Review,
    Commit,
    Push,
    Pr,
    System,
    Exit,
    Usage,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct NormalizedEvent {
    pub seq: u64,
    pub ts: DateTime<Utc>,
    pub event_type: EventType,
    pub actor: String,
    pub payload: serde_json::Value,
    pub parent_id: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum PermissionMode {
    Supervised,
    AutoAccept,
    Auto,
    PlanOnly,
    FullAccess,
}

impl std::str::FromStr for PermissionMode {
    type Err = anyhow::Error;
    fn from_str(s: &str) -> Result<Self, Self::Err> {
        let t = s.trim().to_lowercase().replace('-', "_");
        match t.as_str() {
            "supervised" => Ok(Self::Supervised),
            "auto_accept" | "autoaccept" | "auto_edit" | "autoedit" | "auto-edit" => {
                Ok(Self::AutoAccept)
            }
            "auto" => Ok(Self::Auto),
            "plan_only" | "planonly" | "plan-only" => Ok(Self::PlanOnly),
            "full_access" | "fullaccess" | "full-access" => Ok(Self::FullAccess),
            _ => Err(anyhow::anyhow!("unknown permission mode: {}", s)),
        }
    }
}

pub struct PermissionRequest {
    pub request_id: String,
    pub action: String,
    pub risk_tier: String,
    pub details: serde_json::Value,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct AdapterCapabilities {
    pub streaming: bool,
    pub interrupt: bool,
    pub permission_prompts: bool,
    pub resume: bool,
}

pub trait Adapter: Send + Sync {
    fn id(&self) -> &str;
    fn detect(&self) -> anyhow::Result<String>;
    fn capabilities(&self) -> AdapterCapabilities;
    fn start(
        &self,
        prompt: &str,
        cwd: &std::path::Path,
        permission_mode: PermissionMode,
    ) -> anyhow::Result<AdapterRun>;
}

pub struct AdapterRun {
    pub external_session_ref: String,
    pub events: Vec<NormalizedEvent>,
    pub exit_code: Option<i32>,
}

/// Permission hook stub: adapters call this to gate an action. Returns allow/deny.
pub trait PermissionHook: Send + Sync {
    fn decide(&self, req: &PermissionRequest, mode: PermissionMode) -> bool;
}

#[derive(Default)]
pub struct DefaultPermissionHook;

impl PermissionHook for DefaultPermissionHook {
    fn decide(&self, req: &PermissionRequest, mode: PermissionMode) -> bool {
        // Policy deny path: red actions always denied; supervised denies commands by default.
        if req.risk_tier == "red" {
            return false;
        }
        match mode {
            PermissionMode::Supervised => req.risk_tier == "green",
            PermissionMode::AutoAccept => {
                // auto-accept file edits inside worktree (green) only
                req.risk_tier == "green"
            }
            PermissionMode::Auto => req.risk_tier != "amber",
            PermissionMode::PlanOnly => false,
            PermissionMode::FullAccess => true,
        }
    }
}

pub fn scrub_payload(v: serde_json::Value) -> serde_json::Value {
    // Minimal redaction: drop keys named with secret-ish hints.
    match v {
        serde_json::Value::Object(mut m) => {
            let keys: Vec<String> = m.keys().cloned().collect();
            for k in keys {
                let lk = k.to_lowercase();
                if lk.contains("token")
                    || lk.contains("secret")
                    || lk.contains("password")
                    || lk.contains("api_key")
                {
                    m.remove(&k);
                } else {
                    let val = m.remove(&k).unwrap();
                    m.insert(k, scrub_payload(val));
                }
            }
            serde_json::Value::Object(m)
        }
        serde_json::Value::Array(arr) => {
            serde_json::Value::Array(arr.into_iter().map(scrub_payload).collect())
        }
        other => other,
    }
}

pub fn seq_events(events: &mut [NormalizedEvent]) {
    for (i, e) in events.iter_mut().enumerate() {
        e.seq = (i as u64) + 1;
    }
}

pub fn _map() -> BTreeMap<String, String> {
    BTreeMap::new()
}

pub struct FakeAdapter {
    pub lines: Vec<String>,
}

impl FakeAdapter {
    pub fn new(lines: Vec<String>) -> Self {
        Self { lines }
    }
}

impl Adapter for FakeAdapter {
    fn id(&self) -> &str {
        "fake"
    }
    fn detect(&self) -> anyhow::Result<String> {
        Ok("fake-1.0".to_string())
    }
    fn capabilities(&self) -> AdapterCapabilities {
        AdapterCapabilities {
            streaming: false,
            interrupt: false,
            permission_prompts: false,
            resume: false,
        }
    }
    fn start(
        &self,
        _prompt: &str,
        _cwd: &std::path::Path,
        _mode: PermissionMode,
    ) -> anyhow::Result<AdapterRun> {
        let mut events = Vec::new();
        let ts = chrono::Utc::now();
        for line in &self.lines {
            let payload = if let Ok(v) = serde_json::from_str::<serde_json::Value>(line) {
                v
            } else {
                serde_json::json!({"text": line})
            };
            events.push(NormalizedEvent {
                seq: 0,
                ts,
                event_type: EventType::AssistantMessage,
                actor: "fake".to_string(),
                payload,
                parent_id: None,
            });
        }
        seq_events(&mut events);
        Ok(AdapterRun {
            external_session_ref: "fake-session".to_string(),
            events,
            exit_code: Some(0),
        })
    }
}
