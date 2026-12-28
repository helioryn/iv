#![cfg(unix)]

use iv_cockpit_core::drip::{
    project_source, record, resolve_iv_bin, run_drip_with, DripRunner, ThreadDrip,
};
use iv_cockpit_core::{Database, DripRequest, EventLog, Project, Thread};
use std::ffi::OsString;
use std::fs;
use std::os::unix::fs::{symlink, PermissionsExt};
use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::{Mutex, MutexGuard};
use std::time::Duration;
use tempfile::TempDir;

/// Serializes tests so a forked child never holds a freshly written script open (ETXTBSY).
fn serial() -> MutexGuard<'static, ()> {
    static LOCK: Mutex<()> = Mutex::new(());
    LOCK.lock().unwrap_or_else(|e| e.into_inner())
}

fn script(path: &Path, body: &str) -> PathBuf {
    fs::create_dir_all(path.parent().unwrap()).unwrap();
    fs::write(path, format!("#!/bin/sh\n{body}\n")).unwrap();
    fs::set_permissions(path, fs::Permissions::from_mode(0o755)).unwrap();
    path.to_path_buf()
}

/// A fake `iv` that records its arguments and writes a pack.
fn fake_iv(dir: &Path) -> DripRunner {
    let bin = script(
        &dir.join("fake-iv"),
        r#"for a in "$@"; do case "$a" in --out=*) out="${a#--out=}";; esac; done
printf '%s\n' "$@" > "$out/context-pack.md"
echo '{}' > "$out/context-pack.json""#,
    );
    DripRunner {
        bin,
        timeout: Duration::from_secs(10),
    }
}

fn req(out: &Path, question: &str) -> DripRequest {
    DripRequest {
        source: PathBuf::from("/src"),
        out_dir: out.to_path_buf(),
        task: None,
        question: Some(question.into()),
        budget: 100,
    }
}

fn git(dir: &Path, args: &[&str]) -> String {
    let o = Command::new("git")
        .arg("-C")
        .arg(dir)
        .args(args)
        .output()
        .unwrap();
    assert!(o.status.success());
    String::from_utf8(o.stdout).unwrap()
}

#[test]
fn binary_lookup_order() {
    let _guard = serial();
    let t = TempDir::new().unwrap();
    let root = t.path();
    let on_path = script(&root.join("path/iv"), "");
    let path_var = std::env::join_paths([root.join("path")]).unwrap();
    let exe = script(&root.join("repo/cockpit/target/debug/deps/test"), "");
    fs::create_dir_all(root.join("repo/drip")).unwrap();
    fs::write(root.join("repo/drip/Cargo.toml"), "").unwrap();
    fs::write(root.join("repo/cockpit/Cargo.toml"), "").unwrap();

    let find = |iv: Option<&Path>, exe: &Path| {
        resolve_iv_bin(iv.map(OsString::from), Some(exe), Some(&path_var))
    };
    assert_eq!(find(None, &exe).unwrap(), on_path);
    let sibling = script(&exe.with_file_name("iv"), "");
    assert_eq!(find(None, &exe).unwrap(), sibling);
    let own = script(&root.join("repo/drip/target/debug/iv"), "");
    assert_eq!(find(None, &exe).unwrap(), own);
    assert_eq!(find(Some(&on_path), &exe).unwrap(), on_path);

    assert!(find(Some(&root.join("missing")), &exe).is_err());
    assert!(find(Some(Path::new("")), &exe).is_err());
    let plain = root.join("plain");
    fs::write(&plain, "").unwrap();
    assert!(find(Some(&plain), &exe).is_err());
    fs::set_permissions(&on_path, fs::Permissions::from_mode(0o644)).unwrap();
    let elsewhere = root.join("bin/cockpit");
    assert!(find(None, &elsewhere).is_err());

    fs::set_permissions(&on_path, fs::Permissions::from_mode(0o755)).unwrap();
    let cwd = std::env::current_dir().unwrap();
    let rel: PathBuf = cwd
        .components()
        .skip(1)
        .map(|_| Path::new(".."))
        .collect::<PathBuf>()
        .join(root.join("path").strip_prefix("/").unwrap());
    assert!(rel.join("iv").is_file());
    assert!(resolve_iv_bin(None, Some(&elsewhere), Some(rel.as_os_str())).is_err());
}

