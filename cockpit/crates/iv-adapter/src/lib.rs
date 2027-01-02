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
            "auto_accept" | "autoaccept" | "auto_edit" | "autoedit" => Ok(Self::AutoAccept),
            "auto" => Ok(Self::Auto),
            "plan_only" | "planonly" => Ok(Self::PlanOnly),
            "full_access" | "fullaccess" => Ok(Self::FullAccess),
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
    /// Run a session that streams events through `control` and stops when it is cancelled.
    /// Events returned in `AdapterRun` are recorded after the streamed ones.
    fn start_controlled(
        &self,
        prompt: &str,
        cwd: &std::path::Path,
        permission_mode: PermissionMode,
        _control: &control::SessionControl,
    ) -> anyhow::Result<AdapterRun> {
        self.start(prompt, cwd, permission_mode)
    }
}

pub mod control;
pub mod process;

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
            // Supervised asks for edits, commands, network, and anything outside the worktree.
            PermissionMode::Supervised => false,
            PermissionMode::AutoAccept => {
                // Auto-accept file edits inside the worktree (green) only.
                req.risk_tier == "green" && is_worktree_edit_action(&req.action)
            }
            PermissionMode::Auto => req.risk_tier == "green",
            PermissionMode::PlanOnly => false,
            // Full access skips prompts; daemon hard blocks still apply.
            PermissionMode::FullAccess => req.risk_tier != "red",
        }
    }
}

fn is_worktree_edit_action(action: &str) -> bool {
    matches!(
        action,
        "edit" | "write" | "file_edit" | "apply_patch" | "read" | "list" | "glob" | "grep"
    )
}

