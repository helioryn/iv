//! The session path shared by `iv-cockpit thread run` and the daemon.

use crate::drip::{infuse_prompt, record, ThreadDrip};
use crate::EventLog;
use anyhow::{bail, Context, Result};
use iv_adapter::control::SessionControl;
use iv_adapter::{Adapter, EventType, NormalizedEvent, PermissionMode};
use rusqlite::{params, Connection};
use serde_json::{json, Value};
use std::path::PathBuf;
use std::sync::mpsc::RecvTimeoutError;
use std::time::{Duration, Instant};

const POLL: Duration = Duration::from_millis(100);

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
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SessionOutcome {
    pub status: &'static str,
    pub events: usize,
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
        let (worktree, status): (Option<String>, String) = conn
            .query_row(
                "SELECT worktree_path, status FROM thread WHERE id=?1",
                [thread_id],
                |r| Ok((r.get(0)?, r.get(1)?)),
            )
            .context("thread not found")?;
        if status == "archived" {
            bail!("thread is archived");
        }
        let cwd = worktree.context("thread has no worktree")?;
        let drip = ThreadDrip::for_thread(conn, thread_id, prompt)?;
        let id = uuid::Uuid::new_v4().to_string();
        conn.execute(
            "INSERT INTO session (id,thread_id,adapter_id,status,started_at,cwd) VALUES (?1,?2,?3,'running',?4,?5)",
            params![id, thread_id, adapter.id(), chrono::Utc::now().to_rfc3339(), cwd],
        )?;
        let session = Self {
            id,
            thread_id: thread_id.to_string(),
            adapter_id: adapter.id().to_string(),
            prompt: prompt.to_string(),
            cwd: PathBuf::from(cwd),
            drip,
        };
        session.append(
            conn,
            &event(
                EventType::System,
                "iv",
                json!({"kind": "session.start", "session_id": session.id, "adapter": session.adapter_id}),
            ),
        )?;
        Ok(session)
    }

    fn append(&self, conn: &Connection, ev: &NormalizedEvent) -> Result<()> {
        EventLog { conn }.append(&self.thread_id, Some(&self.id), ev)?;
        Ok(())
    }

    fn stopped(&self, conn: &Connection) -> bool {
        conn.query_row("SELECT status FROM session WHERE id=?1", [&self.id], |r| {
            r.get::<_, String>(0)
        })
        .is_ok_and(|s| s == "stopped")
    }

    /// Infuse a context pack into the prompt and run the harness until it exits or the session
    /// is marked `stopped` in the database.
    pub fn run(&self, db: &impl SessionDb, adapter: &dyn Adapter) -> Result<SessionOutcome> {
        let dripped = self.drip.run();
        let (pack, stopped) = db.with_conn(|c| {
            Ok::<_, anyhow::Error>((
                record(c, &self.thread_id, &self.drip, dripped)?,
                self.stopped(c),
            ))
        })?;
        if stopped {
            return self.finish(db, "stopped", None, None, 0);
        }
        let prompt = match pack {
            Some(p) => infuse_prompt(&p.markdown, &self.prompt),
            None => self.prompt.clone(),
        };

        let (control, rx) = SessionControl::new();
        let mut count = 0;
        let result = std::thread::scope(|scope| {
            let ctl = control.clone();
            let prompt = prompt.as_str();
            let worker = scope.spawn(move || {
                adapter.start_controlled(prompt, &self.cwd, PermissionMode::Supervised, &ctl)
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
                self.finish(
                    db,
                    "completed",
                    run.exit_code,
                    Some(&run.external_session_ref),
                    count,
                )
            }
            Err(e) => {
                let error = self.drip.safe_error(&e);
                let ev = event(
                    EventType::System,
                    &self.adapter_id,
                    json!({"kind": "session.error", "error": error}),
                );
                db.with_conn(|c| self.append(c, &ev))?;
                self.finish(db, "failed", None, None, count + 1)
            }
        }
    }

    fn finish(
        &self,
        db: &impl SessionDb,
        status: &'static str,
        code: Option<i32>,
        external: Option<&str>,
        events: usize,
    ) -> Result<SessionOutcome> {
        db.with_conn(|c| {
            let status = if self.stopped(c) { "stopped" } else { status };
            self.append(
                c,
                &event(
                    EventType::Exit,
                    &self.adapter_id,
                    json!({"code": code, "status": status, "session_id": self.id}),
                ),
            )?;
            c.execute(
                "UPDATE session SET status=?1, ended_at=COALESCE(ended_at, ?2), external_session_ref=?3 WHERE id=?4",
                params![status, chrono::Utc::now().to_rfc3339(), external, self.id],
            )?;
            Ok(SessionOutcome {
                status,
                events: events + 1,
            })
        })
    }
}
