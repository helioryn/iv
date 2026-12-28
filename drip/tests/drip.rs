use iv::pack::{drip, output_is_safe, pack_json};
use iv::rank::{estimate_tokens, question_id};
use iv::sanitize::{is_safe_output, scrub};
use iv::serve::{handle_line, ServeCtx};
use std::fs;
use std::path::PathBuf;
use std::process::Command;

fn fixture_root() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../fixtures/studio")
}

#[test]
fn scrub_redacts_home_email_and_session() {
    let raw = "see /home/alice/Projects/x and alice@example.com and ses_abcdef12";
    let out = scrub(raw);
    assert!(!out.contains("/home/"));
    assert!(!out.contains("alice@example.com"));
    assert!(!out.contains("ses_abcdef12"));
    assert!(is_safe_output(&out));
}

#[test]
fn question_id_is_stable() {
    let a = question_id("What is the context drip?");
    let b = question_id("  what   is the CONTEXT drip? ");
    assert_eq!(a, b);
    assert!(a.starts_with("Q-"));
    assert_eq!(a.len(), 18);
}

#[test]
fn fixture_drip_writes_receipts_and_stays_in_budget() {
    let source = fixture_root();
    let res = drip(
        source.to_str().unwrap(),
        "",
        "T-20260115-001",
        "",
        1200,
        false,
        false,
    );
    assert!(res.pack.task_found);
    assert!(res.pack.estimated_tokens <= 1200);
    assert_eq!(
        res.pack.estimated_tokens,
        estimate_tokens(res.markdown.len())
    );
    assert!(res.markdown.contains("# IV context pack — T-20260115-001"));
    assert!(res.markdown.contains("receipt:"));
    for f in &res.pack.facts {
        assert!(f.receipt.is_valid(), "{}", f.receipt.reference);
    }
    let json = pack_json(&res).unwrap();
    assert!(output_is_safe(&res, &json));
    assert!(!json.contains("/home/"));
}

#[test]
fn unknown_task_emits_empty_pack() {
    let source = fixture_root();
    let res = drip(
        source.to_str().unwrap(),
        "",
        "T-20990101-999",
        "",
        800,
        false,
        false,
    );
    assert!(!res.pack.task_found);
    assert_eq!(res.pack.stats.included, 0);
    assert!(res.markdown.contains("not found"));
}

#[test]
fn question_mode_uses_q_id() {
    let source = fixture_root();
    let res = drip(
        source.to_str().unwrap(),
        "",
        "",
        "fixture context drip receipts",
        1200,
        true,
        false,
    );
    assert!(res.pack.task.starts_with("Q-"));
    assert!(res.markdown.contains("Question:"));
    assert!(res.markdown.contains("## explain"));
    assert!(res.explain.is_some());
}

#[test]
fn cli_drip_and_pack_and_usage_errors() {
    let bin = env!("CARGO_BIN_EXE_iv");
    let source = fixture_root();
    let tmp = tempfile::tempdir().unwrap();
    let out = tmp.path().join("pack");
    let status = Command::new(bin)
        .args([
            "drip",
            "--task",
            "T-20260115-001",
            "--budget",
            "1200",
            "--source",
            source.to_str().unwrap(),
            "--out",
            out.to_str().unwrap(),
        ])
        .status()
        .unwrap();
    assert!(status.success());
    let md = fs::read_to_string(out.join("context-pack.md")).unwrap();
    let json = fs::read_to_string(out.join("context-pack.json")).unwrap();
    assert!(md.contains("T-20260115-001"));
    assert!(json.contains("\"schema\": 1"));

    let recipe = tmp.path().join("AGENTS.md");
    let status = Command::new(bin)
        .args([
            "pack",
            "--task",
            "T-20260115-001",
            "--budget",
            "1200",
            "--source",
            source.to_str().unwrap(),
            "--out",
            recipe.to_str().unwrap(),
        ])
        .status()
        .unwrap();
    assert!(status.success());
    assert!(recipe.exists());

    let status = Command::new(bin)
        .args(["drip", "--budget", "10"])
        .status()
        .unwrap();
    assert_eq!(status.code(), Some(2));
}

#[test]
fn mcp_initialize_and_drip() {
    let source = fixture_root();
    let ctx = ServeCtx {
        source: source.to_string_lossy().to_string(),
        home: String::new(),
    };
    let init = handle_line(
        r#"{"jsonrpc":"2.0","id":1,"method":"initialize","params":{"protocolVersion":"2025-03-26"}}"#,
        &ctx,
    )
    .unwrap();
    assert!(init.contains("2025-03-26"));
    let drip = handle_line(
        r#"{"jsonrpc":"2.0","id":2,"method":"tools/call","params":{"name":"iv_drip","arguments":{"task":"T-20260115-001","budget":1200}}}"#,
        &ctx,
    )
    .unwrap();
    assert!(drip.contains("IV context pack"));
    assert!(!drip.contains("\"isError\":true"));
}
