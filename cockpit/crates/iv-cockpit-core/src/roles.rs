use anyhow::{bail, Result};
use serde::Serialize;

/// Named roster role with capability and checkout constraints.
#[derive(Debug, Clone, Serialize, PartialEq, Eq)]
pub struct RoleDef {
    pub id: &'static str,
    pub brief: &'static str,
    pub default_permission_mode: &'static str,
    pub can_edit: bool,
    pub can_commit: bool,
    pub can_push: bool,
    pub can_review: bool,
    pub can_merge: bool,
    pub can_approve: bool,
    pub read_only_checkout: bool,
}

/// Default IV roster. Reviewer is isolated and read-only; merge stays master-only.
pub const ROSTER: &[RoleDef] = &[
    RoleDef {
        id: "master",
        brief: "Coordinates the roster, records owner decisions, and performs explicit merges after independent review.",
        default_permission_mode: "supervised",
        can_edit: true,
        can_commit: true,
        can_push: true,
        can_review: false,
        can_merge: true,
        can_approve: true,
        read_only_checkout: false,
    },
    RoleDef {
        id: "chief",
        brief: "Plans slices, assigns roster cells, and keeps the ledger current.",
        default_permission_mode: "supervised",
        can_edit: true,
        can_commit: true,
        can_push: true,
        can_review: false,
        can_merge: false,
        can_approve: true,
        read_only_checkout: false,
    },
    RoleDef {
        id: "engineer",
        brief: "Implements the assigned task in a thread worktree.",
        default_permission_mode: "supervised",
        can_edit: true,
        can_commit: true,
        can_push: true,
        can_review: false,
        can_merge: false,
        can_approve: false,
        read_only_checkout: false,
    },
    RoleDef {
        id: "reviewer",
        brief: "Independently reviews a change in a read-only checkout. Cannot edit files or approve their own work.",
        default_permission_mode: "supervised",
        can_edit: false,
        can_commit: false,
        can_push: false,
        can_review: true,
        can_merge: false,
        can_approve: false,
        read_only_checkout: true,
    },
    RoleDef {
        id: "webmaster",
        brief: "Maintains local UI copy and cockpit presentation within the worktree.",
        default_permission_mode: "supervised",
        can_edit: true,
        can_commit: true,
        can_push: true,
        can_review: false,
        can_merge: false,
        can_approve: false,
        read_only_checkout: false,
    },
    RoleDef {
        id: "uiux",
        brief: "Shapes the IV / The Drip interface from real event data.",
        default_permission_mode: "supervised",
        can_edit: true,
        can_commit: true,
        can_push: true,
        can_review: false,
        can_merge: false,
        can_approve: false,
        read_only_checkout: false,
    },
    RoleDef {
        id: "radar",
        brief: "Watches checks, receipts, and replay; reports status without editing.",
        default_permission_mode: "supervised",
        can_edit: false,
        can_commit: false,
        can_push: false,
        can_review: false,
        can_merge: false,
        can_approve: false,
        read_only_checkout: true,
    },
];

pub fn role_by_id(id: &str) -> Option<&'static RoleDef> {
    let key = id.trim().to_ascii_lowercase();
    ROSTER.iter().find(|r| r.id == key)
}

pub fn is_known_role(id: &str) -> bool {
    role_by_id(id).is_some()
}

pub fn role_can_edit(id: &str) -> bool {
    role_by_id(id).map(|r| r.can_edit).unwrap_or(false)
}

pub fn role_is_read_only(id: &str) -> bool {
    role_by_id(id)
        .map(|r| r.read_only_checkout || !r.can_edit)
        .unwrap_or(false)
}

/// Enforce role constraints for a named action. Unknown roles are treated as engineer-like
/// only when empty (legacy threads); otherwise they are refused.
pub fn enforce_role_action(role: Option<&str>, action: &str) -> Result<()> {
    let Some(role) = role.map(str::trim).filter(|s| !s.is_empty()) else {
        return Ok(());
    };
    let Some(def) = role_by_id(role) else {
        bail!("unknown role: {}", role);
    };
    let write_actions = [
        "edit",
        "write",
        "file_edit",
        "apply_patch",
        "commit",
        "push",
        "pr",
        "merge",
        "delete",
    ];
    if write_actions.contains(&action) && (!def.can_edit || def.read_only_checkout) {
        bail!("role {} is read-only and cannot perform {}", def.id, action);
    }
    if action == "commit" && !def.can_commit {
        bail!("role {} cannot commit", def.id);
    }
    if action == "push" && !def.can_push {
        bail!("role {} cannot push", def.id);
    }
    if action == "review" && !def.can_review {
        bail!("role {} cannot submit a review verdict", def.id);
    }
    if action == "merge" && !def.can_merge {
        bail!("role {} cannot merge", def.id);
    }
    if action == "approve" && !def.can_approve {
        bail!("role {} cannot approve", def.id);
    }
    Ok(())
}

pub fn seed_roles(conn: &rusqlite::Connection) -> Result<()> {
    for role in ROSTER {
        conn.execute(
            "INSERT OR REPLACE INTO role (id,brief,default_permission_mode,can_edit,can_commit,can_push,can_review,can_merge,can_approve,read_only_checkout) VALUES (?1,?2,?3,?4,?5,?6,?7,?8,?9,?10)",
            rusqlite::params![
                role.id,
                role.brief,
                role.default_permission_mode,
                role.can_edit as i64,
                role.can_commit as i64,
                role.can_push as i64,
                role.can_review as i64,
                role.can_merge as i64,
                role.can_approve as i64,
                role.read_only_checkout as i64,
            ],
        )?;
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reviewer_is_read_only() {
        let r = role_by_id("reviewer").unwrap();
        assert!(!r.can_edit);
        assert!(r.read_only_checkout);
        assert!(r.can_review);
        assert!(!r.can_merge);
        assert!(enforce_role_action(Some("reviewer"), "edit").is_err());
        assert!(enforce_role_action(Some("reviewer"), "commit").is_err());
        assert!(enforce_role_action(Some("reviewer"), "review").is_ok());
    }

    #[test]
    fn master_can_merge_engineer_cannot() {
        assert!(enforce_role_action(Some("master"), "merge").is_ok());
        assert!(enforce_role_action(Some("engineer"), "merge").is_err());
        assert!(enforce_role_action(Some("engineer"), "edit").is_ok());
    }
}
