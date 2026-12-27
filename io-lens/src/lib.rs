use chrono::Utc;
use notify::Event as NotifyEvent;
use serde::Serialize;

#[derive(Debug, Clone, Serialize)]
pub struct IoEvent {
    pub ts: String,
    pub event: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub path: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub from: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub to: Option<String>,
}

impl IoEvent {
    pub fn created(path: impl Into<String>) -> Self {
        Self {
            ts: now_ts(),
            event: "created".to_string(),
            path: Some(path.into()),
            from: None,
            to: None,
        }
    }
    pub fn modified(path: impl Into<String>) -> Self {
        Self {
            ts: now_ts(),
            event: "modified".to_string(),
            path: Some(path.into()),
            from: None,
            to: None,
        }
    }
    pub fn removed(path: impl Into<String>) -> Self {
        Self {
            ts: now_ts(),
            event: "removed".to_string(),
            path: Some(path.into()),
            from: None,
            to: None,
        }
    }
    pub fn renamed(from: impl Into<String>, to: impl Into<String>) -> Self {
        Self {
            ts: now_ts(),
            event: "renamed".to_string(),
            path: None,
            from: Some(from.into()),
            to: Some(to.into()),
        }
    }

    pub fn to_json_line(&self) -> String {
        serde_json::to_string(self).unwrap_or_else(|_| "{}".to_string())
    }

    pub fn to_text(&self) -> String {
        match self.event.as_str() {
            "renamed" => format!(
                "{} renamed {} -> {}",
                self.ts,
                self.from.as_deref().unwrap_or(""),
                self.to.as_deref().unwrap_or("")
            ),
            _ => format!(
                "{} {} {}",
                self.ts,
                self.event,
                self.path.as_deref().unwrap_or("")
            ),
        }
    }
}

pub fn now_ts() -> String {
    Utc::now().format("%Y-%m-%dT%H:%M:%S%.3fZ").to_string()
}

/// Classify a notify event into zero or more IoEvents.
pub fn classify(notify_event: &NotifyEvent) -> Vec<IoEvent> {
    use notify::event::{EventKind as NEK, ModifyKind, RenameMode};
    let mut out = Vec::new();
    match &notify_event.kind {
        NEK::Create(_) => {
            for p in &notify_event.paths {
                out.push(IoEvent::created(p.display().to_string()));
            }
        }
        NEK::Remove(_) => {
            for p in &notify_event.paths {
                out.push(IoEvent::removed(p.display().to_string()));
            }
        }
        NEK::Modify(mk) => match mk {
            ModifyKind::Name(rm) => match rm {
                RenameMode::Both => {
                    if notify_event.paths.len() >= 2 {
                        out.push(IoEvent::renamed(
                            notify_event.paths[0].display().to_string(),
                            notify_event.paths[1].display().to_string(),
                        ));
                    } else if let Some(p) = notify_event.paths.first() {
                        out.push(IoEvent::modified(p.display().to_string()));
                    }
                }
                RenameMode::To => {
                    for p in &notify_event.paths {
                        out.push(IoEvent::created(p.display().to_string()));
                    }
                }
                RenameMode::From => {
                    for p in &notify_event.paths {
                        out.push(IoEvent::removed(p.display().to_string()));
                    }
                }
                _ => {
                    for p in &notify_event.paths {
                        out.push(IoEvent::modified(p.display().to_string()));
                    }
                }
            },
            _ => {
                for p in &notify_event.paths {
                    out.push(IoEvent::modified(p.display().to_string()));
                }
            }
        },
        _ => {}
    }
    out
}

pub mod net;
pub mod proc_io;
pub mod tokens;

pub fn within_depth(root: &std::path::Path, p: &std::path::Path, max_depth: Option<usize>) -> bool {
    let Some(max) = max_depth else { return true; };
    let rel = match p.strip_prefix(root) {
        Ok(r) => r,
        Err(_) => return true,
    };
    // depth: number of components; root itself depth 0; immediate child depth 1
    rel.components().count() <= max
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::path::PathBuf;

    #[test]
    fn text_format_created() {
        let e = IoEvent {
            ts: "2026-01-01T00:00:00.000Z".to_string(),
            event: "created".to_string(),
            path: Some("/tmp/x".to_string()),
            from: None,
            to: None,
        };
        assert_eq!(e.to_text(), "2026-01-01T00:00:00.000Z created /tmp/x");
    }

    #[test]
    fn json_format_renamed() {
        let e = IoEvent {
            ts: "t".to_string(),
            event: "renamed".to_string(),
            path: None,
            from: Some("a".to_string()),
            to: Some("b".to_string()),
        };
        let j = e.to_json_line();
        assert!(j.contains("\"event\":\"renamed\""));
        assert!(j.contains("\"from\":\"a\""));
        assert!(j.contains("\"to\":\"b\""));
    }

    #[test]
    fn within_depth_works() {
        let root = PathBuf::from("/tmp/root");
        assert!(within_depth(&root, &PathBuf::from("/tmp/root/a.txt"), Some(1)));
        assert!(within_depth(&root, &PathBuf::from("/tmp/root/sub/b.txt"), Some(2)));
        assert!(!within_depth(&root, &PathBuf::from("/tmp/root/sub/b.txt"), Some(1)));
        assert!(within_depth(&root, &PathBuf::from("/tmp/root/sub/b.txt"), None));
    }
}