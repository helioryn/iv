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
        let id = Uuid::new_v4().to_string();
        conn.execute(
            "INSERT INTO project (id, name, path, default_branch) VALUES (?1,?2,?3,?4)",
            params![id, name, path, default_branch],
        )?;
        Ok(Self {
            id,
            name: name.to_string(),
            path: path.to_string(),
            default_branch: default_branch.to_string(),
            source_root: None,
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
