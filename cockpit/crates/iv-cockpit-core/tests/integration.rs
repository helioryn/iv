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

#[test]
fn worktree_status_diff_commit() {
    let repo = TempDir::new().unwrap();
    init_repo(repo.path());
    let dest = repo.path().parent().unwrap().join("wt2");
    WorktreeManager::create(repo.path(), &dest, "iv/test-branch2", "HEAD").unwrap();
    // create unstaged file
    std::fs::write(dest.join("a.txt"), "hello").unwrap();
    let st = WorktreeManager::status(&dest).unwrap();
    assert!(!st.staged.is_empty() || !st.unstaged.is_empty() || !st.untracked.is_empty());
    assert!(
        st.untracked.contains(&"a.txt".to_string())
            || st.unstaged.iter().any(|f| f.path == "a.txt")
    );

    // stage it
    std::process::Command::new("git")
        .arg("-C")
        .arg(&dest)
        .args(["add", "a.txt"])
        .status()
        .unwrap();
    let st2 = WorktreeManager::status(&dest).unwrap();
    assert!(st2.staged.iter().any(|f| f.path == "a.txt"));

    // diff unstaged empty after stage? staged diff present
    let d = WorktreeManager::diff(&dest, true, None).unwrap();
    assert!(d.contains("a.txt") || !d.is_empty());

    // commit
    let sha = WorktreeManager::commit(&dest, "add a").unwrap();
    assert!(!sha.is_empty());
    let st3 = WorktreeManager::status(&dest).unwrap();
    assert!(st3.clean);

    let _ = WorktreeManager::remove(repo.path(), &dest, true);
}

#[test]
fn commit_refuses_default_branch() {
    let repo = TempDir::new().unwrap();
    init_repo(repo.path());
    std::fs::write(repo.path().join("b.txt"), "x").unwrap();
    std::process::Command::new("git")
        .arg("-C")
        .arg(repo.path())
        .args(["add", "."])
        .status()
        .unwrap();
    let res = WorktreeManager::commit(repo.path(), "on default");
    assert!(res.is_err());
    assert!(res.unwrap_err().to_string().contains("default branch"));
}

#[test]
fn push_refuses_force_and_default() {
    // force refusal
    let repo = TempDir::new().unwrap();
    init_repo(repo.path());
    let res = WorktreeManager::push(repo.path(), Some("origin"), None, true);
    assert!(res.is_err());
    assert!(res.unwrap_err().to_string().contains("force push"));

    // default branch push refusal (no remote needed; branch check first)
    let res2 = WorktreeManager::push(repo.path(), Some("origin"), None, false);
    assert!(res2.is_err());
    assert!(res2.unwrap_err().to_string().contains("default branch"));
}

#[test]
fn gh_preflight_runs() {
    let pf = WorktreeManager::gh_preflight();
    // just ensure struct populated; available may be true/false depending env
    let _ = pf.available;
}

#[test]
fn pr_preflight_failure() {
    let repo = TempDir::new().unwrap();
    init_repo(repo.path());
    let dest = repo.path().parent().unwrap().join("wt3");
    WorktreeManager::create(repo.path(), &dest, "iv/test-branch3", "HEAD").unwrap();
    // create_pr should fail (no remote / gh auth)
    let res = WorktreeManager::create_pr(&dest, "title", "body");
    assert!(res.is_err());
    let _ = WorktreeManager::remove(repo.path(), &dest, true);
}

