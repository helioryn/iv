//! Frozen source evidence written next to the pack as `snapshot.json` (opt-in `--snapshot`).

use crate::fsutil::{lstat_inside, read_regular};
use crate::model::{Pack, PackStats, Receipt, SourceInfo};
use crate::pack::{receipt_is_safe, source_is_safe};
use crate::sanitize::{
    is_safe_output, is_safe_reference, is_safe_relative, mask_multiline_secrets, scrub,
};
use crate::textutil::{fnv1a64, hex16, limit};
use serde::{Deserialize, Serialize};
use std::collections::{HashMap, HashSet};
use std::path::Path;

pub const MAX_EVIDENCE_LINES: usize = 8;
pub const MAX_EVIDENCE_CHARS: usize = 240;
pub const MAX_SOURCE_BYTES: u64 = 1_048_576;

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct SnapshotFile {
    pub path: String,
    pub available: bool,
    pub bytes: u64,
    pub lines: u64,
    pub fnv64: String,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct SnapshotCommit {
    pub sha: String,
    pub subject: String,
    pub included: bool,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct SnapshotFact {
    pub id: String,
    pub kind: String,
    pub receipt: Receipt,
    pub score: u64,
    pub reason: String,
    pub excerpt: String,
    pub included: bool,
    pub omitted_reason: String,
    pub evidence: Vec<String>,
    pub evidence_note: String,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Snapshot {
    pub schema: u64,
    pub generator: String,
    pub toolchain: String,
    pub pack_schema: u64,
    pub mode: String,
    pub task: String,
    pub task_title: String,
    pub budget: u64,
    pub source: SourceInfo,
    pub stats: PackStats,
    pub files: Vec<SnapshotFile>,
    pub commits: Vec<SnapshotCommit>,
    pub facts: Vec<SnapshotFact>,
}

/// Read one cited file: regular files only, at most 1 MiB, no symlinks, inside the root.
fn probe_file(source: &str, rel: &str) -> (u64, Option<String>) {
    if !is_safe_relative(rel) {
        return (0, None);
    }
    match lstat_inside(Path::new(source), rel) {
        Some((full, meta)) => (
            meta.len(),
            read_regular(&full, &meta, Some(MAX_SOURCE_BYTES)),
        ),
        None => (0, None),
    }
}

fn scrub_line(raw: &str) -> String {
    limit(scrub(raw).trim(), MAX_EVIDENCE_CHARS)
}

pub fn build(source: &str, pack: &Pack, question: bool) -> Snapshot {
    let mut cache: HashMap<String, Vec<String>> = HashMap::new();
    let mut committed = HashSet::new();
    let mut files = Vec::new();
    let mut commits = Vec::new();
    let mut facts = Vec::new();
    for f in &pack.facts {
        let mut evidence = Vec::new();
        let mut note = String::new();
        let r = &f.receipt;
        if r.kind == "commit" {
            note = "commit receipt (see commits)".into();
            if committed.insert(r.sha.clone()) {
                commits.push(SnapshotCommit {
                    sha: r.sha.clone(),
                    subject: f
                        .text
                        .split_once(' ')
                        .map_or(f.text.as_str(), |(_, s)| s)
                        .to_string(),
                    included: f.included,
                });
            }
        } else {
            let lines = cache.entry(r.path.clone()).or_insert_with(|| {
                let (bytes, text) = probe_file(source, &r.path);
                let lines: Vec<String> = text
                    .as_deref()
                    .map(|t| {
                        mask_multiline_secrets(t)
                            .lines()
                            .map(str::to_string)
                            .collect()
                    })
                    .unwrap_or_default();
                files.push(SnapshotFile {
                    path: r.path.clone(),
                    available: text.is_some(),
                    bytes,
                    lines: lines.len() as u64,
                    fnv64: text
                        .map(|t| hex16(fnv1a64(t.as_bytes())))
                        .unwrap_or_default(),
                });
                lines
            });
            let n = lines.len() as u64;
            if n == 0 || r.line_start == 0 || r.line_start > n || r.line_end < r.line_start {
                note = "source lines unavailable at snapshot time".into();
            } else {
                let last = r.line_end.min(n);
                let total = last - r.line_start + 1;
                let start = (r.line_start - 1) as usize;
                evidence.extend(
                    lines[start..last as usize]
                        .iter()
                        .take(MAX_EVIDENCE_LINES)
                        .map(|l| scrub_line(l)),
                );
                if total > MAX_EVIDENCE_LINES as u64 {
                    note = format!("truncated to {MAX_EVIDENCE_LINES} of {total} cited lines");
                }
            }
        }
        facts.push(SnapshotFact {
            id: f.id.clone(),
            kind: f.kind.clone(),
            receipt: r.clone(),
            score: f.score,
            reason: f.reason.clone(),
            excerpt: f.text.clone(),
            included: f.included,
            omitted_reason: f.omitted_reason.clone(),
            evidence,
            evidence_note: note,
        });
    }
    Snapshot {
        schema: 1,
        generator: pack.generator.clone(),
        toolchain: pack.toolchain.clone(),
        pack_schema: pack.schema,
        mode: if question { "question" } else { "task" }.into(),
        task: pack.task.clone(),
        task_title: pack.task_title.clone(),
        budget: pack.budget,
        source: pack.source.clone(),
        stats: pack.stats.clone(),
        files,
        commits,
        facts,
    }
}

pub fn snapshot_json(snap: &Snapshot) -> Result<String, serde_json::Error> {
    let mut s = serde_json::to_string_pretty(snap)?;
    s.push('\n');
    Ok(s)
}

pub fn snapshot_is_safe(s: &Snapshot, text: &str) -> bool {
    let header = [
        text,
        &s.generator,
        &s.toolchain,
        &s.mode,
        &s.task,
        &s.task_title,
    ];
    header.iter().all(|v| is_safe_output(v))
        && source_is_safe(&s.source)
        && s.files.iter().all(|f| {
            is_safe_relative(&f.path) && is_safe_reference(&f.path) && is_safe_output(&f.fnv64)
        })
        && s.commits
            .iter()
            .all(|c| is_safe_output(&c.sha) && is_safe_output(&c.subject))
        && s.facts.iter().all(|f| {
            [
                &f.id,
                &f.kind,
                &f.reason,
                &f.excerpt,
                &f.omitted_reason,
                &f.evidence_note,
            ]
            .iter()
            .all(|v| is_safe_output(v))
                && receipt_is_safe(&f.receipt)
                && f.evidence.iter().all(|l| is_safe_output(l))
        })
}