#[test]
fn run_drip_passes_flags_and_reads_pack() {
    let _guard = serial();
    let t = TempDir::new().unwrap();
    let iv = fake_iv(t.path());
    let out = t.path().join("out");
    let pack = run_drip_with(&iv, &req(&out, "  --help me ")).unwrap();
    assert!(pack.markdown.contains("--question=--help me\n"));
    assert!(pack.markdown.contains("--budget=100\n"));
    assert!(pack.markdown.contains("--source=/src\n"));
    assert_eq!(pack.json_path, out.join("context-pack.json"));

    let mut task = req(&out, "");
    task.task = Some("T-1".into());
    assert!(run_drip_with(&iv, &task)
        .unwrap()
        .markdown
        .contains("--task=T-1"));
    task.question = Some("q".into());
    assert!(run_drip_with(&iv, &task).is_err());
    assert!(run_drip_with(&iv, &req(&out, " ")).is_err());
}

#[test]
fn run_drip_failures_clean_up() {
    let _guard = serial();
    let t = TempDir::new().unwrap();
    let out = t.path().join("a/b");
    for (body, want) in [
        ("echo boom >&2; exit 3", "boom"),
        ("exit 0", "missing context-pack.md"),
        ("exec sleep 5", "timed out"),
    ] {
        let iv = DripRunner {
            bin: script(&t.path().join("iv"), body),
            timeout: Duration::from_millis(500),
        };
        let e = run_drip_with(&iv, &req(&out, "q")).unwrap_err();
        assert!(e.to_string().contains(want), "{e}");
        assert!(!t.path().join("a").exists());
    }
}

#[test]
fn run_drip_refuses_symlinks() {
    let _guard = serial();
    let t = TempDir::new().unwrap();
    let iv = fake_iv(t.path());
    let target = t.path().join("target");
    fs::create_dir(&target).unwrap();
    let link = t.path().join("link");
    symlink(&target, &link).unwrap();
    assert!(run_drip_with(&iv, &req(&link, "q")).is_err());
    let victim = t.path().join("victim");
    fs::write(&victim, "keep").unwrap();
    symlink(&victim, target.join("context-pack.json")).unwrap();
    assert!(run_drip_with(&iv, &req(&target, "q")).is_err());
    assert_eq!(fs::read_to_string(&victim).unwrap(), "keep");
}

struct Fixture {
    t: TempDir,
    db: Database,
    project: Project,
    thread: Thread,
    wt: PathBuf,
}

fn fixture() -> Fixture {
    let t = TempDir::new().unwrap();
    let wt = t.path().join("wt");
    fs::create_dir(&wt).unwrap();
    git(&wt, &["init", "-q"]);
    let db = Database::open_in_memory().unwrap();
    let project = Project::add(&db.conn, "p", t.path().to_str().unwrap(), "main").unwrap();
    let thread = Thread::create(
        &db.conn,
        &project.id,
        "t",
        Some(wt.to_string_lossy().into()),
        None,
        None,
    )
    .unwrap();
    Fixture {
        t,
        db,
        project,
        thread,
        wt,
    }
}

#[test]
fn project_paths_and_source_root() {
    let _guard = serial();
    let db = Database::open_in_memory().unwrap();
    let cwd = std::env::current_dir().unwrap();
    let p = Project::add(&db.conn, "a", "rel", "main").unwrap();
    assert_eq!(Path::new(&p.path), cwd.join("rel"));
    assert_eq!(project_source(&db.conn, &p.id).unwrap(), cwd.join("rel"));
    let q = Project::add_with_source(&db.conn, "b", "rel", "main", Some("records")).unwrap();
    assert_eq!(
        project_source(&db.conn, &q.id).unwrap(),
        cwd.join("rel/records")
    );
    let r = Project::add_with_source(&db.conn, "c", "/x", "main", Some("/y")).unwrap();
    assert_eq!(project_source(&db.conn, &r.id).unwrap(), Path::new("/y"));
}

