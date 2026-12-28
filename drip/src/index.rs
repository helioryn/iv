use crate::model::Candidate;
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
use std::fs;
use std::path::Path;
use std::time::UNIX_EPOCH;

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct IndexEntry {
    pub path: String,
    pub mtime_ns: u128,
    pub size: u64,
    pub dropped_receipt: u64,
    pub dropped_empty: u64,
    pub facts: Vec<Candidate>,
}

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
pub struct Index {
    pub entries: BTreeMap<String, IndexEntry>,
}

pub fn stamp(source: &Path, rel: &str) -> Option<(u128, u64)> {
    let meta = fs::symlink_metadata(source.join(rel)).ok()?;
    if !meta.file_type().is_file() {
        return None;
    }
    let mtime = meta
        .modified()
        .ok()?
        .duration_since(UNIX_EPOCH)
        .ok()?
        .as_nanos();
    Some((mtime, meta.len()))
}

impl Index {
    pub fn load(source: &Path) -> Self {
        let path = source.join(".iv-index.json");
        let Ok(text) = fs::read_to_string(path) else {
            return Self::default();
        };
        serde_json::from_str(&text).unwrap_or_default()
    }

    pub fn hit(&self, source: &Path, rel: &str) -> Option<&IndexEntry> {
        let (mtime_ns, size) = stamp(source, rel)?;
        let entry = self.entries.get(rel)?;
        if entry.mtime_ns == mtime_ns && entry.size == size {
            Some(entry)
        } else {
            None
        }
    }

    pub fn store(
        &mut self,
        source: &Path,
        rel: &str,
        facts: Vec<Candidate>,
        dropped_receipt: u64,
        dropped_empty: u64,
    ) {
        if let Some((mtime_ns, size)) = stamp(source, rel) {
            self.entries.insert(
                rel.to_string(),
                IndexEntry {
                    path: rel.to_string(),
                    mtime_ns,
                    size,
                    dropped_receipt,
                    dropped_empty,
                    facts,
                },
            );
        }
    }

    pub fn save(&self, source: &Path) {
        if let Ok(text) = serde_json::to_string_pretty(self) {
            let _ = fs::write(source.join(".iv-index.json"), format!("{text}\n"));
        }
    }
}