pub fn scrub_payload(v: serde_json::Value) -> serde_json::Value {
    // Drop secret-ish keys and redact remaining string values before persistence.
    match v {
        serde_json::Value::Object(mut m) => {
            let keys: Vec<String> = m.keys().cloned().collect();
            for k in keys {
                let lk = k.to_lowercase();
                if lk.contains("token")
                    || lk.contains("secret")
                    || lk.contains("password")
                    || lk.contains("api_key")
                    || lk.contains("authorization")
                    || lk.contains("credential")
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
        serde_json::Value::String(s) => serde_json::Value::String(redact_text(&s)),
        other => other,
    }
}

/// Redact credential prefixes, home paths, and secret assignments in free text.
pub fn redact_text(input: &str) -> String {
    let mut out = redact_home_paths(input);
    out = redact_pem_blocks(&out);
    out = redact_token_prefixes(&out);
    out = redact_assignments(&out);
    out
}

/// True when text contains credential material that must never be committed or logged.
pub fn contains_secret(input: &str) -> bool {
    let normalized = input.replace("\r\n", "\n").replace('\r', "\n");
    let mut probe = redact_pem_blocks(&normalized);
    probe = redact_token_prefixes(&probe);
    probe = redact_assignments(&probe);
    probe != normalized
}

fn redact_home_paths(input: &str) -> String {
    let mut out = String::with_capacity(input.len());
    let mut rest = input;
    while !rest.is_empty() {
        if let Some(after) = rest.strip_prefix("/home/") {
            if let Some(slash) = after.find('/') {
                out.push_str("~/");
                rest = &after[slash + 1..];
                continue;
            }
        }
        if let Some(after) = rest.strip_prefix("/Users/") {
            if let Some(slash) = after.find('/') {
                out.push_str("~/");
                rest = &after[slash + 1..];
                continue;
            }
        }
        let ch = rest.chars().next().unwrap();
        out.push(ch);
        rest = &rest[ch.len_utf8()..];
    }
    out
}

fn redact_pem_blocks(input: &str) -> String {
    let upper = input.to_ascii_uppercase();
    let Some(start) = upper.find("BEGIN ") else {
        return input.to_string();
    };
    if !upper[start..].contains("PRIVATE KEY") {
        return input.to_string();
    }
    let after = &upper[start..];
    let end = after
        .find("END ")
        .and_then(|rel| {
            let at = start + rel;
            input[at..]
                .find('\n')
                .map(|line_end| at + line_end)
                .or(Some(input.len()))
        })
        .unwrap_or(input.len());
    let mut out = String::new();
    out.push_str(&input[..start]);
    out.push_str("[redacted]");
    if end < input.len() {
        out.push_str(&input[end..]);
        return redact_pem_blocks(&out);
    }
    out
}

fn redact_token_prefixes(input: &str) -> String {
    const PREFIXES: &[&str] = &[
        "github_pat_",
        "ghp_",
        "gho_",
        "ghs_",
        "ghu_",
        "ghr_",
        "xoxb-",
        "akia",
        "sk-",
        "bearer ",
    ];
    let lower = input.to_ascii_lowercase();
    let mut ranges: Vec<(usize, usize)> = Vec::new();
    for prefix in PREFIXES {
        let mut search = 0;
        while let Some(rel) = lower[search..].find(prefix) {
            let start = search + rel;
            let at_boundary = start == 0
                || !lower.as_bytes()[start - 1].is_ascii_alphanumeric()
                    && lower.as_bytes()[start - 1] != b'_';
            if at_boundary {
                let mut end = start + prefix.len();
                while end < input.len() {
                    let c = input.as_bytes()[end];
                    if c.is_ascii_alphanumeric() || c == b'_' || c == b'-' || c == b'.' {
                        end += 1;
                    } else {
                        break;
                    }
                }
                if end > start + prefix.len() {
                    ranges.push((start, end));
                }
            }
            search = start + prefix.len();
        }
    }
    if ranges.is_empty() {
        return input.to_string();
    }
    ranges.sort_by_key(|r| r.0);
    let mut out = String::new();
    let mut cursor = 0;
    for (start, end) in ranges {
        if start < cursor {
            continue;
        }
        out.push_str(&input[cursor..start]);
        out.push_str("[redacted]");
        cursor = end;
    }
    out.push_str(&input[cursor..]);
    out
}

fn redact_assignments(input: &str) -> String {
    const KEYS: &[&str] = &[
        "password",
        "passwd",
        "secret",
        "api_key",
        "apikey",
        "access_key",
        "private_key",
        "authorization",
        "credential",
        "token",
    ];
    let mut out = String::new();
    for (idx, line) in input.lines().enumerate() {
        if idx > 0 {
            out.push('\n');
        }
        let lower = line.to_ascii_lowercase();
        let mut redacted_line = line.to_string();
        for key in KEYS {
            if let Some(pos) = lower.find(key) {
                let before_ok = pos == 0
                    || matches!(
                        lower.as_bytes()[pos - 1],
                        b'_' | b'-' | b'.' | b'/' | b'\\' | b' ' | b'\t'
                    )
                    || !lower.as_bytes()[pos - 1].is_ascii_alphanumeric();
                let after_key = lower.get(pos + key.len()..).unwrap_or("");
                let ident_continues = after_key
                    .chars()
                    .next()
                    .map(|c| c.is_ascii_alphanumeric() || c == '_')
                    .unwrap_or(false);
                if !before_ok || ident_continues {
                    continue;
                }
                let after = &line[pos + key.len()..];
                let trimmed = after.trim_start();
                if trimmed.starts_with('=') || trimmed.starts_with(':') {
                    let sep_off = after.find(['=', ':']).unwrap_or(0);
                    let value = after[sep_off + 1..]
                        .trim()
                        .trim_matches(|c: char| c == ';' || c == ',' || c == '"' || c == '\'');
                    let value = value
                        .split_once("//")
                        .map(|(head, _)| head)
                        .or_else(|| value.split_once('#').map(|(head, _)| head))
                        .unwrap_or(value)
                        .trim()
                        .trim_end_matches(';')
                        .trim();
                    let value_low = value.to_ascii_lowercase();
                    if value_low == "string"
                        || value_low.starts_with("string ")
                        || value_low.starts_with("string<")
                        || value_low.starts_with("&str")
                        || value_low.starts_with("option<")
                    {
                        continue;
                    }
                    if !value.is_empty()
                        && !matches!(
                            value_low.as_str(),
                            "ok" | "none" | "true" | "false" | "null" | "unset" | "empty"
                        )
                    {
                        redacted_line =
                            format!("{}[redacted]", &line[..pos + key.len() + sep_off + 1]);
                        break;
                    }
                }
            }
        }
        out.push_str(&redacted_line);
    }
    if input.ends_with('\n') {
        out.push('\n');
    }
    out
}

/// Flags a harness CLI can take for a cockpit permission mode. `None` means IV cannot
/// enforce that mode in the subprocess and must rely on its own policy engine.
pub fn permission_cli_args(mode: PermissionMode) -> Option<&'static [&'static str]> {
    match mode {
        PermissionMode::Supervised => Some(&["--permission-mode", "default"]),
        PermissionMode::AutoAccept => Some(&["--permission-mode", "acceptEdits"]),
        PermissionMode::Auto => Some(&["--permission-mode", "auto"]),
        PermissionMode::PlanOnly => Some(&["--permission-mode", "plan"]),
        PermissionMode::FullAccess => Some(&["--permission-mode", "bypassPermissions"]),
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
