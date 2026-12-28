//! Incremental index cache for parsed facts (`.iv/index.json` under the source root).

use crate::fsutil::{lstat_inside, read_regular, write_atomic};
use crate::model::Candidate;
use crate::sanitize::{is_safe_output, scrub};
use crate::textutil::collapse_ws;
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
use std::ffi::OsString;
use std::fs::{self, Metadata, OpenOptions};
use std::io::{self, Write};
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::time::{Duration, Instant, UNIX_EPOCH};

pub const CACHE_DIR: &str = ".iv";
pub const CACHE_FILE: &str = ".iv/index.json";
/// Prefix of the directory staged before it becomes `.iv/`.
pub const STAGING_PREFIX: &str = ".iv.tmp-";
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

const GIT_TIMEOUT: Duration = Duration::from_secs(5);
const IGNORE_ALL: &[u8] = b"*\n";

/// Whether `cmd` exits successfully within `timeout`.
fn succeeds_within(cmd: &mut Command, timeout: Duration) -> bool {
    let Ok(mut child) = cmd
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn()
    else {
        return false;
    };
    let deadline = Instant::now() + timeout;
    loop {
        match child.try_wait() {
            Ok(Some(status)) => return status.success(),
            Ok(None) if Instant::now() < deadline => std::thread::sleep(Duration::from_millis(2)),
            _ => {
                let _ = child.kill();
                let _ = child.wait();
                return false;
            }
        }
    }
}

fn inside_repo(source: &Path) -> bool {
    let abs = fs::canonicalize(source).unwrap_or_else(|_| source.to_path_buf());
    abs.ancestors()
        .any(|d| fs::symlink_metadata(d.join(".git")).is_ok())
}

fn ignored(source: &Path, name: &str) -> bool {
    let mut cmd = Command::new("git");
    cmd.arg("-C")
        .arg(source)
        .args(["check-ignore", "-q", "--", name]);
    succeeds_within(&mut cmd, GIT_TIMEOUT)
}

fn is_real_dir(path: &Path) -> bool {
    fs::symlink_metadata(path).is_ok_and(|m| m.file_type().is_dir())
}

/// Resolve a path even when its last component does not exist yet.
fn resolved(path: &Path) -> Option<PathBuf> {
    if let Ok(p) = fs::canonicalize(path) {
        return Some(p);
    }
    let name = path.file_name()?;
    let parent = match path.parent() {
        Some(p) if !p.as_os_str().is_empty() => p,
        _ => Path::new("."),
    };
    Some(fs::canonicalize(parent).ok()?.join(name))
}

/// Whether `dir` is the cockpit home (`~/.iv` or `IV_HOME`).
fn is_cockpit_home(dir: &Path, home: Option<OsString>, iv_home: Option<OsString>) -> bool {
    let Some(dir) = resolved(dir) else {
        return false;
    };
    [
        home.filter(|h| !h.is_empty())
            .map(|h| PathBuf::from(h).join(CACHE_DIR)),
        iv_home.filter(|h| !h.is_empty()).map(PathBuf::from),
    ]
    .into_iter()
    .flatten()
    .any(|h| resolved(&h).is_some_and(|h| h == dir))
}

fn cockpit_home(dir: &Path) -> bool {
    is_cockpit_home(dir, std::env::var_os("HOME"), std::env::var_os("IV_HOME"))
}

/// Whether an existing `.iv/` looks like one the drip or the cockpit created: it holds the
/// ignore-all `.gitignore` and only IV's own files.
fn owned_by_iv(dir: &Path) -> bool {
    if !is_real_dir(dir) {
        return false;
    }
    let ignore = dir.join(".gitignore");
    let marked = fs::symlink_metadata(&ignore)
        .is_ok_and(|m| m.file_type().is_file() && m.len() == IGNORE_ALL.len() as u64)
        && fs::read(&ignore).is_ok_and(|c| c == IGNORE_ALL);
    if !marked {
        return false;
    }
    let Ok(entries) = fs::read_dir(dir) else {
        return false;
    };
    entries.into_iter().all(|e| {
        let Ok(e) = e else { return false };
        let Ok(kind) = e.file_type() else {
            return false;
        };
        let name = e.file_name();
        match name.to_str() {
            Some(".gitignore" | "index.json") => kind.is_file(),
            Some("packs") => kind.is_dir(),
            Some(n) if n.starts_with("index.json.tmp-") => kind.is_file(),
            _ => false,
        }
    })
}

