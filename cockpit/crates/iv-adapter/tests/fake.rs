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

#[test]
fn secret_scan_covers_prefixed_keys_crlf_and_unterminated_pem() {
    assert!(iv_adapter::contains_secret("DB_PASSWORD=hunter2\r\n"));
    assert!(iv_adapter::contains_secret(
        "-----BEGIN RSA PRIVATE KEY-----\nMIIEowIBAAKCAQEA\n"
    ));
    assert!(!iv_adapter::contains_secret("token: String"));
    assert!(!iv_adapter::contains_secret(
        "token: String // not a secret"
    ));
    assert!(!iv_adapter::contains_secret(
        "let password: Option<String> = None;"
    ));
}

#[test]
fn permission_cli_args_cover_claude_modes() {
    assert_eq!(
        iv_adapter::permission_cli_args(PermissionMode::Supervised),
        Some(&["--permission-mode", "default"][..])
    );
    assert_eq!(
        iv_adapter::permission_cli_args(PermissionMode::FullAccess),
        Some(&["--permission-mode", "bypassPermissions"][..])
    );
}
