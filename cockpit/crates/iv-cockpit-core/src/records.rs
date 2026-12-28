//! Compatible markdown records for `work/ledger.md`, `work/decisions.md`, and
//! `work/tasks/T-YYYYMMDD-NNN.md`. Writers emit the same shapes `iv drip` already ingests.

use anyhow::{bail, Result};
use serde::{Deserialize, Serialize};
use std::path::{Path, PathBuf};

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct LedgerRow {
    pub section: String,
    pub line: u64,
    pub id: String,
    pub cells: Vec<String>,
    pub text: String,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct LedgerDoc {
    pub rows: Vec<LedgerRow>,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct DecisionBullet {
    pub text: String,
    pub line: u64,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct DecisionEntry {
    pub heading: String,
    pub line: u64,
    pub bullets: Vec<DecisionBullet>,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct HeaderField {
    pub key: String,
    pub value: String,
    pub line: u64,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct DocLine {
    pub text: String,
    pub line: u64,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct TaskSection {
    pub heading: String,
    pub line: u64,
    pub body: Vec<DocLine>,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct TaskDoc {
    pub path: String,
    pub id: String,
    pub title: String,
    pub title_line: u64,
    pub fields: Vec<HeaderField>,
    pub sections: Vec<TaskSection>,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct TaskWrite {
    pub id: String,
    pub title: String,
    pub project: String,
    pub risk_tier: String,
    pub owner_role: String,
    pub created: String,
    pub status: String,
    pub request: String,
    pub scope: String,
    pub acceptance: String,
}

fn split_cells(trimmed_line: &str) -> Vec<String> {
    let parts: Vec<&str> = trimmed_line.split('|').collect();
    if parts.is_empty() {
        return Vec::new();
    }
    let start = if trimmed_line.starts_with('|') { 1 } else { 0 };
    let end = if trimmed_line.ends_with('|') {
        parts.len().saturating_sub(1)
    } else {
        parts.len()
    };
    if start >= end {
        return Vec::new();
    }
    parts[start..end]
        .iter()
        .map(|c| c.trim().to_string())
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
        for ch in c.chars() {
            if ch == '-' {
                has_dash = true;
            } else if ch != ':' && ch != ' ' {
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

/// Parse ledger text using the same section/table rules as the context drip.
pub fn parse_ledger(text: &str) -> LedgerDoc {
    let mut rows = Vec::new();
    let mut section = String::new();
    for (i, line) in text.lines().enumerate() {
        let t = line.trim();
        if let Some(rest) = t.strip_prefix("## ") {
            section = rest.trim().to_string();
        } else if t.starts_with('|') {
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
            if section.starts_with("Waiting on owner") {
                if cells.len() >= 4 {
                    rows.push(LedgerRow {
                        section: section.clone(),
                        line: (i as u64) + 1,
                        id: if cells[0] == "—" {
                            String::new()
                        } else {
                            cells[0].clone()
                        },
                        text: join_cells(&cells),
                        cells,
                    });
                }
            } else if cells.len() >= 2 && cells[0].starts_with("T-") {
                rows.push(LedgerRow {
                    section: section.clone(),
                    line: (i as u64) + 1,
                    id: cells[0].clone(),
                    text: join_cells(&cells),
                    cells,
                });
            }
        }
    }
    LedgerDoc { rows }
}

pub fn parse_decisions(text: &str) -> Vec<DecisionEntry> {
    let mut out = Vec::new();
    let mut in_entry = false;
    for (i, line) in text.lines().enumerate() {
        let t = line.trim();
        if let Some(rest) = t.strip_prefix("## ") {
            out.push(DecisionEntry {
                heading: rest.trim().to_string(),
                line: (i as u64) + 1,
                bullets: Vec::new(),
            });
            in_entry = true;
        } else if in_entry && !t.is_empty() {
            let body = if let Some(rest) = t.strip_prefix("- ") {
                rest.trim().to_string()
            } else {
                t.to_string()
            };
            if let Some(last) = out.last_mut() {
                last.bullets.push(DecisionBullet {
                    text: body,
                    line: (i as u64) + 1,
                });
            }
        }
    }
    out
}

pub fn parse_task(path: &str, text: &str) -> TaskDoc {
    let mut fields = Vec::new();
    let mut sections = Vec::new();
    let mut title = String::new();
    let mut title_line = 1u64;
    let mut has_title = false;
    let mut in_section = false;
    for (i, line) in text.lines().enumerate() {
        let t = line.trim();
        if !has_title {
            if let Some(rest) = t.strip_prefix("# ") {
                title = rest.trim().to_string();
                title_line = (i as u64) + 1;
                has_title = true;
                continue;
            }
        }
        if let Some(rest) = t.strip_prefix("## ") {
            sections.push(TaskSection {
                heading: rest.trim().to_string(),
                line: (i as u64) + 1,
                body: Vec::new(),
            });
            in_section = true;
            continue;
        }
        if !in_section && t.starts_with("- **") {
            if let Some(idx) = t.find(":**") {
                if idx > 4 {
                    let key = t[4..idx].trim().to_string();
                    let value = t[idx + 3..].trim().to_string();
                    fields.push(HeaderField {
                        key,
                        value,
                        line: (i as u64) + 1,
                    });
                    continue;
                }
            }
        }
        if in_section && !t.is_empty() {
            if let Some(last) = sections.last_mut() {
                last.body.push(DocLine {
                    text: t.to_string(),
                    line: (i as u64) + 1,
                });
            }
        }
    }
    let id = Path::new(path)
        .file_stem()
        .and_then(|s| s.to_str())
        .unwrap_or("")
        .to_string();
    TaskDoc {
        path: path.to_string(),
        id,
        title,
        title_line,
        fields,
        sections,
    }
}

pub fn empty_ledger() -> String {
    [
        "# Work ledger",
        "",
        "Last updated: —",
        "",
        "## Active",
        "",
        "| ID | Task | Projects | Owner | Status | Next step / link |",
        "| --- | --- | --- | --- | --- | --- |",
        "",
        "## Waiting on owner",
        "",
        "| ID | Question | Projects | Risk | Asked | Next step |",
        "| --- | --- | --- | --- | --- | --- |",
        "| — | | | | | |",
        "",
        "## Blocked",
        "",
        "| ID | Task | Projects | Blocked by | Next step |",
        "| --- | --- | --- | --- | --- | --- |",
        "| _None._ | | | | |",
        "",
        "## Recently completed",
        "",
        "| ID | Task | Projects | Outcome | Closed |",
        "| --- | --- | --- | --- | --- |",
        "",
        "## Parked",
        "",
        "| ID | Task | Projects | Why parked / note |",
        "| --- | --- | --- | --- |",
        "",
    ]
    .join("\n")
}

pub fn empty_decisions() -> String {
    "# Standing decisions\n".to_string()
}

fn ledger_row_line(id: &str, title: &str, project: &str, owner: &str, status: &str) -> String {
    format!(
        "| {} | {} | {} | {} | {} | [task](tasks/{}.md) |",
        id, title, project, owner, status, id
    )
}

/// Insert or replace a task row in the Active table. Creates a compatible ledger if missing.
pub fn upsert_ledger_task(
    existing: Option<&str>,
    id: &str,
    title: &str,
    project: &str,
    owner: &str,
    status: &str,
    updated: &str,
) -> String {
    let mut text = existing.map(|s| s.to_string()).unwrap_or_else(empty_ledger);
    if !text.contains("## Active") {
        if !text.ends_with('\n') {
            text.push('\n');
        }
        text.push_str(
            "\n## Active\n\n| ID | Task | Projects | Owner | Status | Next step / link |\n| --- | --- | --- | --- | --- | --- |\n",
        );
    }
    let new_row = ledger_row_line(id, title, project, owner, status);
    let mut lines: Vec<String> = text.lines().map(|l| l.to_string()).collect();
    if let Some(pos) = lines.iter().position(|l| l.starts_with("Last updated:")) {
        lines[pos] = format!("Last updated: {}", updated);
    }
    let mut replaced = false;
    for line in lines.iter_mut() {
        let t = line.trim();
        if t.starts_with('|') {
            let cells = split_cells(t);
            if cells.first().map(|c| c.as_str()) == Some(id) {
                *line = new_row.clone();
                replaced = true;
                break;
            }
        }
    }
    if !replaced {
        // Insert after the Active separator row.
        let mut insert_at = None;
        let mut in_active = false;
        for (i, line) in lines.iter().enumerate() {
            let t = line.trim();
            if t.starts_with("## ") {
                in_active = t.starts_with("## Active");
            } else if in_active && t.starts_with('|') && is_separator_row(&split_cells(t)) {
                insert_at = Some(i + 1);
                break;
            }
        }
        if let Some(i) = insert_at {
            lines.insert(i, new_row);
        } else {
            lines.push(new_row);
        }
    }
    let mut out = lines.join("\n");
    if !out.ends_with('\n') {
        out.push('\n');
    }
    out
}

pub fn append_decision(
    existing: Option<&str>,
    date: &str,
    title: &str,
    bullets: &[String],
) -> String {
    let mut text = existing
        .map(|s| s.to_string())
        .unwrap_or_else(empty_decisions);
    if !text.ends_with('\n') {
        text.push('\n');
    }
    if !text.ends_with("\n\n") {
        text.push('\n');
    }
    text.push_str(&format!("## {} — {}\n\n", date, title));
    for b in bullets {
        text.push_str(&format!("- {}\n", b));
    }
    text
}

pub fn write_task(task: &TaskWrite) -> String {
    format!(
        "# {} — {}\n\n- **Project(s):** {}\n- **Risk tier:** {}\n- **Owner (agent):** {}\n- **Created:** {}\n- **Status:** {}\n\n## Request\n\n{}\n\n## Scope\n\n{}\n\n## Acceptance\n\n{}\n",
        task.id,
        task.title,
        task.project,
        task.risk_tier,
        task.owner_role,
        task.created,
        task.status,
        task.request,
        task.scope,
        task.acceptance
    )
}

/// Update only the Status header so existing task sections and fields stay intact.
pub fn set_task_status(text: &str, status: &str) -> String {
    let mut found = false;
    let mut lines: Vec<String> = text
        .lines()
        .map(|line| {
            let trimmed = line.trim();
            if !found && trimmed.starts_with("- **Status:**") {
                found = true;
                format!("- **Status:** {}", status)
            } else {
                line.to_string()
            }
        })
        .collect();
    if !found {
        let insert_at = lines
            .iter()
            .position(|l| l.trim().starts_with("## "))
            .unwrap_or(lines.len());
        lines.insert(insert_at, format!("- **Status:** {}", status));
        if insert_at > 0 && !lines[insert_at - 1].trim().is_empty() {
            lines.insert(insert_at, String::new());
        }
    }
    let mut out = lines.join("\n");
    if !out.ends_with('\n') {
        out.push('\n');
    }
    out
}

pub fn task_field<'a>(doc: &'a TaskDoc, key: &str) -> Option<&'a str> {
    doc.fields
        .iter()
        .find(|f| f.key.eq_ignore_ascii_case(key))
        .map(|f| f.value.as_str())
}

pub fn work_dir(project_path: &Path) -> PathBuf {
    project_path.join("work")
}

pub fn ensure_work_layout(project_path: &Path) -> Result<()> {
    let work = work_dir(project_path);
    std::fs::create_dir_all(work.join("tasks"))?;
    std::fs::create_dir_all(work.join("features"))?;
    std::fs::create_dir_all(work.join("knowledge"))?;
    let ledger = work.join("ledger.md");
    if !ledger.exists() {
        std::fs::write(&ledger, empty_ledger())?;
    }
    let decisions = work.join("decisions.md");
    if !decisions.exists() {
        std::fs::write(&decisions, empty_decisions())?;
    }
    Ok(())
}

pub fn read_optional(path: &Path) -> Result<Option<String>> {
    if path.exists() {
        Ok(Some(std::fs::read_to_string(path)?))
    } else {
        Ok(None)
    }
}

pub fn next_task_id(project_path: &Path, date: &str) -> Result<String> {
    let tasks = work_dir(project_path).join("tasks");
    let prefix = format!("T-{}-", date);
    let mut max_n = 0u32;
    if tasks.is_dir() {
        for entry in std::fs::read_dir(&tasks)? {
            let name = entry?.file_name().to_string_lossy().to_string();
            if let Some(rest) = name.strip_prefix(&prefix) {
                let num: String = rest.chars().take_while(|c| c.is_ascii_digit()).collect();
                if let Ok(n) = num.parse::<u32>() {
                    max_n = max_n.max(n);
                }
            }
        }
    }
    Ok(format!("T-{}-{:03}", date, max_n + 1))
}

pub fn validate_task_id(id: &str) -> Result<()> {
    let ok = id.len() >= 14
        && id.starts_with("T-")
        && id.as_bytes().get(10) == Some(&b'-')
        && id[2..10].chars().all(|c| c.is_ascii_digit())
        && id[11..].chars().all(|c| c.is_ascii_digit());
    if !ok {
        bail!("task id must match T-YYYYMMDD-NNN: {}", id);
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    const LEDGER: &str = r#"# Work ledger

Last updated: 2026-01-15 09:00Z — fixture sweep.

## Active

| ID | Task | Projects | Owner | Status | Next step / link |
| --- | --- | --- | --- | --- | --- |
| T-20260115-001 | Fixture context drip task | alpha | engineer | in progress — implementing | Ship the context pack; [task](tasks/T-20260115-001.md) |
| T-20260115-002 | Related fixture task beta | alpha | engineer | review-ready — PR [#7](https://example.invalid/alpha/pull/7) | Follow-up on T-20260115-001. [task](tasks/T-20260115-002.md) |

## Waiting on owner

| ID | Question | Projects | Risk | Asked | Next step |
| --- | --- | --- | --- | --- | --- |
| — | Should the fixture wait for an owner decision? | alpha | amber | 2026-01-15 09:00Z | Wait for owner. |

## Blocked

| ID | Task | Projects | Blocked by | Next step |
| --- | --- | --- | --- | --- |
| _None._ | | | | |

## Recently completed

| ID | Task | Projects | Outcome | Closed |
| --- | --- | --- | --- | --- |
| T-20260115-003 | Fixture docs tune-up | alpha | Merged in fixture (#8) | 2026-01-15 |

## Parked (not this sprint — triaged 2026-01-15)

| ID | Task | Projects | Why parked / note |
| --- | --- | --- | --- |
| T-20260115-004 | Fixture parked idea | alpha | not this sprint |
"#;

    const DECISIONS: &str = r#"# Standing decisions

## 2026-01-15 — Fixture decision alpha: context drip approved

- Owner approved the fixture context drip task T-20260115-001 under the name IV.
- The first slice is a local context pack within a token budget, receipts for every fact.

## 2026-01-14 — Older fixture decision

- Older fixture decision that predates the task; unrelated to the current sprint.
"#;

    const TASK: &str = r#"# T-20260115-001 — Fixture context drip: build the receipt-backed context pack

- **Project(s):** alpha (`~/Projects/alpha`, `helioryn/alpha`)
- **Risk tier:** green (local-only CLI)
- **Owner (agent):** engineer → reviewer → master
- **Created:** 2026-01-15
- **Status:** in progress — fixture slice

## Request

Build the fixture context drip: ingest real records, index facts with receipts, rank fastest.

## Scope

- Context drip CLI with a token budget and deterministic ranking.

## Acceptance

- `iv drip --task T-20260115-001 --budget 1200` emits Markdown and JSON deterministically.
"#;

    #[test]
    fn parse_compatible_ledger_rows() {
        let doc = parse_ledger(LEDGER);
        assert!(doc.rows.iter().any(|r| r.id == "T-20260115-001"));
        assert!(doc.rows.iter().any(|r| r.section.starts_with("Active")));
        assert!(doc
            .rows
            .iter()
            .any(|r| r.section.starts_with("Waiting on owner")));
        assert!(doc
            .rows
            .iter()
            .any(|r| r.id == "T-20260115-003" && r.section.starts_with("Recently completed")));
    }

    #[test]
    fn parse_compatible_decisions() {
        let entries = parse_decisions(DECISIONS);
        assert_eq!(entries.len(), 2);
        assert!(entries[0].heading.contains("Fixture decision alpha"));
        assert_eq!(entries[0].bullets.len(), 2);
        assert!(entries[0].line >= 1);
    }

    #[test]
    fn parse_compatible_task() {
        let doc = parse_task("work/tasks/T-20260115-001.md", TASK);
        assert_eq!(doc.id, "T-20260115-001");
        assert!(doc.title.contains("Fixture context drip"));
        assert_eq!(
            task_field(&doc, "Risk tier"),
            Some("green (local-only CLI)")
        );
        assert!(doc.sections.iter().any(|s| s.heading == "Request"));
        assert!(doc.fields.iter().any(|f| f.key == "Status"));
    }

    #[test]
    fn written_records_round_trip() {
        let task = TaskWrite {
            id: "T-20261228-001".into(),
            title: "Institution layer".into(),
            project: "iv".into(),
            risk_tier: "amber".into(),
            owner_role: "engineer".into(),
            created: "2026-12-28".into(),
            status: "in progress".into(),
            request: "Add roster, records, and review gate.".into(),
            scope: "cockpit only".into(),
            acceptance: "round-trip tests pass".into(),
        };
        let written = write_task(&task);
        let parsed = parse_task("work/tasks/T-20261228-001.md", &written);
        assert_eq!(parsed.id, task.id);
        assert!(parsed.title.contains("Institution layer"));
        assert_eq!(task_field(&parsed, "Risk tier"), Some("amber"));
        assert_eq!(task_field(&parsed, "Owner (agent)"), Some("engineer"));
        assert_eq!(task_field(&parsed, "Status"), Some("in progress"));
        assert!(parsed.sections.iter().any(|s| s.heading == "Acceptance"));

        let ledger = upsert_ledger_task(
            None,
            &task.id,
            &task.title,
            "iv",
            "engineer",
            "in progress",
            "2026-12-28",
        );
        let ldoc = parse_ledger(&ledger);
        assert!(ldoc.rows.iter().any(|r| r.id == "T-20261228-001"));
        let ledger2 = upsert_ledger_task(
            Some(&ledger),
            &task.id,
            &task.title,
            "iv",
            "engineer",
            "review-ready",
            "2026-12-28",
        );
        let ldoc2 = parse_ledger(&ledger2);
        let row = ldoc2
            .rows
            .iter()
            .find(|r| r.id == "T-20261228-001")
            .unwrap();
        assert!(row.text.contains("review-ready"));
        assert_eq!(
            ldoc2
                .rows
                .iter()
                .filter(|r| r.id == "T-20261228-001")
                .count(),
            1
        );
        let kept = upsert_ledger_task(
            Some("# Notes\n\nKeep this paragraph.\n"),
            "T-20261228-009",
            "Later",
            "iv",
            "engineer",
            "in progress",
            "2026-12-28",
        );
        assert!(kept.contains("Keep this paragraph."), "{kept}");
        assert!(kept.contains("## Active"), "{kept}");
        assert!(kept.contains("T-20261228-009"), "{kept}");

        let decisions = append_decision(
            None,
            "2026-12-28",
            "Owner go: institution layer",
            &["Approved P3-S5 records stay markdown-canonical.".into()],
        );
        let dents = parse_decisions(&decisions);
        assert_eq!(dents.len(), 1);
        assert!(dents[0].heading.contains("institution layer"));
        assert_eq!(dents[0].bullets.len(), 1);

        // Re-parse written files the same way a second reader would.
        let reparsed_task = parse_task("work/tasks/T-20261228-001.md", &written);
        assert_eq!(reparsed_task.fields.len(), parsed.fields.len());
        let reparsed_ledger = parse_ledger(&ledger2);
        assert_eq!(reparsed_ledger.rows.len(), ldoc2.rows.len());
        let reparsed_dec = parse_decisions(&decisions);
        assert_eq!(reparsed_dec[0].heading, dents[0].heading);
    }

    #[test]
    fn status_update_preserves_extra_task_sections() {
        let original = format!("{TASK}\n## Notes\n\nkeep this extra section\n");
        let updated = set_task_status(&original, "review-ready");
        assert!(updated.contains("- **Status:** review-ready"));
        assert!(updated.contains("keep this extra section"));
        assert!(updated.contains("## Request"));
        let parsed = parse_task("work/tasks/T-20260115-001.md", &updated);
        assert_eq!(task_field(&parsed, "Status"), Some("review-ready"));
        assert!(parsed.sections.iter().any(|s| s.heading == "Notes"));
    }
}
