//! Bridge to the Rust `iv` context drip CLI.

use anyhow::{anyhow, bail, Context, Result};
use iv_adapter::{EventType, NormalizedEvent};
use rusqlite::Connection;
use std::ffi::{OsStr, OsString};
use std::fs;
use std::io::{self, Read, Write};
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::time::{Duration, Instant};

pub const DEFAULT_BUDGET: u64 = 4000;
pub const DRIP_TIMEOUT: Duration = Duration::from_secs(60);
/// Number of per-run packs kept under a worktree's `.iv/packs/`.
pub const MAX_PACKS: usize = 20;
const IV_NAME: &str = if cfg!(windows) { "iv.exe" } else { "iv" };
const OUTPUTS: [&str; 2] = ["context-pack.md", "context-pack.json"];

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

/// How to run `iv`: which binary and for how long.
#[derive(Debug, Clone)]
pub struct DripRunner {
    pub bin: PathBuf,
    pub timeout: Duration,
}

impl DripRunner {
    pub fn from_env() -> Result<Self> {
        Ok(Self {
            bin: find_iv_bin()?,
            timeout: DRIP_TIMEOUT,
        })
    }
}

fn is_executable(path: &Path) -> bool {
    let Ok(meta) = fs::metadata(path) else {
        return false;
    };
    if !meta.is_file() {
        return false;
    }
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        meta.permissions().mode() & 0o111 != 0
    }
    #[cfg(not(unix))]
    {
        true
    }
}

pub fn find_iv_bin() -> Result<PathBuf> {
    resolve_iv_bin(
        std::env::var_os("IV_BIN"),
        std::env::current_exe().ok().as_deref(),
        std::env::var_os("PATH").as_deref(),
    )
}

/// Lookup order: `IV_BIN` (an error when set but unusable), the `drip/` build of the IV checkout
/// the running executable lives in, an `iv` beside the executable, then absolute `PATH` entries.
pub fn resolve_iv_bin(
    iv_bin: Option<OsString>,
    exe: Option<&Path>,
    path_var: Option<&OsStr>,
) -> Result<PathBuf> {
    if let Some(p) = iv_bin {
        let path = PathBuf::from(p);
        if path.as_os_str().is_empty() || !is_executable(&path) {
            bail!("IV_BIN does not point to an executable file");
        }
        return Ok(std::path::absolute(path)?);
    }
    if let Some(exe) = exe.filter(|e| e.is_absolute()) {
        let checkout = exe.ancestors().skip(1).find(|d| {
            d.join("drip/Cargo.toml").is_file() && d.join("cockpit/Cargo.toml").is_file()
        });
        if let Some(root) = checkout {
            let newest = ["release", "debug"]
                .iter()
                .map(|profile| root.join("drip/target").join(profile).join(IV_NAME))
                .filter(|p| is_executable(p))
                .max_by_key(|p| fs::metadata(p).and_then(|m| m.modified()).ok());
            if let Some(p) = newest {
                return Ok(p);
            }
        }
        if let Some(sibling) = exe.parent().map(|d| d.join(IV_NAME)) {
            if is_executable(&sibling) {
                return Ok(sibling);
            }
        }
    }
    if let Some(path_var) = path_var {
        for dir in std::env::split_paths(path_var) {
            let candidate = dir.join(IV_NAME);
            if dir.is_absolute() && is_executable(&candidate) {
                return Ok(candidate);
            }
        }
    }
    Err(anyhow!(
        "iv binary not found; build drip/ or set IV_BIN to the Rust iv executable"
    ))
}

/// Refuse anything at `path` that is not a real directory. Returns whether it exists.
fn check_dir(path: &Path) -> Result<bool> {
    match fs::symlink_metadata(path) {
        Ok(m) if m.file_type().is_dir() => Ok(true),
        Ok(_) => bail!("refusing symlinked or non-directory drip output directory"),
        Err(e) if e.kind() == io::ErrorKind::NotFound => Ok(false),
        Err(e) => Err(e.into()),
    }
}

fn check_file(path: &Path) -> Result<bool> {
    match fs::symlink_metadata(path) {
        Ok(m) if m.file_type().is_file() => Ok(true),
        Ok(_) => bail!("refusing symlinked or non-regular drip output file"),
        Err(e) if e.kind() == io::ErrorKind::NotFound => Ok(false),
        Err(e) => Err(e.into()),
    }
}

