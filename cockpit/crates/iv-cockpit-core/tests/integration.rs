use iv_adapter::{seq_events, EventType, NormalizedEvent};
use iv_cockpit_core::{
    find_iv_bin, infuse_prompt, Database, EventLog, PolicyEngine, WorktreeManager,
};
use std::process::Command;
use tempfile::TempDir;

fn init_repo(dir: &std::path::Path) {
    Command::new("git")
        .arg("init")
        .arg("-q")
        .arg(dir)
        .status()
        .unwrap();
    Command::new("git")
        .arg("-C")
        .arg(dir)
        .args(["config", "user.email", "t@t.com"])
        .status()
        .unwrap();
    Command::new("git")
        .arg("-C")
        .arg(dir)
        .args(["config", "user.name", "t"])
        .status()
        .unwrap();
    std::fs::write(dir.join("README.md"), "hi").unwrap();
    Command::new("git")
        .arg("-C")
        .arg(dir)
        .args(["add", "."])
        .status()
        .unwrap();
    Command::new("git")
        .arg("-C")
        .arg(dir)
        .args(["commit", "-m", "init"])
        .status()
        .unwrap();
}

#[test]
fn drip_helpers_find_binary_and_infuse_prompt() {
    let prompt = infuse_prompt("# IV context pack — T-1\n", "do the task");
    assert!(prompt.contains("IV context pack"));
    assert!(prompt.contains("do the task"));
    match find_iv_bin() {
        Ok(bin) => assert!(bin.is_absolute() && bin.is_file()),
        Err(e) => assert!(e.to_string().contains("IV_BIN"), "{e}"),
    }
}

#[test]
fn worktree_create_remove() {
    let repo = TempDir::new().unwrap();
    init_repo(repo.path());
    let dest = repo.path().parent().unwrap().join("wt1");
    WorktreeManager::create(repo.path(), &dest, "iv/test-branch", "HEAD").unwrap();
    assert!(dest.exists());
    assert!(dest.join(".git").exists() || dest.join(".git").is_file());
    WorktreeManager::remove(repo.path(), &dest, true).unwrap();
    assert!(!dest.exists());
}

#[test]
fn event_sequencing() {
    let db = Database::open_in_memory().unwrap();
    // need a project+thread
    db.conn
        .execute(
            "INSERT INTO project (id,name,path,default_branch) VALUES ('p','p','/tmp','main')",
            [],
        )
        .unwrap();
    db.conn.execute("INSERT INTO thread (id,project_id,title,status,created_at,updated_at) VALUES ('t','p','t','active','2020-01-01','2020-01-01')", []).unwrap();
    let log = EventLog { conn: &db.conn };
    let mut events = vec![
        NormalizedEvent {
            seq: 0,
            ts: chrono::Utc::now(),
            event_type: EventType::UserMessage,
            actor: "u".into(),
            payload: serde_json::json!({"x":1}),
            parent_id: None,
        },
        NormalizedEvent {
            seq: 0,
            ts: chrono::Utc::now(),
            event_type: EventType::AssistantMessage,
            actor: "a".into(),
            payload: serde_json::json!({"y":2}),
            parent_id: None,
        },
    ];
    seq_events(&mut events);
    for e in &events {
        log.append("t", None, e).unwrap();
    }
    let got = log.list("t").unwrap();
    assert_eq!(got.len(), 2);
    assert_eq!(got[0].seq, 1);
    assert_eq!(got[1].seq, 2);
}

#[test]
fn policy_deny_path() {
    let db = Database::open_in_memory().unwrap();
    let pe = PolicyEngine { conn: &db.conn };
    let d = pe
        .evaluate(Some("t"), Some("p"), "commit_default_branch", "red")
        .unwrap();
    assert!(!d.allowed);
    let d2 = pe
        .evaluate(Some("t"), Some("p"), "force_push", "red")
        .unwrap();
    assert!(!d2.allowed);
    let d3 = pe
        .evaluate(Some("t"), Some("p"), "auto_merge", "red")
        .unwrap();
    assert!(!d3.allowed);
}