#[test]
fn thread_drip_is_per_run_and_ignored_by_git() {
    let _guard = serial();
    let f = fixture();
    let iv = fake_iv(f.t.path());
    let a = ThreadDrip::for_thread(&f.db.conn, &f.thread.id, "one").unwrap();
    let b = ThreadDrip::for_thread(&f.db.conn, &f.thread.id, "two").unwrap();
    assert_eq!(a.source, Path::new(&f.project.path));
    assert_ne!(a.rel_dir(), b.rel_dir());
    for d in [&a, &b] {
        assert!(record(&f.db.conn, &f.thread.id, d, d.run_with(&iv))
            .unwrap()
            .is_some());
    }
    let events = EventLog { conn: &f.db.conn }.list(&f.thread.id).unwrap();
    assert_eq!(events.len(), 2);
    for (e, d) in events.iter().zip([&a, &b]) {
        let v: serde_json::Value = serde_json::from_str(&e.payload_json).unwrap();
        assert_eq!(v["kind"], "context.drip");
        assert_eq!(v["status"], "ok");
        assert_eq!(v["markdown"], format!("{}/context-pack.md", d.rel_dir()));
        assert!(f.wt.join(v["json"].as_str().unwrap()).is_file());
        assert!(!e.payload_json.contains(f.t.path().to_str().unwrap()));
    }
    assert_eq!(git(&f.wt, &["status", "--porcelain"]), "");
    git(&f.wt, &["add", "-A"]);
    assert_eq!(git(&f.wt, &["ls-files"]), "");
}

#[test]
fn failed_thread_drip_leaves_nothing_and_records_failure() {
    let _guard = serial();
    let f = fixture();
    let iv = DripRunner {
        bin: script(
            &f.t.path().join("iv"),
            "echo 'bad /home/someone/x' >&2; exit 1",
        ),
        timeout: Duration::from_secs(5),
    };
    let d = ThreadDrip::for_thread(&f.db.conn, &f.thread.id, "q").unwrap();
    assert!(record(&f.db.conn, &f.thread.id, &d, d.run_with(&iv))
        .unwrap()
        .is_none());
    assert!(!f.wt.join(".iv").exists());
    let e = &EventLog { conn: &f.db.conn }.list(&f.thread.id).unwrap()[0];
    let v: serde_json::Value = serde_json::from_str(&e.payload_json).unwrap();
    assert_eq!(v["kind"], "context.drip");
    assert_eq!(v["status"], "failed");
    assert!(v["error"].as_str().unwrap().contains("bad <path>"));
}

#[test]
fn thread_drip_refuses_unsafe_iv_dirs() {
    let _guard = serial();
    let f = fixture();
    let iv = fake_iv(f.t.path());
    let d = ThreadDrip::for_thread(&f.db.conn, &f.thread.id, "q").unwrap();
    let iv_dir = f.wt.join(".iv");
    symlink(f.t.path(), &iv_dir).unwrap();
    assert!(d.run_with(&iv).is_err());
    fs::remove_file(&iv_dir).unwrap();

    fs::create_dir(&iv_dir).unwrap();
    symlink(f.t.path(), iv_dir.join("packs")).unwrap();
    assert!(d.run_with(&iv).is_err());
    fs::remove_file(iv_dir.join("packs")).unwrap();

    fs::write(iv_dir.join(".gitignore"), "nothing\n").unwrap();
    assert!(d.run_with(&iv).is_err());
    assert!(!iv_dir.join("packs").exists());
}

#[test]
fn old_packs_are_pruned() {
    use iv_cockpit_core::drip::MAX_PACKS;
    let _guard = serial();
    let f = fixture();
    let iv = fake_iv(f.t.path());
    let packs = f.wt.join(".iv/packs");
    fs::create_dir_all(packs.join("unrelated")).unwrap();
    let base = std::time::SystemTime::now() - Duration::from_secs(10_000);
    let mut old = Vec::new();
    for i in 0..MAX_PACKS + 3 {
        let dir = packs.join(uuid::Uuid::new_v4().to_string());
        fs::create_dir(&dir).unwrap();
        fs::File::open(&dir)
            .unwrap()
            .set_modified(base + Duration::from_secs(i as u64))
            .unwrap();
        old.push(dir);
    }
    let d = ThreadDrip::for_thread(&f.db.conn, &f.thread.id, "q").unwrap();
    d.run_with(&iv).unwrap();
    assert!(packs.join(&d.run_id).is_dir());
    assert!(packs.join("unrelated").is_dir());
    assert_eq!(fs::read_dir(&packs).unwrap().count(), MAX_PACKS + 1);
    assert!(old[..4].iter().all(|p| !p.exists()));
    assert!(old[4..].iter().all(|p| p.exists()));
}
