use crate::collect::{collect, Collected};
use crate::model::{
    drop_reason, drop_suffix, excerpt, pack_toolchain, ExplainEntry, ExplainInfo, Fact,
    OmittedFact, Pack, PackStats, SourceInfo, SourceStatus,
};
use crate::rank::{
    estimate_tokens, fact_block, question_id, rank, rank_question, Ranked, TaskContext,
};
use crate::sanitize::{is_safe_output, is_safe_reference};
use crate::textutil::{basename, limit};

#[derive(Clone, Debug)]
pub struct DripResult {
    pub pack: Pack,
    pub markdown: String,
    pub explain: Option<ExplainInfo>,
}

pub fn explain_cap() -> u64 {
    8
}

pub fn explain_logic(question: bool) -> String {
    let ranked = if question {
        "ranked by keyword overlap with the question (+10 per matched keyword, at most 4; commit recency +8/+4/+1 applies only to keyword-matched commits)"
    } else {
        "ranked by task signals (target task file +80, task-id mentions +40 plus kind bonuses, keyword overlap +10 per matched keyword at most 4, cross-references +30, commit recency +8/+4/+1)"
    };
    format!("{ranked}; included in strict rank order while the rendered markdown stays within budget; the first fact that does not fit is omitted as budget, later positive-score facts as lower_score; zero-score facts are excluded_unnecessary; repeated text is duplicate")
}

fn explain_entry(f: &Fact) -> ExplainEntry {
    ExplainEntry {
        id: f.id.clone(),
        kind: f.kind.clone(),
        score: f.score,
        omitted_reason: f.omitted_reason.clone(),
        reason: limit(&f.reason, 70),
        reference: f.receipt.reference.clone(),
    }
}

pub fn explain_for(facts: &[Fact], question: bool) -> ExplainInfo {
    let cap = explain_cap();
    let omitted_total = facts.iter().filter(|f| !f.included).count() as u64;
    let mut chosen = std::collections::HashSet::new();
    let mut out = Vec::new();
    for f in facts {
        if out.len() as u64 >= cap {
            break;
        }
        if f.included {
            continue;
        }
        let priority = matches!(
            f.omitted_reason.as_str(),
            "budget" | "lower_score" | "unknown_task"
        );
        if priority {
            chosen.insert(f.id.clone());
            out.push(explain_entry(f));
        }
    }
    for f in facts {
        if out.len() as u64 >= cap {
            break;
        }
        if f.included || chosen.contains(&f.id) {
            continue;
        }
        chosen.insert(f.id.clone());
        out.push(explain_entry(f));
    }
    ExplainInfo {
        logic: explain_logic(question),
        omitted_cap: cap,
        omitted_total,
        omitted_shown: out,
    }
}

fn stats_for(facts: &[Fact]) -> PackStats {
    let mut included = 0;
    let mut budget = 0;
    let mut lower = 0;
    let mut duplicate = 0;
    let mut excluded = 0;
    let mut unknown = 0;
    for f in facts {
        if f.included {
            included += 1;
        } else if f.omitted_reason == "budget" {
            budget += 1;
        } else if f.omitted_reason == "lower_score" {
            lower += 1;
        } else if f.omitted_reason == "duplicate" {
            duplicate += 1;
        } else if f.omitted_reason == "excluded_unnecessary" {
            excluded += 1;
        } else if f.omitted_reason == "unknown_task" {
            unknown += 1;
        }
    }
    let total = facts.len() as u64;
    PackStats {
        candidates: total,
        included,
        omitted: total - included,
        omit_budget: budget,
        omit_lower_score: lower,
        omit_duplicate: duplicate,
        omit_excluded_unnecessary: excluded,
        omit_unknown_task: unknown,
    }
}

fn source_counts(statuses: &[SourceStatus]) -> (u64, u64, u64, u64) {
    let mut ok = 0;
    let mut empty = 0;
    let mut partial = 0;
    let mut unavailable = 0;
    for s in statuses {
        match s.state.as_str() {
            "ok" => ok += 1,
            "empty" => empty += 1,
            "partial" => partial += 1,
            _ => unavailable += 1,
        }
    }
    (ok, empty, partial, unavailable)
}

