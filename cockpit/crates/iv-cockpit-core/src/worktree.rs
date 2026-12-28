use anyhow::{bail, Result};
use std::path::{Path, PathBuf};
use std::process::Command;

pub struct WorktreeManager;

impl WorktreeManager {
    /// Create a git worktree at `dest` on new branch `branch` from `base_ref` in repo at `repo`.
    pub fn create(repo: &Path, dest: &Path, branch: &str, base_ref: &str) -> Result<()> {
        if let Some(parent) = dest.parent() {
            std::fs::create_dir_all(parent)?;
        }
        let out = Command::new("git")
            .arg("-C")
            .arg(repo)
            .arg("worktree")
            .arg("add")
            .arg("-b")
            .arg(branch)
            .arg(dest)
            .arg(base_ref)
            .output()?;
        if !out.status.success() {
            bail!(
                "git worktree add failed: {}",
                String::from_utf8_lossy(&out.stderr)
            );
        }
        Ok(())
    }

    pub fn remove(repo: &Path, dest: &Path, force: bool) -> Result<()> {
        let mut cmd = Command::new("git");
        cmd.arg("-C").arg(repo).arg("worktree").arg("remove");
        if force {
            cmd.arg("--force");
        }
        cmd.arg(dest);
        let out = cmd.output()?;
        if !out.status.success() {
            bail!(
                "git worktree remove failed: {}",
                String::from_utf8_lossy(&out.stderr)
            );
        }
        Ok(())
    }

    pub fn repo_default_branch(repo: &Path) -> Result<String> {
        let out = Command::new("git")
            .arg("-C")
            .arg(repo)
            .arg("symbolic-ref")
            .arg("--short")
            .arg("HEAD")
            .output()?;
        if out.status.success() {
            Ok(String::from_utf8_lossy(&out.stdout).trim().to_string())
        } else {
            Ok("main".to_string())
        }
    }

    pub fn is_git_repo(path: &Path) -> bool {
        PathBuf::from(path).join(".git").exists()
    }
}
