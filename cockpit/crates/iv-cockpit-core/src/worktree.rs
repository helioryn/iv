use anyhow::{bail, Result};
use serde::Serialize;
use std::path::Path;
use std::process::Command;

#[derive(Debug, Clone, Serialize)]
pub struct FileChange {
    pub path: String,
    pub code: String,
}

#[derive(Debug, Clone, Serialize)]
pub struct WorktreeStatus {
    pub branch: String,
    pub default_branch: String,
    pub on_default_branch: bool,
    pub staged: Vec<FileChange>,
    pub unstaged: Vec<FileChange>,
    pub untracked: Vec<String>,
    pub clean: bool,
}

#[derive(Debug, Clone, Serialize)]
pub struct GhPreflight {
    pub available: bool,
    pub authenticated: bool,
    pub version: Option<String>,
    pub error: Option<String>,
}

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
        // Guard: refuse to remove dirty/unpushed worktree unless force explicitly.
        if !force {
            if let Ok(st) = Self::status(dest) {
                if !st.clean {
                    bail!("refusing to remove dirty worktree without force");
                }
                // unpushed check
                if Self::has_unpushed(dest).unwrap_or(false) {
                    bail!("refusing to remove worktree with unpushed commits without force");
                }
            }
        }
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
            // try origin HEAD
            let out2 = Command::new("git")
                .arg("-C")
                .arg(repo)
                .arg("symbolic-ref")
                .arg("refs/remotes/origin/HEAD")
                .output()?;
            if out2.status.success() {
                let s = String::from_utf8_lossy(&out2.stdout).trim().to_string();
                return Ok(s.trim_start_matches("refs/remotes/origin/").to_string());
            }
            Ok("main".to_string())
        }
    }

    pub fn is_git_repo(path: &Path) -> bool {
        path.join(".git").exists()
    }

    pub fn current_branch(wt: &Path) -> Result<String> {
        let out = Command::new("git")
            .arg("-C")
            .arg(wt)
            .arg("rev-parse")
            .arg("--abbrev-ref")
            .arg("HEAD")
            .output()?;
        if !out.status.success() {
            bail!(
                "git rev-parse failed: {}",
                String::from_utf8_lossy(&out.stderr)
            );
        }
        Ok(String::from_utf8_lossy(&out.stdout).trim().to_string())
    }

    pub fn default_branch(wt: &Path) -> Result<String> {
        // try origin HEAD in worktree
        let out = Command::new("git")
            .arg("-C")
            .arg(wt)
            .arg("symbolic-ref")
            .arg("refs/remotes/origin/HEAD")
            .output()?;
        if out.status.success() {
            let s = String::from_utf8_lossy(&out.stdout).trim().to_string();
            let b = s.trim_start_matches("refs/remotes/origin/").to_string();
            if !b.is_empty() {
                return Ok(b);
            }
        }
        // fallback: common names
        for candidate in ["main", "master"] {
            let out = Command::new("git")
                .arg("-C")
                .arg(wt)
                .arg("rev-parse")
                .arg("--verify")
                .arg(candidate)
                .output()?;
            if out.status.success() {
                return Ok(candidate.to_string());
            }
        }
        // fallback to repo_default_branch on parent? use main
        Ok("main".to_string())
    }

    pub fn status(wt: &Path) -> Result<WorktreeStatus> {
        let branch = Self::current_branch(wt).unwrap_or_else(|_| "HEAD".to_string());
        let default_branch = Self::default_branch(wt).unwrap_or_else(|_| "main".to_string());
        let on_default_branch = branch == default_branch;

        let out = Command::new("git")
            .arg("-C")
            .arg(wt)
            .arg("status")
            .arg("--porcelain=v1")
            .arg("-z")
            .output()?;
        if !out.status.success() {
            bail!(
                "git status failed: {}",
                String::from_utf8_lossy(&out.stderr)
            );
        }
        let raw = String::from_utf8_lossy(&out.stdout);
        // parse NUL-separated records
        let mut staged = Vec::new();
        let mut unstaged = Vec::new();
        let mut untracked = Vec::new();
        // -z output: "XY path\0" possibly with rename "XY orig\0path\0"
        for rec in raw.split('\0') {
            if rec.is_empty() {
                continue;
            }
            if rec.len() < 3 {
                continue;
            }
            let xy = &rec[0..2];
            let path = rec[3..].to_string();
            let x = xy.chars().nth(0).unwrap_or(' ');
            let y = xy.chars().nth(1).unwrap_or(' ');
            if xy == "??" {
                untracked.push(path);
                continue;
            }
            if x != ' ' && x != '?' {
                staged.push(FileChange {
                    path: path.clone(),
                    code: x.to_string(),
                });
            }
            if y != ' ' && y != '?' {
                unstaged.push(FileChange {
                    path,
                    code: y.to_string(),
                });
            }
        }
        let clean = staged.is_empty() && unstaged.is_empty() && untracked.is_empty();
        Ok(WorktreeStatus {
            branch,
            default_branch,
            on_default_branch,
            staged,
            unstaged,
            untracked,
            clean,
        })
    }

    pub fn diff(wt: &Path, staged: bool, path: Option<&str>) -> Result<String> {
        let mut cmd = Command::new("git");
        cmd.arg("-C").arg(wt).arg("diff");
        if staged {
            cmd.arg("--cached");
        }
        if let Some(p) = path {
            cmd.arg("--").arg(p);
        }
        let out = cmd.output()?;
        if !out.status.success() {
            bail!("git diff failed: {}", String::from_utf8_lossy(&out.stderr));
        }
        Ok(String::from_utf8_lossy(&out.stdout).to_string())
    }

    pub fn diff_stat(wt: &Path) -> Result<String> {
        let out = Command::new("git")
            .arg("-C")
            .arg(wt)
            .arg("diff")
            .arg("--stat")
            .output()?;
        if !out.status.success() {
            bail!(
                "git diff --stat failed: {}",
                String::from_utf8_lossy(&out.stderr)
            );
        }
        Ok(String::from_utf8_lossy(&out.stdout).to_string())
    }

    pub fn has_unpushed(wt: &Path) -> Result<bool> {
        // compare HEAD to upstream
        let out = Command::new("git")
            .arg("-C")
            .arg(wt)
            .arg("rev-list")
            .arg("--count")
            .arg("@{u}..HEAD")
            .output()?;
        if !out.status.success() {
            // no upstream -> consider unpushed if there are commits? treat as unpushed true only if commits exist
            return Ok(false);
        }
        let n: i64 = String::from_utf8_lossy(&out.stdout)
            .trim()
            .parse()
            .unwrap_or(0);
        Ok(n > 0)
    }

    pub fn commit(wt: &Path, message: &str) -> Result<String> {
        if message.trim().is_empty() {
            bail!("empty commit message");
        }
        let branch = Self::current_branch(wt)?;
        let default_branch = Self::default_branch(wt)?;
        if branch == default_branch {
            bail!("refusing to commit to default branch ({})", default_branch);
        }
        // stage all
        let add = Command::new("git")
            .arg("-C")
            .arg(wt)
            .arg("add")
            .arg("-A")
            .output()?;
        if !add.status.success() {
            bail!("git add failed: {}", String::from_utf8_lossy(&add.stderr));
        }
        let out = Command::new("git")
            .arg("-C")
            .arg(wt)
            .arg("commit")
            .arg("-m")
            .arg(message)
            .output()?;
        if !out.status.success() {
            bail!(
                "git commit failed: {}",
                String::from_utf8_lossy(&out.stderr)
            );
        }
        // return new HEAD sha
        let sha = Command::new("git")
            .arg("-C")
            .arg(wt)
            .arg("rev-parse")
            .arg("HEAD")
            .output()?;
        Ok(String::from_utf8_lossy(&sha.stdout).trim().to_string())
    }

    pub fn push(wt: &Path, remote: Option<&str>, branch: Option<&str>, force: bool) -> Result<()> {
        if force {
            bail!("refusing force push");
        }
        let cur_branch = Self::current_branch(wt)?;
        let default_branch = Self::default_branch(wt)?;
        if cur_branch == default_branch {
            bail!("refusing to push default branch ({})", default_branch);
        }
        let remote = remote.unwrap_or("origin");
        let mut cmd = Command::new("git");
        cmd.arg("-C").arg(wt).arg("push").arg(remote);
        if let Some(b) = branch {
            cmd.arg(b);
        } else {
            cmd.arg("HEAD");
        }
        // never force flags
        let out = cmd.output()?;
        if !out.status.success() {
            bail!("git push failed: {}", String::from_utf8_lossy(&out.stderr));
        }
        Ok(())
    }

    pub fn gh_preflight() -> GhPreflight {
        // available?
        let ver = Command::new("gh").arg("--version").output();
        match ver {
            Ok(o) if o.status.success() => {
                let version = String::from_utf8_lossy(&o.stdout).trim().to_string();
                // auth status
                let auth = Command::new("gh").arg("auth").arg("status").output();
                match auth {
                    Ok(a) if a.status.success() => GhPreflight {
                        available: true,
                        authenticated: true,
                        version: Some(version),
                        error: None,
                    },
                    Ok(a) => GhPreflight {
                        available: true,
                        authenticated: false,
                        version: Some(version),
                        error: Some(String::from_utf8_lossy(&a.stderr).trim().to_string()),
                    },
                    Err(e) => GhPreflight {
                        available: true,
                        authenticated: false,
                        version: Some(version),
                        error: Some(e.to_string()),
                    },
                }
            }
            Ok(o) => GhPreflight {
                available: false,
                authenticated: false,
                version: None,
                error: Some(String::from_utf8_lossy(&o.stderr).trim().to_string()),
            },
            Err(e) => GhPreflight {
                available: false,
                authenticated: false,
                version: None,
                error: Some(e.to_string()),
            },
        }
    }

    pub fn create_pr(wt: &Path, title: &str, body: &str) -> Result<String> {
        let pf = Self::gh_preflight();
        if !pf.available {
            bail!("gh not available: {}", pf.error.unwrap_or_default());
        }
        if !pf.authenticated {
            bail!("gh not authenticated: {}", pf.error.unwrap_or_default());
        }
        if title.trim().is_empty() {
            bail!("empty PR title");
        }
        let out = Command::new("gh")
            .arg("pr")
            .arg("create")
            .arg("--title")
            .arg(title)
            .arg("--body")
            .arg(body)
            .current_dir(wt)
            .output()?;
        if !out.status.success() {
            bail!(
                "gh pr create failed: {}",
                String::from_utf8_lossy(&out.stderr)
            );
        }
        // gh prints URL
        let url = String::from_utf8_lossy(&out.stdout).trim().to_string();
        if url.is_empty() {
            // try stderr
            let u = String::from_utf8_lossy(&out.stderr).trim().to_string();
            return Ok(u);
        }
        Ok(url)
    }
}
