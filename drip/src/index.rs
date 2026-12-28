//! Incremental index cache for parsed facts (`.iv/index.json` under the source root).

use crate::fsutil::{lstat_inside, read_regular, write_atomic};
use crate::model::Candidate;
use crate::sanitize::{is_safe_output, scrub};
use crate::textutil::collapse_ws;
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
use std::fs::{self, Metadata, OpenOptions};
use std::io::{self, Write};
use std::path::Path;
use std::process::{Command, Stdio};
use std::time::UNIX_EPOCH;

pub const CACHE_DIR: &str = ".iv";
pub const CACHE_FILE: &str = ".iv/index.json";
/// Cache file written by earlier versions. It is never read, written or deleted.
pub const LEGACY_CACHE_FILE: &str = ".iv-index.json";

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

fn is_real_dir(path: &Path) -> bool {
    fs::symlink_metadata(path).is_ok_and(|m| m.file_type().is_dir())
}

/// Ensure `.iv/.gitignore` hides the cache from git. An existing file is left as is.
fn ensure_git_ignored(source: &Path) -> bool {
    let ignore = source.join(CACHE_DIR).join(".gitignore");
    match fs::symlink_metadata(&ignore) {
        Ok(m) if !m.file_type().is_file() => return false,
        Ok(_) => {}
        Err(e) if e.kind() == io::ErrorKind::NotFound => {
            let created = OpenOptions::new()
                .write(true)
                .create_new(true)
                .open(&ignore)
                .and_then(|mut f| f.write_all(b"*\n"));
            match created {
                Ok(()) => {}
                Err(e) if e.kind() == io::ErrorKind::AlreadyExists => {}
                Err(_) => return false,
            }
        }
        Err(_) => return false,
    }
    !inside_repo(source)
        || (ignored(source, CACHE_FILE) && ignored(source, &format!("{CACHE_FILE}.tmp-0-0")))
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

    /// Atomically write the cache into the self-ignoring `.iv/` directory. Refuses symlinks and
    /// skips the write when the directory is not writable or git would see the cache. Returns
    /// whether the cache is on disk.
    pub fn save(&self, source: &Path) -> bool {
        let dir = source.join(CACHE_DIR);
        let created = match fs::symlink_metadata(&dir) {
            Ok(_) => false,
            Err(_) => match fs::create_dir(&dir) {
                Ok(()) => true,
                Err(e) if e.kind() == io::ErrorKind::AlreadyExists => false,
                Err(_) => return false,
            },
        };
        if !is_real_dir(&dir) {
            return false;
        }
        let saved = self.save_in(source);
        if !saved && created {
            let _ = fs::remove_file(dir.join(".gitignore"));
            let _ = fs::remove_dir(&dir);
        }
        saved
    }

    fn save_in(&self, source: &Path) -> bool {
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
