use crate::index::Index;
use crate::model::{drop_suffix, Batch, Candidate, Receipt, SourceStatus};
use crate::sanitize::scrub;
use crate::textutil::{basename, basename_no_md};
use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;

#[derive(Clone, Debug)]
pub struct TaskSection {
    pub heading: String,
    pub line: u64,
    pub body: Vec<(String, u64)>,
}

#[derive(Clone, Debug)]
pub struct TaskDoc {
    pub path: String,
    pub id: String,
    pub raw: String,
    pub title: String,
    pub title_line: u64,
    pub fields: Vec<(String, String, u64)>,
    pub sections: Vec<TaskSection>,
}

#[derive(Clone, Debug)]
pub struct Collected {
    pub source_dir: String,
    pub display: String,
    pub available: bool,
    pub statuses: Vec<SourceStatus>,
    pub tasks: Vec<TaskDoc>,
    pub source_facts: Vec<Candidate>,
}

pub fn display_source(source_dir: &str, home: &str) -> String {
    if !home.is_empty() && source_dir == home {
        return "~".into();
    }
    if !home.is_empty() {
        let prefix = format!("{home}/");
        if let Some(rest) = source_dir.strip_prefix(&prefix) {
            return format!("~/{rest}");
        }
    }
    if source_dir.starts_with('/') {
        return basename(source_dir);
    }
    source_dir.to_string()
}

fn read_text(source: &Path, rel: &str) -> Option<String> {
    let full = source.join(rel);
    let meta = fs::symlink_metadata(&full).ok()?;
    if !meta.file_type().is_file() || meta.len() > 131072 {
        return None;
    }
    fs::read_to_string(full).ok()
}

fn list_md_names(source: &Path, rel: &str) -> Option<Vec<String>> {
    let dir = source.join(rel);
    let mut names = Vec::new();
    for entry in fs::read_dir(dir).ok()? {
        let entry = entry.ok()?;
        let name = entry.file_name().to_string_lossy().to_string();
        if entry.file_type().ok()?.is_file() && name.ends_with(".md") {
            names.push(name);
        }
    }
    names.sort();
    Some(names)
}

fn excluded_dir_name(name: &str) -> bool {
    matches!(
        name,
        ".git"
            | "node_modules"
            | "target"
            | "build"
            | "dist"
            | "out"
            | ".next"
            | ".venv"
            | "venv"
            | "vendor"
            | ".cache"
            | "coverage"
            | "blood-build"
            | ".blood"
            | ".blood-db"
            | ".tmp"
            | "logs"
            | "approvals"
            | "tools"
    )
}

fn excluded_ext(lower: &str) -> bool {
    const EXTS: &[&str] = &[
        ".env", ".key", ".pem", ".log", ".db", ".sqlite", ".sqlite3", ".jsonl", ".pyc", ".o",
        ".so", ".dylib", ".dll", ".wasm", ".exe", ".png", ".jpg", ".jpeg", ".gif", ".webp", ".ico",
        ".svg", ".pdf", ".zip", ".gz", ".zst", ".tar", ".tgz", ".ttf", ".woff", ".woff2", ".eot",
        ".mp3", ".mp4", ".mov", ".wav", ".map", ".lock", ".bcmap", ".sample", ".bak", ".out",
    ];
    EXTS.iter().any(|e| lower.ends_with(e))
}

fn allowed_text_ext(lower: &str) -> bool {
    const EXTS: &[&str] = &[
        ".blood", ".js", ".mjs", ".cjs", ".ts", ".tsx", ".jsx", ".py", ".sh", ".json", ".jsonc",
        ".yml", ".yaml", ".toml", ".xml", ".plist", ".css", ".html", ".txt", ".sql", ".swift",
        ".kt", ".java", ".c", ".h", ".cc", ".rs", ".go", ".rb", ".conf", ".ini", ".m",
    ];
    EXTS.iter().any(|e| lower.ends_with(e))
}

