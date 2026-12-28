use crate::collect::{task_facts, task_title_candidate, Collected, TaskDoc};
use crate::model::{excerpt, Candidate, Fact};
use crate::sanitize::scrub;
use crate::textutil::{
    ascii_lower, collapse_ws, contains_token_ci, fnv1a64, hex16, keywords, pad4, task_ids,
};
use std::collections::HashSet;

#[derive(Clone, Debug)]
pub struct TaskContext {
    pub id: String,
    pub title: String,
    pub keywords: Vec<String>,
    pub ref_ids: Vec<String>,
    pub target_path: String,
    pub found: bool,
    pub question: bool,
}

#[derive(Clone, Debug)]
pub struct Ranked {
    pub ctx: TaskContext,
    pub facts: Vec<Fact>,
    pub dropped_receipt: u64,
    pub dropped_empty: u64,
}

pub fn find_task<'a>(c: &'a Collected, task_id: &str) -> Option<&'a TaskDoc> {
    c.tasks.iter().find(|t| t.id == task_id)
}

pub fn context(c: &Collected, task_id: &str) -> TaskContext {
    match find_task(c, task_id) {
        Some(doc) => {
            let mut kw_text = doc.title.clone();
            for section in &doc.sections {
                kw_text.push(' ');
                kw_text.push_str(&section.heading);
            }
            let kws = keywords(&kw_text, 14);
            let all_refs = task_ids(&doc.raw, task_id);
            let refs = all_refs.into_iter().take(8).collect();
            TaskContext {
                id: task_id.to_string(),
                title: doc.title.clone(),
                keywords: kws,
                ref_ids: refs,
                target_path: doc.path.clone(),
                found: true,
                question: false,
            }
        }
        None => TaskContext {
            id: task_id.to_string(),
            title: String::new(),
            keywords: keywords(task_id, 4),
            ref_ids: Vec::new(),
            target_path: String::new(),
            found: false,
            question: false,
        },
    }
}

pub fn normalize_question(question: &str) -> String {
    let s = scrub(question);
    let s = collapse_ws(&s);
    ascii_lower(s.trim())
}

pub fn question_id(question: &str) -> String {
    let norm = normalize_question(question);
    format!("Q-{}", hex16(fnv1a64(norm.as_bytes())))
}

pub fn question_context(question: &str) -> TaskContext {
    let shown = normalize_question(question);
    TaskContext {
        id: question_id(question),
        title: shown.clone(),
        keywords: keywords(&shown, 14),
        ref_ids: Vec::new(),
        target_path: String::new(),
        found: false,
        question: true,
    }
}

struct Assembled {
    candidates: Vec<Candidate>,
    dropped_receipt: u64,
    dropped_empty: u64,
}

fn assemble(c: &Collected, ctx: &TaskContext) -> Assembled {
    let mut out = Vec::new();
    let mut dropped_receipt = 0;
    let mut dropped_empty = 0;
    for doc in &c.tasks {
        let is_target = doc.id == ctx.id;
        let mentioned = contains_token_ci(&doc.raw, &ctx.id);
        let is_ref = ctx.ref_ids.iter().any(|r| r == &doc.id);
        let batch = if is_target || mentioned || is_ref {
            task_facts(doc)
        } else {
            task_title_candidate(doc)
        };
        dropped_receipt += batch.dropped_receipt;
        dropped_empty += batch.dropped_empty;
        out.extend(batch.facts);
    }
    out.extend(c.source_facts.iter().cloned());
    Assembled {
        candidates: out,
        dropped_receipt,
        dropped_empty,
    }
}

