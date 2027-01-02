use crate::events::EventLog;
use crate::records::{
    self, append_decision, parse_decisions, parse_ledger, parse_task, set_task_status, task_field,
    upsert_ledger_task, write_task, TaskWrite,
};
use crate::roles::{enforce_role_action, seed_roles, ROSTER};
use crate::worktree::WorktreeManager;
use anyhow::{bail, Result};
use chrono::Utc;
use rusqlite::{params, Connection};
use serde::Serialize;
use serde_json::json;
use std::path::{Path, PathBuf};
use uuid::Uuid;

pub const RECEIPT_KINDS: &[&str] = &[
    "file", "ledger", "decision", "commit", "pack", "pr", "approval", "review", "check",
];

pub const REVIEW_VERDICTS: &[&str] = &["approve", "approve_with_notes", "fail"];

#[derive(Debug, Clone, Serialize)]
pub struct TaskRecord {
    pub id: String,
    pub project_id: String,
    pub title: String,
    pub status: String,
    pub owner_role: Option<String>,
    pub risk_tier: Option<String>,
    pub thread_ids: Option<String>,
    pub brief_path: Option<String>,
    pub links: Option<String>,
    pub created_at: String,
    pub updated_at: String,
}

#[derive(Debug, Clone, Serialize)]
pub struct DecisionRecord {
    pub id: String,
    pub project_id: String,
    pub scope: Option<String>,
    pub text: String,
    pub approved_action: Option<String>,
    pub decided_by: Option<String>,
    pub decided_at: String,
    pub source_ref: Option<String>,
}

#[derive(Debug, Clone, Serialize)]
pub struct ApprovalRecord {
    pub id: String,
    pub thread_id: Option<String>,
    pub project_id: Option<String>,
    pub requester: Option<String>,
    pub action: String,
    pub risk_tier: String,
    pub status: String,
    pub approver: Option<String>,
    pub decided_at: Option<String>,
    pub note: Option<String>,
}

#[derive(Debug, Clone, Serialize)]
pub struct ReviewRecord {
    pub id: String,
    pub thread_id: String,
    pub head_sha: String,
    pub reviewer_role: String,
    pub reviewer_actor: String,
    pub author_actor: Option<String>,
    pub verdict: String,
    pub findings: Option<String>,
    pub independent_of_author: bool,
    pub created_at: String,
}

#[derive(Debug, Clone, Serialize)]
pub struct ReceiptRecord {
    pub id: String,
    pub kind: String,
    pub reference: String,
    pub path: Option<String>,
    pub line_start: Option<i64>,
    pub line_end: Option<i64>,
    pub sha: Option<String>,
    pub created_at: String,
}

#[derive(Debug, Clone, Serialize)]
pub struct MergeReadiness {
    pub thread_id: String,
    pub head_sha: String,
    pub checks_status: String,
    pub review_ok: bool,
    pub checks_green: bool,
    pub ready: bool,
    pub reasons: Vec<String>,
}

#[derive(Debug, Clone, Serialize)]
pub struct ReplayFrame {
    pub seq: u64,
    pub ts: String,
    pub event_type: String,
    pub actor: String,
    pub payload: serde_json::Value,
    pub receipt_refs: Vec<String>,
}

#[derive(Debug, Clone, Serialize)]
pub struct RosterCell {
    pub role: String,
    pub actor: Option<String>,
    pub thread_id: Option<String>,
    pub session_id: Option<String>,
    pub status: String,
}

#[derive(Debug, Clone, Serialize)]
pub struct LiveSnapshot {
    pub roster: Vec<RosterCell>,
    pub bag_level: u32,
    pub drip_rate: u32,
    pub infusions: Vec<ReplayFrame>,
    pub tasks: Vec<TaskRecord>,
    pub events_total: u64,
}

pub struct Institution<'a> {
    pub conn: &'a Connection,
}

impl<'a> Institution<'a> {
    pub fn new(conn: &'a Connection) -> Self {
        Self { conn }
    }

    pub fn ensure_ready(&self) -> Result<()> {
        seed_roles(self.conn)
    }

    pub fn institution_thread_id(project_id: &str) -> String {
        format!("institution-{}", project_id)
    }

    pub fn ensure_institution_thread(&self, project_id: &str) -> Result<String> {
        let tid = Self::institution_thread_id(project_id);
        let exists: bool = self
            .conn
            .query_row("SELECT 1 FROM thread WHERE id=?1", [&tid], |_| Ok(true))
            .unwrap_or(false);
        if !exists {
            let now = Utc::now().to_rfc3339();
            self.conn.execute(
                "INSERT INTO thread (id,project_id,title,status,permission_mode,role,created_at,updated_at) VALUES (?1,?2,'institution','active','supervised','chief',?3,?3)",
                params![tid, project_id, now],
            )?;
        }
        Ok(tid)
    }

    fn project_path(&self, project_id: &str) -> Result<String> {
        let path: String =
            self.conn
                .query_row("SELECT path FROM project WHERE id=?1", [project_id], |r| {
                    r.get(0)
                })?;
        Ok(path)
    }

    fn project_name(&self, project_id: &str) -> Result<String> {
        let name: String =
            self.conn
                .query_row("SELECT name FROM project WHERE id=?1", [project_id], |r| {
                    r.get(0)
                })?;
        Ok(name)
    }

    fn log_event(
        &self,
        project_id: &str,
        thread_id: Option<&str>,
        event_type: &str,
        actor: &str,
        payload: serde_json::Value,
        receipts: &[String],
    ) -> Result<String> {
        let tid = match thread_id {
            Some(t) if !t.is_empty() => t.to_string(),
            _ => self.ensure_institution_thread(project_id)?,
        };
        let log = EventLog { conn: self.conn };
        let ev = log.append_json_with_receipts(&tid, event_type, actor, payload, receipts)?;
        Ok(ev.id)
    }