fn flag(name: &str, value: &OsStr) -> OsString {
    let mut arg = OsString::from(format!("--{name}="));
    arg.push(value);
    arg
}

pub fn run_drip(req: &DripRequest) -> Result<DripOutcome> {
    run_drip_with(&DripRunner::from_env()?, req)
}

pub fn run_drip_with(runner: &DripRunner, req: &DripRequest) -> Result<DripOutcome> {
    run_drip_cancellable(runner, req, &|| false)
}

fn run_drip_cancellable(
    runner: &DripRunner,
    req: &DripRequest,
    cancelled: &dyn Fn() -> bool,
) -> Result<DripOutcome> {
    let task = req.task.as_deref().unwrap_or("").trim();
    let question = req.question.as_deref().unwrap_or("").trim();
    if task.is_empty() == question.is_empty() {
        bail!("pass exactly one of task or question");
    }
    let existed = check_dir(&req.out_dir)?;
    for name in OUTPUTS {
        check_file(&req.out_dir.join(name))?;
    }
    let mut created = Vec::new();
    if !existed {
        for dir in req.out_dir.ancestors() {
            if dir.as_os_str().is_empty() || fs::symlink_metadata(dir).is_ok() {
                break;
            }
            created.push(dir.to_path_buf());
        }
        fs::create_dir_all(&req.out_dir)?;
    }
    let result = execute(runner, req, task, question, cancelled);
    if result.is_err() && !existed {
        for name in OUTPUTS {
            let _ = fs::remove_file(req.out_dir.join(name));
        }
        for dir in created {
            let _ = fs::remove_dir(dir);
        }
    }
    result
}

fn execute(
    runner: &DripRunner,
    req: &DripRequest,
    task: &str,
    question: &str,
    cancelled: &dyn Fn() -> bool,
) -> Result<DripOutcome> {
    let selector = if task.is_empty() {
        flag("question", OsStr::new(question))
    } else {
        flag("task", OsStr::new(task))
    };
    let mut child = Command::new(&runner.bin)
        .arg("drip")
        .arg(flag("budget", OsStr::new(&req.budget.to_string())))
        .arg(flag("source", req.source.as_os_str()))
        .arg(flag("out", req.out_dir.as_os_str()))
        .arg(selector)
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::piped())
        .spawn()
        .context("failed to launch iv")?;
    let mut pipe = child.stderr.take().context("iv stderr unavailable")?;
    let (tx, rx) = std::sync::mpsc::channel();
    std::thread::spawn(move || {
        let mut buf = Vec::new();
        let _ = pipe.by_ref().take(4096).read_to_end(&mut buf);
        let _ = io::copy(&mut pipe, &mut io::sink());
        let _ = tx.send(buf);
    });
    let deadline = Instant::now() + runner.timeout;
    let status = loop {
        if let Some(status) = child.try_wait()? {
            break status;
        }
        if cancelled() {
            let _ = child.kill();
            let _ = child.wait();
            bail!("iv drip cancelled");
        }
        if Instant::now() >= deadline {
            let _ = child.kill();
            let _ = child.wait();
            bail!("iv drip timed out after {}s", runner.timeout.as_secs_f32());
        }
        std::thread::sleep(Duration::from_millis(10));
    };
    if !status.success() {
        let err = rx.recv_timeout(Duration::from_secs(1)).unwrap_or_default();
        bail!(
            "iv drip exited with {status}: {}",
            String::from_utf8_lossy(&err).trim()
        );
    }
    check_dir(&req.out_dir)?;
    let [markdown_path, json_path] = OUTPUTS.map(|n| req.out_dir.join(n));
    for (path, name) in [&markdown_path, &json_path].into_iter().zip(OUTPUTS) {
        if !check_file(path)? {
            bail!("missing {name}");
        }
    }
    let markdown = fs::read_to_string(&markdown_path).context("unreadable context-pack.md")?;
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

/// The drip source for a project: `project.source_root` when set, otherwise the project's
/// canonical checkout. The thread worktree is never the source (docs/PHASE3.md).
pub fn project_source(conn: &Connection, project_id: &str) -> Result<PathBuf> {
    let (path, source_root): (String, Option<String>) = conn
        .query_row(
            "SELECT path, source_root FROM project WHERE id=?1",
            [project_id],
            |r| Ok((r.get(0)?, r.get(1)?)),
        )
        .context("project not found")?;
    let path = std::path::absolute(path)?;
    Ok(match source_root.filter(|s| !s.trim().is_empty()) {
        Some(root) => path.join(root),
        None => path,
    })
}

