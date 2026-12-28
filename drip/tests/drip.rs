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

fn fixture_copy() -> (tempfile::TempDir, PathBuf) {
    let tmp = tempfile::tempdir().unwrap();
    let dest = tmp.path().join("studio");
    copy_dir(&fixture_root(), &dest);
    (tmp, dest)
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
    let (_tmp, source) = fixture_copy();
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
    let (_tmp, source) = fixture_copy();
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
    let (_tmp, source) = fixture_copy();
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
    let (_src_tmp, source) = fixture_copy();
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
fn snapshot_and_index_cache_are_written() {
    let bin = env!("CARGO_BIN_EXE_iv");
    let source = fixture_root();
    let tmp = tempfile::tempdir().unwrap();
    let src = tmp.path().join("src");
    copy_dir(&source, &src);
    let out = tmp.path().join("pack");
    let status = Command::new(bin)
        .args([
            "drip",
            "--task",
            "T-20260115-001",
            "--budget",
            "1200",
            "--source",
            src.to_str().unwrap(),
            "--out",
            out.to_str().unwrap(),
            "--snapshot",
        ])
        .status()
        .unwrap();
    assert!(status.success());
    assert!(out.join("snapshot.json").exists());
    assert!(src.join(".iv-index.json").exists());
    let first = fs::read_to_string(out.join("context-pack.json")).unwrap();
    let status = Command::new(bin)
        .args([
            "drip",
            "--task",
            "T-20260115-001",
            "--budget",
            "1200",
            "--source",
            src.to_str().unwrap(),
            "--out",
            out.to_str().unwrap(),
        ])
        .status()
        .unwrap();
    assert!(status.success());
    let second = fs::read_to_string(out.join("context-pack.json")).unwrap();
    assert_eq!(first, second);
}

fn copy_dir(from: &std::path::Path, to: &std::path::Path) {
    fs::create_dir_all(to).unwrap();
    for entry in fs::read_dir(from).unwrap() {
        let entry = entry.unwrap();
        let dest = to.join(entry.file_name());
        if entry.file_type().unwrap().is_dir() {
            copy_dir(&entry.path(), &dest);
        } else {
            fs::copy(entry.path(), dest).unwrap();
        }
    }
}

#[test]
fn mcp_initialize_and_drip() {
    let (_tmp, source) = fixture_copy();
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