pub fn file_allowed(rel: &str) -> bool {
    let name = basename(rel);
    let lower = name.to_ascii_lowercase();
    if lower.starts_with(".env") || lower.contains(".env.") {
        return false;
    }
    if lower.contains("secret") || lower.contains("credential") || lower.contains("transcript") {
        return false;
    }
    if lower == ".ds_store" || name == ".iv-index.json" {
        return false;
    }
    if excluded_ext(&lower) {
        return false;
    }
    lower.ends_with(".md") || allowed_text_ext(&lower)
}

fn is_note_skip(rel: &str) -> bool {
    rel == "work/ledger.md"
        || rel == "work/decisions.md"
        || rel == "work/ledger-archive.md"
        || rel.starts_with("work/tasks/")
        || rel.starts_with("work/features/")
        || rel.starts_with("work/knowledge/")
}

fn walk_dir(source: &Path, rel: &str, depth: u32, root_walk: bool, out: &mut Vec<String>) {
    if depth > 8 || out.len() >= 2000 {
        return;
    }
    let dir = if rel.is_empty() {
        source.to_path_buf()
    } else {
        source.join(rel)
    };
    let mut entries: Vec<_> = match fs::read_dir(&dir) {
        Ok(rd) => rd.filter_map(|e| e.ok()).collect(),
        Err(_) => return,
    };
    entries.sort_by_key(|e| e.file_name());
    for entry in entries {
        if out.len() >= 2000 {
            return;
        }
        let name = entry.file_name().to_string_lossy().to_string();
        let child = if rel.is_empty() {
            name.clone()
        } else {
            format!("{rel}/{name}")
        };
        let ft = match entry.file_type() {
            Ok(t) => t,
            Err(_) => continue,
        };
        if ft.is_symlink() {
            continue;
        }
        if ft.is_dir() {
            if excluded_dir_name(&name) {
                continue;
            }
            if root_walk
                && rel.is_empty()
                && matches!(name.as_str(), "work" | "examples" | "fixtures")
            {
                continue;
            }
            if !root_walk && rel == "work/design-council" {
                continue;
            }
            walk_dir(source, &child, depth + 1, root_walk, out);
        } else if ft.is_file() {
            out.push(child);
        }
    }
}

fn state_of(loaded: u64, failed: u64, dropped: u64) -> &'static str {
    if failed > 0 || dropped > 0 {
        "partial"
    } else if loaded == 0 {
        "empty"
    } else {
        "ok"
    }
}

fn push_status(c: &mut Collected, source: &str, state: &str, detail: &str) {
    c.statuses.push(SourceStatus::new(source, state, detail));
}

fn add_batch(dst: &mut Vec<Candidate>, batch: &Batch) {
    dst.extend(batch.facts.iter().cloned());
}

fn cached_or_build<F>(index: &mut Index, source: &Path, rel: &str, build: F) -> Batch
where
    F: FnOnce() -> Batch,
{
    if let Some(entry) = index.hit(source, rel) {
        return Batch {
            facts: entry.facts.clone(),
            dropped_receipt: entry.dropped_receipt,
            dropped_empty: entry.dropped_empty,
        };
    }
    let batch = build();
    index.store(
        source,
        rel,
        batch.facts.clone(),
        batch.dropped_receipt,
        batch.dropped_empty,
    );
    batch
}

#[derive(Clone, Debug)]
struct Chunk {
    text: String,
    line_start: u64,
    line_end: u64,
}

fn is_heading(t: &str) -> bool {
    t.starts_with("# ") || t.starts_with("## ") || t.starts_with("### ") || t.starts_with("#### ")
}

fn strip_heading(t: &str) -> String {
    t.trim_start_matches('#').trim().to_string()
}

