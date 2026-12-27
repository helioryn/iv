use anyhow::Result;
use chrono::Utc;
use rusqlite::{params, Connection};
use uuid::Uuid;

#[derive(Debug, Clone)]
pub struct PolicyDecision {
    pub id: String,
    pub allowed: bool,
    pub reason: String,
    pub risk_tier: String,
}

pub struct PolicyEngine<'a> {
    pub conn: &'a Connection,
}

impl<'a> PolicyEngine<'a> {
    pub fn evaluate(
        &self,
        thread_id: Option<&str>,
        project_id: Option<&str>,
        action: &str,
        risk_tier: &str,
    ) -> Result<PolicyDecision> {
        // Hard blocks (red): default-branch commit, force-push, secret exposure, auto-merge.
        let blocked = matches!(
            action,
            "commit_default_branch" | "force_push" | "expose_secret" | "auto_merge"
        );
        let allowed = if blocked {
            false
        } else {
            // green allowed, amber denied by default (needs approval), red denied
            risk_tier == "green"
        };
        let reason = if blocked {
            format!("hard block: {}", action)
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
        })
    }
}
