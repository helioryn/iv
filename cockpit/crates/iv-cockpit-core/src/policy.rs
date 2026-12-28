use anyhow::Result;
use chrono::Utc;
use rusqlite::{params, Connection};
use uuid::Uuid;

pub const HARD_BLOCKS: &[&str] = &[
    "commit_default_branch",
    "force_push",
    "expose_secret",
    "auto_merge",
    "delete_dirty_worktree",
    "push_default_branch",
];

pub const CANONICAL_MODES: &[&str] = &["supervised", "auto_accept", "auto", "full_access"];

#[derive(Debug, Clone)]
pub struct PolicyDecision {
    pub id: String,
    pub allowed: bool,
    pub reason: String,
    pub risk_tier: String,
    pub mode: String,
}

pub struct PolicyEngine<'a> {
    pub conn: &'a Connection,
}

impl<'a> PolicyEngine<'a> {
    /// Evaluate an action. Mode is resolved from the thread if thread_id is given,
    /// otherwise defaults to "supervised".
    pub fn evaluate(
        &self,
        thread_id: Option<&str>,
        project_id: Option<&str>,
        action: &str,
        risk_tier: &str,
    ) -> Result<PolicyDecision> {
        let mode = self
            .mode_for_thread(thread_id)
            .unwrap_or_else(|_| "supervised".to_string());
        self.evaluate_with_mode(thread_id, project_id, action, risk_tier, &mode)
    }

    pub fn evaluate_with_mode(
        &self,
        thread_id: Option<&str>,
        project_id: Option<&str>,
        action: &str,
        risk_tier: &str,
        mode: &str,
    ) -> Result<PolicyDecision> {
        let mode = normalize_mode(mode);
        let hard_blocked = HARD_BLOCKS.contains(&action);
        let allowed = if hard_blocked || risk_tier == "red" {
            false
        } else {
            decide(&mode, action, risk_tier)
        };

        let reason = if hard_blocked {
            format!("hard block: {}", action)
        } else if risk_tier == "red" {
            "red actions are blocked".to_string()
        } else if allowed {
            "allowed by policy".to_string()
        } else {
            "requires approval / denied".to_string()
        };

        let id = Uuid::new_v4().to_string();
        let now = Utc::now().to_rfc3339();
        self.conn.execute(
            "INSERT INTO policy_decision (id,thread_id,project_id,action,risk_tier,allowed,reason,decided_at) VALUES (?1,?2,?3,?4,?5,?6,?7,?8)",
            params![id, thread_id, project_id, action, risk_tier, allowed as i64, reason, now],
        )?;
        Ok(PolicyDecision {
            id,
            allowed,
            reason,
            risk_tier: risk_tier.to_string(),
            mode,
        })
    }

    pub fn mode_for_thread(&self, thread_id: Option<&str>) -> Result<String> {
        if let Some(tid) = thread_id {
            let m: String = self
                .conn
                .query_row(
                    "SELECT permission_mode FROM thread WHERE id=?1",
                    [tid],
                    |r| r.get(0),
                )
                .unwrap_or_else(|_| "supervised".to_string());
            Ok(normalize_mode(&m))
        } else {
            Ok("supervised".to_string())
        }
    }

    /// Record an approval (owner/delegated) for a prior policy decision.
    #[allow(clippy::too_many_arguments)]
    pub fn record_approval(
        &self,
        decision_id: Option<&str>,
        thread_id: Option<&str>,
        project_id: Option<&str>,
        requester: &str,
        action: &str,
        risk_tier: &str,
        approver: &str,
        note: Option<&str>,
    ) -> Result<String> {
        if HARD_BLOCKS.contains(&action) || risk_tier == "red" {
            anyhow::bail!("cannot approve hard-blocked/red action: {}", action);
        }
        let id = Uuid::new_v4().to_string();
        let now = Utc::now().to_rfc3339();
        let note = note.map(iv_adapter::redact_text);
        self.conn.execute(
            "INSERT INTO approval (id,decision_id,thread_id,project_id,requester,action,risk_tier,status,approver,decided_at,note) VALUES (?1,?2,?3,?4,?5,?6,?7,'approved',?8,?9,?10)",
            params![id, decision_id, thread_id, project_id, requester, action, risk_tier, approver, now, note],
        )?;
        Ok(id)
    }

    pub fn record_audit(
        &self,
        thread_id: Option<&str>,
        project_id: Option<&str>,
        actor: &str,
        action: &str,
        outcome: &str,
        detail: Option<&str>,
    ) -> Result<()> {
        let id = Uuid::new_v4().to_string();
        let now = Utc::now().to_rfc3339();
        let detail = detail.map(iv_adapter::redact_text);
        self.conn.execute(
            "INSERT INTO audit_event (id,thread_id,project_id,actor,action,outcome,detail,ts) VALUES (?1,?2,?3,?4,?5,?6,?7,?8)",
            params![id, thread_id, project_id, actor, action, outcome, detail, now],
        )?;
        Ok(())
    }
}

pub fn normalize_mode_pub(m: &str) -> String {
    normalize_mode(m)
}

pub fn is_canonical_mode(m: &str) -> bool {
    CANONICAL_MODES.contains(&normalize_mode(m).as_str())
}

fn decide(mode: &str, action: &str, risk_tier: &str) -> bool {
    match mode {
        "full_access" => risk_tier == "green" || risk_tier == "amber",
        "auto" => risk_tier == "green",
        "auto_accept" => risk_tier == "green" && is_worktree_edit_action(action),
        "plan_only" => false,
        // Supervised (default): ask for green and amber.
        _ => false,
    }
}

fn is_worktree_edit_action(action: &str) -> bool {
    matches!(
        action,
        "edit" | "write" | "file_edit" | "apply_patch" | "read" | "list" | "glob" | "grep"
    )
}

fn normalize_mode(m: &str) -> String {
    match m.trim().to_ascii_lowercase().replace('-', "_").as_str() {
        "supervised" => "supervised".to_string(),
        "auto_edit" | "autoedit" | "autoaccept" | "auto_accept" => "auto_accept".to_string(),
        "auto" => "auto".to_string(),
        "plan_only" | "planonly" => "plan_only".to_string(),
        "full_access" | "fullaccess" => "full_access".to_string(),
        other => other.to_string(),
    }
}

pub fn mode_from_permission_mode(pm: &str) -> String {
    normalize_mode(pm)
}
