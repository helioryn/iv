//! Filesystem helpers that never follow symlinks below a source root.

use std::fs::{self, File, Metadata, OpenOptions};
use std::io::{self, Read, Write};
use std::path::{Component, Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};

/// Resolve `rel` under `root`, refusing any component that is a symlink or that leaves `root`.
/// Returns the full path and the final component's `lstat` metadata.
pub fn lstat_inside(root: &Path, rel: &str) -> Option<(PathBuf, Metadata)> {
    let mut full = root.to_path_buf();
    let parts: Vec<_> = Path::new(rel).components().collect();
    if parts.is_empty() {
        return None;
    }
    for (i, part) in parts.iter().enumerate() {
        let Component::Normal(name) = part else {
            return None;
        };
        full.push(name);
        let meta = fs::symlink_metadata(&full).ok()?;
        if i + 1 == parts.len() {
            return Some((full, meta));
        }
        if !meta.file_type().is_dir() {
            return None;
        }
    }
    None
}

#[cfg(unix)]
fn same_file(a: &Metadata, b: &Metadata) -> bool {
    use std::os::unix::fs::MetadataExt;
    a.dev() == b.dev() && a.ino() == b.ino()
}

#[cfg(not(unix))]
fn same_file(_: &Metadata, _: &Metadata) -> bool {
    true
}

/// Read a regular file that was just `lstat`ed as `meta`, refusing a swapped-in replacement and
/// anything larger than `cap` bytes.
pub fn read_regular(path: &Path, meta: &Metadata, cap: Option<u64>) -> Option<String> {
    if !meta.file_type().is_file() || cap.is_some_and(|c| meta.len() > c) {
        return None;
    }
    let file = File::open(path).ok()?;
    let opened = file.metadata().ok()?;
    if !opened.is_file() || !same_file(meta, &opened) {
        return None;
    }
    let mut buf = Vec::new();
    match cap {
        Some(c) => {
            file.take(c + 1).read_to_end(&mut buf).ok()?;
            if buf.len() as u64 > c {
                return None;
            }
        }
        None => {
            let mut file = file;
            file.read_to_end(&mut buf).ok()?;
        }
    }
    String::from_utf8(buf).ok()
}

static TMP_SEQ: AtomicU64 = AtomicU64::new(0);

/// Atomically replace `path` with `contents` through a sibling temporary file. A symlink or
/// non-regular file at `path` is refused.
pub fn write_atomic(path: &Path, contents: &[u8]) -> io::Result<()> {
    match fs::symlink_metadata(path) {
        Ok(m) if !m.file_type().is_file() => {
            return Err(io::Error::new(
                io::ErrorKind::InvalidInput,
                "refusing to replace a symlink or non-regular file",
            ))
        }
        _ => {}
    }
    let name = path
        .file_name()
        .ok_or_else(|| io::Error::new(io::ErrorKind::InvalidInput, "missing file name"))?
        .to_string_lossy();
    let tmp = path.with_file_name(format!(
        "{name}.tmp-{}-{}",
        std::process::id(),
        TMP_SEQ.fetch_add(1, Ordering::Relaxed)
    ));
    let mut f = OpenOptions::new().write(true).create_new(true).open(&tmp)?;
    let result = (|| {
        f.write_all(contents)?;
        f.sync_all()?;
        drop(f);
        fs::rename(&tmp, path)
    })();
    if result.is_err() {
        let _ = fs::remove_file(&tmp);
    }
    result
}
