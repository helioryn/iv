#![cfg(unix)]

use std::fs;
use std::os::unix::fs::PermissionsExt;
use std::path::Path;
use std::process::Command;

fn script(path: &Path, body: &str) {
    fs::write(path, format!("#!/bin/sh\n{body}\n")).unwrap();
    fs::set_permissions(path, fs::Permissions::from_mode(0o755)).unwrap();
}

#[test]
fn thread_new_and_run_use_the_drip() {
    let t = tempfile::tempdir().unwrap();
    let root = t.path();
    let repo = root.join("repo");
    fs::create_dir(&repo).unwrap();
    for args in [
        &["init", "-q", "-b", "main"][..],
        &[
            "-c",
            "user.name=t",
            "-c",
            "user.email=t@t",
            "commit",
            "-q",
            "--allow-empty",
            "-m",
            "init",
        ],
    ] {
        assert!(Command::new("git")
            .arg("-C")
            .arg(&repo)
            .args(args)
            .status()
            .unwrap()
            .success());
    }
    let bin = root.join("bin");
    fs::create_dir(&bin).unwrap();
    script(
        &bin.join("iv"),
        r#"for a in "$@"; do case "$a" in --out=*) out="${a#--out=}";; esac; done
printf 'PACK %s\n' "$@" > "$out/context-pack.md"
echo '{}' > "$out/context-pack.json""#,
    );
    let seen = root.join("seen");
    script(
        &bin.join("opencode"),
        &format!("printf '%s' \"$2\" > '{}'\necho done", seen.display()),
    );
    let path = format!("{}:{}", bin.display(), std::env::var("PATH").unwrap());
    let cli = |args: &[&str]| {
        let o = Command::new(env!("CARGO_BIN_EXE_iv-cockpit"))
            .current_dir(root)
            .env("IV_HOME", root.join("home"))
            .env("IV_BIN", bin.join("iv"))
            .env("PATH", &path)
            .args(args)
            .output()
            .unwrap();
        assert!(o.status.success(), "{}", String::from_utf8_lossy(&o.stderr));
        String::from_utf8(o.stdout).unwrap()
    };

    cli(&[
        "project",
        "add",
        "--name",
        "p",
        "--path",
        "repo",
        "--source-root",
        "records",
    ]);
    assert!(cli(&["project", "list"]).contains(repo.to_str().unwrap()));
    let created = cli(&["thread", "new", "--project", "p", "--title", "first"]);
    let tid = created.split_whitespace().nth(2).unwrap().to_string();
    let wt = created.split_whitespace().nth(4).unwrap().to_string();
    let events = cli(&["thread", "events", "--thread", &tid]);
    assert!(events.contains("\"kind\":\"context.drip\"") && events.contains("\"status\":\"ok\""));

    cli(&["thread", "run", "--thread", &tid, "--prompt", "-do it"]);
    let prompt = fs::read_to_string(&seen).unwrap();
    assert!(prompt.starts_with("IV context pack"));
    assert!(prompt.contains("PACK --question=-do it"));
    assert!(prompt.contains(&format!("PACK --source={}/records", repo.display())));
    assert!(prompt.ends_with("-do it"));
    let events = cli(&["thread", "events", "--thread", &tid]);
    assert_eq!(events.matches("context.drip").count(), 2);
    assert!(!events.contains(root.to_str().unwrap()));
    assert_eq!(
        fs::read_dir(Path::new(&wt).join(".iv/packs"))
            .unwrap()
            .count(),
        2
    );

    let out = root.join("out");
    cli(&[
        "context-drip",
        "--project",
        "p",
        "--out",
        out.to_str().unwrap(),
        "--question",
        "-q",
    ]);
    let md = fs::read_to_string(out.join("context-pack.md")).unwrap();
    assert!(md.contains("/records") && md.contains("--question=-q"));
}