#[test]
fn policy_modes_tiers() {
    use iv_cockpit_core::PolicyEngine;
    let db = Database::open_in_memory().unwrap();
    // thread with mode
    db.conn
        .execute(
            "INSERT INTO project (id,name,path,default_branch) VALUES ('p','p','/tmp','main')",
            [],
        )
        .unwrap();
    for (tid, mode) in [
        ("ts", "supervised"),
        ("ta", "auto_accept"),
        ("tu", "auto"),
        ("tf", "full_access"),
    ] {
        db.conn.execute(
            "INSERT INTO thread (id,project_id,title,status,permission_mode,created_at,updated_at) VALUES (?1,'p','t','active',?2,'2020-01-01','2020-01-01')",
            rusqlite::params![tid, mode],
        ).unwrap();
    }

    // helper
    let check = |tid: &str, action: &str, tier: &str| -> bool {
        let pe = PolicyEngine { conn: &db.conn };
        pe.evaluate(Some(tid), Some("p"), action, tier)
            .unwrap()
            .allowed
    };

    // supervised asks even for green
    assert!(!check("ts", "read", "green"), "supervised asks for green");
    // auto-accept allows green worktree edits, asks for commands
    assert!(
        check("ta", "edit", "green"),
        "auto_accept allows green edits"
    );
    assert!(
        !check("ta", "command", "green"),
        "auto_accept asks for commands"
    );
    // auto allows green, including commands
    assert!(
        check("tu", "command", "green"),
        "auto allows green commands"
    );
    // full access allows green
    assert!(check("tf", "read", "green"), "full_access allows green");
    // amber allowed only full_access
    for tid in ["ts", "ta", "tu"] {
        assert!(!check(tid, "push", "amber"), "amber denied in {}", tid);
    }
    assert!(check("tf", "push", "amber"), "amber allowed in full_access");
    // red always denied
    for tid in ["ts", "ta", "tu", "tf"] {
        assert!(!check(tid, "force_push", "red"), "red denied in {}", tid);
    }
    // hard blocks denied even full_access
    assert!(!check("tf", "auto_merge", "red"));
    assert!(!check("tf", "commit_default_branch", "red"));
}

#[test]
fn normalize_and_approval() {
    use iv_cockpit_core::PolicyEngine;
    let db = Database::open_in_memory().unwrap();
    let pe = PolicyEngine { conn: &db.conn };
    // approval of amber ok
    let aid = pe
        .record_approval(
            None,
            None,
            None,
            "user",
            "push",
            "amber",
            "owner",
            Some("ok"),
        )
        .unwrap();
    assert!(!aid.is_empty());
    // approval of red/hard block fails
    assert!(pe
        .record_approval(None, None, None, "user", "auto_merge", "red", "owner", None)
        .is_err());
}

#[test]
fn push_refuses_default_dest_and_force_refspec() {
    let repo = TempDir::new().unwrap();
    init_repo(repo.path());
    let dest = repo.path().parent().unwrap().join("wt-push-guard");
    WorktreeManager::create(repo.path(), &dest, "iv/push-guard", "HEAD").unwrap();
    let default_branch = WorktreeManager::default_branch(&dest).unwrap();
    let spec = format!("HEAD:{}", default_branch);
    let res = WorktreeManager::push(&dest, Some("origin"), Some(&spec), false);
    assert!(res.is_err());
    assert!(res.unwrap_err().to_string().contains("default branch"));
    let res2 = WorktreeManager::push(&dest, Some("origin"), Some("+HEAD"), false);
    assert!(res2.is_err());
    assert!(res2.unwrap_err().to_string().contains("force push"));
    let _ = WorktreeManager::remove(repo.path(), &dest, true);
}

#[test]
fn commit_refuses_secret_material() {
    let repo = TempDir::new().unwrap();
    init_repo(repo.path());
    let dest = repo.path().parent().unwrap().join("wt-secret");
    WorktreeManager::create(repo.path(), &dest, "iv/secret-guard", "HEAD").unwrap();
    std::fs::write(
        dest.join("leak.txt"),
        "token ghp_abcdefghijklmnopqrstuvwxyz1234\n",
    )
    .unwrap();
    let res = WorktreeManager::commit(&dest, "leak");
    assert!(res.is_err());
    assert!(res.unwrap_err().to_string().contains("secret"));
    let _ = WorktreeManager::remove(repo.path(), &dest, true);
}

#[test]
fn redact_text_covers_tokens_and_home_paths() {
    let raw = "see /home/alice/proj and ghp_abcdefghijklmnopqrstuvwxyz1234";
    let red = iv_adapter::redact_text(raw);
    assert!(!red.contains("/home/alice"));
    assert!(!red.contains("ghp_abcdefghijklmnopqrstuvwxyz1234"));
    assert!(red.contains("[redacted]"));
}

fn git_out(dir: &std::path::Path, args: &[&str]) -> String {
    let o = Command::new("git")
        .arg("-C")
        .arg(dir)
        .args(args)
        .output()
        .unwrap();
    assert!(o.status.success(), "{}", String::from_utf8_lossy(&o.stderr));
    String::from_utf8_lossy(&o.stdout).into_owned()
}