/// A drip for one thread run, prepared under the DB lock and executed without it.
#[derive(Debug, Clone)]
pub struct ThreadDrip {
    pub source: PathBuf,
    pub worktree: PathBuf,
    pub question: String,
    pub run_id: String,
}

impl ThreadDrip {
    pub fn new(
        conn: &Connection,
        project_id: &str,
        worktree: &Path,
        question: &str,
    ) -> Result<Self> {
        Ok(Self {
            source: project_source(conn, project_id)?,
            worktree: worktree.to_path_buf(),
            question: question.to_string(),
            run_id: uuid::Uuid::new_v4().to_string(),
        })
    }

    pub fn for_thread(conn: &Connection, thread_id: &str, question: &str) -> Result<Self> {
        let (project_id, worktree): (String, Option<String>) = conn
            .query_row(
                "SELECT project_id, worktree_path FROM thread WHERE id=?1",
                [thread_id],
                |r| Ok((r.get(0)?, r.get(1)?)),
            )
            .context("thread not found")?;
        let worktree = worktree.context("thread has no worktree")?;
        Self::new(conn, &project_id, Path::new(&worktree), question)
    }

    /// Worktree-relative directory holding this run's pack.
    pub fn rel_dir(&self) -> String {
        format!(".iv/packs/{}", self.run_id)
    }

    pub fn run(&self) -> Result<DripOutcome> {
        self.run_with(&DripRunner::from_env()?)
    }

    pub fn run_cancellable(&self, cancelled: &dyn Fn() -> bool) -> Result<DripOutcome> {
        self.run_inner(&DripRunner::from_env()?, cancelled)
    }

    pub fn run_with(&self, runner: &DripRunner) -> Result<DripOutcome> {
        self.run_inner(runner, &|| false)
    }

    fn run_inner(&self, runner: &DripRunner, cancelled: &dyn Fn() -> bool) -> Result<DripOutcome> {
        let iv_dir = default_out_dir(&self.worktree);
        let packs = iv_dir.join("packs");
        let iv_existed = check_dir(&iv_dir)?;
        let packs_existed = iv_existed && check_dir(&packs)?;
        let ignore = iv_dir.join(".gitignore");
        let ignore_existed = iv_existed && check_file(&ignore)?;
        let out_dir = self.worktree.join(self.rel_dir());
        let result = (|| {
            fs::create_dir_all(&packs)?;
            if !ignore_existed {
                match fs::OpenOptions::new()
                    .write(true)
                    .create_new(true)
                    .open(&ignore)
                {
                    Ok(mut f) => f.write_all(b"*\n")?,
                    Err(e) if e.kind() == io::ErrorKind::AlreadyExists => {
                        check_file(&ignore)?;
                    }
                    Err(e) => return Err(e.into()),
                }
            }
            ensure_ignored(&self.worktree, &self.rel_dir())?;
            run_drip_cancellable(
                runner,
                &DripRequest {
                    source: self.source.clone(),
                    out_dir: out_dir.clone(),
                    task: None,
                    question: Some(self.question.clone()),
                    budget: DEFAULT_BUDGET,
                },
                cancelled,
            )
        })();
        if result.is_ok() {
            prune_packs(&packs, &self.run_id);
        }
        if result.is_err() {
            if !packs_existed {
                let _ = fs::remove_dir(&packs);
            }
            if !iv_existed {
                let _ = fs::remove_file(&ignore);
                let _ = fs::remove_dir(&iv_dir);
            }
        }
        result
    }

    /// The `context.drip` event for this run. Paths are relative to the thread worktree.
    pub fn event(&self, result: &Result<DripOutcome>) -> NormalizedEvent {
        let payload = match result {
            Ok(_) => {
                let rel = self.rel_dir();
                serde_json::json!({
                    "kind": "context.drip",
                    "status": "ok",
                    "markdown": format!("{rel}/context-pack.md"),
                    "json": format!("{rel}/context-pack.json"),
                })
            }
            Err(e) => serde_json::json!({
                "kind": "context.drip",
                "status": "failed",
                "error": self.safe_error(e),
            }),
        };
        NormalizedEvent {
            seq: 0,
            ts: chrono::Utc::now(),
            event_type: EventType::System,
            actor: "iv".to_string(),
            payload,
            parent_id: None,
        }
    }

