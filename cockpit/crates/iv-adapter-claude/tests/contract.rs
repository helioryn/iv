use iv_adapter::{Adapter, AdapterCapabilities};
use iv_adapter_claude::ClaudeCodeAdapter;

fn lines() -> Vec<String> {
    include_str!("fixtures/stream.jsonl")
        .lines()
        .map(|s| s.to_string())
        .filter(|s| !s.trim().is_empty())
        .collect()
}

#[test]
fn normalize_fixture_deterministic() {
    let a = ClaudeCodeAdapter::normalize_lines(&lines());
    let b = ClaudeCodeAdapter::normalize_lines(&lines());
    assert_eq!(a.len(), b.len());
    for (x, y) in a.iter().zip(b.iter()) {
        assert_eq!(x.seq, y.seq);
        assert_eq!(x.event_type, y.event_type);
        assert_eq!(x.actor, y.actor);
    }
    // seq contiguous
    for (i, e) in a.iter().enumerate() {
        assert_eq!(e.seq, (i as u64) + 1);
    }
}

#[test]
fn contract_event_types() {
    let events = ClaudeCodeAdapter::normalize_lines(&lines());
    // system, assistant msg, tool call, tool result, usage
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
    let a = ClaudeCodeAdapter::new("claude");
    let c = a.capabilities();
    assert_eq!(
        c,
        AdapterCapabilities {
            streaming: true,
            interrupt: true,
            permission_prompts: true,
            resume: true,
        }
    );
}

#[test]
fn no_credential_capture() {
    let raw = include_str!("fixtures/stream.jsonl");
    let events = ClaudeCodeAdapter::normalize_lines(&lines());
    let serialized = serde_json::to_string(&events).unwrap();
    // fixture itself must not contain credential-ish env dumps
    assert!(
        !raw.contains("ANTHROPIC_API_KEY"),
        "fixture captured credential"
    );
    // normalized events must not include env dumps
    assert!(!serialized.to_lowercase().contains("anthropic_api_key"));
    // scrub: no token/secret keys remain
    assert!(!serialized.to_lowercase().contains("\"token\""));
}

#[test]
fn detect_unsupported_errors() {
    // missing binary should error clearly
    let a = ClaudeCodeAdapter::new("definitely-not-a-real-binary-xyz");
    assert!(a.detect().is_err());
    assert!(ClaudeCodeAdapter::is_supported_version("") == false);
    assert!(ClaudeCodeAdapter::is_supported_version("   ") == false);
    assert!(ClaudeCodeAdapter::is_supported_version("1.0.0") == true);
}