fn kinds() -> &'static [&'static str] {
    &[
        "task",
        "ledger",
        "decision",
        "feature",
        "knowledge",
        "note",
        "doc",
        "repo",
        "commit",
    ]
}

fn explain_section(facts: &[Fact], question: bool) -> String {
    let ex = explain_for(facts, question);
    let stats = stats_for(facts);
    let mut md = String::new();
    md.push_str("## explain\n\n");
    md.push_str(&format!(
        "Included: {} (each fact block above carries id, kind, score and reason)\n",
        stats.included
    ));
    md.push_str(&format!("Logic: {}\n", ex.logic));
    md.push_str(&format!(
        "Omitted candidates shown: {} of {} (cap {}; full candidate list with scores and reasons in context-pack.json)\n",
        ex.omitted_shown.len(),
        ex.omitted_total,
        ex.omitted_cap
    ));
    for e in &ex.omitted_shown {
        let r = if e.reason.is_empty() {
            "(no signal)"
        } else {
            e.reason.as_str()
        };
        md.push_str(&format!(
            "- {} · {} · score {} · {} · {} · {}\n",
            e.id, e.kind, e.score, e.omitted_reason, r, e.reference
        ));
    }
    md.push('\n');
    md
}

struct RenderCtx<'a> {
    task_id: &'a str,
    title: &'a str,
    question: bool,
    budget: u64,
    facts: &'a [Fact],
    statuses: &'a [SourceStatus],
    notes: &'a [String],
    explain: bool,
}

fn compose(ctx: &RenderCtx<'_>, used: u64) -> String {
    let task_id = ctx.task_id;
    let title = ctx.title;
    let question = ctx.question;
    let budget = ctx.budget;
    let facts = ctx.facts;
    let statuses = ctx.statuses;
    let notes = ctx.notes;
    let explain = ctx.explain;
    let mut md = String::new();
    md.push_str(&format!("# IV context pack — {task_id}\n"));
    if question {
        md.push_str(&format!("Question: {title}\n"));
    } else {
        let shown = if title.is_empty() {
            "(task file not found)"
        } else {
            title
        };
        md.push_str(&format!("Task: {shown}\n"));
    }
    md.push_str(&format!(
        "Budget: {budget} tokens · Used: {used} tokens (estimated ceil(bytes/4))\n"
    ));
    let counts = source_counts(statuses);
    md.push_str(&format!(
        "Sources: {} ok, {} empty, {} partial, {} unavailable\n",
        counts.0, counts.1, counts.2, counts.3
    ));
    for n in notes {
        md.push_str(&format!("Note: {n}\n"));
    }
    md.push('\n');
    for kind in kinds() {
        let any = facts.iter().any(|f| f.included && f.kind == *kind);
        if !any {
            continue;
        }
        md.push_str(&format!("## {kind}\n\n"));
        for f in facts {
            if f.included && f.kind == *kind {
                md.push_str(&fact_block(f));
                md.push('\n');
            }
        }
    }
    if explain {
        md.push_str(&explain_section(facts, question));
    }
    let stats = stats_for(facts);
    md.push_str("## omitted\n\n");
    md.push_str(&format!(
        "Omitted: {} (budget {}, lower_score {}, duplicate {}, excluded_unnecessary {}, unknown_task {})\n",
        stats.omitted,
        stats.omit_budget,
        stats.omit_lower_score,
        stats.omit_duplicate,
        stats.omit_excluded_unnecessary,
        stats.omit_unknown_task
    ));
    md
}

fn render_full(ctx: &RenderCtx<'_>) -> String {
    let mut text = compose(ctx, 0);
    let mut used = 0;
    for _ in 0..8 {
        let est = estimate_tokens(text.len());
        if est == used {
            break;
        }
        used = est;
        text = compose(ctx, used);
    }
    text
}

