#![cfg(unix)]

use iv_cockpit_core::{Database, Project, Thread};
use std::fs;
use std::os::unix::fs::PermissionsExt;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::time::Duration;

fn script(path: &Path, body: &str) {
    fs::write(path, format!("#!/bin/sh\n{body}\n")).unwrap();
    fs::set_permissions(path, fs::Permissions::from_mode(0o755)).unwrap();
}

fn cli(root: &Path, args: &[&str]) -> Command {
    let bin = root.join("bin");
    let mut cmd = Command::new(env!("CARGO_BIN_EXE_iv-cockpit"));
    cmd.env("IV_HOME", root.join("home"))
        .env("IV_BIN", bin.join("iv"))
        .env(
            "PATH",
            format!("{}:{}", bin.display(), std::env::var("PATH").unwrap()),
        )
        .args(args);
    cmd
}

fn read_pid(path: &Path) -> u32 {
    for _ in 0..300 {
        if let Ok(pid) = fs::read_to_string(path).unwrap_or_default().trim().parse() {
            return pid;
        }
        std::thread::sleep(Duration::from_millis(30));
    }
    panic!("no pid in {}", path.display());
}

fn alive(pid: u32) -> bool {
    let out = Command::new("ps")
        .args(["-o", "stat=", "-p", &pid.to_string()])
        .output()
        .unwrap();
    let stat = String::from_utf8_lossy(&out.stdout);
    let stat = stat.trim();
    !stat.is_empty() && !stat.starts_with('Z')
}

fn status(db: &Database) -> (String, String) {
    db.conn
        .query_row(
            "SELECT id, status FROM session ORDER BY started_at DESC LIMIT 1",
            [],
            |r| Ok((r.get(0)?, r.get(1)?)),
        )
        .unwrap()
}

#[test]
fn thread_run_lifecycle() {
    let t = tempfile::tempdir().unwrap();
    let root: PathBuf = t.path().into();
    let wt = root.join("wt");
    let bin = root.join("bin");
    fs::create_dir(&wt).unwrap();
    fs::create_dir(&bin).unwrap();
    script(
        &bin.join("iv"),
        r#"for a in "$@"; do case "$a" in --out=*) out="${a#--out=}";; esac; done
echo PACK > "$out/context-pack.md"; echo '{}' > "$out/context-pack.json""#,
    );
    let db = Database::open(&root.join("home/cockpit.sqlite")).unwrap();
    let p = Project::add(&db.conn, "p", root.to_str().unwrap(), "main").unwrap();
    let tid = Thread::create(
        &db.conn,
        &p.id,
        "t",
        Some(wt.to_str().unwrap().into()),
        None,
        None,
    )
    .unwrap()
    .id;
    let run = ["thread", "run", "--thread", tid.as_str(), "--prompt", "go"];

    script(&bin.join("opencode"), "echo broken >&2\nexit 2");
    let out = cli(&root, &run).output().unwrap();
    assert!(!out.status.success());
    assert!(String::from_utf8_lossy(&out.stderr).contains("broken"));
    let (sid, st) = status(&db);
    assert_eq!(st, "failed");
    let out = cli(&root, &["session", "stop", "--session", &sid])
        .output()
        .unwrap();
    assert!(!out.status.success());
    assert_eq!(status(&db).1, "failed");

    let pidfile = root.join("pid");
    let got = root.join("got");
    script(
        &bin.join("opencode"),
        &format!(
            "trap 'echo int > \"{}\"; exit 130' INT\nsleep 60 &\necho $! > '{}'\nwait",
            got.display(),
            pidfile.display()
        ),
    );
    let mut child = cli(&root, &run)
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn()
        .unwrap();
    let harness_child = read_pid(&pidfile);
    let second = cli(&root, &run).output().unwrap();
    assert!(!second.status.success());
    assert!(String::from_utf8_lossy(&second.stderr).contains("already running"));
    assert_eq!(status(&db).1, "running");

    assert!(Command::new("kill")
        .args(["-INT", &child.id().to_string()])
        .status()
        .unwrap()
        .success());
    assert_eq!(child.wait().unwrap().code(), Some(130));
    assert_eq!(fs::read_to_string(&got).unwrap().trim(), "int");
    assert_eq!(status(&db).1, "stopped");
    for _ in 0..100 {
        if !alive(harness_child) {
            return;
        }
        std::thread::sleep(Duration::from_millis(30));
    }
    panic!("harness child survived");
}
