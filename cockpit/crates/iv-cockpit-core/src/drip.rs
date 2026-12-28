use anyhow::{anyhow, Context, Result};
use std::path::{Path, PathBuf};
use std::process::Command;

#[derive(Debug, Clone)]
pub struct DripRequest {
    pub source: PathBuf,
    pub out_dir: PathBuf,
    pub task: Option<String>,
    pub question: Option<String>,
    pub budget: u64,
}

#[derive(Debug, Clone)]
pub struct DripOutcome {
    pub markdown_path: PathBuf,
    pub json_path: PathBuf,
    pub markdown: String,
}

pub fn find_iv_bin() -> Option<PathBuf> {
    if let Ok(p) = std::env::var("IV_BIN") {
        let path = PathBuf::from(p);
        if path.is_file() {
            return Some(path);
        }
    }
    if let Ok(path) = which("iv") {
        return Some(path);
    }
    let mut candidates = Vec::new();
    if let Ok(exe) = std::env::current_exe() {
        if let Some(dir) = exe.parent() {
            candidates.push(dir.join("iv"));
            candidates.push(dir.join("../../../drip/target/debug/iv"));
            candidates.push(dir.join("../../../drip/target/release/iv"));
        }
    }
    candidates.push(PathBuf::from("drip/target/debug/iv"));
    candidates.push(PathBuf::from("drip/target/release/iv"));
    candidates.into_iter().find(|p| p.is_file())
}

fn which(name: &str) -> Result<PathBuf> {
    let path = std::env::var_os("PATH").ok_or_else(|| anyhow!("PATH is not set"))?;
    for dir in std::env::split_paths(&path) {
        let candidate = dir.join(name);
        if candidate.is_file() {
            return Ok(candidate);
        }
    }
    Err(anyhow!("{name} not found on PATH"))
}

pub fn run_drip(req: &DripRequest) -> Result<DripOutcome> {
    let bin = find_iv_bin().ok_or_else(|| {
        anyhow!("iv binary not found; build drip/ or set IV_BIN to the Rust iv executable")
    })?;
    let task = req.task.as_deref().unwrap_or("").trim();
    let question = req.question.as_deref().unwrap_or("").trim();
    if task.is_empty() == question.is_empty() {
        return Err(anyhow!("pass exactly one of task or question"));
    }
    std::fs::create_dir_all(&req.out_dir)?;
    let mut cmd = Command::new(&bin);
    cmd.arg("drip")
        .arg("--budget")
        .arg(req.budget.to_string())
        .arg("--source")
        .arg(&req.source)
        .arg("--out")
        .arg(&req.out_dir);
    if !task.is_empty() {
        cmd.arg("--task").arg(task);
    } else {
        cmd.arg("--question").arg(question);
    }
    let output = cmd
        .output()
        .with_context(|| format!("failed to launch {}", bin.display()))?;
    if !output.status.success() {
        let err = String::from_utf8_lossy(&output.stderr);
        let out = String::from_utf8_lossy(&output.stdout);
        return Err(anyhow!(
            "iv drip exited with {}: {}{}",
            output.status,
            err.trim(),
            out.trim()
        ));
    }
    let markdown_path = req.out_dir.join("context-pack.md");
    let json_path = req.out_dir.join("context-pack.json");
    let markdown = std::fs::read_to_string(&markdown_path)
        .with_context(|| format!("missing {}", markdown_path.display()))?;
    if !json_path.is_file() {
        return Err(anyhow!("missing {}", json_path.display()));
    }
    Ok(DripOutcome {
        markdown_path,
        json_path,
        markdown,
    })
}

pub fn infuse_prompt(pack_markdown: &str, prompt: &str) -> String {
    format!("IV context pack (receipt-backed, budgeted):\n\n{pack_markdown}\n\n---\n\n{prompt}")
}

pub fn default_out_dir(worktree: &Path) -> PathBuf {
    worktree.join(".iv")
}
