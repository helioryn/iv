use iv_adapter::{Adapter, FakeAdapter, PermissionMode};

#[test]
fn fake_adapter_fixture() {
    let adapter = FakeAdapter::new(vec!["hello".to_string(), "{\"n\":2}".to_string()]);
    let run = adapter
        .start(
            "prompt",
            std::path::Path::new("/tmp"),
            PermissionMode::Supervised,
        )
        .unwrap();
    assert_eq!(run.events.len(), 2);
    assert_eq!(run.events[0].seq, 1);
    assert_eq!(run.events[1].seq, 2);
    assert_eq!(run.exit_code, Some(0));
}