    #[allow(clippy::too_many_arguments)]
    pub fn record_receipt(
        &self,
        kind: &str,
        reference: &str,
        path: Option<&str>,
        line_start: Option<i64>,
        line_end: Option<i64>,
        sha: Option<&str>,
        project_id: Option<&str>,
        thread_id: Option<&str>,
        event_id: Option<&str>,
    ) -> Result<ReceiptRecord> {
        if !RECEIPT_KINDS.contains(&kind) {
            bail!("unknown receipt kind: {}", kind);
        }
        let id = Uuid::new_v4().to_string();
        let now = Utc::now().to_rfc3339();
        self.conn.execute(
            "INSERT INTO receipt (id,kind,reference,path,line_start,line_end,sha,project_id,thread_id,event_id,created_at) VALUES (?1,?2,?3,?4,?5,?6,?7,?8,?9,?10,?11)",
            params![id, kind, reference, path, line_start, line_end, sha, project_id, thread_id, event_id, now],
        )?;
        Ok(ReceiptRecord {
            id,
            kind: kind.to_string(),
            reference: reference.to_string(),
            path: path.map(str::to_string),
            line_start,
            line_end,
            sha: sha.map(str::to_string),
            created_at: now,
        })
    }

    pub fn list_receipts(&self, project_id: Option<&str>) -> Result<Vec<ReceiptRecord>> {
        let mut stmt = if project_id.is_some() {
            self.conn.prepare(
                "SELECT id,kind,reference,path,line_start,line_end,sha,created_at FROM receipt WHERE project_id=?1 ORDER BY created_at",
            )?
        } else {
            self.conn.prepare(
                "SELECT id,kind,reference,path,line_start,line_end,sha,created_at FROM receipt ORDER BY created_at",
            )?
        };
        let mapper = |r: &rusqlite::Row| {
            Ok(ReceiptRecord {
                id: r.get(0)?,
                kind: r.get(1)?,
                reference: r.get(2)?,
                path: r.get(3)?,
                line_start: r.get(4)?,
                line_end: r.get(5)?,
                sha: r.get(6)?,
                created_at: r.get(7)?,
            })
        };
        let rows = if let Some(pid) = project_id {
            stmt.query_map([pid], mapper)?
        } else {
            stmt.query_map([], mapper)?
        };
        let mut out = Vec::new();
        for r in rows {
            out.push(r?);
        }
        Ok(out)
    }

    pub fn assign_role(
        &self,
        project_id: &str,
        thread_id: Option<&str>,
        session_id: Option<&str>,
        role_id: &str,
        actor: &str,
    ) -> Result<String> {
        if crate::roles::role_by_id(role_id).is_none() {
            bail!("unknown role: {}", role_id);
        }
        let id = Uuid::new_v4().to_string();
        let now = Utc::now().to_rfc3339();
        self.conn.execute(
            "INSERT INTO roster_assignment (id,project_id,thread_id,session_id,role_id,actor,assigned_at) VALUES (?1,?2,?3,?4,?5,?6,?7)",
            params![id, project_id, thread_id, session_id, role_id, actor, now],
        )?;
        if let Some(tid) = thread_id {
            // Keep the authoring thread's role; reviewer assignment is recorded on the roster.
            if role_id != "reviewer" {
                self.conn.execute(
                    "UPDATE thread SET role=?1, author=COALESCE(author, ?2), updated_at=?3 WHERE id=?4",
                    params![role_id, actor, now, tid],
                )?;
            }
        }
        let receipt = format!("role:{}", role_id);
        self.log_event(
            project_id,
            thread_id,
            "system",
            actor,
            json!({"role": role_id, "assignment": id}),
            &[receipt],
        )?;
        Ok(id)
    }

    pub fn create_task(
        &self,
        project_id: &str,
        title: &str,
        owner_role: &str,
        risk_tier: &str,
        request: &str,
        actor: &str,
    ) -> Result<TaskRecord> {
        self.ensure_ready()?;
        let path = self.project_path(project_id)?;
        let project_name = self.project_name(project_id)?;
        let root = PathBuf::from(&path);
        records::ensure_work_layout(&root)?;
        let date = Utc::now().format("%Y%m%d").to_string();
        let created = Utc::now().format("%Y-%m-%d").to_string();
        let id = records::next_task_id(&root, &date)?;
        records::validate_task_id(&id)?;
        let write = TaskWrite {
            id: id.clone(),
            title: title.to_string(),
            project: project_name.clone(),
            risk_tier: risk_tier.to_string(),
            owner_role: owner_role.to_string(),
            created: created.clone(),
            status: "in progress".into(),
            request: request.to_string(),
            scope: "Recorded by the cockpit institution layer.".into(),
            acceptance: "Independent review approve and green checks before merge.".into(),
        };
        let task_rel = format!("work/tasks/{}.md", id);
        let task_path = root.join(&task_rel);
        std::fs::write(&task_path, write_task(&write))?;
        let ledger_path = root.join("work/ledger.md");
        let existing = records::read_optional(&ledger_path)?;
        let ledger = upsert_ledger_task(
            existing.as_deref(),
            &id,
            title,
            &project_name,
            owner_role,
            "in progress",
            &created,
        );
        std::fs::write(&ledger_path, ledger)?;
        let now = Utc::now().to_rfc3339();
        self.conn.execute(
            "INSERT INTO task (id,project_id,title,status,owner_role,risk_tier,brief_path,created_at,updated_at) VALUES (?1,?2,?3,'in progress',?4,?5,?6,?7,?7)",
            params![id, project_id, title, owner_role, risk_tier, task_rel, now],
        )?;
        let parsed = parse_task(&task_rel, &std::fs::read_to_string(&task_path)?);
        let rec = self.record_receipt(
            "file",
            &format!("{}:{}", task_rel, parsed.title_line),
            Some(&task_rel),
            Some(parsed.title_line as i64),
            Some(parsed.title_line as i64),
            None,
            Some(project_id),
            None,
            None,
        )?;
        let ledger_doc = parse_ledger(&std::fs::read_to_string(&ledger_path)?);
        if let Some(row) = ledger_doc.rows.iter().find(|r| r.id == id) {
            let _ = self.record_receipt(
                "ledger",
                &format!("work/ledger.md:{}", row.line),
                Some("work/ledger.md"),
                Some(row.line as i64),
                Some(row.line as i64),
                None,
                Some(project_id),
                None,
                None,
            )?;
        }
        self.log_event(
            project_id,
            None,
            "system",
            actor,
            json!({"task": id, "status": "in progress", "title": title}),
            &[rec.reference],
        )?;
        self.get_task(project_id, &id)
    }