fn markdown_chunks(text: &str, skip_tables: bool) -> Vec<Chunk> {
    let mut out = Vec::new();
    let mut active = false;
    let mut has_body = false;
    let mut start = 0u64;
    let mut last = 0u64;
    let mut body = String::new();
    for (i, line) in text.lines().enumerate() {
        let t = line.trim();
        let n = (i + 1) as u64;
        if t.is_empty() {
            if active && has_body {
                out.push(Chunk {
                    text: body.clone(),
                    line_start: start,
                    line_end: last,
                });
                active = false;
                has_body = false;
                body.clear();
            }
            continue;
        }
        if skip_tables && t.starts_with('|') {
            continue;
        }
        if is_heading(t) {
            if active {
                out.push(Chunk {
                    text: body.clone(),
                    line_start: start,
                    line_end: last,
                });
            }
            body = strip_heading(t);
            start = n;
            last = n;
            active = true;
            has_body = false;
            continue;
        }
        if !active {
            active = true;
            has_body = true;
            start = n;
            last = n;
            body = t.to_string();
        } else {
            body.push(' ');
            body.push_str(t);
            last = n;
            has_body = true;
        }
    }
    if active {
        out.push(Chunk {
            text: body,
            line_start: start,
            line_end: last,
        });
    }
    out
}

fn markdown_facts(
    path: &str,
    text: &str,
    kind: &str,
    max_chunks: usize,
    skip_tables: bool,
) -> Batch {
    let mut b = Batch::default();
    let cs = markdown_chunks(text, skip_tables);
    let limit = if max_chunks == 0 || max_chunks > cs.len() {
        cs.len()
    } else {
        max_chunks
    };
    for c in cs.into_iter().take(limit) {
        b.add(
            kind,
            &c.text,
            Receipt::file("file", path, c.line_start, c.line_end),
        );
    }
    b
}

fn split_cells(line: &str) -> Vec<String> {
    let parts: Vec<&str> = line.split('|').collect();
    if parts.is_empty() {
        return Vec::new();
    }
    let start = if line.starts_with('|') { 1 } else { 0 };
    let end = if line.ends_with('|') {
        parts.len().saturating_sub(1)
    } else {
        parts.len()
    };
    if start >= end {
        return Vec::new();
    }
    parts[start..end]
        .iter()
        .map(|s| s.trim().to_string())
        .collect()
}

fn is_separator_row(cells: &[String]) -> bool {
    if cells.is_empty() {
        return false;
    }
    let mut has_dash = false;
    for c in cells {
        if c.is_empty() {
            return false;
        }
        for b in c.bytes() {
            if b == b'-' {
                has_dash = true;
            } else if b != b':' && b != b' ' {
                return false;
            }
        }
    }
    has_dash
}

fn join_cells(cells: &[String]) -> String {
    cells.join(" | ")
}

fn wanted_section(section: &str) -> bool {
    section.starts_with("Active")
        || section.starts_with("Waiting on owner")
        || section.starts_with("Blocked")
        || section.starts_with("Recently completed")
        || section.starts_with("Parked")
}

fn ledger_facts(text: &str, path: &str) -> Batch {
    let mut b = Batch::default();
    let mut section = String::new();
    for (i, line) in text.lines().enumerate() {
        let t = line.trim();
        if let Some(rest) = t.strip_prefix("## ") {
            section = rest.trim().to_string();
            continue;
        }
        if !t.starts_with('|') {
            continue;
        }
        let cells = split_cells(t);
        if cells.is_empty()
            || is_separator_row(&cells)
            || cells[0].starts_with('_')
            || cells[0] == "ID"
        {
            continue;
        }
        if !wanted_section(&section) {
            continue;
        }
        let n = (i + 1) as u64;
        if section.starts_with("Waiting on owner") {
            if cells.len() >= 4 {
                b.add(
                    "ledger",
                    &join_cells(&cells),
                    Receipt::file("ledger", path, n, n),
                );
            }
        } else if cells.len() >= 2 && cells[0].starts_with("T-") {
            b.add(
                "ledger",
                &join_cells(&cells),
                Receipt::file("ledger", path, n, n),
            );
        }
    }
    b
}

