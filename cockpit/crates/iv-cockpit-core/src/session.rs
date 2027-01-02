//! The session path shared by `iv-cockpit thread run` and the daemon.

use crate::drip::{infuse_prompt, record_for, ThreadDrip};
use crate::worktree::WorktreeLock;
use crate::EventLog;
use anyhow::{bail, Context, Result};
use iv_adapter::control::{SessionControl, StderrSink};
use iv_adapter::process::{pid_alive, pid_start, shutdown_signal};
use iv_adapter::{Adapter, EventType, NormalizedEvent, PermissionMode};
use rusqlite::{params, Connection, OptionalExtension, Transaction, TransactionBehavior};
use serde_json::{json, Value};
use std::cell::Cell;
use std::path::PathBuf;
use std::sync::mpsc::RecvTimeoutError;
use std::time::{Duration, Instant};

const POLL: Duration = Duration::from_millis(100);
/// Longest accepted prompt in bytes. The prompt and its pack travel as one command argument.
pub const MAX_PROMPT_BYTES: usize = 32 * 1024;
const STDERR_TAIL_CHARS: usize = 1000;

/// Short-lived access to the database, so long work runs without holding it.
pub trait SessionDb {
    fn with_conn<R>(&self, f: impl FnOnce(&Connection) -> R) -> R;
}

impl SessionDb for Connection {
    fn with_conn<R>(&self, f: impl FnOnce(&Connection) -> R) -> R {
        f(self)
    }
}

#[derive(Debug, Clone)]
pub struct Session {
    pub id: String,
    pub thread_id: String,
    adapter_id: String,
    prompt: String,
    cwd: PathBuf,
    drip: ThreadDrip,
    mode: PermissionMode,
    lock: std::sync::Arc<std::sync::Mutex<Option<WorktreeLock>>>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SessionOutcome {
    pub status: &'static str,
    pub events: usize,
    /// Redacted harness stderr for a failed session.
    pub stderr: String,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum StopResult {
    Stopped,
    AlreadyEnded(String),
    NotFound,
}

fn event(event_type: EventType, actor: &str, payload: Value) -> NormalizedEvent {
    NormalizedEvent {
        seq: 0,
        ts: chrono::Utc::now(),
        event_type,
        actor: actor.to_string(),
        payload,
        parent_id: None,
    }
}

fn write_tx(conn: &Connection) -> Result<Transaction<'_>> {
    Ok(Transaction::new_unchecked(
        conn,
        TransactionBehavior::Immediate,
    )?)
}

fn status_of(conn: &Connection, id: &str) -> Result<Option<String>> {
    Ok(conn
        .query_row("SELECT status FROM session WHERE id=?1", [id], |r| r.get(0))
        .optional()?)
}

/// Ask a running session to stop. The session stays `stopping`, holding its thread, until its
/// harness has exited. Finished sessions are left unchanged.
pub fn stop(conn: &Connection, id: &str) -> Result<StopResult> {
    let changed = conn.execute(
        "UPDATE session SET status='stopping' WHERE id=?1 AND status='running'",
        [id],
    )?;
    if changed > 0 {
        return Ok(StopResult::Stopped);
    }
    Ok(match status_of(conn, id)? {
        Some(status) if status == "stopping" => StopResult::Stopped,
        Some(status) => StopResult::AlreadyEnded(status),
        None => StopResult::NotFound,
    })
}

/// The id of the session currently running on `thread_id`.
pub fn running_on(conn: &Connection, thread_id: &str) -> Result<Option<String>> {
    Ok(conn
        .query_row(
            "SELECT id FROM session WHERE thread_id=?1 AND status IN ('running','stopping') LIMIT 1",
            [thread_id],
            |r| r.get(0),
        )
        .optional()?)
}

/// End `running` sessions whose owning process is gone. Sessions owned by a live process, such
/// as a concurrent `iv-cockpit thread run`, are kept. Returns how many were ended.
pub fn end_stale_sessions(conn: &Connection) -> Result<usize> {
    let mut stmt = conn.prepare(
        "SELECT s.id, s.thread_id, s.adapter_id, o.pid, o.pid_start FROM session s
         LEFT JOIN session_owner o ON o.session_id = s.id WHERE s.status IN ('running','stopping')",
    )?;
    let rows = stmt
        .query_map([], |r| {
            Ok((
                r.get::<_, String>(0)?,
                r.get::<_, String>(1)?,
                r.get::<_, String>(2)?,
                r.get::<_, Option<u32>>(3)?,
                r.get::<_, Option<String>>(4)?,
            ))
        })?
        .collect::<rusqlite::Result<Vec<_>>>()?;
    let mut ended = 0;
    for (id, thread_id, adapter, pid, start) in rows {
        if let Some(pid) = pid {
            if pid_alive(pid) && start.unwrap_or_default() == pid_start(pid) {
                continue;
            }
        }
        let changed = conn.execute(
            "UPDATE session SET status=CASE status WHEN 'stopping' THEN 'stopped' ELSE 'interrupted' END, ended_at=?1 WHERE id=?2 AND status IN ('running','stopping')",
            params![chrono::Utc::now().to_rfc3339(), id],
        )?;
        if changed > 0 {
            ended += 1;
            let ev = event(
                EventType::Exit,
                &adapter,
                json!({"code": null, "status": status_of(conn, &id)?, "session_id": id}),
            );
            EventLog { conn }.append(&thread_id, Some(&id), &ev)?;
        }
    }
    Ok(ended)
}

struct RedactedStderr(iv::sanitize::RedactedTail);

impl StderrSink for RedactedStderr {
    fn push(&mut self, bytes: &[u8]) {
        self.0.push(bytes);
    }

