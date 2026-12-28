#![allow(dead_code)]

use iv::collect::{add_commits, collect_local, Collected};
use iv::pack::{build, build_question, DripResult};
use iv::rank::{rank, rank_question};
use std::fs;
use std::path::{Path, PathBuf};
use std::process::{Command, Output};

pub const TASK: &str = "T-20260115-001";
pub const BIN: &str = env!("CARGO_BIN_EXE_iv");

pub fn repo() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("..")
}

pub fn fixture(rel: &str) -> String {
    fs::read_to_string(repo().join("fixtures").join(rel)).unwrap()
}

pub fn studio(rel: &str) -> String {
    fixture(&format!("studio/{rel}"))
}

pub fn copy_dir(from: &Path, to: &Path) {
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

pub struct Src {
    pub tmp: tempfile::TempDir,
    pub root: PathBuf,
}

impl Src {
    pub fn fixture(rel: &str) -> Self {
        let tmp = tempfile::tempdir().unwrap();
        let name = Path::new(rel).file_name().unwrap();
        let root = tmp.path().join(name);
        copy_dir(&repo().join("fixtures").join(rel), &root);
        Src { tmp, root }
    }

    pub fn studio() -> Self {
        Self::fixture("studio")
    }

    pub fn empty() -> Self {
        let tmp = tempfile::tempdir().unwrap();
        let root = tmp.path().join("src");
        fs::create_dir_all(&root).unwrap();
        Src { tmp, root }
    }

    pub fn write(&self, rel: &str, text: &str) {
        let p = self.root.join(rel);
        fs::create_dir_all(p.parent().unwrap()).unwrap();
        fs::write(p, text).unwrap();
    }

    pub fn path(&self) -> &str {
        self.root.to_str().unwrap()
    }

    pub fn out(&self, name: &str) -> String {
        self.tmp.path().join(name).to_str().unwrap().to_string()
    }

    /// Collected fixture with the fixture git log attached.
    pub fn collected(&self) -> Collected {
        let mut c = collect_local(self.path(), "/home/test");
        add_commits(&mut c, &fixture("gitlog.txt"));
        c
    }

    pub fn task_pack(&self, task: &str, budget: u64, explain: bool) -> DripResult {
        let c = self.collected();
        let (d, s) = (c.display.clone(), c.statuses.clone());
        build(task, budget, "studio", &d, s, rank(c, task), explain)
    }

    pub fn question_pack(&self, q: &str, budget: u64, explain: bool) -> DripResult {
        let c = self.collected();
        let (d, s) = (c.display.clone(), c.statuses.clone());
        build_question(q, budget, "studio", &d, s, rank_question(c, q), explain)
    }
}

pub fn iv(args: &[&str]) -> Output {
    Command::new(BIN).args(args).output().unwrap()
}

pub fn code(o: &Output) -> i32 {
    o.status.code().unwrap()
}

pub fn stdout(o: &Output) -> String {
    String::from_utf8_lossy(&o.stdout).into_owned()
}

pub fn stderr(o: &Output) -> String {
    String::from_utf8_lossy(&o.stderr).into_owned()
}

pub fn git(dir: &Path, args: &[&str]) -> String {
    let o = Command::new("git")
        .arg("-C")
        .arg(dir)
        .args([
            "-c",
            "user.name=t",
            "-c",
            "user.email=t@t",
            "-c",
            "commit.gpgsign=false",
        ])
        .args(args)
        .output()
        .unwrap();
    assert!(o.status.success(), "git {args:?}: {}", stderr(&o));
    stdout(&o)
}