#[test]
fn git_actions_never_include_iv_files() {
    let repo = TempDir::new().unwrap();
    let wts = TempDir::new().unwrap();
    init_repo(repo.path());
    let dest = wts.path().join("wt");
    WorktreeManager::create(repo.path(), &dest, "iv/private", "HEAD").unwrap();
    std::fs::create_dir_all(dest.join(".iv/packs/r")).unwrap();
    std::fs::write(dest.join(".iv/packs/r/context-pack.md"), "privatepack").unwrap();
    std::fs::create_dir_all(dest.join("sub/.iv")).unwrap();
    std::fs::write(dest.join("sub/.iv/index.json"), "privatepack").unwrap();
    std::fs::write(dest.join(".iv-index.json"), "privatepack").unwrap();
    std::fs::write(dest.join("a.txt"), "hello").unwrap();
    let st = WorktreeManager::status(&dest).unwrap();
    assert!(!st.untracked.iter().any(|p| p.contains(".iv")));
    assert!(!WorktreeManager::diff_untracked(&dest, None)
        .unwrap()
        .contains("privatepack"));
    WorktreeManager::commit(&dest, "add a").unwrap();
    assert!(!git_out(&dest, &["ls-files"]).contains(".iv"));

    git_out(&dest, &["add", "-f", ".iv/packs/r/context-pack.md"]);
    std::fs::write(dest.join("b.txt"), "b").unwrap();
    assert!(!WorktreeManager::diff(&dest, true, None)
        .unwrap()
        .contains("privatepack"));
    assert_eq!(
        WorktreeManager::diff(&dest, true, Some(".iv/packs/r/context-pack.md")).unwrap(),
        ""
    );
    let err = WorktreeManager::commit(&dest, "add b").unwrap_err();
    assert!(err.to_string().contains(".iv/"), "{err}");

    git_out(&dest, &["commit", "-qm", "manual"]);
    let err = WorktreeManager::push(&dest, Some("origin"), None, false).unwrap_err();
    assert!(err.to_string().contains(".iv/"), "{err}");
}

#[test]
fn worktree_lock_is_exclusive() {
    use iv_cockpit_core::worktree::WorktreeLock;
    let repo = TempDir::new().unwrap();
    init_repo(repo.path());
    let held = WorktreeLock::acquire(repo.path()).unwrap();
    assert!(held.is_some());
    assert!(WorktreeLock::acquire(repo.path()).is_err());
    drop(held);
    assert!(WorktreeLock::acquire(repo.path()).unwrap().is_some());
}

#[test]
fn migrations_apply_to_fresh_and_existing_databases() {
    use iv_cockpit_core::db::MIGRATIONS;
    let names = |db: &Database| -> Vec<String> {
        let mut st = db
            .conn
            .prepare("SELECT name FROM schema_migrations ORDER BY name")
            .unwrap();
        st.query_map([], |r| r.get(0))
            .unwrap()
            .map(Result::unwrap)
            .collect()
    };
    let mut all: Vec<String> = MIGRATIONS.iter().map(|(n, _)| n.to_string()).collect();
    all.sort();
    assert_eq!(names(&Database::open_in_memory().unwrap()), all);

    // Databases created by main (0001 + 0004) and by each earlier prefix of the list.
    let mut starts: Vec<Vec<&str>> = vec![vec!["0001_init", "0004_session_owner"]];
    for n in 1..MIGRATIONS.len() {
        starts.push(MIGRATIONS[..n].iter().map(|(m, _)| *m).collect());
    }
    for start in starts {
        let t = TempDir::new().unwrap();
        let path = t.path().join("c.sqlite");
        let conn = rusqlite::Connection::open(&path).unwrap();
        conn.execute(
            "CREATE TABLE schema_migrations (name TEXT PRIMARY KEY, applied_at TEXT NOT NULL)",
            [],
        )
        .unwrap();
        for (name, sql) in MIGRATIONS.iter().filter(|(m, _)| start.contains(m)) {
            conn.execute_batch(sql).unwrap();
            conn.execute("INSERT INTO schema_migrations VALUES (?1, 't')", [name])
                .unwrap();
        }
        conn.execute(
            "INSERT INTO project (id,name,path,default_branch) VALUES ('p','p','/x','main')",
            [],
        )
        .unwrap();
        drop(conn);
        let db = Database::open(&path).unwrap();
        assert_eq!(names(&db), all);
        let n: i64 = db
            .conn
            .query_row("SELECT count(*) FROM project", [], |r| r.get(0))
            .unwrap();
        assert_eq!(n, 1);
        drop(db);
        assert_eq!(names(&Database::open(&path).unwrap()), all);
    }
}