    pub fn get_task(&self, project_id: &str, id: &str) -> Result<TaskRecord> {
        self.conn
            .query_row(
                "SELECT id,project_id,title,status,owner_role,risk_tier,thread_ids,brief_path,links,created_at,updated_at FROM task WHERE project_id=?1 AND id=?2",
                params![project_id, id],
                |r| {
                    Ok(TaskRecord {
                        id: r.get(0)?,
                        project_id: r.get(1)?,
                        title: r.get(2)?,
                        status: r.get(3)?,
                        owner_role: r.get(4)?,
                        risk_tier: r.get(5)?,
                        thread_ids: r.get(6)?,
                        brief_path: r.get(7)?,
                        links: r.get(8)?,
                        created_at: r.get(9)?,
                        updated_at: r.get(10)?,
                    })
                },
            )
            .map_err(|_| anyhow::anyhow!("task not found"))
    }

    pub fn list_tasks(&self, project_id: Option<&str>) -> Result<Vec<TaskRecord>> {
        let mut stmt = if project_id.is_some() {
            self.conn.prepare(
                "SELECT id,project_id,title,status,owner_role,risk_tier,thread_ids,brief_path,links,created_at,updated_at FROM task WHERE project_id=?1 ORDER BY created_at",
            )?
        } else {
            self.conn.prepare(
                "SELECT id,project_id,title,status,owner_role,risk_tier,thread_ids,brief_path,links,created_at,updated_at FROM task ORDER BY created_at",
            )?
        };
        let mapper = |r: &rusqlite::Row| {
            Ok(TaskRecord {
                id: r.get(0)?,
                project_id: r.get(1)?,
                title: r.get(2)?,
                status: r.get(3)?,
                owner_role: r.get(4)?,
                risk_tier: r.get(5)?,
                thread_ids: r.get(6)?,
                brief_path: r.get(7)?,
                links: r.get(8)?,
                created_at: r.get(9)?,
                updated_at: r.get(10)?,
            })
        };
        let rows = if let Some(pid) = project_id {
            stmt.query_map([pid], mapper)?
        } else {
            stmt.query_map([], mapper)?
        };
        let mut out = Vec::new();
        for r in rows {
            out.push(r?);
        }
        Ok(out)
    }

    pub fn update_task_status(
        &self,
        project_id: &str,
        id: &str,
        status: &str,
        actor: &str,
    ) -> Result<TaskRecord> {
        let task = self.get_task(project_id, id)?;
        let path = self.project_path(&task.project_id)?;
        let project_name = self.project_name(&task.project_id)?;
        let root = PathBuf::from(&path);
        let now = Utc::now().to_rfc3339();
        let created = Utc::now().format("%Y-%m-%d").to_string();
        self.conn.execute(
            "UPDATE task SET status=?1, updated_at=?2 WHERE project_id=?3 AND id=?4",
            params![status, now, task.project_id, id],
        )?;
        if let Some(rel) = &task.brief_path {
            let task_path = root.join(rel);
            if task_path.exists() {
                let text = std::fs::read_to_string(&task_path)?;
                std::fs::write(&task_path, set_task_status(&text, status))?;
            }
        }
        let ledger_path = root.join("work/ledger.md");
        let existing = records::read_optional(&ledger_path)?;
        let ledger = upsert_ledger_task(
            existing.as_deref(),
            &task.id,
            &task.title,
            &project_name,
            task.owner_role.as_deref().unwrap_or("engineer"),
            status,
            &created,
        );
        std::fs::write(&ledger_path, ledger)?;
        self.log_event(
            &task.project_id,
            None,
            "system",
            actor,
            json!({"task": id, "status": status}),
            &[format!("task:{}", id)],
        )?;
        self.get_task(project_id, id)
    }

    pub fn create_decision(
        &self,
        project_id: &str,
        title: &str,
        bullets: &[String],
        approved_action: Option<&str>,
        decided_by: &str,
    ) -> Result<DecisionRecord> {
        let path = self.project_path(project_id)?;
        let root = PathBuf::from(&path);
        records::ensure_work_layout(&root)?;
        let date = Utc::now().format("%Y-%m-%d").to_string();
        let decisions_path = root.join("work/decisions.md");
        let existing = records::read_optional(&decisions_path)?;
        let text = append_decision(existing.as_deref(), &date, title, bullets);
        std::fs::write(&decisions_path, &text)?;
        let entries = parse_decisions(&text);
        let last = entries.last();
        let source_ref = last.map(|e| format!("work/decisions.md:{}", e.line));
        let id = Uuid::new_v4().to_string();
        let now = Utc::now().to_rfc3339();
        let body = bullets.join(" ");
        self.conn.execute(
            "INSERT INTO decision (id,project_id,scope,text,approved_action,decided_by,decided_at,source_ref) VALUES (?1,?2,?3,?4,?5,?6,?7,?8)",
            params![id, project_id, title, body, approved_action, decided_by, now, source_ref],
        )?;
        if let Some(entry) = last {
            let _ = self.record_receipt(
                "decision",
                &format!("work/decisions.md:{}", entry.line),
                Some("work/decisions.md"),
                Some(entry.line as i64),
                Some(entry.line as i64),
                None,
                Some(project_id),
                None,
                None,
            )?;
        }
        self.log_event(
            project_id,
            None,
            "system",
            decided_by,
            json!({"decision": id, "title": title, "approved_action": approved_action}),
            &source_ref.iter().cloned().collect::<Vec<_>>(),
        )?;
        Ok(DecisionRecord {
            id,
            project_id: project_id.to_string(),
            scope: Some(title.to_string()),
            text: body,
            approved_action: approved_action.map(str::to_string),
            decided_by: Some(decided_by.to_string()),
            decided_at: now,
            source_ref,
        })
    }

