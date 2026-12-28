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
        Self::default_branch(repo)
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
            .arg("--untracked-files=all")
            .output()?;
        if !out.status.success() {
            bail!(
                "git status failed: {}",
                String::from_utf8_lossy(&out.stderr)
            );
        }
        let raw = String::from_utf8_lossy(&out.stdout);
        let mut staged = Vec::new();
        let mut unstaged = Vec::new();
        let mut untracked = Vec::new();
        // porcelain v1 -z: "XY path\0"; rename/copy is "XY orig\0path\0"
        let recs: Vec<&str> = raw.split('\0').filter(|r| !r.is_empty()).collect();
        let mut i = 0;
        while i < recs.len() {
            let rec = recs[i];
            if rec.len() < 3 {
                i += 1;
                continue;
            }
            let xy = &rec[0..2];
            let mut path = rec[3..].to_string();
            let x = xy.chars().next().unwrap_or(' ');
            let y = xy.chars().nth(1).unwrap_or(' ');
            if (x == 'R' || x == 'C' || y == 'R' || y == 'C') && i + 1 < recs.len() {
                path = recs[i + 1].to_string();
                i += 1;
            }
            if is_iv_path(&path) {
                i += 1;
                continue;
            }
            if xy == "??" {
                untracked.push(path);
                i += 1;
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
            i += 1;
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
        cmd.arg("--");
        match path {
            Some(p) if is_iv_path(p) => return Ok(String::new()),
            Some(p) => cmd.arg(format!(":(literal){p}")),
            None => cmd.arg(":/"),
        };
        cmd.args(EXCLUDE_IV);
        let out = cmd.output()?;
        if !out.status.success() {
            bail!("git diff failed: {}", String::from_utf8_lossy(&out.stderr));
        }
        Ok(iv_adapter::redact_text(&String::from_utf8_lossy(
            &out.stdout,
        )))
    }

    pub fn diff_untracked(wt: &Path, path: Option<&str>) -> Result<String> {
        let st = Self::status(wt)?;
        let mut out = String::new();
        for p in st.untracked {
            if let Some(filter) = path {
                if is_iv_path(filter) {
                    return Ok(String::new());
                }
                if p != filter && !p.starts_with(&format!("{filter}/")) {
                    continue;
                }
            }
            if is_iv_path(&p) {
                continue;
            }
            let full = wt.join(&p);
            if full.is_dir() {
                continue;
            }
            let diff = Command::new("git")
                .arg("-C")
                .arg(wt)
                .arg("diff")
                .arg("--no-index")
                .arg("--")
                .arg("/dev/null")
                .arg(&p)
                .output()?;
            // --no-index returns 1 when files differ, which is expected.
            out.push_str(&String::from_utf8_lossy(&diff.stdout));
        }
        Ok(iv_adapter::redact_text(&out))
    }

    pub fn diff_stat(wt: &Path) -> Result<String> {
        let out = Command::new("git")
            .arg("-C")
            .arg(wt)
            .arg("diff")
            .arg("--stat")
            .args(["--", ":/"])
            .args(EXCLUDE_IV)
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
            // No upstream: treat commits not on the default branch as unpushed.
            let default_branch = Self::default_branch(wt).unwrap_or_else(|_| "main".to_string());
            let range = format!("{}..HEAD", default_branch);
            let out2 = Command::new("git")
                .arg("-C")
                .arg(wt)
                .arg("rev-list")
                .arg("--count")
                .arg(&range)
                .output()?;
            if !out2.status.success() {
                return Ok(true);
            }
            let n: i64 = String::from_utf8_lossy(&out2.stdout)
                .trim()
                .parse()
                .unwrap_or(1);
            return Ok(n > 0);
        }
        let n: i64 = String::from_utf8_lossy(&out.stdout)
            .trim()
            .parse()
            .unwrap_or(0);
        Ok(n > 0)
    }

    pub fn commit(wt: &Path, message: &str) -> Result<String> {
        Self::commit_on(wt, message, None)
    }

    pub fn commit_on(wt: &Path, message: &str, project_default: Option<&str>) -> Result<String> {
        if message.trim().is_empty() {
            bail!("empty commit message");
        }
        if iv_adapter::contains_secret(message) {
            bail!("refusing to commit: secret material in commit message");
        }
        let branch = Self::current_branch(wt)?;
        let default_branch = resolve_default_branch(wt, project_default)?;
        if branch == default_branch {
            bail!("refusing to commit to default branch ({})", default_branch);
        }
        // Refuse already-staged .iv files before `git add`, which would otherwise drop
        // them from the index because they are excluded.
        if staged_names_include_iv(wt)? {
            bail!("refusing to commit: .iv/ files are staged");
        }
        // stage all except IV's own files, then scan the index so untracked directories
        // and already-staged files are both covered.
        let add = Command::new("git")
            .arg("-C")
            .arg(wt)
            .arg("add")
            .arg("-A")
            .args(["--", ":/"])
            .args(EXCLUDE_IV)
            .output()?;
        if !add.status.success() {
            bail!("git add failed: {}", String::from_utf8_lossy(&add.stderr));
        }
        let staged = Command::new("git")
            .arg("-C")
            .arg(wt)
            .args(["diff", "--cached", "--name-only", "-z"])
            .output()?;
        if !staged.status.success() {
            bail!(
                "git diff failed: {}",
                String::from_utf8_lossy(&staged.stderr)
            );
        }
        if String::from_utf8_lossy(&staged.stdout)
            .split('\0')
            .any(is_iv_path)
        {
            bail!("refusing to commit: .iv/ files are staged");
        }
        if staged_index_contains_secret(wt)? {
            bail!("refusing to commit: secret material in worktree changes");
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
                iv_adapter::redact_text(&String::from_utf8_lossy(&out.stderr))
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
        Self::push_on(wt, remote, branch, force, None)
    }

    pub fn push_on(
        wt: &Path,
        remote: Option<&str>,
        branch: Option<&str>,
        force: bool,
        project_default: Option<&str>,
    ) -> Result<()> {
        if force {
            bail!("refusing force push");
        }
        let cur_branch = Self::current_branch(wt)?;
        let default_branch = resolve_default_branch(wt, project_default)?;
        if cur_branch == default_branch {
            bail!("refusing to push default branch ({})", default_branch);
        }
        if let Some(b) = branch {
            reject_unsafe_push_ref(b, &cur_branch, &default_branch)?;
        }
        refuse_iv_commits(wt, &default_branch)?;
        let remote = remote.unwrap_or("origin");
        if !configured_remote(wt, remote)? {
            bail!("refusing unknown remote name");
        }
        let mut cmd = Command::new("git");
        cmd.arg("-C").arg(wt).arg("push").arg(remote).arg("HEAD");
        // never force flags; always push current HEAD, never an arbitrary dest ref
        let out = cmd.output()?;
        if !out.status.success() {
            bail!(
                "git push failed: {}",
                iv_adapter::redact_text(&String::from_utf8_lossy(&out.stderr))
            );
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
                        error: Some(iv_adapter::redact_text(
                            String::from_utf8_lossy(&a.stderr).trim(),
                        )),
                    },
                    Err(e) => GhPreflight {
                        available: true,
                        authenticated: false,
                        version: Some(version),
                        error: Some(iv_adapter::redact_text(&e.to_string())),
                    },
                }
            }
            Ok(o) => GhPreflight {
                available: false,
                authenticated: false,
                version: None,
                error: Some(iv_adapter::redact_text(
                    String::from_utf8_lossy(&o.stderr).trim(),
                )),
            },
            Err(e) => GhPreflight {
                available: false,
                authenticated: false,
                version: None,
                error: Some(iv_adapter::redact_text(&e.to_string())),
            },
        }
    }

    pub fn head_sha(wt: &Path) -> Result<String> {
        let out = Command::new("git")
            .arg("-C")
            .arg(wt)
            .arg("rev-parse")
            .arg("HEAD")
            .output()?;
        if !out.status.success() {
            bail!(
                "git rev-parse HEAD failed: {}",
                String::from_utf8_lossy(&out.stderr)
            );
        }
        Ok(String::from_utf8_lossy(&out.stdout).trim().to_string())
    }

    /// Isolated detached checkout for independent review. Files are marked read-only.
    pub fn create_readonly_checkout(repo: &Path, dest: &Path, sha: &str) -> Result<()> {
        if dest.exists() {
            Self::restore_writable_checkout(dest)?;
            Self::remove(repo, dest, true)?;
        }
        if let Some(parent) = dest.parent() {
            std::fs::create_dir_all(parent)?;
        }
        let out = Command::new("git")
            .arg("-C")
            .arg(repo)
            .arg("worktree")
            .arg("add")
            .arg("--detach")
            .arg(dest)
            .arg(sha)
            .output()?;
        if !out.status.success() {
            bail!(
                "git worktree add --detach failed: {}",
                String::from_utf8_lossy(&out.stderr)
            );
        }
        make_tree_readonly(dest)?;
        Ok(())
    }

    pub fn is_readonly_checkout(path: &Path) -> bool {
        let probe = path.join("README.md");
        if probe.exists() {
            return probe
                .metadata()
                .map(|m| m.permissions().readonly())
                .unwrap_or(false);
        }
        path.metadata()
            .map(|m| m.permissions().readonly())
            .unwrap_or(false)
    }

    /// Explicit merge only. Never passes `--auto`. Caller must already have passed the review gate.
    pub fn merge_pr(wt: &Path, match_head: Option<&str>) -> Result<String> {
        let pf = Self::gh_preflight();
        if !pf.available {
            bail!("gh not available: {}", pf.error.unwrap_or_default());
        }
        if !pf.authenticated {
            bail!("gh not authenticated: {}", pf.error.unwrap_or_default());
        }
        refuse_iv_commits(wt, &Self::default_branch(wt)?)?;
        let mut cmd = Command::new("gh");
        cmd.arg("pr").arg("merge").arg("--merge").current_dir(wt);
        if let Some(sha) = match_head {
            if !sha.is_empty() {
                cmd.arg("--match-head-commit").arg(sha);
            }
        }
        let out = cmd.output()?;
        if !out.status.success() {
            bail!(
                "gh pr merge failed: {}",
                iv_adapter::redact_text(&String::from_utf8_lossy(&out.stderr))
            );
        }
        Ok(String::from_utf8_lossy(&out.stdout).trim().to_string())
    }

    /// Restore write permission on a review checkout without following symlinks.
    pub fn restore_writable_checkout(root: &Path) -> Result<()> {
        set_tree_mode(root, false)
    }

    /// Read GitHub check rollup for the current branch PR. Never trusts a client-supplied status.
    /// `expected_sha` must match `headRefOid`; otherwise the status is `unknown`.
    pub fn pr_checks_status(wt: &Path, expected_sha: &str) -> Result<String> {
        let pf = Self::gh_preflight();
        if !pf.available {
            bail!("gh not available: {}", pf.error.unwrap_or_default());
        }
        if !pf.authenticated {
            bail!("gh not authenticated: {}", pf.error.unwrap_or_default());
        }
        let out = Command::new("gh")
            .args(["pr", "view", "--json", "statusCheckRollup,headRefOid"])
            .current_dir(wt)
            .output()?;
        if !out.status.success() {
            bail!(
                "gh pr view failed: {}",
                iv_adapter::redact_text(&String::from_utf8_lossy(&out.stderr))
            );
        }
        let parsed: serde_json::Value = serde_json::from_slice(&out.stdout)?;
        let oid = parsed
            .get("headRefOid")
            .and_then(|v| v.as_str())
            .unwrap_or("");
        if expected_sha.is_empty() || oid != expected_sha {
            return Ok("unknown".into());
        }
        Ok(classify_check_rollup(parsed.get("statusCheckRollup")))
    }

    pub fn create_pr(wt: &Path, title: &str, body: &str) -> Result<String> {
        Self::create_pr_on(wt, title, body, None)
    }

    pub fn create_pr_on(
        wt: &Path,
        title: &str,
        body: &str,
        project_default: Option<&str>,
    ) -> Result<String> {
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
        if iv_adapter::contains_secret(title) || iv_adapter::contains_secret(body) {
            bail!("refusing to create PR: secret material in title or body");
        }
        let branch = Self::current_branch(wt)?;
        let default_branch = resolve_default_branch(wt, project_default)?;
        if branch == default_branch {
            bail!(
                "refusing to create PR from default branch ({})",
                default_branch
            );
        }
        refuse_iv_commits(wt, &default_branch)?;
        // Never pass merge/auto-merge flags. PR creation is not a merge path.
        let out = Command::new("gh")
            .arg("pr")
            .arg("create")
            .arg("--base")
            .arg(&default_branch)
            .arg("--title")
            .arg(title)
            .arg("--body")
            .arg(body)
            .current_dir(wt)
            .output()?;
        if !out.status.success() {
            bail!(
                "gh pr create failed: {}",
                iv_adapter::redact_text(&String::from_utf8_lossy(&out.stderr))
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

fn resolve_default_branch(wt: &Path, project_default: Option<&str>) -> Result<String> {
    if let Some(d) = project_default {
        if !d.trim().is_empty() {
            return Ok(d.trim().to_string());
        }
    }
    WorktreeManager::default_branch(wt)
}

fn reject_unsafe_push_ref(spec: &str, cur_branch: &str, default_branch: &str) -> Result<()> {
    let trimmed = spec.trim();
    if trimmed.starts_with('+')
        || trimmed.contains("--force")
        || trimmed.eq_ignore_ascii_case("-f")
        || trimmed.contains("--force-with-lease")
    {
        bail!("refusing force push");
    }
    let dest = trimmed
        .rsplit_once(':')
        .map(|(_, d)| d)
        .unwrap_or(trimmed)
        .trim_start_matches("refs/heads/");
    if dest == default_branch {
        bail!("refusing to push default branch ({})", default_branch);
    }
    if dest != cur_branch && dest != "HEAD" {
        bail!("refusing to push a branch other than the current thread branch");
    }
    Ok(())
}

fn make_tree_readonly(root: &Path) -> Result<()> {
    set_tree_mode(root, true)
}

fn set_tree_mode(root: &Path, readonly: bool) -> Result<()> {
    fn walk(path: &Path, readonly: bool) -> Result<()> {
        let meta = std::fs::symlink_metadata(path)?;
        if meta.file_type().is_symlink() {
            return Ok(());
        }
        if meta.is_dir() {
            for entry in std::fs::read_dir(path)? {
                let entry = entry?;
                let p = entry.path();
                if p.file_name().and_then(|n| n.to_str()) == Some(".git") {
                    continue;
                }
                walk(&p, readonly)?;
            }
        }
        let mut perms = meta.permissions();
        perms.set_readonly(readonly);
        std::fs::set_permissions(path, perms)?;
        Ok(())
    }
    walk(root, readonly)
}

fn classify_check_rollup(rollup: Option<&serde_json::Value>) -> String {
    let Some(serde_json::Value::Array(items)) = rollup else {
        return "unknown".into();
    };
    if items.is_empty() {
        return "unknown".into();
    }
    let mut pending = false;
    for item in items {
        let conclusion = item
            .get("conclusion")
            .and_then(|v| v.as_str())
            .unwrap_or("")
            .to_ascii_uppercase();
        let status = item
            .get("status")
            .and_then(|v| v.as_str())
            .or_else(|| item.get("state").and_then(|v| v.as_str()))
            .unwrap_or("")
            .to_ascii_uppercase();
        if matches!(
            conclusion.as_str(),
            "FAILURE" | "CANCELLED" | "TIMED_OUT" | "ACTION_REQUIRED" | "STARTUP_FAILURE"
        ) || matches!(status.as_str(), "FAILURE" | "ERROR" | "FAILED")
        {
            return "fail".into();
        }
        if conclusion.is_empty()
            && !matches!(
                status.as_str(),
                "SUCCESS" | "COMPLETED" | "NEUTRAL" | "SKIPPED"
            )
        {
            pending = true;
        }
        if matches!(
            status.as_str(),
            "PENDING" | "QUEUED" | "IN_PROGRESS" | "WAITING" | "REQUESTED"
        ) {
            pending = true;
        }
        if !conclusion.is_empty()
            && !matches!(conclusion.as_str(), "SUCCESS" | "NEUTRAL" | "SKIPPED")
        {
            pending = true;
        }
    }
    if pending {
        "pending".into()
    } else {
        "green".into()
    }
}

fn configured_remote(wt: &Path, remote: &str) -> Result<bool> {
    if remote.is_empty()
        || remote.starts_with('-')
        || remote.contains(['/', '\\', ':', '\n', '\r', '\0'])
    {
        return Ok(false);
    }
    let out = Command::new("git")
        .arg("-C")
        .arg(wt)
        .args(["remote"])
        .output()?;
    if !out.status.success() {
        bail!(
            "git remote failed: {}",
            iv_adapter::redact_text(&String::from_utf8_lossy(&out.stderr))
        );
    }
    Ok(String::from_utf8_lossy(&out.stdout)
        .lines()
        .any(|name| name == remote))
}

fn staged_names_include_iv(wt: &Path) -> Result<bool> {
    let staged = Command::new("git")
        .arg("-C")
        .arg(wt)
        .args(["diff", "--cached", "--name-only", "-z"])
        .output()?;
    if !staged.status.success() {
        bail!(
            "git diff failed: {}",
            String::from_utf8_lossy(&staged.stderr)
        );
    }
    Ok(String::from_utf8_lossy(&staged.stdout)
        .split('\0')
        .any(is_iv_path))
}

fn staged_index_contains_secret(wt: &Path) -> Result<bool> {
    let diff = Command::new("git")
        .arg("-C")
        .arg(wt)
        .args(["diff", "--cached", "-U0", "--", ":/"])
        .args(EXCLUDE_IV)
        .output()?;
    if !diff.status.success() {
        bail!(
            "git diff --cached failed: {}",
            String::from_utf8_lossy(&diff.stderr)
        );
    }
    Ok(iv_adapter::contains_secret(&added_diff_text(
        &String::from_utf8_lossy(&diff.stdout),
    )))
}

fn added_diff_text(diff: &str) -> String {
    let mut out = String::new();
    for line in diff.lines() {
        if line.starts_with("+++") || line.starts_with("---") {
            continue;
        }
        if let Some(rest) = line.strip_prefix('+') {
            out.push_str(rest);
            out.push('\n');
        }
    }
    out
}

const IV_PATHS: [&str; 4] = [
    ":(top,glob)**/.iv",
    ":(top,glob)**/.iv/**",
    ":(top,glob)**/.iv-index.json",
    ":(top,glob)**/.iv.tmp-*/**",
];

const EXCLUDE_IV: [&str; 4] = [
    ":(top,exclude,glob)**/.iv",
    ":(top,exclude,glob)**/.iv/**",
    ":(top,exclude,glob)**/.iv-index.json",
    ":(top,exclude,glob)**/.iv.tmp-*/**",
];

/// Whether `path` is inside IV's private `.iv/` directory or is one of its cache files.
pub fn is_iv_path(path: &str) -> bool {
    path.split(['/', '\\'])
        .any(|c| c == ".iv" || c == ".iv-index.json" || c.starts_with(".iv.tmp-"))
}

/// Refuse to publish commits on this branch that touch IV's private files.
fn refuse_iv_commits(wt: &Path, default_branch: &str) -> Result<()> {
    let range = format!("{default_branch}..HEAD");
    let out = Command::new("git")
        .arg("-C")
        .arg(wt)
        .args(["log", "-1", "--format=%H", &range, "--"])
        .args(IV_PATHS)
        .output()?;
    if !out.status.success() {
        bail!(
            "git log failed: {}",
            iv_adapter::redact_text(&String::from_utf8_lossy(&out.stderr))
        );
    }
    if !out.stdout.is_empty() {
        bail!("refusing to publish: branch contains .iv/ files");
    }
    Ok(())
}

/// Exclusive hold on a worktree, shared by sessions and git actions across processes.
#[derive(Debug)]
pub struct WorktreeLock {
    _file: std::fs::File,
}

impl WorktreeLock {
    /// Take the lock for `wt`. Returns `None` when `wt` is not a git worktree.
    pub fn acquire(wt: &Path) -> Result<Option<Self>> {
        if !wt.join(".git").exists() {
            return Ok(None);
        }
        let out = Command::new("git")
            .arg("-C")
            .arg(wt)
            .args(["rev-parse", "--absolute-git-dir"])
            .output()?;
        if !out.status.success() {
            bail!(
                "git rev-parse failed: {}",
                String::from_utf8_lossy(&out.stderr)
            );
        }
        let dir = std::path::PathBuf::from(String::from_utf8_lossy(&out.stdout).trim());
        let file = std::fs::OpenOptions::new()
            .create(true)
            .truncate(false)
            .write(true)
            .open(dir.join("iv-worktree.lock"))?;
        match file.try_lock() {
            Ok(()) => Ok(Some(Self { _file: file })),
            Err(std::fs::TryLockError::WouldBlock) => {
                bail!("worktree is busy with a session or git action")
            }
            Err(std::fs::TryLockError::Error(e)) => Err(e.into()),
        }
    }
}