    fn finish(self: Box<Self>) -> String {
        self.0.finish()
    }
}

/// A bounded, redacted tail of harness stderr.
pub fn redact_stderr(raw: &str) -> String {
    let masked = iv::sanitize::mask_multiline_secrets(raw);
    let clean = iv::sanitize::scrub(masked.trim());
    if !iv::sanitize::is_safe_output(&clean) {
        return "[redacted]".into();
    }
    let count = clean.chars().count();
    clean
        .chars()
        .skip(count.saturating_sub(STDERR_TAIL_CHARS))
        .collect()
}

impl Session {
    /// Record a new running session for `thread_id`.
    pub fn create(
        conn: &Connection,
        thread_id: &str,
        prompt: &str,
        adapter: &dyn Adapter,
    ) -> Result<Self> {
        if prompt.trim().is_empty() {
            bail!("prompt is required");
        }
        if prompt.len() > MAX_PROMPT_BYTES {
            bail!("prompt is longer than {MAX_PROMPT_BYTES} bytes");
        }
        let (worktree, status, mode): (Option<String>, String, String) = conn
            .query_row(
                "SELECT worktree_path, status, permission_mode FROM thread WHERE id=?1",
                [thread_id],
                |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)),
            )
            .context("thread not found")?;
        if status == "archived" {
            bail!("thread is archived");
        }
        let cwd = worktree.context("thread has no worktree")?;
        let drip = ThreadDrip::for_thread(conn, thread_id, prompt)?;
        end_stale_sessions(conn)?;
        if running_on(conn, thread_id)?.is_some() {
            bail!("a session is already running on this thread");
        }
        let lock = WorktreeLock::acquire(std::path::Path::new(&cwd))?;
        let id = uuid::Uuid::new_v4().to_string();
        let pid = std::process::id();
        let tx = write_tx(conn)?;
        let inserted = tx.execute(
            "INSERT INTO session (id,thread_id,adapter_id,status,started_at,cwd)
             SELECT ?1,?2,?3,'running',?4,?5
             WHERE NOT EXISTS (SELECT 1 FROM session WHERE thread_id=?2 AND status IN ('running','stopping'))",
            params![
                id,
                thread_id,
                adapter.id(),
                chrono::Utc::now().to_rfc3339(),
                cwd
            ],
        )?;
        if inserted == 0 {
            bail!("a session is already running on this thread");
        }
        tx.execute(
            "INSERT INTO session_owner (session_id,pid,pid_start) VALUES (?1,?2,?3)",
            params![id, pid, pid_start(pid)],
        )?;
        let session = Self {
            id,
            thread_id: thread_id.to_string(),
            adapter_id: adapter.id().to_string(),
            prompt: prompt.to_string(),
            cwd: PathBuf::from(cwd),
            drip,
            mode: mode.parse().unwrap_or(PermissionMode::Supervised),
            lock: std::sync::Arc::new(std::sync::Mutex::new(lock)),
        };
        session.append(
            &tx,
            &event(
                EventType::System,
                "iv",
                json!({"kind": "session.start", "session_id": session.id, "adapter": session.adapter_id}),
            ),
        )?;
        tx.commit()?;
        Ok(session)
    }

    fn append(&self, conn: &Connection, ev: &NormalizedEvent) -> Result<()> {
        EventLog { conn }.append(&self.thread_id, Some(&self.id), ev)?;
        Ok(())
    }

    fn stopped(&self, conn: &Connection) -> bool {
        shutdown_signal().is_some()
            || status_of(conn, &self.id)
                .ok()
                .flatten()
                .is_some_and(|s| s == "stopping" || s == "stopped")
    }

    /// Infuse a context pack into the prompt and run the harness until it exits or the session
    /// is stopped. A database error during the run marks the session failed where possible.
    pub fn run(&self, db: &impl SessionDb, adapter: &dyn Adapter) -> Result<SessionOutcome> {
        let result = self.drive(db, adapter);
        if result.is_err() {
            db.with_conn(|c| {
                let _ = c.execute(
                    "UPDATE session SET status=CASE status WHEN 'stopping' THEN 'stopped' ELSE 'failed' END, ended_at=?1 WHERE id=?2 AND status IN ('running','stopping')",
                    params![chrono::Utc::now().to_rfc3339(), self.id],
                );
            });
        }
        self.lock.lock().unwrap_or_else(|e| e.into_inner()).take();
        result
    }

    fn drive(&self, db: &impl SessionDb, adapter: &dyn Adapter) -> Result<SessionOutcome> {
        let last = Cell::new(Instant::now());
        let cancelled = || {
            if shutdown_signal().is_some() {
                return true;
            }
            if last.get().elapsed() < POLL {
                return false;
            }
            last.set(Instant::now());
            db.with_conn(|c| self.stopped(c))
        };
        if db.with_conn(|c| self.stopped(c)) {
            return self.finish(db, "stopped", None, None, "", 0);
        }
        let dripped = self.drip.run_cancellable(&cancelled);
        if db.with_conn(|c| self.stopped(c)) {
            return self.finish(db, "stopped", None, None, "", 0);
        }
        let pack =
            db.with_conn(|c| record_for(c, &self.thread_id, Some(&self.id), &self.drip, dripped))?;
        let prompt = match pack {
            Some(p) => infuse_prompt(&p.markdown, &self.prompt),
            None => self.prompt.clone(),
        };

        let (control, rx) = SessionControl::new();
        control.set_stderr_sink(Box::new(RedactedStderr(iv::sanitize::RedactedTail::new(
            4096,
        ))));
        let mut count = 0;
        let result = std::thread::scope(|scope| {
            let ctl = control.clone();
            let prompt = prompt.as_str();
            let worker = scope.spawn(move || {
                adapter.start_controlled(prompt, &self.cwd, self.mode.clone(), &ctl)
            });
            let mut last_poll = Instant::now();
            let mut failure = None;
            loop {
                match rx.recv_timeout(POLL) {
                    Ok(ev) => match db.with_conn(|c| self.append(c, &ev)) {
                        Ok(()) => count += 1,
                        Err(e) => {
                            failure.get_or_insert(e);
                            control.cancel();
                        }
                    },
                    Err(RecvTimeoutError::Disconnected) => break,
                    Err(RecvTimeoutError::Timeout) => {
                        if worker.is_finished() {
                            break;
                        }
                    }
                }
                if last_poll.elapsed() >= POLL {
                    last_poll = Instant::now();
                    if db.with_conn(|c| self.stopped(c)) {
                        control.cancel();
                    }
                }
            }
            let joined = worker
                .join()
                .unwrap_or_else(|_| Err(anyhow::anyhow!("adapter panicked")));
            match failure {
                Some(e) => Err(e),
                None => Ok(joined),
            }
        })?;

        match result {
            Ok(run) => {
                db.with_conn(|c| run.events.iter().try_for_each(|ev| self.append(c, ev)))?;
                count += run.events.len();
                let status = if run.exit_code == Some(0) {
                    "completed"
                } else {
                    "failed"
                };
                self.finish(
                    db,
                    status,
                    run.exit_code,
                    Some(&run.external_session_ref),
                    &control.stderr_tail(),
                    count,
                )
            }
            Err(e) => {
                let ev = event(
                    EventType::System,
                    &self.adapter_id,
                    json!({"kind": "session.error", "error": self.drip.safe_error(&e)}),
                );
                db.with_conn(|c| self.append(c, &ev))?;
                self.finish(db, "failed", None, None, "", count + 1)
            }
        }
    }

    fn finish(
        &self,
        db: &impl SessionDb,
        status: &'static str,
        code: Option<i32>,
        external: Option<&str>,
        stderr: &str,
        events: usize,
    ) -> Result<SessionOutcome> {
        db.with_conn(|c| {
            let tx = write_tx(c)?;
            let status = if self.stopped(&tx) { "stopped" } else { status };
            let mut payload = json!({"code": code, "status": status, "session_id": self.id});
            let tail = if status == "failed" {
                redact_stderr(stderr)
            } else {
                String::new()
            };
            if !tail.is_empty() {
                payload["stderr"] = json!(tail);
            }
            self.append(&tx, &event(EventType::Exit, &self.adapter_id, payload))?;
            tx.execute(
                "UPDATE session SET status=?1, ended_at=?2, external_session_ref=?3 WHERE id=?4",
                params![status, chrono::Utc::now().to_rfc3339(), external, self.id],
            )?;
            tx.commit()?;
            Ok(SessionOutcome {
                status,
                events: events + 1,
                stderr: tail,
            })
        })
    }
}
