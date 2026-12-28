use anyhow::{anyhow, Result};
use chrono::Utc;
use iv_adapter::{Adapter, AdapterCapabilities, AdapterRun, NormalizedEvent, PermissionMode};
use std::process::Command;

pub struct CodexAdapter {
    pub command: String,
}

impl CodexAdapter {
    pub fn new(command: impl Into<String>) -> Self {
        Self {
            command: command.into(),
        }
    }

    pub fn is_supported_version(version: &str) -> bool {
        !version.trim().is_empty()
    }

    pub fn normalize_lines(lines: &[String]) -> Vec<NormalizedEvent> {
        let ts = Utc::now();
        let mut events = Vec::new();
        for line in lines {
            let trimmed = line.trim();
            if trimmed.is_empty() {
                continue;
            }
            if let Ok(v) = serde_json::from_str::<serde_json::Value>(trimmed) {
                let ty = v.get("type").and_then(|x| x.as_str()).unwrap_or("");
                match ty {
                    "thread.started" => {
                        events.push(NormalizedEvent {
                            seq: 0,
                            ts,
                            event_type: iv_adapter::EventType::System,
                            actor: "codex".to_string(),
                            payload: iv_adapter::scrub_payload(v),
                            parent_id: None,
                        });
                    }
                    "turn.started" => {
                        events.push(NormalizedEvent {
                            seq: 0,
                            ts,
                            event_type: iv_adapter::EventType::System,
                            actor: "codex".to_string(),
                            payload: iv_adapter::scrub_payload(v),
                            parent_id: None,
                        });
                    }
                    "item.completed" => {
                        let item = v.get("item").cloned().unwrap_or(serde_json::Value::Null);
                        let item_type = item.get("type").and_then(|x| x.as_str()).unwrap_or("");
                        match item_type {
                            "agent_message" => {
                                events.push(NormalizedEvent {
                                    seq: 0,
                                    ts,
                                    event_type: iv_adapter::EventType::AssistantMessage,
                                    actor: "codex".to_string(),
                                    payload: iv_adapter::scrub_payload(item),
                                    parent_id: None,
                                });
                            }
                            "command_execution" => {
                                events.push(NormalizedEvent {
                                    seq: 0,
                                    ts,
                                    event_type: iv_adapter::EventType::ToolCall,
                                    actor: "codex".to_string(),
                                    payload: iv_adapter::scrub_payload(item.clone()),
                                    parent_id: None,
                                });
                                // tool result from aggregated output
                                events.push(NormalizedEvent {
                                    seq: 0,
                                    ts,
                                    event_type: iv_adapter::EventType::ToolResult,
                                    actor: "codex".to_string(),
                                    payload: iv_adapter::scrub_payload(serde_json::json!({
                                        "output": item.get("aggregated_output"),
                                        "exit_code": item.get("exit_code"),
                                    })),
                                    parent_id: None,
                                });
                            }
                            _ => {
                                events.push(NormalizedEvent {
                                    seq: 0,
                                    ts,
                                    event_type: iv_adapter::EventType::System,
                                    actor: "codex".to_string(),
                                    payload: iv_adapter::scrub_payload(item),
                                    parent_id: None,
                                });
                            }
                        }
                    }
                    "approval.requested" | "permission_request" => {
                        events.push(NormalizedEvent {
                            seq: 0,
                            ts,
                            event_type: iv_adapter::EventType::PermissionRequest,
                            actor: "codex".to_string(),
                            payload: iv_adapter::scrub_payload(v),
                            parent_id: None,
                        });
                    }
                    "turn.completed" => {
                        let usage = v.get("usage").cloned().unwrap_or(serde_json::Value::Null);
                        events.push(NormalizedEvent {
                            seq: 0,
                            ts,
                            event_type: iv_adapter::EventType::Usage,
                            actor: "codex".to_string(),
                            payload: iv_adapter::scrub_payload(serde_json::json!({"usage": usage})),
                            parent_id: None,
                        });
                    }
                    _ => {
                        events.push(NormalizedEvent {
                            seq: 0,
                            ts,
                            event_type: iv_adapter::EventType::System,
                            actor: "codex".to_string(),
                            payload: iv_adapter::scrub_payload(v),
                            parent_id: None,
                        });
                    }
                }
            } else {
                events.push(NormalizedEvent {
                    seq: 0,
                    ts,
                    event_type: iv_adapter::EventType::AssistantMessage,
                    actor: "codex".to_string(),
                    payload: serde_json::json!({"text": trimmed}),
                    parent_id: None,
                });
            }
        }
        iv_adapter::seq_events(&mut events);
        events
    }
}

impl Adapter for CodexAdapter {
    fn id(&self) -> &str {
        "codex"
    }
    fn detect(&self) -> Result<String> {
        let out = Command::new(&self.command).arg("--version").output()?;
        let version = String::from_utf8_lossy(&out.stdout).trim().to_string();
        if version.is_empty() {
            let v2 = String::from_utf8_lossy(&out.stderr).trim().to_string();
            if v2.is_empty() {
                return Err(anyhow!("unable to detect codex version"));
            }
            return Ok(v2);
        }
        Ok(version)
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
        let version = self.detect()?;
        if !Self::is_supported_version(&version) {
            return Err(anyhow!(
                "unsupported mode: codex version '{}' is not supported",
                version
            ));
        }
        let mut cmd = Command::new(&self.command);
        cmd.arg("exec").arg("--json");
        apply_codex_mode(&mut cmd, mode);
        let output = cmd.arg(prompt).current_dir(cwd).output()?;
        let lines: Vec<String> = String::from_utf8_lossy(&output.stdout)
            .lines()
            .map(|s| s.to_string())
            .collect();
        let mut events = Self::normalize_lines(&lines);
        iv_adapter::seq_events(&mut events);
        Ok(AdapterRun {
            external_session_ref: format!("codex-{}", std::process::id()),
            events,
            exit_code: output.status.code(),
        })
    }

    fn start_controlled(
        &self,
        prompt: &str,
        cwd: &std::path::Path,
        mode: PermissionMode,
        control: &iv_adapter::control::SessionControl,
    ) -> Result<AdapterRun> {
        let version = self.detect()?;
        if !Self::is_supported_version(&version) {
            return Err(anyhow!(
                "unsupported mode: codex version '{}' is not supported",
                version
            ));
        }
        let mut cmd = Command::new(&self.command);
        cmd.args(["exec", "--json"]);
        apply_codex_mode(&mut cmd, mode);
        cmd.arg(prompt).current_dir(cwd);
        iv_adapter::process::run_harness("codex", cmd, control, |line| {
            Self::normalize_lines(&[line.to_string()])
        })
    }
}

fn apply_codex_mode(cmd: &mut Command, mode: PermissionMode) {
    match mode {
        PermissionMode::FullAccess => {
            cmd.args(["--sandbox", "danger-full-access"]);
        }
        PermissionMode::PlanOnly => {
            cmd.args(["--sandbox", "read-only"]);
        }
        PermissionMode::Supervised | PermissionMode::AutoAccept | PermissionMode::Auto => {
            cmd.args(["--sandbox", "workspace-write"]);
        }
    }
}
