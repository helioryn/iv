#![cfg(unix)]

use iv_adapter::control::SessionControl;
use iv_adapter::{Adapter, PermissionMode};
use iv_adapter_claude::ClaudeCodeAdapter;
use std::os::unix::fs::PermissionsExt;
use std::time::{Duration, Instant};

#[test]
fn controlled_run_streams_and_stops() {
    let t = tempfile::tempdir().unwrap();
    let bin = t.path().join("claude");
    std::fs::write(
        &bin,
        "#!/bin/sh\nif [ \"$1\" = --version ]; then echo 1.0.0; exit 0; fi\necho working\nsleep 30\n",
    )
    .unwrap();
    std::fs::set_permissions(&bin, std::fs::Permissions::from_mode(0o755)).unwrap();
    let adapter = ClaudeCodeAdapter::new(bin.to_str().unwrap());
    let (control, rx) = SessionControl::new();
    let started = Instant::now();
    std::thread::scope(|s| {
        let worker = s.spawn(|| {
            adapter.start_controlled("go", t.path(), PermissionMode::Supervised, &control)
        });
        let ev = rx.recv_timeout(Duration::from_secs(10)).unwrap();
        assert_eq!(ev.payload["text"], "working");
        control.cancel();
        let run = worker.join().unwrap().unwrap();
        assert!(run.events.is_empty());
        assert_ne!(run.exit_code, Some(0));
    });
    assert!(started.elapsed() < Duration::from_secs(15));
}