/// Create `.iv/` with its `.gitignore` already inside, so a crash cannot leave an unmarked
/// directory behind. Returns false when another writer created `.iv/` first.
fn create_cache_dir(source: &Path) -> io::Result<bool> {
    static SEQ: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);
    let seq = SEQ.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
    let staging = source.join(format!("{STAGING_PREFIX}{}-{seq}", std::process::id()));
    fs::create_dir(&staging)?;
    let ignore = staging.join(".gitignore");
    let dir = source.join(CACHE_DIR);
    let result = OpenOptions::new()
        .write(true)
        .create_new(true)
        .open(&ignore)
        .and_then(|mut f| f.write_all(IGNORE_ALL))
        .and_then(|()| {
            if fs::symlink_metadata(&dir).is_ok() {
                return Ok(false);
            }
            match fs::rename(&staging, &dir) {
                Ok(()) => Ok(true),
                Err(_) if fs::symlink_metadata(&dir).is_ok() => Ok(false),
                Err(e) => Err(e),
            }
        });
    if !matches!(result, Ok(true)) {
        let _ = fs::remove_file(&ignore);
        let _ = fs::remove_dir(&staging);
    }
    result
}

fn hidden_from_git(source: &Path) -> bool {
    !inside_repo(source)
        || (ignored(source, CACHE_FILE) && ignored(source, &format!("{CACHE_FILE}.tmp-0-0")))
}

impl Index {
    /// Load the cache; `None` when it is missing, not a regular file or corrupt.
    pub fn try_load(source: &Path) -> Option<Self> {
        let dir = source.join(CACHE_DIR);
        if !owned_by_iv(&dir) || cockpit_home(&dir) {
            return None;
        }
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

    /// Atomically write the cache into the self-ignoring `.iv/` directory. Skips the write when
    /// `.iv/` is the cockpit home or an existing directory IV did not create, when the directory
    /// is not writable, or when git would see the cache. Returns whether the cache is on disk.
    pub fn save(&self, source: &Path) -> bool {
        let dir = source.join(CACHE_DIR);
        if cockpit_home(&dir) {
            return false;
        }
        let created = match fs::symlink_metadata(&dir) {
            Ok(_) => false,
            Err(e) if e.kind() == io::ErrorKind::NotFound => match create_cache_dir(source) {
                Ok(created) => created,
                Err(_) => return false,
            },
            Err(_) => return false,
        };
        if created {
            let saved = self.save_in(source);
            if !saved {
                let _ = fs::remove_file(dir.join(".gitignore"));
                let _ = fs::remove_dir(&dir);
            }
            return saved;
        }
        owned_by_iv(&dir) && self.save_in(source)
    }

    fn save_in(&self, source: &Path) -> bool {
        let path = source.join(CACHE_FILE);
        if let Ok(m) = fs::symlink_metadata(&path) {
            if !m.file_type().is_file() {
                return false;
            }
        }
        if !hidden_from_git(source) {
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

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn cockpit_home_is_recognized() {
        let t = tempfile::tempdir().unwrap();
        let root = t.path();
        let dir = root.join(CACHE_DIR);
        let home = Some(root.as_os_str().to_owned());
        assert!(is_cockpit_home(&dir, home.clone(), None));
        fs::create_dir(&dir).unwrap();
        assert!(is_cockpit_home(&dir, home.clone(), None));
        assert!(is_cockpit_home(&dir, None, Some(dir.clone().into())));
        assert!(!is_cockpit_home(&dir, None, None));
        let wt = dir.join("worktrees/t");
        fs::create_dir_all(&wt).unwrap();
        assert!(!is_cockpit_home(
            &wt.join(CACHE_DIR),
            home,
            Some(dir.clone().into())
        ));
    }

    #[cfg(unix)]
    #[test]
    fn slow_commands_time_out() {
        let mut slow = Command::new("sleep");
        slow.arg("30");
        let started = Instant::now();
        assert!(!succeeds_within(&mut slow, Duration::from_millis(50)));
        assert!(started.elapsed() < Duration::from_secs(10));
        assert!(succeeds_within(&mut Command::new("true"), GIT_TIMEOUT));
    }
}