    pub fn list_decisions(&self, project_id: Option<&str>) -> Result<Vec<DecisionRecord>> {
        let mut stmt = if project_id.is_some() {
            self.conn.prepare(
                "SELECT id,project_id,scope,text,approved_action,decided_by,decided_at,source_ref FROM decision WHERE project_id=?1 ORDER BY decided_at",
            )?
        } else {
            self.conn.prepare(
                "SELECT id,project_id,scope,text,approved_action,decided_by,decided_at,source_ref FROM decision ORDER BY decided_at",
            )?
        };
        let mapper = |r: &rusqlite::Row| {
            Ok(DecisionRecord {
                id: r.get(0)?,
                project_id: r.get(1)?,
                scope: r.get(2)?,
                text: r.get(3)?,
                approved_action: r.get(4)?,
                decided_by: r.get(5)?,
                decided_at: r.get(6)?,
                source_ref: r.get(7)?,
            })
        };
        let rows = if let Some(pid) = project_id {
            stmt.query_map([pid], mapper)?
        } else {
            stmt.query_map([], mapper)?
        };
        let mut out = Vec::new();
        for r in rows {
            out.push(r?);
        }
        Ok(out)
    }

    pub fn request_approval(
        &self,
        project_id: &str,
        thread_id: Option<&str>,
        requester: &str,
        action: &str,
        risk_tier: &str,
        note: Option<&str>,
    ) -> Result<ApprovalRecord> {
        if crate::policy::HARD_BLOCKS.contains(&action) || risk_tier == "red" {
            bail!(
                "cannot request approval for hard-blocked/red action: {}",
                action
            );
        }
        let id = Uuid::new_v4().to_string();
        let now = Utc::now().to_rfc3339();
        let note = note.map(iv_adapter::redact_text);
        self.conn.execute(
            "INSERT INTO approval (id,thread_id,project_id,requester,action,risk_tier,status,note,created_at) VALUES (?1,?2,?3,?4,?5,?6,'pending',?7,?8)",
            params![id, thread_id, project_id, requester, action, risk_tier, note, now],
        )?;
        let rec = self.record_receipt(
            "approval",
            &format!("approval:{}", id),
            None,
            None,
            None,
            None,
            Some(project_id),
            thread_id,
            None,
        )?;
        self.log_event(
            project_id,
            thread_id,
            "approval",
            requester,
            json!({"approval": id, "action": action, "status": "pending"}),
            &[rec.reference],
        )?;
        self.get_approval(&id)
    }

    pub fn decide_approval(
        &self,
        id: &str,
        approver: &str,
        role: Option<&str>,
        approve: bool,
        note: Option<&str>,
    ) -> Result<ApprovalRecord> {
        let Some(role) = role.map(str::trim).filter(|s| !s.is_empty()) else {
            bail!("approval requires an explicit role that can approve");
        };
        enforce_role_action(Some(role), "approve")?;
        let current = self.get_approval(id)?;
        if current.status != "pending" {
            bail!("approval {} is already {}", id, current.status);
        }
        if crate::policy::HARD_BLOCKS.contains(&current.action.as_str())
            || current.risk_tier == "red"
        {
            bail!("cannot approve hard-blocked/red action: {}", current.action);
        }
        let status = if approve { "approved" } else { "denied" };
        let now = Utc::now().to_rfc3339();
        let note = note.map(iv_adapter::redact_text);
        self.conn.execute(
            "UPDATE approval SET status=?1, approver=?2, decided_at=?3, note=COALESCE(?4, note) WHERE id=?5",
            params![status, approver, now, note, id],
        )?;
        if let Some(pid) = current.project_id.as_deref() {
            self.log_event(
                pid,
                current.thread_id.as_deref(),
                "approval",
                approver,
                json!({"approval": id, "status": status, "action": current.action}),
                &[format!("approval:{}", id)],
            )?;
        }
        self.get_approval(id)
    }

    pub fn get_approval(&self, id: &str) -> Result<ApprovalRecord> {
        self.conn
            .query_row(
                "SELECT id,thread_id,project_id,requester,action,risk_tier,status,approver,decided_at,note FROM approval WHERE id=?1",
                [id],
                |r| {
                    Ok(ApprovalRecord {
                        id: r.get(0)?,
                        thread_id: r.get(1)?,
                        project_id: r.get(2)?,
                        requester: r.get(3)?,
                        action: r.get(4)?,
                        risk_tier: r.get(5)?,
                        status: r.get(6)?,
                        approver: r.get(7)?,
                        decided_at: r.get(8)?,
                        note: r.get(9)?,
                    })
                },
            )
            .map_err(|e| e.into())
    }

