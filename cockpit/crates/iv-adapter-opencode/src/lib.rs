use anyhow::Result;
use iv_adapter::control::SessionControl;
use iv_adapter::{Adapter, AdapterCapabilities, AdapterRun, NormalizedEvent, PermissionMode};
use std::io::{BufRead, BufReader};
use std::process::{Command, Stdio};
use std::time::Duration;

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
        _mode: PermissionMode,
    ) -> Result<AdapterRun> {
        // Subprocess invocation. We attempt `opencode run` with JSON output if supported;
        // normalize stdout lines as assistant messages. This is a best-effort adapter.
        let output = Command::new(&self.command)
            .arg("run")
            .arg(prompt)
            .current_dir(cwd)
            .output()?;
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
        _mode: PermissionMode,
        control: &SessionControl,
    ) -> Result<AdapterRun> {
        let mut cmd = Command::new(&self.command);
        cmd.arg("run")
            .arg(prompt)
            .current_dir(cwd)
            .stdin(Stdio::null())
            .stdout(Stdio::piped())
            .stderr(Stdio::null());
        #[cfg(unix)]
        {
            use std::os::unix::process::CommandExt;
            cmd.process_group(0);
        }
        let mut child = cmd.spawn()?;
        let stdout = child.stdout.take().expect("piped stdout");
        let sink = control.clone();
        let (done_tx, done_rx) = std::sync::mpsc::channel();
        std::thread::spawn(move || {
            let mut reader = BufReader::new(stdout);
            let mut buf = Vec::new();
            while reader.read_until(b'\n', &mut buf).unwrap_or(0) > 0 {
                let line = String::from_utf8_lossy(&buf);
                let line = line.trim_end_matches(['\n', '\r']);
                if !line.trim().is_empty() {
                    let payload = serde_json::from_str(line)
                        .unwrap_or_else(|_| serde_json::json!({"text": line}));
                    sink.emit(NormalizedEvent {
                        seq: 0,
                        ts: chrono::Utc::now(),
                        event_type: iv_adapter::EventType::AssistantMessage,
                        actor: "opencode".to_string(),
                        payload,
                        parent_id: None,
                    });
                }
                buf.clear();
            }
            let _ = done_tx.send(());
        });
        let status = loop {
            if let Some(status) = child.try_wait()? {
                break status;
            }
            if control.is_cancelled() {
                #[cfg(unix)]
                {
                    let _ = Command::new("kill")
                        .args(["-KILL", "--", &format!("-{}", child.id())])
                        .stderr(Stdio::null())
                        .status();
                }
                let _ = child.kill();
                break child.wait()?;
            }
            std::thread::sleep(Duration::from_millis(20));
        };
        let _ = done_rx.recv_timeout(Duration::from_secs(2));
        Ok(AdapterRun {
            external_session_ref: format!("opencode-{}", child.id()),
            events: Vec::new(),
            exit_code: status.code(),
        })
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