fn decision_facts(text: &str, path: &str) -> (usize, Batch) {
    struct Entry {
        heading: String,
        line: u64,
        bullets: Vec<(String, u64)>,
    }
    let mut entries = Vec::new();
    let mut in_entry = false;
    for (i, line) in text.lines().enumerate() {
        let t = line.trim();
        if let Some(rest) = t.strip_prefix("## ") {
            entries.push(Entry {
                heading: rest.trim().to_string(),
                line: (i + 1) as u64,
                bullets: Vec::new(),
            });
            in_entry = true;
        } else if in_entry && !t.is_empty() {
            let body = t.strip_prefix("- ").unwrap_or(t).trim().to_string();
            if let Some(last) = entries.last_mut() {
                last.bullets.push((body, (i + 1) as u64));
            }
        }
    }
    let sections = entries.len();
    let mut batch = Batch::default();
    for entry in entries {
        if entry.bullets.is_empty() {
            batch.add(
                "decision",
                &entry.heading,
                Receipt::file("decision", path, entry.line, entry.line),
            );
            continue;
        }
        let mut chunk = entry.heading.clone();
        let mut chunk_end = entry.line;
        let mut has_bullet = false;
        for (text, line) in entry.bullets {
            if has_bullet && chunk.len() + text.len() > 320 {
                batch.add(
                    "decision",
                    &chunk,
                    Receipt::file("decision", path, entry.line, chunk_end),
                );
                chunk = format!("{} — {text}", entry.heading);
                chunk_end = line;
            } else if has_bullet {
                chunk.push(' ');
                chunk.push_str(&text);
                chunk_end = line;
            } else {
                chunk = format!("{} — {text}", entry.heading);
                chunk_end = line;
            }
            has_bullet = true;
        }
        batch.add(
            "decision",
            &chunk,
            Receipt::file("decision", path, entry.line, chunk_end),
        );
    }
    (sections, batch)
}

fn parse_task(path: &str, text: &str) -> TaskDoc {
    let mut title = String::new();
    let mut title_line = 1u64;
    let mut has_title = false;
    let mut fields = Vec::new();
    let mut sections: Vec<TaskSection> = Vec::new();
    let mut in_section = false;
    for (i, line) in text.lines().enumerate() {
        let t = line.trim();
        let n = (i + 1) as u64;
        if !has_title {
            if let Some(rest) = t.strip_prefix("# ") {
                title = rest.trim().to_string();
                title_line = n;
                has_title = true;
                continue;
            }
        }
        if let Some(rest) = t.strip_prefix("## ") {
            sections.push(TaskSection {
                heading: rest.trim().to_string(),
                line: n,
                body: Vec::new(),
            });
            in_section = true;
            continue;
        }
        if !in_section && t.starts_with("- **") {
            if let Some(idx) = t.find(":**") {
                if idx > 4 {
                    fields.push((
                        t[4..idx].trim().to_string(),
                        t[idx + 3..].trim().to_string(),
                        n,
                    ));
                    continue;
                }
            }
        }
        if in_section && !t.is_empty() {
            if let Some(last) = sections.last_mut() {
                last.body.push((t.to_string(), n));
            }
        }
    }
    TaskDoc {
        path: path.to_string(),
        id: basename_no_md(path),
        raw: text.to_string(),
        title,
        title_line,
        fields,
        sections,
    }
}

pub fn task_title_candidate(doc: &TaskDoc) -> Batch {
    let mut b = Batch::default();
    if !doc.title.is_empty() {
        b.add(
            "task",
            &doc.title,
            Receipt::file("file", &doc.path, doc.title_line, doc.title_line),
        );
    }
    b
}

pub fn task_facts(doc: &TaskDoc) -> Batch {
    let mut batch = Batch::default();
    if !doc.title.is_empty() {
        batch.add(
            "task",
            &doc.title,
            Receipt::file("file", &doc.path, doc.title_line, doc.title_line),
        );
    }
    for (key, value, line) in &doc.fields {
        batch.add(
            "task",
            &format!("{key}: {value}"),
            Receipt::file("file", &doc.path, *line, *line),
        );
    }
    for section in &doc.sections {
        let mut text = String::new();
        let mut end = section.line;
        for (i, (t, n)) in section.body.iter().enumerate() {
            if i > 0 {
                text.push(' ');
            }
            text.push_str(t);
            end = *n;
        }
        let raw = if text.is_empty() {
            section.heading.clone()
        } else {
            format!("{} — {text}", section.heading)
        };
        batch.add(
            "task",
            &raw,
            Receipt::file("file", &doc.path, section.line, end),
        );
    }
    batch
}

