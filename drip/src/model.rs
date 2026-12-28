use crate::sanitize::{is_safe_reference, is_safe_relative, scrub};
use crate::textutil::{collapse_ws, limit};
use serde::{Deserialize, Serialize};

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Receipt {
    pub kind: String,
    pub reference: String,
    pub path: String,
    pub line_start: u64,
    pub line_end: u64,
    pub sha: String,
}

fn is_hex40(s: &str) -> bool {
    s.len() == 40
        && s.bytes()
            .all(|b| b.is_ascii_hexdigit() && !b.is_ascii_uppercase())
}

impl Receipt {
    pub fn file(kind: &str, path: &str, line_start: u64, line_end: u64) -> Option<Self> {
        if kind != "file" && kind != "ledger" && kind != "decision" {
            return None;
        }
        if !is_safe_relative(path) || line_start == 0 || line_end < line_start {
            return None;
        }
        let reference = if line_end == line_start {
            format!("{path}:{line_start}")
        } else {
            format!("{path}:{line_start}-{line_end}")
        };
        Some(Self {
            kind: kind.to_string(),
            reference,
            path: path.to_string(),
            line_start,
            line_end,
            sha: String::new(),
        })
    }

    pub fn commit(sha: &str) -> Option<Self> {
        if !is_hex40(sha) {
            return None;
        }
        Some(Self {
            kind: "commit".into(),
            reference: format!("commit:{sha}"),
            path: String::new(),
            line_start: 0,
            line_end: 0,
            sha: sha.to_string(),
        })
    }

    pub fn is_valid(&self) -> bool {
        if self.kind == "commit" {
            return self.path.is_empty()
                && self.line_start == 0
                && self.line_end == 0
                && is_hex40(&self.sha)
                && is_safe_reference(&self.reference)
                && self.reference == format!("commit:{}", self.sha);
        }
        if self.kind != "file" && self.kind != "ledger" && self.kind != "decision" {
            return false;
        }
        if !self.sha.is_empty() || !is_safe_relative(&self.path) {
            return false;
        }
        if !is_safe_reference(&self.path) || !is_safe_reference(&self.reference) {
            return false;
        }
        if self.line_start == 0 || self.line_end < self.line_start {
            return false;
        }
        let want = if self.line_end == self.line_start {
            format!("{}:{}", self.path, self.line_start)
        } else {
            format!("{}:{}-{}", self.path, self.line_start, self.line_end)
        };
        self.reference == want
    }
}

pub fn excerpt(raw: &str, max: usize) -> String {
    let s = scrub(raw);
    let s = collapse_ws(&s);
    limit(&s, max)
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Candidate {
    pub kind: String,
    pub text: String,
    pub receipt: Receipt,
    pub seq: u64,
}

impl Candidate {
    pub fn new(kind: &str, raw: &str, receipt: Receipt) -> Option<Self> {
        if !receipt.is_valid() {
            return None;
        }
        let text = excerpt(raw, 420);
        if text.is_empty() {
            return None;
        }
        Some(Self {
            kind: kind.to_string(),
            text,
            receipt,
            seq: 0,
        })
    }
}

#[derive(Clone, Debug, Default)]
pub struct Batch {
    pub facts: Vec<Candidate>,
    pub dropped_receipt: u64,
    pub dropped_empty: u64,
}

impl Batch {
    pub fn add(&mut self, kind: &str, raw: &str, receipt: Option<Receipt>) {
        match receipt {
            Some(r) if r.is_valid() => {
                let text = excerpt(raw, 420);
                if text.is_empty() {
                    self.dropped_empty = self.dropped_empty.saturating_add(1);
                } else {
                    self.facts.push(Candidate {
                        kind: kind.to_string(),
                        text,
                        receipt: r,
                        seq: 0,
                    });
                }
            }
            _ => self.dropped_receipt = self.dropped_receipt.saturating_add(1),
        }
    }

    pub fn merge(&mut self, other: Batch) {
        self.facts.extend(other.facts);
        self.dropped_receipt = self.dropped_receipt.saturating_add(other.dropped_receipt);
        self.dropped_empty = self.dropped_empty.saturating_add(other.dropped_empty);
    }
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct SourceStatus {
    pub source: String,
    pub state: String,
    pub detail: String,
}

impl SourceStatus {
    pub fn new(source: &str, state: &str, detail: &str) -> Self {
        Self {
            source: source.to_string(),
            state: state.to_string(),
            detail: scrub(detail),
        }
    }
}

pub fn drop_reason(dropped_receipt: u64, dropped_empty: u64) -> &'static str {
    if dropped_receipt > 0 && dropped_empty > 0 {
        "invalid receipt, empty excerpt"
    } else if dropped_receipt > 0 {
        "invalid receipt"
    } else {
        "empty excerpt"
    }
}

pub fn drop_suffix(dropped_receipt: u64, dropped_empty: u64) -> String {
    let total = dropped_receipt.saturating_add(dropped_empty);
    if total == 0 {
        String::new()
    } else {
        format!(
            ", {total} dropped ({})",
            drop_reason(dropped_receipt, dropped_empty)
        )
    }
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Fact {
    pub id: String,
    pub kind: String,
    pub text: String,
    pub receipt: Receipt,
    pub score: u64,
    pub reason: String,
    pub tokens: u64,
    pub included: bool,
    pub omitted_reason: String,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct OmittedFact {
    pub id: String,
    pub kind: String,
    pub score: u64,
    pub reference: String,
    pub reason: String,
    pub omitted_reason: String,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct ExplainEntry {
    pub id: String,
    pub kind: String,
    pub score: u64,
    pub omitted_reason: String,
    pub reason: String,
    pub reference: String,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct ExplainInfo {
    pub logic: String,
    pub omitted_cap: u64,
    pub omitted_total: u64,
    pub omitted_shown: Vec<ExplainEntry>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct PackStats {
    pub candidates: u64,
    pub included: u64,
    pub omitted: u64,
    pub omit_budget: u64,
    pub omit_lower_score: u64,
    pub omit_duplicate: u64,
    pub omit_excluded_unnecessary: u64,
    pub omit_unknown_task: u64,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct SourceInfo {
    pub name: String,
    pub display: String,
    pub statuses: Vec<SourceStatus>,
}

/// The toolchain string recorded in every pack. It names the crate's declared minimum Rust
/// version (`rust-version` in `Cargo.toml`) so pack bytes stay identical across compilers.
pub fn pack_toolchain() -> String {
    concat!("rust ", env!("CARGO_PKG_RUST_VERSION"), "+ (edition 2021)").into()
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Pack {
    pub schema: u64,
    pub generator: String,
    pub toolchain: String,
    pub task: String,
    pub task_title: String,
    pub task_found: bool,
    pub budget: u64,
    pub budget_scope: String,
    pub estimated_tokens: u64,
    pub pack_bytes: u64,
    pub budget_too_small: bool,
    pub notes: Vec<String>,
    pub source: SourceInfo,
    pub stats: PackStats,
    pub facts: Vec<Fact>,
    pub omitted: Vec<OmittedFact>,
}