    pub fn list_approvals(&self, project_id: Option<&str>) -> Result<Vec<ApprovalRecord>> {
        let mut stmt = if project_id.is_some() {
            self.conn.prepare(
                "SELECT id,thread_id,project_id,requester,action,risk_tier,status,approver,decided_at,note FROM approval WHERE project_id=?1 ORDER BY COALESCE(created_at, decided_at, id)",
            )?
        } else {
            self.conn.prepare(
                "SELECT id,thread_id,project_id,requester,action,risk_tier,status,approver,decided_at,note FROM approval ORDER BY COALESCE(created_at, decided_at, id)",
            )?
        };
        let mapper = |r: &rusqlite::Row| {
            Ok(ApprovalRecord {
                id: r.get(0)?,
                thread_id: r.get(1)?,
                project_id: r.get(2)?,
                requester: r.get(3)?,
                action: r.get(4)?,
                risk_tier: r.get(5)?,
                status: r.get(6)?,
                approver: r.get(7)?,
                decided_at: r.get(8)?,
                note: r.get(9)?,
            })
        };
        let rows = if let Some(pid) = project_id {
            stmt.query_map([pid], mapper)?
        } else {
            stmt.query_map([], mapper)?
        };
        let mut out = Vec::new();
        for r in rows {
            out.push(r?);
        }
        Ok(out)
    }