fn apply_states(
    facts: &mut [Fact],
    eligible: &[usize],
    included_count: usize,
    cutoff_set: bool,
    cutoff_pos: usize,
) {
    for &idx in eligible {
        facts[idx].included = false;
        facts[idx].omitted_reason.clear();
    }
    for (p, &idx) in eligible.iter().enumerate() {
        if p < included_count {
            facts[idx].included = true;
            facts[idx].omitted_reason.clear();
        } else if cutoff_set && p == cutoff_pos {
            facts[idx].included = false;
            facts[idx].omitted_reason = "budget".into();
        } else {
            facts[idx].included = false;
            facts[idx].omitted_reason = "lower_score".into();
        }
    }
}

fn mark_all_eligible_budget(facts: &mut [Fact], eligible: &[usize]) {
    for &idx in eligible {
        facts[idx].included = false;
        facts[idx].omitted_reason = "budget".into();
    }
}

fn compute_tokens(facts: &mut [Fact]) {
    for f in facts {
        f.tokens = estimate_tokens(fact_block(f).len());
    }
}

fn omitted_list(facts: &[Fact]) -> Vec<OmittedFact> {
    facts
        .iter()
        .filter(|f| !f.included)
        .map(|f| OmittedFact {
            id: f.id.clone(),
            kind: f.kind.clone(),
            score: f.score,
            reference: f.receipt.reference.clone(),
            reason: f.reason.clone(),
            omitted_reason: f.omitted_reason.clone(),
        })
        .collect()
}

struct FinishArgs<'a> {
    task_id: &'a str,
    budget: u64,
    source_name: &'a str,
    source_display: &'a str,
    statuses: Vec<SourceStatus>,
    ctx: &'a TaskContext,
    facts: Vec<Fact>,
    notes: Vec<String>,
    md: String,
    budget_too_small: bool,
    explain: bool,
}

fn finish(args: FinishArgs<'_>) -> DripResult {
    let FinishArgs {
        task_id,
        budget,
        source_name,
        source_display,
        statuses,
        ctx,
        mut facts,
        notes,
        md,
        budget_too_small,
        explain,
    } = args;
    compute_tokens(&mut facts);
    let est = estimate_tokens(md.len());
    let omitted = omitted_list(&facts);
    let stats = stats_for(&facts);
    let explain_info = if explain {
        Some(explain_for(&facts, ctx.question))
    } else {
        None
    };
    let pack = Pack {
        schema: 1,
        generator: "iv 0.1.0".into(),
        toolchain: pack_toolchain(),
        task: task_id.to_string(),
        task_title: excerpt(&ctx.title, 200),
        task_found: ctx.found,
        budget,
        budget_scope: "context-pack.md".into(),
        estimated_tokens: est,
        pack_bytes: md.len() as u64,
        budget_too_small,
        notes,
        source: SourceInfo {
            name: source_name.to_string(),
            display: source_display.to_string(),
            statuses,
        },
        stats,
        facts,
        omitted,
    };
    DripResult {
        pack,
        markdown: md,
        explain: explain_info,
    }
}

fn adjust_statuses(
    statuses: Vec<SourceStatus>,
    dropped_receipt: u64,
    dropped_empty: u64,
) -> Vec<SourceStatus> {
    let dropped = dropped_receipt.saturating_add(dropped_empty);
    let suffix = drop_suffix(dropped_receipt, dropped_empty);
    statuses
        .into_iter()
        .map(|st| {
            if dropped > 0 && st.source == "tasks" {
                let state = if st.state == "ok" || st.state == "empty" {
                    "partial"
                } else {
                    st.state.as_str()
                };
                SourceStatus::new("tasks", state, &format!("{}{suffix}", st.detail))
            } else {
                st
            }
        })
        .collect()
}

