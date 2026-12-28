use crate::model::Pack;
use crate::sanitize::{is_safe_output, scrub};
use crate::textutil::{fnv1a64, hex16};
use serde::{Deserialize, Serialize};
use std::fs;
use std::path::Path;

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct SnapshotFile {
    pub path: String,
    pub available: bool,
    pub bytes: u64,
    pub lines: u64,
    pub fnv64: String,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct SnapshotEvidence {
    pub id: String,
    pub reference: String,
    pub available: bool,
    pub lines: Vec<String>,
    pub note: String,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Snapshot {
    pub schema: u64,
    pub task: String,
    pub question_mode: bool,
    pub files: Vec<SnapshotFile>,
    pub evidence: Vec<SnapshotEvidence>,
}

pub fn build(source: &str, pack: &Pack, question_mode: bool) -> Snapshot {
    let mut files = Vec::new();
    let mut seen = std::collections::BTreeSet::new();
    let mut evidence = Vec::new();
    for fact in &pack.facts {
        if fact.receipt.kind == "commit" {
            evidence.push(SnapshotEvidence {
                id: fact.id.clone(),
                reference: fact.receipt.reference.clone(),
                available: true,
                lines: vec![scrub(&fact.text)],
                note: String::new(),
            });
            continue;
        }
        let path = fact.receipt.path.clone();
        if seen.insert(path.clone()) {
            files.push(file_entry(source, &path));
        }
        evidence.push(cite_lines(
            source,
            fact.id.as_str(),
            &fact.receipt.reference,
            &path,
            fact.receipt.line_start,
            fact.receipt.line_end,
        ));
    }
    Snapshot {
        schema: 1,
        task: pack.task.clone(),
        question_mode,
        files,
        evidence,
    }
}

fn file_entry(source: &str, rel: &str) -> SnapshotFile {
    let full = Path::new(source).join(rel);
    match fs::symlink_metadata(&full) {
        Ok(meta) if meta.file_type().is_file() && meta.len() <= 1_048_576 => {
            match fs::read(&full) {
                Ok(bytes) => SnapshotFile {
                    path: rel.to_string(),
                    available: true,
                    bytes: bytes.len() as u64,
                    lines: bytes.iter().filter(|b| **b == b'\n').count() as u64
                        + if bytes.is_empty() { 0 } else { 1 },
                    fnv64: hex16(fnv1a64(&bytes)),
                },
                Err(_) => SnapshotFile {
                    path: rel.to_string(),
                    available: false,
                    bytes: meta.len(),
                    lines: 0,
                    fnv64: String::new(),
                },
            }
        }
        Ok(meta) => SnapshotFile {
            path: rel.to_string(),
            available: false,
            bytes: meta.len(),
            lines: 0,
            fnv64: String::new(),
        },
        Err(_) => SnapshotFile {
            path: rel.to_string(),
            available: false,
            bytes: 0,
            lines: 0,
            fnv64: String::new(),
        },
    }
}

fn cite_lines(
    source: &str,
    id: &str,
    reference: &str,
    path: &str,
    start: u64,
    end: u64,
) -> SnapshotEvidence {
    let full = Path::new(source).join(path);
    let text = match fs::read_to_string(&full) {
        Ok(t) => t,
        Err(_) => {
            return SnapshotEvidence {
                id: id.to_string(),
                reference: reference.to_string(),
                available: false,
                lines: Vec::new(),
                note: "source unavailable".into(),
            };
        }
    };
    let all: Vec<&str> = text.lines().collect();
    let mut lines = Vec::new();
    let mut truncated = false;
    for n in start..=end {
        if lines.len() >= 8 {
            truncated = true;
            break;
        }
        if n == 0 || (n as usize) > all.len() {
            continue;
        }
        let mut line = scrub(all[(n as usize) - 1]);
        if line.len() > 240 {
            line = crate::textutil::limit(&line, 240);
            truncated = true;
        }
        lines.push(line);
    }
    SnapshotEvidence {
        id: id.to_string(),
        reference: reference.to_string(),
        available: true,
        lines,
        note: if truncated {
            "truncated".into()
        } else {
            String::new()
        },
    }
}

pub fn snapshot_json(snap: &Snapshot) -> Result<String, serde_json::Error> {
    let mut s = serde_json::to_string_pretty(snap)?;
    s.push('\n');
    Ok(s)
}

pub fn snapshot_is_safe(snap: &Snapshot, text: &str) -> bool {
    if !is_safe_output(text) {
        return false;
    }
    for e in &snap.evidence {
        for line in &e.lines {
            if !is_safe_output(line) {
                return false;
            }
        }
    }
    true
}