    /// A short error description without absolute paths, safe for events and logs.
    pub fn safe_error(&self, e: &anyhow::Error) -> String {
        let mut text = format!("{e:#}");
        for (path, label) in [(&self.worktree, "<worktree>"), (&self.source, "<source>")] {
            let p = path.to_string_lossy();
            if p.len() > 1 {
                text = text.replace(p.as_ref(), label);
            }
        }
        let first = text.lines().next().unwrap_or("");
        let words: Vec<&str> = first
            .split_whitespace()
            .map(|w| {
                let bare = w.trim_start_matches(['\'', '"', '(', '`']);
                let windows = bare.len() > 2 && bare.as_bytes()[1] == b':' && bare.contains('\\');
                if bare.starts_with('/')
                    || windows
                    || bare.contains("/home/")
                    || bare.contains("/Users/")
                {
                    "<path>"
                } else {
                    w
                }
            })
            .collect();
        words.join(" ").chars().take(240).collect()
    }
}

/// Remove the oldest pack directories beyond `MAX_PACKS`. Only UUID-named real directories are
/// considered, and the pack just written is always kept.
fn prune_packs(packs: &Path, current: &str) {
    let Ok(entries) = fs::read_dir(packs) else {
        return;
    };
    let mut others: Vec<(std::time::SystemTime, PathBuf)> = entries
        .filter_map(|e| e.ok())
        .filter(|e| {
            let name = e.file_name();
            let name = name.to_string_lossy();
            name != current && uuid::Uuid::parse_str(&name).is_ok()
        })
        .filter_map(|e| {
            let meta = fs::symlink_metadata(e.path()).ok()?;
            meta.file_type()
                .is_dir()
                .then(|| (meta.modified().unwrap_or(std::time::UNIX_EPOCH), e.path()))
        })
        .collect();
    others.sort_unstable_by(|a, b| b.cmp(a));
    for (_, dir) in others.into_iter().skip(MAX_PACKS - 1) {
        let _ = fs::remove_dir_all(dir);
    }
}

/// Refuse to store packs where git would pick them up.
fn ensure_ignored(worktree: &Path, rel_dir: &str) -> Result<()> {
    let git = |args: &[&str]| {
        Command::new("git")
            .arg("-C")
            .arg(worktree)
            .args(args)
            .stdin(Stdio::null())
            .stderr(Stdio::null())
            .output()
    };
    let in_repo = git(&["rev-parse", "--is-inside-work-tree"]).is_ok_and(|o| o.status.success());
    if !in_repo {
        return Ok(());
    }
    for name in OUTPUTS {
        let probe = format!("{rel_dir}/{name}");
        if !git(&["check-ignore", "-q", "--", &probe]).is_ok_and(|o| o.status.success()) {
            bail!(".iv/ is not ignored by git; refusing to store a context pack there");
        }
    }
    Ok(())
}

/// Run a thread drip and record its `context.drip` event. Failures are recorded and logged.
pub fn drip_and_record(
    conn: &Connection,
    thread_id: &str,
    question: &str,
) -> Result<Option<DripOutcome>> {
    let drip = ThreadDrip::for_thread(conn, thread_id, question)?;
    let result = drip.run();
    record(conn, thread_id, &drip, result)
}

pub fn record(
    conn: &Connection,
    thread_id: &str,
    drip: &ThreadDrip,
    result: Result<DripOutcome>,
) -> Result<Option<DripOutcome>> {
    record_for(conn, thread_id, None, drip, result)
}

pub(crate) fn record_for(
    conn: &Connection,
    thread_id: &str,
    session_id: Option<&str>,
    drip: &ThreadDrip,
    result: Result<DripOutcome>,
) -> Result<Option<DripOutcome>> {
    crate::EventLog { conn }.append(thread_id, session_id, &drip.event(&result))?;
    match result {
        Ok(pack) => Ok(Some(pack)),
        Err(e) => {
            eprintln!("iv context drip skipped: {}", drip.safe_error(&e));
            Ok(None)
        }
    }
}
