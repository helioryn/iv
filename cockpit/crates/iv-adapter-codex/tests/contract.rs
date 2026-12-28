use iv_adapter::{Adapter, AdapterCapabilities};
use iv_adapter_codex::CodexAdapter;

fn lines() -> Vec<String> {
    include_str!("fixtures/stream.jsonl")
        .lines()
        .map(|s| s.to_string())
        .filter(|s| !s.trim().is_empty())
        .collect()
}

#[test]
fn normalize_fixture_deterministic() {
    let a = CodexAdapter::normalize_lines(&lines());
    let b = CodexAdapter::normalize_lines(&lines());
    assert_eq!(a.len(), b.len());
    for (x, y) in a.iter().zip(b.iter()) {
        assert_eq!(x.seq, y.seq);
        assert_eq!(x.event_type, y.event_type);
    }
    for (i, e) in a.iter().enumerate() {
        assert_eq!(e.seq, (i as u64) + 1);
    }
}

#[test]
fn contract_event_types() {
    let events = CodexAdapter::normalize_lines(&lines());
    assert!(events
        .iter()
        .any(|e| e.event_type == iv_adapter::EventType::System));
    assert!(events
        .iter()
        .any(|e| e.event_type == iv_adapter::EventType::AssistantMessage));
    assert!(events
        .iter()
        .any(|e| e.event_type == iv_adapter::EventType::ToolCall));
    assert!(events
        .iter()
        .any(|e| e.event_type == iv_adapter::EventType::ToolResult));
    assert!(events
        .iter()
        .any(|e| e.event_type == iv_adapter::EventType::Usage));
}

#[test]
fn capabilities_matrix() {
    let a = CodexAdapter::new("codex");
    let c = a.capabilities();
    assert_eq!(
        c,
        AdapterCapabilities {
            streaming: true,
            interrupt: true,
            permission_prompts: true,
            resume: false,
        }
    );
}

#[test]
fn no_credential_capture() {
    let raw = include_str!("fixtures/stream.jsonl");
    let events = CodexAdapter::normalize_lines(&lines());
    let serialized = serde_json::to_string(&events).unwrap();
    assert!(!raw.contains("OPENAI_API_KEY"));
    assert!(!serialized.to_lowercase().contains("openai_api_key"));
    assert!(!serialized.to_lowercase().contains("\"token\""));
}

#[test]
fn detect_unsupported_errors() {
    let a = CodexAdapter::new("definitely-not-a-real-binary-xyz");
    assert!(a.detect().is_err());
    assert!(!CodexAdapter::is_supported_version(""));
    assert!(CodexAdapter::is_supported_version("0.1.0") == true);
}