fn score_one(ctx: &TaskContext, cand: &Candidate, commit_pos: u64) -> (u64, String) {
    let mut score = 0u64;
    let mut reason = String::new();
    let mut has_reason = false;
    let on_target =
        ctx.found && !ctx.target_path.is_empty() && cand.receipt.path == ctx.target_path;
    if on_target {
        score += 80;
        reason.push_str("target task file");
        has_reason = true;
    }
    let mentions_id = !ctx.id.is_empty() && contains_token_ci(&cand.text, &ctx.id);
    if mentions_id {
        score += 40;
        if has_reason {
            reason.push_str("; ");
        }
        reason.push_str(&format!("mentions {}", ctx.id));
        has_reason = true;
        if cand.kind == "ledger" {
            score += 20;
            reason.push_str("; ledger row for task");
        } else if cand.kind == "decision" {
            score += 20;
            reason.push_str("; decision mentions task");
        } else if cand.kind == "feature" {
            score += 15;
            reason.push_str("; feature map mentions task");
        } else if cand.kind == "commit" {
            score += 25;
            reason.push_str("; commit mentions task");
        } else if cand.kind == "task" && !on_target {
            score += 10;
            reason.push_str("; task file mentions task");
        }
    }
    let mut matched = Vec::new();
    for kw in &ctx.keywords {
        if matched.len() >= 4 {
            break;
        }
        if contains_token_ci(&cand.text, kw) {
            matched.push(kw.clone());
        }
    }
    if !matched.is_empty() {
        score += (matched.len() as u64) * 10;
        if has_reason {
            reason.push_str("; ");
        }
        reason.push_str("keywords: ");
        reason.push_str(&matched.join(", "));
        has_reason = true;
    }
    let mut cross = String::new();
    for r in &ctx.ref_ids {
        if contains_token_ci(&cand.text, r) || cand.receipt.path.contains(r) {
            cross = r.clone();
            break;
        }
    }
    if !cross.is_empty() {
        score += 30;
        if has_reason {
            reason.push_str("; ");
        }
        reason.push_str(&format!("cross-ref {cross}"));
        has_reason = true;
    }
    if cand.kind == "commit" && (!ctx.question || score > 0) {
        if commit_pos < 10 {
            score += 8;
            if has_reason {
                reason.push_str("; ");
            }
            reason.push_str("recent commit");
        } else if commit_pos < 50 {
            score += 4;
            if has_reason {
                reason.push_str("; ");
            }
            reason.push_str("recent commit");
        } else {
            score += 1;
            if has_reason {
                reason.push_str("; ");
            }
            reason.push_str("older commit");
        }
    }
    (score, reason)
}

fn path_key(f: &Fact) -> String {
    if f.receipt.kind == "commit" {
        "git".into()
    } else {
        f.receipt.path.clone()
    }
}

fn rank_with(c: Collected, ctx: TaskContext) -> Ranked {
    let asm = assemble(&c, &ctx);
    let mut scored = Vec::new();
    let mut commit_pos = 0u64;
    for cand in asm.candidates {
        let (score, reason) = score_one(&ctx, &cand, commit_pos);
        if cand.kind == "commit" {
            commit_pos += 1;
        }
        scored.push(Fact {
            id: String::new(),
            kind: cand.kind,
            text: cand.text,
            receipt: cand.receipt,
            score,
            reason,
            tokens: 0,
            included: false,
            omitted_reason: String::new(),
        });
    }
    scored.sort_by(|a, b| {
        b.score
            .cmp(&a.score)
            .then_with(|| path_key(a).cmp(&path_key(b)))
            .then_with(|| a.receipt.line_start.cmp(&b.receipt.line_start))
            .then_with(|| a.text.cmp(&b.text))
            .then_with(|| a.kind.cmp(&b.kind))
            .then_with(|| a.receipt.reference.cmp(&b.receipt.reference))
    });
    let mut seen = HashSet::new();
    let mut out = Vec::new();
    for (i, f) in scored.into_iter().enumerate() {
        let norm = ascii_lower(&collapse_ws(&f.text));
        let fresh = seen.insert(norm);
        let omitted = if !fresh {
            "duplicate".to_string()
        } else if f.score == 0 {
            "excluded_unnecessary".to_string()
        } else {
            String::new()
        };
        out.push(Fact {
            id: format!("F{}", pad4((i + 1) as u64)),
            omitted_reason: omitted,
            ..f
        });
    }
    Ranked {
        ctx,
        facts: out,
        dropped_receipt: asm.dropped_receipt,
        dropped_empty: asm.dropped_empty,
    }
}

pub fn rank(c: Collected, task_id: &str) -> Ranked {
    let ctx = context(&c, task_id);
    rank_with(c, ctx)
}

pub fn rank_question(c: Collected, question: &str) -> Ranked {
    let ctx = question_context(question);
    rank_with(c, ctx)
}

pub fn fact_block(f: &Fact) -> String {
    let reason = crate::textutil::limit(&f.reason, 90);
    let head = if reason.is_empty() {
        format!("### {} · {} · score {}", f.id, f.kind, f.score)
    } else {
        format!("### {} · {} · score {} · {}", f.id, f.kind, f.score, reason)
    };
    format!("{head}\n{}\nreceipt: {}\n", f.text, f.receipt.reference)
}

pub fn estimate_tokens(bytes: usize) -> u64 {
    if bytes == 0 {
        0
    } else {
        bytes.div_ceil(4) as u64
    }
}

pub fn shown_title(title: &str) -> String {
    excerpt(title, 200)
}