pub fn build(
    task_id: &str,
    budget: u64,
    source_name: &str,
    source_display: &str,
    statuses_in: Vec<SourceStatus>,
    ranked: Ranked,
    explain: bool,
) -> DripResult {
    let ctx = ranked.ctx.clone();
    let statuses = adjust_statuses(statuses_in, ranked.dropped_receipt, ranked.dropped_empty);
    let mut base_notes = Vec::new();
    let task_dropped = ranked.dropped_receipt.saturating_add(ranked.dropped_empty);
    if task_dropped > 0 {
        base_notes.push(format!(
            "{task_dropped} task candidate(s) dropped ({})",
            drop_reason(ranked.dropped_receipt, ranked.dropped_empty)
        ));
    }
    if !ctx.found {
        base_notes.push(format!(
            "task {task_id} not found in source; no facts included"
        ));
    }
    if ranked.facts.is_empty() {
        let counts = source_counts(&statuses);
        if counts.3 == statuses.len() as u64 && !statuses.is_empty() {
            base_notes.push("source root unavailable; no facts ingested".into());
        } else {
            base_notes.push("no facts ingested".into());
        }
    }

    if !ctx.found {
        let mut facts = ranked.facts;
        for f in &mut facts {
            if f.omitted_reason.is_empty() {
                f.omitted_reason = "unknown_task".into();
                f.included = false;
            }
        }
        let md = render_full(&RenderCtx {
            task_id,
            title: &ctx.title,
            question: false,
            budget,
            facts: &facts,
            statuses: &statuses,
            notes: &base_notes,
            explain,
        });
        if estimate_tokens(md.len()) <= budget {
            return finish(FinishArgs {
                task_id,
                budget,
                source_name,
                source_display,
                statuses,
                ctx: &ctx,
                facts,
                notes: base_notes,
                md,
                budget_too_small: false,
                explain,
            });
        }
        for f in &mut facts {
            if f.omitted_reason == "unknown_task" {
                f.omitted_reason = "budget".into();
            }
        }
        let mut notes = base_notes;
        notes.push("budget too small: minimal pack emitted".into());
        let marker = format!(
            "# IV context pack — {task_id}\nbudget too small: {budget} tokens cannot fit the pack header\n"
        );
        return finish(FinishArgs {
            task_id,
            budget,
            source_name,
            source_display,
            statuses,
            ctx: &ctx,
            facts,
            notes,
            md: marker,
            budget_too_small: true,
            explain,
        });
    }

    let facts = ranked.facts;
    let eligible: Vec<usize> = facts
        .iter()
        .enumerate()
        .filter(|(_, f)| f.omitted_reason.is_empty())
        .map(|(i, _)| i)
        .collect();
    let mut included_count = 0usize;
    while included_count < eligible.len() {
        let mut trial = facts.clone();
        apply_states(&mut trial, &eligible, included_count + 1, false, 0);
        let md_try = render_full(&RenderCtx {
            task_id,
            title: &ctx.title,
            question: false,
            budget,
            facts: &trial,
            statuses: &statuses,
            notes: &base_notes,
            explain,
        });
        if estimate_tokens(md_try.len()) <= budget {
            included_count += 1;
        } else {
            break;
        }
    }
    let mut final_facts = facts.clone();
    let cutoff = included_count < eligible.len();
    apply_states(
        &mut final_facts,
        &eligible,
        included_count,
        cutoff,
        included_count,
    );
    let mut notes = base_notes;
    let mut budget_too_small = cutoff && included_count == 0;
    if budget_too_small {
        notes.push(format!(
            "budget too small: no fact fits within {budget} tokens"
        ));
    }
    let mut md = render_full(&RenderCtx {
        task_id,
        title: &ctx.title,
        question: false,
        budget,
        facts: &final_facts,
        statuses: &statuses,
        notes: &notes,
        explain,
    });
    while estimate_tokens(md.len()) > budget && included_count > 0 {
        included_count -= 1;
        let mut shot = facts.clone();
        apply_states(&mut shot, &eligible, included_count, true, included_count);
        final_facts = shot;
        md = render_full(&RenderCtx {
            task_id,
            title: &ctx.title,
            question: false,
            budget,
            facts: &final_facts,
            statuses: &statuses,
            notes: &notes,
            explain,
        });
    }
    if estimate_tokens(md.len()) <= budget {
        return finish(FinishArgs {
            task_id,
            budget,
            source_name,
            source_display,
            statuses,
            ctx: &ctx,
            facts: final_facts,
            notes,
            md,
            budget_too_small,
            explain,
        });
    }
    let mut marker_facts = facts;
    mark_all_eligible_budget(&mut marker_facts, &eligible);
    notes.push("budget too small: minimal pack emitted".into());
    let marker = format!(
        "# IV context pack — {task_id}\nbudget too small: {budget} tokens cannot fit the pack header\n"
    );
    budget_too_small = true;
    finish(FinishArgs {
        task_id,
        budget,
        source_name,
        source_display,
        statuses,
        ctx: &ctx,
        facts: marker_facts,
        notes,
        md: marker,
        budget_too_small,
        explain,
    })
}