fn feature_facts(path: &str, text: &str) -> Batch {
    let mut batch = Batch::default();
    for (i, line) in text.lines().enumerate() {
        let t = line.trim();
        if !t.starts_with('|') {
            continue;
        }
        let cells = split_cells(t);
        if cells.is_empty() || is_separator_row(&cells) {
            continue;
        }
        if cells[0].starts_with('_') || cells[0] == "ID" || cells[0] == "#" {
            continue;
        }
        let n = (i + 1) as u64;
        batch.add(
            "feature",
            &join_cells(&cells),
            Receipt::file("file", path, n, n),
        );
    }
    batch.merge(markdown_facts(path, text, "feature", 8, true));
    batch
}

fn repo_file_facts(rel: &str, text: &str) -> Batch {
    let mut b = Batch::default();
    let mut picked = String::new();
    let mut first = 0u64;
    let mut last = 0u64;
    let mut count = 0u64;
    for (i, line) in text.lines().enumerate() {
        let t = line.trim();
        if t.is_empty() {
            continue;
        }
        if count >= 3 {
            break;
        }
        if count > 0 {
            picked.push(' ');
        }
        picked.push_str(t);
        if count == 0 {
            first = (i + 1) as u64;
        }
        last = (i + 1) as u64;
        count += 1;
    }
    if count > 0 {
        b.add("repo", &picked, Receipt::file("file", rel, first, last));
    }
    b
}