    pub fn start_review_checkout(
        &self,
        thread_id: &str,
        iv_home: &Path,
        reviewer_actor: &str,
    ) -> Result<PathBuf> {
        let (project_id, worktree, repo): (String, String, String) = self.conn.query_row(
            "SELECT t.project_id, t.worktree_path, p.path FROM thread t JOIN project p ON p.id=t.project_id WHERE t.id=?1",
            [thread_id],
            |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)),
        )?;
        let head = WorktreeManager::head_sha(Path::new(&worktree))?;
        let dest = iv_home
            .join("worktrees")
            .join(&project_id)
            .join(format!("{}-review", thread_id));
        if dest.exists() {
            WorktreeManager::restore_writable_checkout(&dest)?;
            WorktreeManager::remove(Path::new(&repo), &dest, true)?;
        }
        WorktreeManager::create_readonly_checkout(Path::new(&repo), &dest, &head)?;
        let now = Utc::now().to_rfc3339();
        self.conn.execute(
            "UPDATE thread SET review_worktree_path=?1, head_sha=?2, updated_at=?3 WHERE id=?4",
            params![dest.to_string_lossy().to_string(), head, now, thread_id],
        )?;
        self.assign_role(
            &project_id,
            Some(thread_id),
            None,
            "reviewer",
            reviewer_actor,
        )?;
        let _ = self.record_receipt(
            "commit",
            &format!("commit:{}", head),
            None,
            None,
            None,
            Some(&head),
            Some(&project_id),
            Some(thread_id),
            None,
        )?;
        self.log_event(
            &project_id,
            Some(thread_id),
            "review",
            reviewer_actor,
            json!({"action": "start_review", "head_sha": head, "checkout": dest.to_string_lossy()}),
            &[format!("commit:{}", head)],
        )?;
        Ok(dest)
    }

    #[allow(clippy::too_many_arguments)]
    pub fn submit_review(
        &self,
        thread_id: &str,
        reviewer_actor: &str,
        reviewer_role: &str,
        verdict: &str,
        findings: Option<&str>,
        claimed_head_sha: &str,
    ) -> Result<ReviewRecord> {
        enforce_role_action(Some(reviewer_role), "review")?;
        if !REVIEW_VERDICTS.contains(&verdict) {
            bail!("invalid verdict: {}", verdict);
        }
        let (project_id, worktree, author, review_wt): (
            String,
            Option<String>,
            Option<String>,
            Option<String>,
        ) = self.conn.query_row(
            "SELECT project_id, worktree_path, author, review_worktree_path FROM thread WHERE id=?1",
            [thread_id],
            |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?)),
        )?;
        let Some(review_checkout) = review_wt.filter(|p| !p.is_empty()) else {
            bail!("cannot review: start an isolated read-only review checkout first");
        };
        if !WorktreeManager::is_readonly_checkout(Path::new(&review_checkout)) {
            bail!("cannot review: review checkout is not read-only");
        }
        let current_sha = if let Some(wt) = worktree.as_deref() {
            WorktreeManager::head_sha(Path::new(wt)).unwrap_or_default()
        } else {
            String::new()
        };
        if current_sha.is_empty() {
            bail!("cannot review: thread has no head sha");
        }
        let review_sha = WorktreeManager::head_sha(Path::new(&review_checkout)).unwrap_or_default();
        if review_sha != current_sha {
            bail!(
                "review checkout sha {} does not match current head {}",
                review_sha,
                current_sha
            );
        }
        if claimed_head_sha != current_sha {
            bail!(
                "review head_sha {} does not match current head {}",
                claimed_head_sha,
                current_sha
            );
        }
        let author_actor = author.clone().unwrap_or_else(|| "author".into());
        if reviewer_actor == author_actor {
            bail!("author cannot review their own change");
        }
        let independent = reviewer_actor != author_actor && reviewer_role == "reviewer";
        if !independent {
            bail!("review must be independent of the author");
        }
        let id = Uuid::new_v4().to_string();
        let now = Utc::now().to_rfc3339();
        let findings = findings.map(iv_adapter::redact_text);
        self.conn.execute(
            "INSERT INTO review (id,thread_id,project_id,head_sha,reviewer_role,reviewer_actor,author_actor,verdict,findings,independent_of_author,created_at) VALUES (?1,?2,?3,?4,?5,?6,?7,?8,?9,1,?10)",
            params![id, thread_id, project_id, current_sha, reviewer_role, reviewer_actor, author_actor, verdict, findings, now],
        )?;
        let rec = self.record_receipt(
            "review",
            &format!("review:{}", id),
            None,
            None,
            None,
            Some(&current_sha),
            Some(&project_id),
            Some(thread_id),
            None,
        )?;
        self.log_event(
            &project_id,
            Some(thread_id),
            "review",
            reviewer_actor,
            json!({
                "review": id,
                "verdict": verdict,
                "head_sha": current_sha,
                "independent_of_author": true
            }),
            &[rec.reference, format!("commit:{}", current_sha)],
        )?;
        Ok(ReviewRecord {
            id,
            thread_id: thread_id.to_string(),
            head_sha: current_sha,
            reviewer_role: reviewer_role.to_string(),
            reviewer_actor: reviewer_actor.to_string(),
            author_actor: Some(author_actor),
            verdict: verdict.to_string(),
            findings,
            independent_of_author: true,
            created_at: now,
        })
    }

    pub fn list_reviews(&self, thread_id: &str) -> Result<Vec<ReviewRecord>> {
        let mut stmt = self.conn.prepare(
            "SELECT id,thread_id,head_sha,reviewer_role,reviewer_actor,author_actor,verdict,findings,independent_of_author,created_at FROM review WHERE thread_id=?1 ORDER BY created_at",
        )?;
        let rows = stmt.query_map([thread_id], |r| {
            Ok(ReviewRecord {
                id: r.get(0)?,
                thread_id: r.get(1)?,
                head_sha: r.get(2)?,
                reviewer_role: r.get(3)?,
                reviewer_actor: r.get(4)?,
                author_actor: r.get(5)?,
                verdict: r.get(6)?,
                findings: r.get(7)?,
                independent_of_author: r.get::<_, i64>(8)? != 0,
                created_at: r.get(9)?,
            })
        })?;
        let mut out = Vec::new();
        for r in rows {
            out.push(r?);
        }
        Ok(out)
    }

    /// Refresh checks from the thread PR. On lookup failure, store `unknown` so a stale green cannot linger.
    pub fn refresh_checks_status(&self, thread_id: &str) -> Result<String> {
        let (worktree, head_sha): (Option<String>, Option<String>) = self.conn.query_row(
            "SELECT worktree_path, head_sha FROM thread WHERE id=?1",
            [thread_id],
            |r| Ok((r.get(0)?, r.get(1)?)),
        )?;
        let expected = head_sha.unwrap_or_default();
        let status = match worktree.as_deref() {
            Some(wt) if !wt.is_empty() => {
                WorktreeManager::pr_checks_status(Path::new(wt), &expected)
                    .unwrap_or_else(|_| "unknown".into())
            }
            _ => "unknown".into(),
        };
        // The UI refreshes readiness on thread events, so an unchanged status must not log one.
        let stored: Option<String> = self
            .conn
            .query_row(
                "SELECT checks_status FROM pull_request WHERE thread_id=?1",
                [thread_id],
                |r| r.get(0),
            )
            .ok()
            .flatten();
        if stored.as_deref() != Some(status.as_str()) {
            self.set_checks_status(thread_id, &status)?;
        }
        Ok(status)
    }

    pub fn set_checks_status(&self, thread_id: &str, status: &str) -> Result<()> {
        let now = Utc::now().to_rfc3339();
        self.conn.execute(
            "UPDATE thread SET checks_status=?1, updated_at=?2 WHERE id=?3",
            params![status, now, thread_id],
        )?;
        self.conn.execute(
            "INSERT INTO pull_request (thread_id,checks_status,updated_at) VALUES (?1,?2,?3)
             ON CONFLICT(thread_id) DO UPDATE SET checks_status=excluded.checks_status, updated_at=excluded.updated_at",
            params![thread_id, status, now],
        )?;
        let project_id: String = self.conn.query_row(
            "SELECT project_id FROM thread WHERE id=?1",
            [thread_id],
            |r| r.get(0),
        )?;
        let _ = self.record_receipt(
            "check",
            &format!("check:{}:{}", thread_id, status),
            None,
            None,
            None,
            None,
            Some(&project_id),
            Some(thread_id),
            None,
        )?;
        self.log_event(
            &project_id,
            Some(thread_id),
            "system",
            "daemon",
            json!({"checks_status": status}),
            &[format!("check:{}:{}", thread_id, status)],
        )?;
        Ok(())
    }

    pub fn merge_readiness(&self, thread_id: &str) -> Result<MergeReadiness> {
        let (worktree, stored_sha, checks): (Option<String>, Option<String>, Option<String>) =
            self.conn.query_row(
                "SELECT worktree_path, head_sha, checks_status FROM thread WHERE id=?1",
                [thread_id],
                |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)),
            )?;
        let head_sha = if let Some(wt) = worktree.as_deref() {
            WorktreeManager::head_sha(Path::new(wt))
                .unwrap_or_else(|_| stored_sha.unwrap_or_default())
        } else {
            stored_sha.unwrap_or_default()
        };
        let checks_status = checks.unwrap_or_else(|| "unknown".into());
        let checks_green = checks_status == "green" || checks_status == "success";
        let reviews = self.list_reviews(thread_id)?;
        // Latest independent verdict for the current head SHA wins. A later fail closes the gate.
        let review_ok = reviews
            .iter()
            .rev()
            .find(|r| r.head_sha == head_sha && r.independent_of_author)
            .map(|r| r.verdict == "approve" || r.verdict == "approve_with_notes")
            .unwrap_or(false);
        let mut reasons = Vec::new();
        if head_sha.is_empty() {
            reasons.push("missing head sha".into());
        }
        if !review_ok {
            reasons.push(
                "independent approve or approve_with_notes required for current head_sha".into(),
            );
        }
        if !checks_green {
            reasons.push("checks are not green".into());
        }
        let ready = review_ok && checks_green && !head_sha.is_empty();
        Ok(MergeReadiness {
            thread_id: thread_id.to_string(),
            head_sha,
            checks_status,
            review_ok,
            checks_green,
            ready,
            reasons,
        })
    }

    /// Explicit merge. Never auto-merges. Hard-blocked until review + green checks.
    pub fn merge_thread(
        &self,
        thread_id: &str,
        actor: &str,
        role: Option<&str>,
        confirm: bool,
    ) -> Result<String> {
        if !confirm {
            bail!("merge requires explicit confirmation");
        }
        let Some(role) = role.map(str::trim).filter(|s| !s.is_empty()) else {
            bail!("merge requires an explicit master role");
        };
        enforce_role_action(Some(role), "merge")?;
        let ready = self.merge_readiness(thread_id)?;
        let project_id: String = self.conn.query_row(
            "SELECT project_id FROM thread WHERE id=?1",
            [thread_id],
            |r| r.get(0),
        )?;
        if !ready.ready {
            let _ = self.log_event(
                &project_id,
                Some(thread_id),
                "system",
                actor,
                json!({"merge": "blocked", "reasons": ready.reasons, "head_sha": ready.head_sha}),
                &[],
            )?;
            bail!("merge blocked: {}", ready.reasons.join("; "));
        }
        // Still no auto-merge: this is an explicit authorized action after the gate.
        let worktree: String = self.conn.query_row(
            "SELECT worktree_path FROM thread WHERE id=?1",
            [thread_id],
            |r| r.get(0),
        )?;
        let url = WorktreeManager::merge_pr(Path::new(&worktree), Some(&ready.head_sha))?;
        self.log_event(
            &project_id,
            Some(thread_id),
            "system",
            actor,
            json!({"merge": "completed", "head_sha": ready.head_sha, "url": url}),
            &[format!("commit:{}", ready.head_sha)],
        )?;
        Ok(url)
    }

    pub fn rebuild_projection(&self, project_id: &str) -> Result<()> {
        let path = self.project_path(project_id)?;
        let root = PathBuf::from(&path);
        let ledger_path = root.join("work/ledger.md");
        if ledger_path.exists() {
            let doc = parse_ledger(&std::fs::read_to_string(&ledger_path)?);
            for row in doc.rows {
                if !row.id.starts_with("T-") {
                    continue;
                }
                let title = row.cells.get(1).cloned().unwrap_or_else(|| row.id.clone());
                let owner = row.cells.get(3).cloned();
                let status = row
                    .cells
                    .get(4)
                    .cloned()
                    .unwrap_or_else(|| "unknown".into());
                let now = Utc::now().to_rfc3339();
                self.conn.execute(
                    "INSERT INTO task (id,project_id,title,status,owner_role,brief_path,created_at,updated_at)
                     VALUES (?1,?2,?3,?4,?5,?6,?7,?7)
                     ON CONFLICT(project_id, id) DO UPDATE SET title=excluded.title, status=excluded.status, owner_role=excluded.owner_role, updated_at=excluded.updated_at",
                    params![
                        row.id,
                        project_id,
                        title,
                        status,
                        owner,
                        format!("work/tasks/{}.md", row.id),
                        now
                    ],
                )?;
            }
        }
        let decisions_path = root.join("work/decisions.md");
        if decisions_path.exists() {
            let entries = parse_decisions(&std::fs::read_to_string(&decisions_path)?);
            for entry in entries {
                let source_ref = format!("work/decisions.md:{}", entry.line);
                let exists: bool = self
                    .conn
                    .query_row(
                        "SELECT 1 FROM decision WHERE project_id=?1 AND source_ref=?2",
                        params![project_id, source_ref],
                        |_| Ok(true),
                    )
                    .unwrap_or(false);
                if exists {
                    continue;
                }
                let id = Uuid::new_v4().to_string();
                let now = Utc::now().to_rfc3339();
                let text = entry
                    .bullets
                    .iter()
                    .map(|b| b.text.clone())
                    .collect::<Vec<_>>()
                    .join(" ");
                self.conn.execute(
                    "INSERT INTO decision (id,project_id,scope,text,decided_at,source_ref) VALUES (?1,?2,?3,?4,?5,?6)",
                    params![id, project_id, entry.heading, text, now, source_ref],
                )?;
            }
        }
        let tasks_dir = root.join("work/tasks");
        if tasks_dir.is_dir() {
            for entry in std::fs::read_dir(&tasks_dir)? {
                let entry = entry?;
                let name = entry.file_name().to_string_lossy().to_string();
                if !name.starts_with("T-") || !name.ends_with(".md") {
                    continue;
                }
                let rel = format!("work/tasks/{}", name);
                let text = std::fs::read_to_string(entry.path())?;
                let doc = parse_task(&rel, &text);
                let title = doc
                    .title
                    .split_once('—')
                    .map(|(_, t)| t.trim().to_string())
                    .unwrap_or(doc.title.clone());
                let status = task_field(&doc, "Status").unwrap_or("unknown").to_string();
                let owner = task_field(&doc, "Owner (agent)").map(str::to_string);
                let risk = task_field(&doc, "Risk tier").map(str::to_string);
                let now = Utc::now().to_rfc3339();
                self.conn.execute(
                    "INSERT INTO task (id,project_id,title,status,owner_role,risk_tier,brief_path,created_at,updated_at)
                     VALUES (?1,?2,?3,?4,?5,?6,?7,?8,?8)
                     ON CONFLICT(project_id, id) DO UPDATE SET title=excluded.title, status=excluded.status, owner_role=excluded.owner_role, risk_tier=excluded.risk_tier, brief_path=excluded.brief_path, updated_at=excluded.updated_at",
                    params![doc.id, project_id, title, status, owner, risk, rel, now],
                )?;
            }
        }
        Ok(())
    }

    pub fn replay(&self, thread_id: &str) -> Result<Vec<ReplayFrame>> {
        let log = EventLog { conn: self.conn };
        let events = log.list(thread_id)?;
        let mut frames = Vec::new();
        for ev in events {
            let payload = serde_json::from_str(&ev.payload_json).unwrap_or(json!({}));
            frames.push(ReplayFrame {
                seq: ev.seq,
                ts: ev.ts,
                event_type: ev.event_type,
                actor: ev.actor,
                payload,
                receipt_refs: ev.receipt_refs,
            });
        }
        Ok(frames)
    }

    pub fn live_snapshot(&self, project_id: Option<&str>) -> Result<LiveSnapshot> {
        let mut roster = Vec::new();
        for role in ROSTER {
            let assigned: Option<(String, Option<String>, Option<String>)> = if let Some(pid) =
                project_id
            {
                self.conn
                    .query_row(
                        "SELECT actor, thread_id, session_id FROM roster_assignment WHERE project_id=?1 AND role_id=?2 ORDER BY assigned_at DESC LIMIT 1",
                        params![pid, role.id],
                        |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)),
                    )
                    .ok()
            } else {
                self.conn
                    .query_row(
                        "SELECT actor, thread_id, session_id FROM roster_assignment WHERE role_id=?1 ORDER BY assigned_at DESC LIMIT 1",
                        [role.id],
                        |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)),
                    )
                    .ok()
            };
            let (actor, thread_id, session_id, status) = if let Some((a, t, s)) = assigned {
                let st = if let Some(sid) = s.as_deref() {
                    self.conn
                        .query_row("SELECT status FROM session WHERE id=?1", [sid], |r| {
                            r.get::<_, String>(0)
                        })
                        .unwrap_or_else(|_| "assigned".into())
                } else if let Some(tid) = t.as_deref() {
                    self.conn
                        .query_row("SELECT status FROM thread WHERE id=?1", [tid], |r| {
                            r.get::<_, String>(0)
                        })
                        .unwrap_or_else(|_| "assigned".into())
                } else {
                    "assigned".into()
                };
                (Some(a), t, s, st)
            } else {
                (None, None, None, "idle".into())
            };
            roster.push(RosterCell {
                role: role.id.to_string(),
                actor,
                thread_id,
                session_id,
                status,
            });
        }

        let tasks = self.list_tasks(project_id)?;
        let pending = tasks
            .iter()
            .filter(|t| !t.status.starts_with("done") && !t.status.starts_with("completed"))
            .count() as u32;

        let events_total: i64 = if let Some(pid) = project_id {
            self.conn.query_row(
                "SELECT COUNT(*) FROM event e JOIN thread t ON t.id=e.thread_id WHERE t.project_id=?1",
                [pid],
                |r| r.get(0),
            )?
        } else {
            self.conn
                .query_row("SELECT COUNT(*) FROM event", [], |r| r.get(0))?
        };

        let cutoff = (Utc::now() - chrono::Duration::seconds(60)).to_rfc3339();
        let drip_rate: i64 = if let Some(pid) = project_id {
            self.conn.query_row(
                "SELECT COUNT(*) FROM event e JOIN thread t ON t.id=e.thread_id WHERE t.project_id=?1 AND e.ts>=?2",
                params![pid, cutoff],
                |r| r.get(0),
            )?
        } else {
            self.conn
                .query_row("SELECT COUNT(*) FROM event WHERE ts>=?1", [cutoff], |r| {
                    r.get(0)
                })?
        };

        let mut infusions = Vec::new();
        let mut stmt = if project_id.is_some() {
            self.conn.prepare(
                "SELECT e.seq,e.ts,e.event_type,e.actor,e.payload_json,e.receipt_refs FROM event e JOIN thread t ON t.id=e.thread_id WHERE t.project_id=?1 ORDER BY e.ts DESC, e.seq DESC LIMIT 24",
            )?
        } else {
            self.conn.prepare(
                "SELECT seq,ts,event_type,actor,payload_json,receipt_refs FROM event ORDER BY ts DESC, seq DESC LIMIT 24",
            )?
        };
        let mapper = |r: &rusqlite::Row| {
            let payload_json: String = r.get(4)?;
            let refs: Option<String> = r.get(5)?;
            Ok(ReplayFrame {
                seq: r.get::<_, i64>(0)? as u64,
                ts: r.get(1)?,
                event_type: r.get(2)?,
                actor: r.get(3)?,
                payload: serde_json::from_str(&payload_json).unwrap_or(json!({})),
                receipt_refs: refs
                    .as_deref()
                    .and_then(|s| serde_json::from_str(s).ok())
                    .unwrap_or_default(),
            })
        };
        let rows = if let Some(pid) = project_id {
            stmt.query_map([pid], mapper)?
        } else {
            stmt.query_map([], mapper)?
        };
        for r in rows {
            infusions.push(r?);
        }

        Ok(LiveSnapshot {
            roster,
            bag_level: pending,
            drip_rate: drip_rate as u32,
            infusions,
            tasks,
            events_total: events_total as u64,
        })
    }

    pub fn reviewer_write_file(&self, thread_id: &str, rel: &str, contents: &str) -> Result<()> {
        let (role, review_wt, worktree): (Option<String>, Option<String>, Option<String>) =
            self.conn.query_row(
                "SELECT role, review_worktree_path, worktree_path FROM thread WHERE id=?1",
                [thread_id],
                |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)),
            )?;
        enforce_role_action(role.as_deref(), "edit")?;
        if review_wt.is_some() && role.as_deref() == Some("reviewer") {
            bail!("reviewer cannot edit files");
        }
        let dest_root = worktree.unwrap_or_default();
        if dest_root.is_empty() {
            bail!("no checkout for thread");
        }
        if role.as_deref() == Some("reviewer") {
            bail!("reviewer cannot edit files");
        }
        let path = Path::new(&dest_root).join(rel);
        if let Some(parent) = path.parent() {
            std::fs::create_dir_all(parent)?;
        }
        std::fs::write(&path, contents)?;
        Ok(())
    }

    pub fn reviewer_try_edit(&self, thread_id: &str, rel: &str, contents: &str) -> Result<()> {
        let review_wt: Option<String> = self.conn.query_row(
            "SELECT review_worktree_path FROM thread WHERE id=?1",
            [thread_id],
            |r| r.get(0),
        )?;
        let Some(root) = review_wt else {
            bail!("no review checkout");
        };
        enforce_role_action(Some("reviewer"), "edit")?;
        let path = Path::new(&root).join(rel);
        std::fs::write(path, contents)?;
        Ok(())
    }
}
