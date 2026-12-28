use anyhow::Result;
use chrono::Utc;
use rusqlite::{params, Connection};
use uuid::Uuid;

#[derive(Debug, Clone)]
pub struct Thread {
    pub id: String,
    pub project_id: String,
    pub title: String,
    pub status: String,
    pub worktree_path: Option<String>,
    pub branch: Option<String>,
    pub base_ref: Option<String>,
    pub permission_mode: String,
}

impl Thread {
    pub fn create(
        conn: &Connection,
        project_id: &str,
        title: &str,
        worktree_path: Option<String>,
        branch: Option<String>,
        base_ref: Option<String>,
    ) -> Result<Self> {
        let id = Uuid::new_v4().to_string();
        let now = Utc::now().to_rfc3339();
        conn.execute(
            "INSERT INTO thread (id,project_id,title,status,worktree_path,branch,base_ref,permission_mode,created_at,updated_at) VALUES (?1,?2,?3,'active',?4,?5,?6,'supervised',?7,?7)",
            params![id, project_id, title, worktree_path, branch, base_ref, now],
        )?;
        Ok(Self {
            id,
            project_id: project_id.to_string(),
            title: title.to_string(),
            status: "active".to_string(),
            worktree_path,
            branch,
            base_ref,
            permission_mode: "supervised".to_string(),
        })
    }

    pub fn list(conn: &Connection, project_id: Option<&str>) -> Result<Vec<Self>> {
        let sql = if project_id.is_some() {
            "SELECT id,project_id,title,status,worktree_path,branch,base_ref,permission_mode FROM thread WHERE project_id=?1 ORDER BY created_at"
        } else {
            "SELECT id,project_id,title,status,worktree_path,branch,base_ref,permission_mode FROM thread ORDER BY created_at"
        };
        let mut stmt = conn.prepare(sql)?;
        let mapper = |r: &rusqlite::Row| {
            Ok(Self {
                id: r.get(0)?,
                project_id: r.get(1)?,
                title: r.get(2)?,
                status: r.get(3)?,
                worktree_path: r.get(4)?,
                branch: r.get(5)?,
                base_ref: r.get(6)?,
                permission_mode: r.get(7)?,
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

    pub fn archive(conn: &Connection, id: &str) -> Result<()> {
        let now = Utc::now().to_rfc3339();
        conn.execute(
            "UPDATE thread SET status='archived', updated_at=?1 WHERE id=?2",
            params![now, id],
        )?;
        Ok(())
    }

    pub fn set_permission_mode(conn: &Connection, id: &str, mode: &str) -> Result<()> {
        let now = Utc::now().to_rfc3339();
        let n = conn.execute(
            "UPDATE thread SET permission_mode=?1, updated_at=?2 WHERE id=?3",
            params![mode, now, id],
        )?;
        if n == 0 {
            anyhow::bail!("thread not found: {}", id);
        }
        Ok(())
    }
}