pub fn collect_local(source_dir: &str, home: &str) -> Collected {
    let display = display_source(source_dir, home);
    let mut c = Collected {
        source_dir: source_dir.to_string(),
        display,
        available: false,
        statuses: Vec::new(),
        tasks: Vec::new(),
        source_facts: Vec::new(),
    };
    let source = PathBuf::from(source_dir);
    if !source.exists() {
        for name in [
            "ledger",
            "decisions",
            "tasks",
            "features",
            "knowledge",
            "notes",
            "docs",
            "repo",
        ] {
            push_status(&mut c, name, "unavailable", "source root not found");
        }
        return c;
    }
    c.available = true;
    let mut index = Index::load(&source);

    match read_text(&source, "work/ledger.md") {
        Some(text) => {
            let batch = cached_or_build(&mut index, &source, "work/ledger.md", || {
                ledger_facts(&text, "work/ledger.md")
            });
            let n = batch.facts.len() as u64;
            let dropped = batch.dropped_receipt + batch.dropped_empty;
            add_batch(&mut c.source_facts, &batch);
            let detail = if n == 0 && dropped == 0 {
                "work/ledger.md has no ledger rows".to_string()
            } else {
                format!(
                    "{n} ledger rows{}",
                    drop_suffix(batch.dropped_receipt, batch.dropped_empty)
                )
            };
            push_status(&mut c, "ledger", state_of(n, 0, dropped), &detail);
        }
        None => push_status(
            &mut c,
            "ledger",
            "unavailable",
            "work/ledger.md not found or unreadable",
        ),
    }

    match read_text(&source, "work/decisions.md") {
        Some(text) => {
            let parsed = decision_facts(&text, "work/decisions.md");
            let sections = parsed.0;
            let batch = cached_or_build(&mut index, &source, "work/decisions.md", || parsed.1);
            let n = batch.facts.len() as u64;
            let dropped = batch.dropped_receipt + batch.dropped_empty;
            add_batch(&mut c.source_facts, &batch);
            let detail = if n == 0 && dropped == 0 {
                "work/decisions.md has no sections".to_string()
            } else {
                format!(
                    "{sections} sections, {n} fact chunks{}",
                    drop_suffix(batch.dropped_receipt, batch.dropped_empty)
                )
            };
            push_status(&mut c, "decisions", state_of(n, 0, dropped), &detail);
        }
        None => push_status(
            &mut c,
            "decisions",
            "unavailable",
            "work/decisions.md not found or unreadable",
        ),
    }

    match list_md_names(&source, "work/tasks") {
        Some(names) => {
            let mut loaded = 0u64;
            let mut failed = 0u64;
            for name in names {
                let rel = format!("work/tasks/{name}");
                if !file_allowed(&rel) {
                    continue;
                }
                match read_text(&source, &rel) {
                    Some(text) => {
                        c.tasks.push(parse_task(&rel, &text));
                        loaded += 1;
                    }
                    None => failed += 1,
                }
            }
            if loaded == 0 && failed == 0 {
                push_status(&mut c, "tasks", "empty", "work/tasks has no task files");
            } else if failed > 0 {
                push_status(
                    &mut c,
                    "tasks",
                    "partial",
                    &format!("{loaded} task files parsed, {failed} unreadable"),
                );
            } else {
                push_status(&mut c, "tasks", "ok", &format!("{loaded} task files"));
            }
        }
        None => push_status(&mut c, "tasks", "unavailable", "work/tasks not found"),
    }

    match list_md_names(&source, "work/features") {
        Some(names) => {
            let mut loaded = 0u64;
            let mut failed = 0u64;
            let mut facts_all = Batch::default();
            for name in names {
                let rel = format!("work/features/{name}");
                if !file_allowed(&rel) {
                    continue;
                }
                match read_text(&source, &rel) {
                    Some(text) => {
                        facts_all.merge(cached_or_build(&mut index, &source, &rel, || {
                            feature_facts(&rel, &text)
                        }));
                        loaded += 1;
                    }
                    None => failed += 1,
                }
            }
            let n = facts_all.facts.len() as u64;
            let dropped = facts_all.dropped_receipt + facts_all.dropped_empty;
            add_batch(&mut c.source_facts, &facts_all);
            let detail = if n == 0 && failed == 0 && dropped == 0 {
                format!("{loaded} feature files, no facts")
            } else {
                let unread = if failed > 0 {
                    format!("{failed} unreadable, ")
                } else {
                    String::new()
                };
                format!(
                    "{loaded} feature files, {unread}{n} facts{}",
                    drop_suffix(facts_all.dropped_receipt, facts_all.dropped_empty)
                )
            };
            push_status(&mut c, "features", state_of(n, failed, dropped), &detail);
        }
        None => push_status(&mut c, "features", "unavailable", "work/features not found"),
    }

    match list_md_names(&source, "work/knowledge") {
        Some(names) => {
            let mut loaded = 0u64;
            let mut failed = 0u64;
            let mut facts_all = Batch::default();
            for name in names {
                let rel = format!("work/knowledge/{name}");
                if !file_allowed(&rel) {
                    continue;
                }
                match read_text(&source, &rel) {
                    Some(text) => {
                        facts_all.merge(cached_or_build(&mut index, &source, &rel, || {
                            markdown_facts(&rel, &text, "knowledge", 10, false)
                        }));
                        loaded += 1;
                    }
                    None => failed += 1,
                }
            }
            let n = facts_all.facts.len() as u64;
            let dropped = facts_all.dropped_receipt + facts_all.dropped_empty;
            add_batch(&mut c.source_facts, &facts_all);
            let detail = if n == 0 && failed == 0 && dropped == 0 {
                format!("{loaded} knowledge files, no chunks")
            } else {
                let unread = if failed > 0 {
                    format!("{failed} unreadable, ")
                } else {
                    String::new()
                };
                format!(
                    "{loaded} knowledge files, {unread}{n} chunks{}",
                    drop_suffix(facts_all.dropped_receipt, facts_all.dropped_empty)
                )
            };
            push_status(&mut c, "knowledge", state_of(n, failed, dropped), &detail);
        }
        None => push_status(
            &mut c,
            "knowledge",
            "unavailable",
            "work/knowledge not found",
        ),
    }

    if !source.join("work").exists() {
        push_status(&mut c, "notes", "unavailable", "work directory not found");
    } else {
        let mut paths = Vec::new();
        walk_dir(&source, "work", 0, false, &mut paths);
        paths.sort();
        let mut files_loaded = 0u64;
        let mut failed = 0u64;
        let mut chunks = 0u64;
        let mut dropped_receipt = 0u64;
        let mut dropped_empty = 0u64;
        for rel in paths {
            if files_loaded >= 80 || chunks >= 240 {
                break;
            }
            if !rel.ends_with(".md") || is_note_skip(&rel) || !file_allowed(&rel) {
                continue;
            }
            match read_text(&source, &rel) {
                Some(text) => {
                    let left = 240 - chunks;
                    let per_file = left.min(8) as usize;
                    let batch = cached_or_build(&mut index, &source, &rel, || {
                        markdown_facts(&rel, &text, "note", per_file, false)
                    });
                    dropped_receipt += batch.dropped_receipt;
                    dropped_empty += batch.dropped_empty;
                    chunks += batch.facts.len() as u64;
                    files_loaded += 1;
                    add_batch(&mut c.source_facts, &batch);
                }
                None => failed += 1,
            }
        }
        let dropped = dropped_receipt + dropped_empty;
        let detail = if files_loaded == 0 && failed == 0 && dropped == 0 {
            "0 note files under work/".to_string()
        } else {
            let unread = if failed > 0 {
                format!("{failed} unreadable, ")
            } else {
                String::new()
            };
            format!(
                "{files_loaded} note files, {unread}{chunks} chunks{}",
                drop_suffix(dropped_receipt, dropped_empty)
            )
        };
        push_status(
            &mut c,
            "notes",
            state_of(files_loaded, failed, dropped),
            &detail,
        );
    }

    let mut root_paths = Vec::new();
    walk_dir(&source, "", 0, true, &mut root_paths);
    root_paths.sort();
    let mut docs_files = 0u64;
    let mut docs_failed = 0u64;
    let mut docs_chunks = 0u64;
    let mut docs_dr = 0u64;
    let mut docs_de = 0u64;
    let mut repo_files = 0u64;
    let mut repo_failed = 0u64;
    let mut repo_facts = 0u64;
    let mut repo_dr = 0u64;
    let mut repo_de = 0u64;
    for rel in root_paths {
        if !file_allowed(&rel) {
            continue;
        }
        if rel.ends_with(".md") {
            if docs_files >= 80 || docs_chunks >= 120 {
                continue;
            }
            match read_text(&source, &rel) {
                Some(text) => {
                    let left = 120 - docs_chunks;
                    let per_file = left.min(8) as usize;
                    let batch = cached_or_build(&mut index, &source, &rel, || {
                        markdown_facts(&rel, &text, "doc", per_file, false)
                    });
                    docs_dr += batch.dropped_receipt;
                    docs_de += batch.dropped_empty;
                    docs_chunks += batch.facts.len() as u64;
                    docs_files += 1;
                    add_batch(&mut c.source_facts, &batch);
                }
                None => docs_failed += 1,
            }
        } else if repo_files < 80 {
            match read_text(&source, &rel) {
                Some(text) => {
                    let batch =
                        cached_or_build(&mut index, &source, &rel, || repo_file_facts(&rel, &text));
                    repo_dr += batch.dropped_receipt;
                    repo_de += batch.dropped_empty;
                    repo_facts += batch.facts.len() as u64;
                    repo_files += 1;
                    add_batch(&mut c.source_facts, &batch);
                }
                None => repo_failed += 1,
            }
        }
    }
    let docs_dropped = docs_dr + docs_de;
    let docs_detail = if docs_files == 0 && docs_failed == 0 && docs_dropped == 0 {
        "0 markdown docs outside work/".to_string()
    } else {
        let unread = if docs_failed > 0 {
            format!("{docs_failed} unreadable, ")
        } else {
            String::new()
        };
        format!(
            "{docs_files} doc files, {unread}{docs_chunks} chunks{}",
            drop_suffix(docs_dr, docs_de)
        )
    };
    push_status(
        &mut c,
        "docs",
        state_of(docs_files, docs_failed, docs_dropped),
        &docs_detail,
    );
    let repo_dropped = repo_dr + repo_de;
    let repo_detail = if repo_files == 0 && repo_failed == 0 && repo_dropped == 0 {
        "0 eligible repo files".to_string()
    } else {
        let unread = if repo_failed > 0 {
            format!("{repo_failed} unreadable, ")
        } else {
            String::new()
        };
        format!(
            "{repo_files} repo files, {unread}{repo_facts} facts{}",
            drop_suffix(repo_dr, repo_de)
        )
    };
    push_status(
        &mut c,
        "repo",
        state_of(repo_files, repo_failed, repo_dropped),
        &repo_detail,
    );
    index.save(&source);
    c
}

