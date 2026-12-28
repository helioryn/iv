use anyhow::Result;
use chrono::Utc;
use rusqlite::{params, Connection};
use uuid::Uuid;

#[derive(Debug, Clone)]
pub struct Project {
    pub id: String,
    pub name: String,
    pub path: String,
    pub default_branch: String,
    pub source_root: Option<String>,
}

impl Project {
    pub fn add(conn: &Connection, name: &str, path: &str, default_branch: &str) -> Result<Self> {
        Self::add_with_source(conn, name, path, default_branch, None)
    }

    /// Add a project, storing absolute paths. `source_root` is the drip `--source`; a relative
    /// value is resolved against the project path.
    pub fn add_with_source(
        conn: &Connection,
        name: &str,
        path: &str,
        default_branch: &str,
        source_root: Option<&str>,
    ) -> Result<Self> {
        let id = Uuid::new_v4().to_string();
        let abs = std::path::absolute(path)?;
        let source_root = source_root.map(|s| abs.join(s).to_string_lossy().into_owned());
        let path = abs.to_string_lossy().into_owned();
        conn.execute(
            "INSERT INTO project (id, name, path, default_branch, source_root) VALUES (?1,?2,?3,?4,?5)",
            params![id, name, path, default_branch, source_root],
        )?;
        Ok(Self {
            id,
            name: name.to_string(),
            path,
            default_branch: default_branch.to_string(),
            source_root,
        })
    }

    pub fn list(conn: &Connection) -> Result<Vec<Self>> {
        let mut stmt = conn
            .prepare("SELECT id,name,path,default_branch,source_root FROM project ORDER BY name")?;
        let rows = stmt.query_map([], |r| {
            Ok(Self {
                id: r.get(0)?,
                name: r.get(1)?,
                path: r.get(2)?,
                default_branch: r.get(3)?,
                source_root: r.get(4)?,
            })
        })?;
        let mut out = Vec::new();
        for r in rows {
            out.push(r?);
        }
        Ok(out)
    }
}

#[allow(unused)]
pub fn _now() -> String {
    Utc::now().to_rfc3339()
}