pub fn build_question(
    question: &str,
    budget: u64,
    source_name: &str,
    source_display: &str,
    statuses_in: Vec<SourceStatus>,
    ranked: Ranked,
    explain: bool,
) -> DripResult {
    let ctx = ranked.ctx.clone();
    let statuses = adjust_statuses(statuses_in, ranked.dropped_receipt, ranked.dropped_empty);
    let qid = question_id(question);
    let shown = excerpt(&ctx.title, 200);
    let mut base_notes = vec![
        "question mode: facts ranked by keyword overlap with the question; no task file targeted"
            .to_string(),
    ];
    let task_dropped = ranked.dropped_receipt.saturating_add(ranked.dropped_empty);
    if task_dropped > 0 {
        base_notes.push(format!(
            "{task_dropped} task candidate(s) dropped ({})",
            drop_reason(ranked.dropped_receipt, ranked.dropped_empty)
        ));
    }
    if ranked.facts.is_empty() {
        let counts = source_counts(&statuses);
        if counts.3 == statuses.len() as u64 && !statuses.is_empty() {
            base_notes.push("source root unavailable; no facts ingested".into());
        } else {
            base_notes.push("no facts ingested".into());
        }
    }
    let facts = ranked.facts;
    let eligible: Vec<usize> = facts
        .iter()
        .enumerate()
        .filter(|(_, f)| f.omitted_reason.is_empty())
        .map(|(i, _)| i)
        .collect();
    if eligible.is_empty() && !facts.is_empty() {
        base_notes.push("no facts matched the question".into());
    }
    let mut included_count = 0usize;
    while included_count < eligible.len() {
        let mut trial = facts.clone();
        apply_states(&mut trial, &eligible, included_count + 1, false, 0);
        let md_try = render_full(&RenderCtx {
            task_id: &qid,
            title: &shown,
            question: true,
            budget,
            facts: &trial,
            statuses: &statuses,
            notes: &base_notes,
            explain,
        });
        if estimate_tokens(md_try.len()) <= budget {
            included_count += 1;
        } else {
            break;
        }
    }
    let mut final_facts = facts.clone();
    let cutoff = included_count < eligible.len();
    apply_states(
        &mut final_facts,
        &eligible,
        included_count,
        cutoff,
        included_count,
    );
    let mut notes = base_notes;
    let budget_too_small = cutoff && included_count == 0 && !eligible.is_empty();
    if budget_too_small {
        notes.push(format!(
            "budget too small: no fact fits within {budget} tokens"
        ));
    }
    let mut md = render_full(&RenderCtx {
        task_id: &qid,
        title: &shown,
        question: true,
        budget,
        facts: &final_facts,
        statuses: &statuses,
        notes: &notes,
        explain,
    });
    while estimate_tokens(md.len()) > budget && included_count > 0 {
        included_count -= 1;
        let mut shot = facts.clone();
        apply_states(&mut shot, &eligible, included_count, true, included_count);
        final_facts = shot;
        md = render_full(&RenderCtx {
            task_id: &qid,
            title: &shown,
            question: true,
            budget,
            facts: &final_facts,
            statuses: &statuses,
            notes: &notes,
            explain,
        });
    }
    if estimate_tokens(md.len()) <= budget {
        return finish(FinishArgs {
            task_id: &qid,
            budget,
            source_name,
            source_display,
            statuses,
            ctx: &ctx,
            facts: final_facts,
            notes,
            md,
            budget_too_small,
            explain,
        });
    }
    let mut marker_facts = facts;
    mark_all_eligible_budget(&mut marker_facts, &eligible);
    notes.push("budget too small: minimal pack emitted".into());
    let marker = format!(
        "# IV context pack — {qid}\nbudget too small: {budget} tokens cannot fit the pack header\n"
    );
    finish(FinishArgs {
        task_id: &qid,
        budget,
        source_name,
        source_display,
        statuses,
        ctx: &ctx,
        facts: marker_facts,
        notes,
        md: marker,
        budget_too_small: true,
        explain,
    })
}