fn is_sha40(s: &str) -> bool {
    s.len() == 40 && s.bytes().all(|b| matches!(b, b'0'..=b'9' | b'a'..=b'f'))
}

pub fn parse_git_log(text: &str) -> Vec<(String, String)> {
    let mut out = Vec::new();
    for line in text.lines() {
        let line = line.trim();
        if line.is_empty() {
            continue;
        }
        let mut parts = line.split('\u{1f}');
        let sha = parts.next().unwrap_or("");
        if !is_sha40(sha) {
            continue;
        }
        let subject = parts.collect::<Vec<_>>().join(" ");
        out.push((sha.to_string(), subject));
    }
    out
}

pub fn add_commits(c: &mut Collected, text: &str) {
    let cs = parse_git_log(text);
    let n = cs.len().min(120);
    let mut batch = Batch::default();
    for (sha, subject) in cs.into_iter().take(n) {
        let short = if sha.len() > 7 { &sha[..7] } else { &sha };
        batch.add(
            "commit",
            &format!("{short} {subject}"),
            Receipt::commit(&sha),
        );
    }
    let count = batch.facts.len() as u64;
    let dropped = batch.dropped_receipt + batch.dropped_empty;
    add_batch(&mut c.source_facts, &batch);
    if count == 0 && dropped == 0 {
        push_status(c, "git", "empty", "0 commits parsed");
    } else {
        let state = if dropped > 0 { "partial" } else { "ok" };
        push_status(
            c,
            "git",
            state,
            &format!(
                "{count} commits{}",
                drop_suffix(batch.dropped_receipt, batch.dropped_empty)
            ),
        );
    }
}

