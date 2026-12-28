//! Incremental index cache for parsed facts (`.iv-index.json` at the source root).

use crate::fsutil::{lstat_inside, read_regular, write_atomic};
use crate::model::Candidate;
use crate::sanitize::{is_safe_output, scrub};
use crate::textutil::collapse_ws;
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
use std::fs::{self, Metadata, OpenOptions};
use std::io::Write;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::time::UNIX_EPOCH;

pub const CACHE_FILE: &str = ".iv-index.json";

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct IndexEntry {
    pub path: String,
    pub mtime_ns: u128,
    pub size: u64,
    pub dropped_receipt: u64,
    pub dropped_empty: u64,
    /// Reader-specific count (decision sections).
    #[serde(default)]
    pub meta: u64,
    /// Per-file chunk limit the entry was built with (0 when unlimited).
    #[serde(default)]
    pub limit: u64,
    pub facts: Vec<Candidate>,
}

impl IndexEntry {
    /// True when a cached entry is something the reader for `kind` could have produced.
    pub fn is_valid_for(&self, rel: &str, kind: &str, limit: u64) -> bool {
        let receipt_kind = match kind {
            "ledger" | "decision" => kind,
            _ => "file",
        };
        let count = (self.facts.len() as u64)
            .checked_add(self.dropped_receipt)
            .and_then(|n| n.checked_add(self.dropped_empty));
        let Some(count) = count else {
            return false;
        };
        // No reader emits more candidates than the file has bytes.
        if self.path != rel || self.limit != limit || count > self.size || self.meta > self.size {
            return false;
        }
        if limit > 0 && count > limit {
            return false;
        }
        self.facts.iter().all(|f| {
            f.kind == kind
                && f.seq == 0
                && f.receipt.kind == receipt_kind
                && f.receipt.path == rel
                && f.receipt.line_end <= self.size
                && f.receipt.is_valid()
                && !f.text.is_empty()
                && f.text.len() <= 423
                && collapse_ws(&f.text) == f.text
                && is_safe_output(&f.text)
                && scrub(&f.text) == f.text
        })
    }
}

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Index {
    pub entries: BTreeMap<String, IndexEntry>,
}

pub fn stamp_of(meta: &Metadata) -> Option<(u128, u64)> {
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

pub fn stamp(source: &Path, rel: &str) -> Option<(u128, u64)> {
    stamp_of(&lstat_inside(source, rel)?.1)
}

fn git(source: &Path, args: &[&str]) -> Option<std::process::Output> {
    Command::new("git")
        .arg("-C")
        .arg(source)
        .args(args)
        .stdin(Stdio::null())
        .stderr(Stdio::null())
        .output()
        .ok()
}

fn inside_repo(source: &Path) -> bool {
    let abs = fs::canonicalize(source).unwrap_or_else(|_| source.to_path_buf());
    abs.ancestors()
        .any(|d| fs::symlink_metadata(d.join(".git")).is_ok())
}

fn ignored(source: &Path, name: &str) -> bool {
    git(source, &["check-ignore", "-q", "--", name]).is_some_and(|o| o.status.success())
}

/// Make sure the cache (and its temporary sibling) is ignored by the enclosing repository,
/// adding patterns to the repository's local `info/exclude` when needed. Returns false when
/// the cache would be visible to git, in which case it is not written.
pub fn ensure_git_ignored(source: &Path) -> bool {
    if !inside_repo(source) {
        return true;
    }
    let tmp_probe = format!("{CACHE_FILE}.tmp-0-0");
    if ignored(source, CACHE_FILE) && ignored(source, &tmp_probe) {
        return true;
    }
    let Some(out) = git(source, &["rev-parse", "--git-path", "info/exclude"]) else {
        return false;
    };
    if !out.status.success() {
        return false;
    }
    let rel = String::from_utf8_lossy(&out.stdout).trim().to_string();
    if rel.is_empty() {
        return false;
    }
    let exclude: PathBuf = source.join(rel);
    if let Some(dir) = exclude.parent() {
        if fs::create_dir_all(dir).is_err() {
            return false;
        }
    }
    let existing = match fs::symlink_metadata(&exclude) {
        Ok(m) if m.file_type().is_file() => fs::read_to_string(&exclude).unwrap_or_default(),
        Ok(_) => return false,
        Err(_) => String::new(),
    };
    let mut add = String::new();
    for pattern in [CACHE_FILE.to_string(), format!("{CACHE_FILE}.tmp-*")] {
        if !existing.lines().any(|l| l.trim() == pattern) {
            add.push_str(&pattern);
            add.push('\n');
        }
    }
    if !add.is_empty() {
        if !existing.is_empty() && !existing.ends_with('\n') {
            add.insert(0, '\n');
        }
        let written = OpenOptions::new()
            .create(true)
            .append(true)
            .open(&exclude)
            .and_then(|mut f| f.write_all(add.as_bytes()));
        if written.is_err() {
            return false;
        }
    }
    ignored(source, CACHE_FILE) && ignored(source, &tmp_probe)
}

impl Index {
    /// Load the cache; `None` when it is missing, not a regular file or corrupt.
    pub fn try_load(source: &Path) -> Option<Self> {
        let (path, meta) = lstat_inside(source, CACHE_FILE)?;
        let text = read_regular(&path, &meta, None)?;
        serde_json::from_str(&text).ok()
    }

    pub fn load(source: &Path) -> Self {
        Self::try_load(source).unwrap_or_default()
    }

    pub fn hit(&self, rel: &str, stamp: (u128, u64)) -> Option<&IndexEntry> {
        let entry = self.entries.get(rel)?;
        (entry.mtime_ns == stamp.0 && entry.size == stamp.1).then_some(entry)
    }

    pub fn insert(&mut self, entry: IndexEntry) {
        self.entries.insert(entry.path.clone(), entry);
    }

    /// Atomically write the cache. Refuses symlinks and skips repositories where the cache
    /// cannot be kept out of git. Returns whether the cache is on disk.
    pub fn save(&self, source: &Path) -> bool {
        let path = source.join(CACHE_FILE);
        if let Ok(m) = fs::symlink_metadata(&path) {
            if !m.file_type().is_file() {
                return false;
            }
        }
        if !ensure_git_ignored(source) {
            return false;
        }
        let Ok(text) = serde_json::to_string_pretty(self) else {
            return false;
        };
        let text = format!("{text}\n");
        if fs::read(&path).is_ok_and(|old| old == text.as_bytes()) {
            return true;
        }
        write_atomic(&path, text.as_bytes()).is_ok()
    }
}