#[test]
fn default_branch_comes_from_remote_head_not_checkout() {
    let repo = TempDir::new().unwrap();
    init_repo(repo.path());
    Command::new("git")
        .arg("-C")
        .arg(repo.path())
        .args(["checkout", "-qb", "feature"])
        .status()
        .unwrap();
    let remote = TempDir::new().unwrap();
    Command::new("git")
        .arg("clone")
        .arg("--bare")
        .arg("-q")
        .arg(repo.path())
        .arg(remote.path())
        .status()
        .unwrap();
    Command::new("git")
        .arg("-C")
        .arg(remote.path())
        .args(["symbolic-ref", "HEAD", "refs/heads/main"])
        .status()
        .ok();
    Command::new("git")
        .arg("-C")
        .arg(repo.path())
        .args(["remote", "add", "origin", remote.path().to_str().unwrap()])
        .status()
        .unwrap();
    Command::new("git")
        .arg("-C")
        .arg(repo.path())
        .args(["fetch", "-q", "origin"])
        .status()
        .unwrap();
    Command::new("git")
        .arg("-C")
        .arg(repo.path())
        .args(["remote", "set-head", "origin", "-a"])
        .status()
        .ok();
    let got = WorktreeManager::default_branch(repo.path()).unwrap();
    assert_ne!(got, "feature");
    assert!(got == "main" || got == "master", "{got}");
}

#[test]
fn secret_scan_covers_untracked_directories_and_skips_type_annotations() {
    let repo = TempDir::new().unwrap();
    init_repo(repo.path());
    let dest = repo.path().parent().unwrap().join("wt-secret-dir");
    WorktreeManager::create(repo.path(), &dest, "iv/secret-dir", "HEAD").unwrap();
    std::fs::create_dir_all(dest.join("nested/dir")).unwrap();
    std::fs::write(dest.join("nested/dir/leak.env"), "DB_PASSWORD=hunter2\r\n").unwrap();
    let err = WorktreeManager::commit(&dest, "leak nested").unwrap_err();
    assert!(err.to_string().contains("secret"), "{err}");

    std::fs::remove_dir_all(dest.join("nested")).unwrap();
    std::fs::write(
        dest.join("types.rs"),
        "token: String\npassword: Option<String>\n",
    )
    .unwrap();
    WorktreeManager::commit(&dest, "types only").unwrap();

    std::fs::write(
        dest.join("pem.txt"),
        "-----BEGIN RSA PRIVATE KEY-----\nMIIEowIBAAKCAQEA\n",
    )
    .unwrap();
    let err = WorktreeManager::commit(&dest, "pem").unwrap_err();
    assert!(err.to_string().contains("secret"), "{err}");
    let _ = WorktreeManager::remove(repo.path(), &dest, true);
}

#[test]
fn untracked_diff_honors_path_filters() {
    let repo = TempDir::new().unwrap();
    init_repo(repo.path());
    let dest = repo.path().parent().unwrap().join("wt-untracked-path");
    WorktreeManager::create(repo.path(), &dest, "iv/untracked-path", "HEAD").unwrap();
    std::fs::create_dir_all(dest.join("keep")).unwrap();
    std::fs::write(dest.join("keep/a.txt"), "alpha\n").unwrap();
    std::fs::write(dest.join("other.txt"), "omega\n").unwrap();
    let all = WorktreeManager::diff_untracked(&dest, None).unwrap();
    assert!(all.contains("alpha"), "{all}");
    assert!(all.contains("omega"), "{all}");
    let keep = WorktreeManager::diff_untracked(&dest, Some("keep/a.txt")).unwrap();
    assert!(keep.contains("alpha"), "{keep}");
    assert!(!keep.contains("omega"), "{keep}");
    let _ = WorktreeManager::remove(repo.path(), &dest, true);
}

#[test]
fn push_refuses_unknown_remote() {
    let repo = TempDir::new().unwrap();
    init_repo(repo.path());
    let dest = repo.path().parent().unwrap().join("wt-remote");
    WorktreeManager::create(repo.path(), &dest, "iv/remote-guard", "HEAD").unwrap();
    let err = WorktreeManager::push(&dest, Some("not-a-remote"), None, false).unwrap_err();
    assert!(err.to_string().contains("unknown remote"), "{err}");
    let _ = WorktreeManager::remove(repo.path(), &dest, true);
}
