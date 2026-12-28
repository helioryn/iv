//! Gated writers and run summaries shared by the CLI and the MCP server.

use crate::model::Pack;
use crate::pack::{output_is_safe, pack_json, DripResult};
use crate::snapshot::{snapshot_is_safe, snapshot_json, Snapshot};
use std::fs;
use std::io::{self, Write};
use std::path::Path;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Written {
    Ok,
    Refused,
    Exists,
}

pub fn parse_budget(s: &str) -> Option<u64> {
    if s.is_empty() || s.len() > 15 || !s.bytes().all(|b| b.is_ascii_digit()) {
        return None;
    }
    s.parse().ok()
}

fn io_err(e: io::Error) -> String {
    format!("iv: io error: {e}")
}

fn json_err(_: serde_json::Error) -> String {
    "iv: JSON error".into()
}

pub fn write_pack(res: &DripResult, out_dir: &str) -> Result<Written, String> {
    let json_text = pack_json(res).map_err(json_err)?;
    if !output_is_safe(res, &json_text) {
        return Ok(Written::Refused);
    }
    fs::create_dir_all(out_dir).map_err(io_err)?;
    let dir = Path::new(out_dir);
    fs::write(dir.join("context-pack.md"), &res.markdown).map_err(io_err)?;
    fs::write(dir.join("context-pack.json"), json_text).map_err(io_err)?;
    Ok(Written::Ok)
}

pub fn write_snapshot(snap: &Snapshot, out_dir: &str) -> Result<Written, String> {
    let text = snapshot_json(snap).map_err(json_err)?;
    if !snapshot_is_safe(snap, &text) {
        return Ok(Written::Refused);
    }
    fs::create_dir_all(out_dir).map_err(io_err)?;
    fs::write(Path::new(out_dir).join("snapshot.json"), text).map_err(io_err)?;
    Ok(Written::Ok)
}

/// Write the pack markdown as one recipe file, behind the pack gate and the overwrite rule.
pub fn write_pack_file(res: &DripResult, out_file: &str, force: bool) -> Result<Written, String> {
    let json_text = pack_json(res).map_err(json_err)?;
    if !output_is_safe(res, &json_text) {
        return Ok(Written::Refused);
    }
    let path = Path::new(out_file);
    if !force && fs::symlink_metadata(path).is_ok() {
        return Ok(Written::Exists);
    }
    if let Some(parent) = path.parent() {
        if !parent.as_os_str().is_empty() {
            fs::create_dir_all(parent).map_err(io_err)?;
        }
    }
    if force {
        fs::write(path, &res.markdown).map_err(io_err)?;
    } else {
        match fs::OpenOptions::new()
            .write(true)
            .create_new(true)
            .open(path)
        {
            Ok(mut f) => f.write_all(res.markdown.as_bytes()).map_err(io_err)?,
            Err(e) if e.kind() == io::ErrorKind::AlreadyExists => return Ok(Written::Exists),
            Err(e) => return Err(io_err(e)),
        }
    }
    Ok(Written::Ok)
}

fn stats_lines(pack: &Pack, question_mode: bool) -> String {
    let mut s = if question_mode {
        format!("  question: {} (question mode)\n", pack.task)
    } else {
        let found = if pack.task_found {
            "found"
        } else {
            "not found"
        };
        format!("  task: {} ({found})\n", pack.task)
    };
    s.push_str(&format!(
        "  facts: {} included, {} omitted of {}\n",
        pack.stats.included, pack.stats.omitted, pack.stats.candidates
    ));
    s.push_str(&format!(
        "  budget: {} tokens; estimated {} tokens ({} bytes)\n",
        pack.budget, pack.estimated_tokens, pack.pack_bytes
    ));
    s
}

const TOO_SMALL: &str = "  note: budget too small — minimal pack emitted\n";

pub fn drip_summary(
    pack: &Pack,
    out_dir: &str,
    question_mode: bool,
    snap: Option<&Snapshot>,
) -> String {
    let mut s = format!("iv: wrote {out_dir}/context-pack.md and {out_dir}/context-pack.json\n");
    s.push_str(&stats_lines(pack, question_mode));
    let mut counts = [0u64; 4];
    for st in &pack.source.statuses {
        let i = match st.state.as_str() {
            "ok" => 0,
            "empty" => 1,
            "partial" => 2,
            _ => 3,
        };
        counts[i] += 1;
    }
    s.push_str(&format!(
        "  sources: {} ok, {} empty, {} partial, {} unavailable\n",
        counts[0], counts[1], counts[2], counts[3]
    ));
    if let Some(snap) = snap {
        s.push_str(&format!(
            "  snapshot: {out_dir}/snapshot.json ({} facts frozen, {} source files)\n",
            snap.facts.len(),
            snap.files.len()
        ));
    }
    if pack.budget_too_small {
        s.push_str(TOO_SMALL);
    }
    s
}

pub fn recipe_summary(pack: &Pack, out_file: &str, question_mode: bool) -> String {
    let mut s = format!("iv: wrote {out_file} (session-start recipe)\n");
    s.push_str(&stats_lines(pack, question_mode));
    if pack.budget_too_small {
        s.push_str(TOO_SMALL);
    }
    s
}
