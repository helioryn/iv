use iv_cockpit_core::records::{parse_decisions, parse_ledger, parse_task, task_field};
use iv_cockpit_core::roles::enforce_role_action;
use iv_cockpit_core::{Database, EventLog, Institution, Project, WorktreeManager};
use std::process::Command;
use tempfile::TempDir;

fn init_repo(dir: &std::path::Path) {
    Command::new("git")
        .args(["init", "-q"])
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

fn setup_project() -> (TempDir, Database, String) {
    let repo = TempDir::new().unwrap();
    init_repo(repo.path());
    let db = Database::open_in_memory().unwrap();
    let p = Project::add(&db.conn, "iv", repo.path().to_str().unwrap(), "main").unwrap();
    (repo, db, p.id)
}

#[test]
fn markdown_records_round_trip_and_project() {
    let (repo, db, pid) = setup_project();
    let inst = Institution::new(&db.conn);
    let task = inst
        .create_task(
            &pid,
            "Institution records",
            "engineer",
            "amber",
            "Write compatible ledger, decisions, and tasks.",
            "engineer",
        )
        .unwrap();
    assert!(task.id.starts_with("T-"));
    let task_path = repo.path().join(format!("work/tasks/{}.md", task.id));
    let task_text = std::fs::read_to_string(&task_path).unwrap();
    let parsed = parse_task(&format!("work/tasks/{}.md", task.id), &task_text);
    assert!(parsed.title.contains("Institution records"));
    assert_eq!(task_field(&parsed, "Risk tier"), Some("amber"));
    assert!(parsed.fields.iter().any(|f| f.key == "Status"));
    assert!(parsed.sections.iter().any(|s| s.heading == "Request"));

    let ledger = std::fs::read_to_string(repo.path().join("work/ledger.md")).unwrap();
    let ldoc = parse_ledger(&ledger);
    assert!(ldoc.rows.iter().any(|r| r.id == task.id));
    assert!(ledger.contains("| ID | Task | Projects | Owner | Status | Next step / link |"));

    inst.create_decision(
        &pid,
        "Owner go: institution records",
        &["Keep markdown canonical and SQLite as projection.".into()],
        Some("write work records"),
        "master",
    )
    .unwrap();
    let decisions = std::fs::read_to_string(repo.path().join("work/decisions.md")).unwrap();
    let dents = parse_decisions(&decisions);
    assert_eq!(dents.len(), 1);
    assert!(dents[0].heading.contains("institution records"));
    assert!(dents[0].bullets[0].text.contains("markdown canonical"));

    // Second parse of the written files recovers the same facts.
    let parsed2 = parse_task(&format!("work/tasks/{}.md", task.id), &task_text);
    assert_eq!(parsed2.fields.len(), parsed.fields.len());
    let ldoc2 = parse_ledger(&ledger);
    assert_eq!(ldoc2.rows.len(), ldoc.rows.len());

    let task_path = repo.path().join(format!("work/tasks/{}.md", task.id));
    let mut task_text = std::fs::read_to_string(&task_path).unwrap();
    assert!(
        task_text.contains("- **Project(s):** iv"),
        "task records must use the project name, got: {}",
        task_text
    );
    task_text.push_str("\n## Notes\n\nkeep this extra section\n");
    std::fs::write(&task_path, &task_text).unwrap();

    inst.update_task_status(&pid, &task.id, "review-ready", "engineer")
        .unwrap();
    let updated_task = std::fs::read_to_string(&task_path).unwrap();
    assert!(updated_task.contains("- **Status:** review-ready"));
    assert!(updated_task.contains("keep this extra section"));
    let ledger2 = std::fs::read_to_string(repo.path().join("work/ledger.md")).unwrap();
    assert!(parse_ledger(&ledger2)
        .rows
        .iter()
        .any(|r| r.id == task.id && r.text.contains("review-ready")));

    inst.rebuild_projection(&pid).unwrap();
    let listed = inst.list_tasks(Some(&pid)).unwrap();
    assert!(listed.iter().any(|t| t.id == task.id));
}

#[test]
fn reviewer_cannot_edit_readonly_checkout() {
    let (repo, db, pid) = setup_project();
    let dest = repo.path().parent().unwrap().join("wt-author");
    WorktreeManager::create(repo.path(), &dest, "iv/author", "HEAD").unwrap();
    std::fs::write(dest.join("change.txt"), "work").unwrap();
    let sha = WorktreeManager::commit(&dest, "author change").unwrap();
    db.conn
        .execute(
            "INSERT INTO thread (id,project_id,title,status,worktree_path,branch,base_ref,permission_mode,role,author,created_at,updated_at) VALUES ('t-author',?1,'author','active',?2,'iv/author','main','supervised','engineer','alice','2020-01-01','2020-01-01')",
            rusqlite::params![pid, dest.to_string_lossy().to_string()],
        )
        .unwrap();
    let inst = Institution::new(&db.conn);
    let home = TempDir::new().unwrap();
    let review = inst
        .start_review_checkout("t-author", home.path(), "rita")
        .unwrap();
    assert!(review.exists());
    assert!(WorktreeManager::is_readonly_checkout(&review));
    assert_eq!(WorktreeManager::head_sha(&review).unwrap(), sha);
    assert!(enforce_role_action(Some("reviewer"), "edit").is_err());
    assert!(enforce_role_action(Some("reviewer"), "commit").is_err());
    let write = inst.reviewer_try_edit("t-author", "hack.txt", "nope");
    assert!(write.is_err(), "reviewer must not edit: {:?}", write);
    let fs_write = std::fs::write(review.join("hack.txt"), "nope");
    assert!(fs_write.is_err(), "readonly checkout must reject writes");
    let _ = WorktreeManager::remove(repo.path(), &dest, true);
    let _ = WorktreeManager::remove(repo.path(), &review, true);
}

#[test]
fn merge_blocked_until_independent_review_and_green_checks() {
    let (repo, db, pid) = setup_project();
    let dest = repo.path().parent().unwrap().join("wt-merge");
    WorktreeManager::create(repo.path(), &dest, "iv/merge", "HEAD").unwrap();
    std::fs::write(dest.join("feat.txt"), "feat").unwrap();
    let sha = WorktreeManager::commit(&dest, "feat").unwrap();
    db.conn
        .execute(
            "INSERT INTO thread (id,project_id,title,status,worktree_path,branch,base_ref,permission_mode,role,author,head_sha,created_at,updated_at) VALUES ('t-merge',?1,'merge','active',?2,'iv/merge','main','supervised','engineer','alice',?3,'2020-01-01','2020-01-01')",
            rusqlite::params![pid, dest.to_string_lossy().to_string(), sha],
        )
        .unwrap();
    let inst = Institution::new(&db.conn);
    let home = TempDir::new().unwrap();

    let blocked = inst.merge_readiness("t-merge").unwrap();
    assert!(!blocked.ready);
    assert!(!blocked.review_ok);
    assert!(inst
        .merge_thread("t-merge", "master", Some("master"), true)
        .is_err());
    assert!(inst.merge_thread("t-merge", "master", None, true).is_err());

    // Verdicts require the isolated review checkout.
    assert!(inst
        .submit_review("t-merge", "rita", "reviewer", "approve", None, &sha)
        .is_err());
    let review = inst
        .start_review_checkout("t-merge", home.path(), "rita")
        .unwrap();

    // Author cannot review their own change.
    assert!(inst
        .submit_review("t-merge", "alice", "reviewer", "approve", None, &sha)
        .is_err());

    // Stale SHA is rejected.
    assert!(inst
        .submit_review(
            "t-merge",
            "rita",
            "reviewer",
            "approve",
            None,
            "0000000000000000000000000000000000000000"
        )
        .is_err());

    inst.submit_review(
        "t-merge",
        "rita",
        "reviewer",
        "approve",
        Some("looks good"),
        &sha,
    )
    .unwrap();
    let after_review = inst.merge_readiness("t-merge").unwrap();
    assert!(after_review.review_ok);
    assert!(!after_review.checks_green);
    assert!(!after_review.ready);
    assert!(inst
        .merge_thread("t-merge", "master", Some("master"), true)
        .is_err());

    inst.set_checks_status("t-merge", "green").unwrap();
    let ready = inst.merge_readiness("t-merge").unwrap();
    assert!(ready.review_ok);
    assert!(ready.checks_green);
    assert!(ready.ready);

    // Gate is open, but merge still requires confirmation and is never automatic.
    assert!(inst
        .merge_thread("t-merge", "master", Some("master"), false)
        .is_err());
    // gh merge may fail in this environment; the gate itself is what we assert.
    let _ = inst.merge_thread("t-merge", "master", Some("master"), true);

    // A later commit invalidates the prior review.
    std::fs::write(dest.join("feat2.txt"), "more").unwrap();
    let sha2 = WorktreeManager::commit(&dest, "more").unwrap();
    assert_ne!(sha, sha2);
    let stale = inst.merge_readiness("t-merge").unwrap();
    assert!(!stale.review_ok);
    assert!(!stale.ready);

    let _ = WorktreeManager::remove(repo.path(), &dest, true);
    let _ = WorktreeManager::remove(repo.path(), &review, true);
}

#[test]
fn approval_flow_and_replay_are_event_logged() {
    let (_repo, db, pid) = setup_project();
    db.conn
        .execute(
            "INSERT INTO thread (id,project_id,title,status,permission_mode,created_at,updated_at) VALUES ('t-flow',?1,'flow','active','supervised','2020-01-01','2020-01-01')",
            rusqlite::params![pid],
        )
        .unwrap();
    let inst = Institution::new(&db.conn);
    let approval = inst
        .request_approval(
            &pid,
            Some("t-flow"),
            "engineer",
            "push",
            "amber",
            Some("need push"),
        )
        .unwrap();
    assert_eq!(approval.status, "pending");
    let decided = inst
        .decide_approval(&approval.id, "master", Some("master"), true, Some("ok"))
        .unwrap();
    assert_eq!(decided.status, "approved");

    let log = EventLog { conn: &db.conn };
    log.append_json_with_receipts(
        "t-flow",
        "user_message",
        "alice",
        serde_json::json!({"text":"start"}),
        &["file:work/tasks/T-1.md:1".into()],
    )
    .unwrap();
    log.append_json(
        "t-flow",
        "commit",
        "alice",
        serde_json::json!({"sha":"abc"}),
    )
    .unwrap();

    let replay = inst.replay("t-flow").unwrap();
    assert!(replay.len() >= 3);
    assert_eq!(replay[0].seq, 1);
    for (i, frame) in replay.iter().enumerate() {
        assert_eq!(frame.seq, (i as u64) + 1);
    }
    let replay2 = inst.replay("t-flow").unwrap();
    assert_eq!(replay.len(), replay2.len());
    assert_eq!(replay[0].event_type, replay2[0].event_type);
    assert!(replay.iter().any(|f| f
        .receipt_refs
        .iter()
        .any(|r| r.contains("approval:") || r.contains("file:"))));

    let live = inst.live_snapshot(Some(&pid)).unwrap();
    assert_eq!(live.roster.len(), 7);
    assert!(live.events_total >= 1);
    assert!(live.roster.iter().any(|c| c.role == "reviewer"));
}

#[test]
fn fail_verdict_does_not_open_merge_gate() {
    let (repo, db, pid) = setup_project();
    let dest = repo.path().parent().unwrap().join("wt-fail");
    WorktreeManager::create(repo.path(), &dest, "iv/fail", "HEAD").unwrap();
    std::fs::write(dest.join("x.txt"), "x").unwrap();
    let sha = WorktreeManager::commit(&dest, "x").unwrap();
    db.conn
        .execute(
            "INSERT INTO thread (id,project_id,title,status,worktree_path,branch,permission_mode,author,created_at,updated_at) VALUES ('t-fail',?1,'fail','active',?2,'iv/fail','supervised','alice','2020-01-01','2020-01-01')",
            rusqlite::params![pid, dest.to_string_lossy().to_string()],
        )
        .unwrap();
    let inst = Institution::new(&db.conn);
    let home = TempDir::new().unwrap();
    let review = inst
        .start_review_checkout("t-fail", home.path(), "rita")
        .unwrap();
    inst.submit_review("t-fail", "rita", "reviewer", "fail", Some("no"), &sha)
        .unwrap();
    inst.set_checks_status("t-fail", "green").unwrap();
    let ready = inst.merge_readiness("t-fail").unwrap();
    assert!(!ready.review_ok);
    assert!(!ready.ready);
    let _ = WorktreeManager::remove(repo.path(), &dest, true);
    let _ = WorktreeManager::remove(repo.path(), &review, true);
}

#[test]
fn later_fail_closes_merge_gate_after_approve() {
    let (repo, db, pid) = setup_project();
    let dest = repo.path().parent().unwrap().join("wt-later-fail");
    WorktreeManager::create(repo.path(), &dest, "iv/later-fail", "HEAD").unwrap();
    std::fs::write(dest.join("x.txt"), "x").unwrap();
    let sha = WorktreeManager::commit(&dest, "x").unwrap();
    db.conn
        .execute(
            "INSERT INTO thread (id,project_id,title,status,worktree_path,branch,permission_mode,author,created_at,updated_at) VALUES ('t-later',?1,'later','active',?2,'iv/later-fail','supervised','alice','2020-01-01','2020-01-01')",
            rusqlite::params![pid, dest.to_string_lossy().to_string()],
        )
        .unwrap();
    let inst = Institution::new(&db.conn);
    let home = TempDir::new().unwrap();
    let review = inst
        .start_review_checkout("t-later", home.path(), "rita")
        .unwrap();
    inst.submit_review("t-later", "rita", "reviewer", "approve", None, &sha)
        .unwrap();
    inst.set_checks_status("t-later", "green").unwrap();
    assert!(inst.merge_readiness("t-later").unwrap().ready);
    inst.submit_review(
        "t-later",
        "rita",
        "reviewer",
        "fail",
        Some("regressed"),
        &sha,
    )
    .unwrap();
    let ready = inst.merge_readiness("t-later").unwrap();
    assert!(!ready.review_ok);
    assert!(!ready.ready);
    let _ = WorktreeManager::remove(repo.path(), &dest, true);
    let _ = WorktreeManager::remove(repo.path(), &review, true);
}

#[test]
fn unchanged_checks_status_logs_once() {
    let (_repo, db, pid) = setup_project();
    let inst = Institution::new(&db.conn);
    db.conn
        .execute(
            "INSERT INTO thread (id,project_id,title,status,worktree_path,branch,base_ref,permission_mode,role,author,created_at,updated_at) VALUES ('t-checks',?1,'checks','active','','iv/checks','main','supervised','engineer','alice','2020-01-01','2020-01-01')",
            rusqlite::params![pid],
        )
        .unwrap();
    assert_eq!(inst.refresh_checks_status("t-checks").unwrap(), "unknown");
    let logged = inst.replay("t-checks").unwrap().len();
    assert!(logged > 0);
    inst.refresh_checks_status("t-checks").unwrap();
    assert_eq!(inst.replay("t-checks").unwrap().len(), logged);
}

#[test]
fn repeated_review_checkout_replaces_the_previous_one() {
    let (repo, db, pid) = setup_project();
    let dest = repo.path().parent().unwrap().join("wt-review-again");
    WorktreeManager::create(repo.path(), &dest, "iv/review-again", "HEAD").unwrap();
    std::fs::write(dest.join("change.txt"), "work").unwrap();
    WorktreeManager::commit(&dest, "author change").unwrap();
    db.conn
        .execute(
            "INSERT INTO thread (id,project_id,title,status,worktree_path,branch,base_ref,permission_mode,role,author,created_at,updated_at) VALUES ('t-again',?1,'again','active',?2,'iv/review-again','main','supervised','engineer','alice','2020-01-01','2020-01-01')",
            rusqlite::params![pid, dest.to_string_lossy().to_string()],
        )
        .unwrap();
    let inst = Institution::new(&db.conn);
    let home = TempDir::new().unwrap();
    let first = inst
        .start_review_checkout("t-again", home.path(), "rita")
        .unwrap();
    let second = inst
        .start_review_checkout("t-again", home.path(), "rita")
        .unwrap();
    assert_eq!(first, second);
    assert!(WorktreeManager::is_readonly_checkout(&second));
    WorktreeManager::restore_writable_checkout(&second).unwrap();
    let _ = WorktreeManager::remove(repo.path(), &dest, true);
    let _ = WorktreeManager::remove(repo.path(), &second, true);
}

#[test]
fn readonly_checkout_does_not_follow_symlinks() {
    let repo = TempDir::new().unwrap();
    init_repo(repo.path());
    let outside = repo.path().parent().unwrap().join("outside-target.txt");
    std::fs::write(&outside, "keep writable").unwrap();
    #[cfg(unix)]
    std::os::unix::fs::symlink(&outside, repo.path().join("link.txt")).unwrap();
    Command::new("git")
        .arg("-C")
        .arg(repo.path())
        .args(["add", "link.txt"])
        .status()
        .unwrap();
    Command::new("git")
        .arg("-C")
        .arg(repo.path())
        .args(["commit", "-qm", "link"])
        .status()
        .unwrap();
    let dest = repo.path().parent().unwrap().join("wt-symlink-review");
    let sha = WorktreeManager::head_sha(repo.path()).unwrap();
    WorktreeManager::create_readonly_checkout(repo.path(), &dest, &sha).unwrap();
    let meta = std::fs::metadata(&outside).unwrap();
    assert!(!meta.permissions().readonly());
    WorktreeManager::restore_writable_checkout(&dest).unwrap();
    let _ = WorktreeManager::remove(repo.path(), &dest, true);
    let _ = std::fs::remove_file(&outside);
}

#[test]
fn same_task_id_can_exist_in_two_projects() {
    let (_repo, db, pid) = setup_project();
    let repo2 = TempDir::new().unwrap();
    init_repo(repo2.path());
    let p2 = Project::add(&db.conn, "other", repo2.path().to_str().unwrap(), "main").unwrap();
    let inst = Institution::new(&db.conn);
    let a = inst
        .create_task(&pid, "One", "engineer", "amber", "first", "user")
        .unwrap();
    db.conn
        .execute(
            "INSERT INTO task (id,project_id,title,status,created_at,updated_at) VALUES (?1,?2,'Two','in progress','2020-01-01','2020-01-01')",
            rusqlite::params![a.id, p2.id],
        )
        .unwrap();
    let one = inst.get_task(&pid, &a.id).unwrap();
    let two = inst.get_task(&p2.id, &a.id).unwrap();
    assert_eq!(one.title, "One");
    assert_eq!(two.title, "Two");
    assert!(inst.get_task(&pid, "T-missing").is_err());
}