pub fn collect_git(c: &mut Collected, source_dir: &str) {
    if !c.available {
        push_status(c, "git", "unavailable", "source root not found");
        return;
    }
    let output = Command::new("git")
        .args(["-C", source_dir, "log", "-n", "120", "--format=%H%x1f%s"])
        .output();
    match output {
        Ok(out) if out.status.success() => {
            let text = String::from_utf8_lossy(&out.stdout);
            add_commits(c, &text);
        }
        Ok(out) => {
            let err = scrub(
                String::from_utf8_lossy(&out.stderr)
                    .lines()
                    .next()
                    .unwrap_or(""),
            );
            let code = out.status.code().unwrap_or(-1);
            if err.is_empty() {
                push_status(
                    c,
                    "git",
                    "unavailable",
                    &format!("git log failed (exit {code})"),
                );
            } else {
                push_status(
                    c,
                    "git",
                    "unavailable",
                    &format!("git log failed (exit {code}): {err}"),
                );
            }
        }
        Err(_) => push_status(c, "git", "unavailable", "git log failed"),
    }
}

pub fn collect(source_dir: &str, home: &str, with_git: bool) -> Collected {
    let mut c = collect_local(source_dir, home);
    if with_git {
        collect_git(&mut c, source_dir);
    } else if !c.available {
        push_status(&mut c, "git", "unavailable", "source root not found");
    } else {
        push_status(&mut c, "git", "unavailable", "git probe skipped");
    }
    c
}
