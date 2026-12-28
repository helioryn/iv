use anyhow::{anyhow, Result};
use chrono::Utc;
use iv_adapter::{Adapter, AdapterCapabilities, AdapterRun, NormalizedEvent, PermissionMode};
use std::process::Command;

pub struct ClaudeCodeAdapter {
    pub command: String,
}

impl ClaudeCodeAdapter {
    pub fn new(command: impl Into<String>) -> Self {
        Self {
            command: command.into(),
        }
    }

    /// Supported CLI version markers. Empty/unknown versions are rejected with a clear error.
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
                    "system" => {
                        events.push(NormalizedEvent {
                            seq: 0,
                            ts,
                            event_type: iv_adapter::EventType::System,
                            actor: "claude-code".to_string(),
                            payload: iv_adapter::scrub_payload(v),
                            parent_id: None,
                        });
                    }
                    "assistant" => {
                        if let Some(content) = v
                            .get("message")
                            .and_then(|m| m.get("content"))
                            .and_then(|c| c.as_array())
                        {
                            for item in content {
                                let item_type =
                                    item.get("type").and_then(|x| x.as_str()).unwrap_or("");
                                if item_type == "tool_use" {
                                    events.push(NormalizedEvent {
                                        seq: 0,
                                        ts,
                                        event_type: iv_adapter::EventType::ToolCall,
                                        actor: "claude-code".to_string(),
                                        payload: iv_adapter::scrub_payload(item.clone()),
                                        parent_id: None,
                                    });
                                } else {
                                    events.push(NormalizedEvent {
                                        seq: 0,
                                        ts,
                                        event_type: iv_adapter::EventType::AssistantMessage,
                                        actor: "claude-code".to_string(),
                                        payload: iv_adapter::scrub_payload(item.clone()),
                                        parent_id: None,
                                    });
                                }
                            }
                        } else {
                            events.push(NormalizedEvent {
                                seq: 0,
                                ts,
                                event_type: iv_adapter::EventType::AssistantMessage,
                                actor: "claude-code".to_string(),
                                payload: iv_adapter::scrub_payload(v),
                                parent_id: None,
                            });
                        }
                    }
                    "user" => {
                        if let Some(content) = v
                            .get("message")
                            .and_then(|m| m.get("content"))
                            .and_then(|c| c.as_array())
                        {
                            for item in content {
                                if item.get("type").and_then(|x| x.as_str()) == Some("tool_result")
                                {
                                    events.push(NormalizedEvent {
                                        seq: 0,
                                        ts,
                                        event_type: iv_adapter::EventType::ToolResult,
                                        actor: "claude-code".to_string(),
                                        payload: iv_adapter::scrub_payload(item.clone()),
                                        parent_id: None,
                                    });
                                }
                            }
                        }
                    }
                    "permission_request" => {
                        events.push(NormalizedEvent {
                            seq: 0,
                            ts,
                            event_type: iv_adapter::EventType::PermissionRequest,
                            actor: "claude-code".to_string(),
                            payload: iv_adapter::scrub_payload(v),
                            parent_id: None,
                        });
                    }
                    "result" => {
                        let usage = v.get("usage").cloned().unwrap_or(serde_json::Value::Null);
                        events.push(NormalizedEvent {
                            seq: 0,
                            ts,
                            event_type: iv_adapter::EventType::Usage,
                            actor: "claude-code".to_string(),
                            payload: iv_adapter::scrub_payload(
                                serde_json::json!({"usage": usage, "result": v.get("result")}),
                            ),
                            parent_id: None,
                        });
                    }
                    _ => {
                        events.push(NormalizedEvent {
                            seq: 0,
                            ts,
                            event_type: iv_adapter::EventType::System,
                            actor: "claude-code".to_string(),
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
                    actor: "claude-code".to_string(),
                    payload: serde_json::json!({"text": trimmed}),
                    parent_id: None,
                });
            }
        }
        iv_adapter::seq_events(&mut events);
        events
    }
}

impl Adapter for ClaudeCodeAdapter {
    fn id(&self) -> &str {
        "claude-code"
    }
    fn detect(&self) -> Result<String> {
        let out = Command::new(&self.command).arg("--version").output()?;
        let version = String::from_utf8_lossy(&out.stdout).trim().to_string();
        if version.is_empty() {
            // try stderr
            let v2 = String::from_utf8_lossy(&out.stderr).trim().to_string();
            if v2.is_empty() {
                return Err(anyhow!("unable to detect claude-code version"));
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
            resume: true,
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
                "unsupported mode: claude-code version '{}' is not supported",
                version
            ));
        }
        // Prefer streaming JSON output.
        let mut cmd = Command::new(&self.command);
        cmd.arg("-p")
            .arg(prompt)
            .arg("--output-format")
            .arg("stream-json");
        apply_claude_mode(&mut cmd, mode);
        let output = cmd.current_dir(cwd).output()?;
        let lines: Vec<String> = String::from_utf8_lossy(&output.stdout)
            .lines()
            .map(|s| s.to_string())
            .collect();
        let mut events = Self::normalize_lines(&lines);
        // Ensure deterministic seq.
        iv_adapter::seq_events(&mut events);
        Ok(AdapterRun {
            external_session_ref: format!("claude-code-{}", std::process::id()),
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
                "unsupported mode: claude-code version '{}' is not supported",
                version
            ));
        }
        let mut cmd = Command::new(&self.command);
        cmd.args(["-p", prompt, "--output-format", "stream-json"]);
        apply_claude_mode(&mut cmd, mode);
        cmd.current_dir(cwd);
        iv_adapter::process::run_harness("claude-code", cmd, control, |line| {
            Self::normalize_lines(&[line.to_string()])
        })
    }
}

fn apply_claude_mode(cmd: &mut Command, mode: PermissionMode) {
    if let Some(args) = iv_adapter::permission_cli_args(mode) {
        cmd.args(args);
    }
}