#[derive(serde::Serialize)]
struct ExplainedPack<'a> {
    #[serde(flatten)]
    pack: &'a Pack,
    explain: &'a ExplainInfo,
}

/// Serialize the pack in schema field order; `explain` is appended last when present.
pub fn pack_json(res: &DripResult) -> Result<String, serde_json::Error> {
    let mut pretty = match &res.explain {
        Some(explain) => serde_json::to_string_pretty(&ExplainedPack {
            pack: &res.pack,
            explain,
        })?,
        None => serde_json::to_string_pretty(&res.pack)?,
    };
    pretty.push('\n');
    Ok(pretty)
}

/// Check every source field (name, display and each status).
pub(crate) fn source_is_safe(source: &SourceInfo) -> bool {
    is_safe_output(&source.name)
        && is_safe_output(&source.display)
        && source.statuses.iter().all(|st| {
            is_safe_output(&st.source) && is_safe_output(&st.state) && is_safe_output(&st.detail)
        })
}

/// Structural receipt check shared by the pack and snapshot gates.
pub(crate) fn receipt_is_safe(r: &crate::model::Receipt) -> bool {
    r.is_valid() && is_safe_reference(&r.reference) && is_safe_reference(&r.path)
}

/// The write gate: both serialized streams and every content field individually, with receipts
/// validated structurally.
pub fn output_is_safe(res: &DripResult, json_text: &str) -> bool {
    let p = &res.pack;
    if !is_safe_output(&res.markdown) || !is_safe_output(json_text) {
        return false;
    }
    let header = [
        &p.generator,
        &p.toolchain,
        &p.task,
        &p.task_title,
        &p.budget_scope,
    ];
    if !header.iter().all(|f| is_safe_output(f)) || !source_is_safe(&p.source) {
        return false;
    }
    if !p.notes.iter().all(|n| is_safe_output(n)) {
        return false;
    }
    let facts_ok = p.facts.iter().all(|f| {
        [&f.kind, &f.text, &f.reason, &f.id, &f.omitted_reason]
            .iter()
            .all(|v| is_safe_output(v))
            && receipt_is_safe(&f.receipt)
    });
    let omitted_ok = p.omitted.iter().all(|o| {
        [&o.id, &o.kind, &o.reason, &o.omitted_reason]
            .iter()
            .all(|v| is_safe_output(v))
            && is_safe_reference(&o.reference)
    });
    let explain_ok = res.explain.as_ref().is_none_or(|ex| {
        is_safe_output(&ex.logic)
            && ex.omitted_shown.iter().all(|e| {
                [&e.id, &e.kind, &e.reason, &e.omitted_reason]
                    .iter()
                    .all(|v| is_safe_output(v))
                    && is_safe_reference(&e.reference)
            })
    });
    facts_ok && omitted_ok && explain_ok
}

pub fn drip(
    source: &str,
    home: &str,
    task: &str,
    question: &str,
    budget: u64,
    explain: bool,
    with_git: bool,
) -> DripResult {
    let c: Collected = collect(source, home, with_git);
    let display = c.display.clone();
    let statuses = c.statuses.clone();
    let source_name = basename(source);
    if !question.is_empty() {
        let ranked = rank_question(c, question);
        build_question(
            question,
            budget,
            &source_name,
            &display,
            statuses,
            ranked,
            explain,
        )
    } else {
        let ranked = rank(c, task);
        build(
            task,
            budget,
            &source_name,
            &display,
            statuses,
            ranked,
            explain,
        )
    }
}
