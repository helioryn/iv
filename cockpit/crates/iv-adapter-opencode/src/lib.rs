use anyhow::Result;
use iv_adapter::control::SessionControl;
use iv_adapter::process::run_harness;
use iv_adapter::{Adapter, AdapterCapabilities, AdapterRun, NormalizedEvent, PermissionMode};
use std::process::Command;

pub struct OpenCodeAdapter {
    pub command: String,
}

impl OpenCodeAdapter {
    pub fn new(command: impl Into<String>) -> Self {
        Self {
            command: command.into(),
        }
    }
}

impl Adapter for OpenCodeAdapter {
    fn id(&self) -> &str {
        "opencode"
    }
    fn detect(&self) -> Result<String> {
        let out = Command::new(&self.command).arg("--version").output()?;
        Ok(String::from_utf8_lossy(&out.stdout).trim().to_string())
    }
    fn capabilities(&self) -> AdapterCapabilities {
        AdapterCapabilities {
            streaming: true,
            interrupt: true,
            permission_prompts: true,
            resume: false,
        }
    }
    fn start(
        &self,
        prompt: &str,
        cwd: &std::path::Path,
        mode: PermissionMode,
    ) -> Result<AdapterRun> {
        // Subprocess invocation. We attempt `opencode run` with JSON output if supported;
        // normalize stdout lines as assistant messages. This is a best-effort adapter.
        let mut cmd = Command::new(&self.command);
        cmd.arg("run");
        apply_opencode_mode(&mut cmd, mode);
        let output = cmd.arg(prompt).current_dir(cwd).output()?;
        let mut events = Vec::new();
        let ts = chrono::Utc::now();
        // stdout lines -> assistant_message
        for line in String::from_utf8_lossy(&output.stdout).lines() {
            if line.trim().is_empty() {
                continue;
            }
            // try parse JSON event
            if let Ok(v) = serde_json::from_str::<serde_json::Value>(line) {
                events.push(NormalizedEvent {
                    seq: 0,
                    ts,
                    event_type: iv_adapter::EventType::AssistantMessage,
                    actor: "opencode".to_string(),
                    payload: v,
                    parent_id: None,
                });
            } else {
                events.push(NormalizedEvent {
                    seq: 0,
                    ts,
                    event_type: iv_adapter::EventType::AssistantMessage,
                    actor: "opencode".to_string(),
                    payload: serde_json::json!({"text": line}),
                    parent_id: None,
                });
            }
        }
        iv_adapter::seq_events(&mut events);
        Ok(AdapterRun {
            external_session_ref: format!("opencode-{}", std::process::id()),
            events,
            exit_code: output.status.code(),
        })
    }

    fn start_controlled(
        &self,
        prompt: &str,
        cwd: &std::path::Path,
        mode: PermissionMode,
        control: &SessionControl,
    ) -> Result<AdapterRun> {
        let mut cmd = Command::new(&self.command);
        cmd.arg("run");
        apply_opencode_mode(&mut cmd, mode);
        cmd.arg(prompt).current_dir(cwd);
        run_harness("opencode", cmd, control, |line| {
            let payload =
                serde_json::from_str(line).unwrap_or_else(|_| serde_json::json!({"text": line}));
            vec![NormalizedEvent {
                seq: 0,
                ts: chrono::Utc::now(),
                event_type: iv_adapter::EventType::AssistantMessage,
                actor: "opencode".to_string(),
                payload,
                parent_id: None,
            }]
        })
    }
}

fn apply_opencode_mode(cmd: &mut Command, mode: PermissionMode) {
    // `opencode run` rejects permission prompts unless `--auto` is set. Supervised and
    // plan-only stay without it so asks are refused. Auto, auto-accept and full access
    // pass `--auto`. OpenCode has no finer CLI mapping for those three modes.
    match mode {
        PermissionMode::Auto | PermissionMode::AutoAccept | PermissionMode::FullAccess => {
            cmd.arg("--auto");
        }
        PermissionMode::Supervised | PermissionMode::PlanOnly => {}
    }
}

// Fake adapter fixture helper for tests
pub struct FakeAdapter {
    pub lines: Vec<String>,
}
impl FakeAdapter {
    pub fn new(lines: Vec<String>) -> Self {
        Self { lines }
    }
}
