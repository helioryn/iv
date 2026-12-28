mod common;
use common::*;
use iv::collect::*;
use iv::model::{drop_suffix, excerpt, Batch, Candidate, Pack, Receipt};
use iv::rank::{context, estimate_tokens, question_context, question_id, rank, rank_question};
use iv::sanitize::is_safe_output;
use iv::textutil::*;
use std::collections::HashSet;

fn lines(t: &str) -> Vec<&str> {
    t.lines().collect()
}

fn status<'a>(c: &'a Collected, name: &str) -> &'a iv::model::SourceStatus {
    c.statuses.iter().find(|s| s.source == name).unwrap()
}

#[test]
fn text_helpers() {
    assert_eq!(ascii_lower("AbC-é"), "abc-é");
    assert!(contains_token_ci("drip the context", "drip"));
    assert!(!contains_token_ci("context drip", "rip"));
    assert!(contains_token_ci(
        "mentions T-20261224-177 here",
        "T-20261224-177"
    ));
    assert!(!contains_token_ci("see T-20261224-177x", "T-20261224-177"));
    assert!(!contains_token_ci("see XT-20261224-177", "T-20261224-177"));
    assert_eq!(collapse_ws("  a\t b\n\nc  "), "a b c");
    assert_eq!(collapse_ws(""), "");
    assert_eq!(limit("abcdef", 3), "abc...");
    assert_eq!(limit("abc", 3), "abc");
    assert_eq!(limit("aé", 2), "a...");
    assert_eq!(pad4(7), "0007");
    assert_eq!(pad4(1234), "1234");
    assert_eq!(basename("work/tasks/T-1.md"), "T-1.md");
    assert_eq!(basename_no_md("work/tasks/T-1.md"), "T-1");
    assert_eq!(
        expand_home("~/Projects/x", "/home/test"),
        "/home/test/Projects/x"
    );
    assert_eq!(expand_home("~", "/home/test"), "/home/test");
    assert_eq!(expand_home("/abs", "/home/test"), "/abs");
    assert_eq!(hex16(fnv1a64(b"a")), "af63dc4c8601ec8c");
}

#[test]
fn keywords_and_task_ids() {
    let ks = keywords(
        "IV (the context drip): onboarding + slice 1 — Rust CLI context pack from real records",
        12,
    );
    assert_eq!(ks[0], "iv");
    for k in ["context", "drip", "rust", "cli"] {
        assert!(ks.iter().any(|x| x == k));
    }
    for k in ["the", "from", "1"] {
        assert!(!ks.iter().any(|x| x == k));
    }
    assert_eq!(
        keywords("alpha beta alpha beta gamma", 10),
        ["alpha", "beta", "gamma"]
    );
    assert_eq!(keywords("alpha beta gamma", 2), ["alpha", "beta"]);
    assert_eq!(
        task_ids(
            "see T-20261224-177 and T-20261223-042, then T-20261224-177 again; XT-20261224-999 no",
            "T-20261224-177"
        ),
        ["T-20261223-042"]
    );
    assert_eq!(
        task_ids("T-20261224-177 and T-20261224-177", ""),
        ["T-20261224-177"]
    );
    assert_eq!(task_ids("T-20261221-119-app-audit", ""), ["T-20261221-119"]);
}

#[test]
fn receipts_candidates_and_batches() {
    let r = Receipt::file("file", "work/tasks/T-1.md", 1, 1).unwrap();
    assert_eq!(r.reference, "work/tasks/T-1.md:1");
    assert!(r.is_valid());
    assert_eq!(
        Receipt::file("ledger", "work/ledger.md", 10, 12)
            .unwrap()
            .reference,
        "work/ledger.md:10-12"
    );
    for (k, p, a, b) in [
        ("file", "/home/llo/x.md", 1, 1),
        ("file", "~/x.md", 1, 1),
        ("file", "work/../x.md", 1, 1),
        ("file", "work/x.md", 0, 1),
        ("file", "work/x.md", 5, 2),
        ("commit", "work/x.md", 1, 1),
    ] {
        assert!(Receipt::file(k, p, a, b).is_none());
    }
    let sha = "bbd98f4a1234567890abcdef1234567890abcdef";
    let c = Receipt::commit(sha).unwrap();
    assert_eq!(c.reference, format!("commit:{sha}"));
    assert!(c.is_valid() && c.path.is_empty());
    assert!(Receipt::commit("bbd98f4").is_none());
    assert!(Receipt::commit(&sha.to_uppercase()).is_none());

    let n = Receipt::file("file", "work/notes.md", 2, 2).unwrap();
    let cand = Candidate::new(
        "note",
        "read /home/alice/x in ses_abc123 with ghp_123\nnext line",
        n.clone(),
    )
    .unwrap();
    assert_eq!(
        cand.text,
        "read ~/x in [redacted-session] with [redacted] next line"
    );
    let mut bad = n.clone();
    bad.reference = "work/notes.md".into();
    assert!(!bad.is_valid());
    assert!(Candidate::new("note", "x", bad.clone()).is_none());
    assert!(Candidate::new("note", "  \n\t ", n.clone()).is_none());
    let e = excerpt(&"abcdefghij".repeat(30), 20);
    assert_eq!(e.len(), 23);
    assert!(e.ends_with("..."));
    for p in [
        "work/notes/token-budget.md",
        "work/notes/authorization.md",
        "work/notes/password-policy.md",
        "work/notes/auth.md",
        "work/notes/cookie.md",
    ] {
        assert!(Receipt::file("file", p, 1, 3).unwrap().is_valid());
    }
    assert!(
        !Receipt::file("file", "work/notes/ses_d5adb6ccbffdMTYlPA8YiTmTH1.md", 1, 1)
            .unwrap()
            .is_valid()
    );

    let mut b = Batch::default();
    b.add("note", "good excerpt", Some(n.clone()));
    b.add("note", "  ", Some(n));
    b.add("note", "text", Some(bad));
    assert_eq!(
        (b.facts.len(), b.dropped_empty, b.dropped_receipt),
        (1, 1, 1)
    );
    assert_eq!(
        drop_suffix(1, 1),
        ", 2 dropped (invalid receipt, empty excerpt)"
    );
    assert_eq!(drop_suffix(1, 0), ", 1 dropped (invalid receipt)");
    assert_eq!(drop_suffix(0, 1), ", 1 dropped (empty excerpt)");
    assert_eq!(drop_suffix(0, 0), "");
    assert!(drop_suffix(u64::MAX, 1).contains("dropped"));

    let src = Src::studio();
    let res = src.task_pack(TASK, 800, false);
    let back: Pack = serde_json::from_str(&iv::pack_json(&res).unwrap()).unwrap();
    assert_eq!(back, res.pack);
}

#[test]
fn markdown_reader() {
    let f = markdown_facts(
        "n.md",
        "# Title\n\nIntro line one\nintro line two.\n\n## Section two\n\nBody under two.\n",
        "note",
        0,
        false,
    )
    .facts;
    assert_eq!(f.len(), 2);
    assert_eq!(f[0].text, "Title Intro line one intro line two.");
    assert_eq!(f[0].receipt.reference, "n.md:1-4");
    assert_eq!(f[1].text, "Section two Body under two.");
    assert_eq!(f[1].receipt.reference, "n.md:6-8");

    let t = "# Map\n\n| ID | Idea |\n| --- | --- |\n| A-1 | row one |\n\nAfter table.\n";
    let with = markdown_facts("n.md", t, "note", 0, false).facts;
    let without = markdown_facts("n.md", t, "note", 0, true).facts;
    assert_eq!(with.len(), 2);
    assert!(with[0].text.contains("A-1"));
    assert_eq!(without.len(), 1);
    assert!(!without[0].text.contains("A-1") && without[0].text.contains("After table."));

    let t = "# One\n\nBody one.\n\n## Two\n\nBody two.\n\n## Three\n\nBody three.\n";
    let f = markdown_facts("work/notes/n.md", t, "note", 2, false).facts;
    assert_eq!(f.len(), 2);
    assert_eq!(f[1].receipt.reference, "work/notes/n.md:5-7");
    assert_eq!(markdown_facts("n.md", t, "note", 0, false).facts.len(), 3);
    assert!(markdown_facts("n.md", "   \n\n", "note", 0, false)
        .facts
        .is_empty());
    assert_eq!(
        markdown_facts("n.md", "line one\r\nline two\r\n", "note", 0, false).facts[0].text,
        "line one line two"
    );
}

#[test]
fn ledger_reader() {
    let t = studio("work/ledger.md");
    let ls = lines(&t);
    let f = ledger_facts(&t, "work/ledger.md").facts;
    assert_eq!(f.len(), 8);
    assert!(f[0].text.starts_with(TASK) && f[0].text.contains("Fixture context drip task"));
    assert!(f[1].text.starts_with("T-20260115-002"));
    assert!(f[2].text.starts_with("T-20260114-099"));
    assert!(f[3].text.contains("owner decision"));
    assert!(f[5].text.starts_with("T-20260115-003"));
    assert!(f[7].text.starts_with("T-20260115-004"));
    assert!(f.iter().any(|x| x.text.contains("Should the fixture wait")));
    for x in &f {
        assert_eq!(
            (x.kind.as_str(), x.receipt.kind.as_str()),
            ("ledger", "ledger")
        );
        assert!(x.receipt.is_valid() && is_safe_output(&x.text));
        assert!(ls[x.receipt.line_start as usize - 1]
            .trim()
            .starts_with('|'));
    }
}

#[test]
fn decisions_reader() {
    let t = studio("work/decisions.md");
    let ls = lines(&t);
    let (n, b) = decision_facts(&t, "work/decisions.md");
    assert_eq!(n, 3);
    assert_eq!(b.facts.len(), 3);
    for x in &b.facts {
        assert_eq!(x.receipt.kind, "decision");
        assert!(x.receipt.is_valid() && is_safe_output(&x.text));
        assert!(ls[x.receipt.line_start as usize - 1].starts_with("## "));
    }
    assert!(b.facts[0]
        .text
        .contains("~/Projects/studio/work/tasks/T-20260115-001.md"));
    assert!(b.facts[1].text.starts_with("2026-01-14"));
    assert!(b.facts[2].text.contains("T-20260115-002"));

    let long = format!(
        "## 2026-01-15 — Long\n\n- {}T-20260115-001\n- {}tail\n- {}end\n",
        "alpha ".repeat(30),
        "beta ".repeat(30),
        "gamma ".repeat(30)
    );
    let ls = lines(&long);
    let f = decision_facts(&long, "work/decisions.md").1.facts;
    assert!(f.len() > 1);
    for x in &f {
        assert!(x.text.starts_with("2026-01-15 — Long"));
        if x.text.contains(TASK) {
            assert!(ls[x.receipt.line_end as usize - 1].contains(TASK));
        }
    }
}

#[test]
fn features_reader() {
    let t = studio("work/features/alpha.md");
    let ls = lines(&t);
    let f = feature_facts("work/features/alpha.md", &t).facts;
    assert!(f.len() > 5);
    let rows: Vec<_> = f.iter().filter(|x| x.text.starts_with("AL-")).collect();
    assert_eq!(rows.len(), 2);
    assert!(rows[0].text.starts_with("AL-001") && rows[1].text.starts_with("AL-002"));
    for r in rows {
        assert!(ls[r.receipt.line_start as usize - 1].contains(&r.text[..6]));
    }
    assert!(f.iter().any(|x| x.text.contains(TASK)));
    let f = feature_facts(
        "work/features/x.md",
        "# Features\n\n| # | Pillar |\n| --- | --- |\n| A | Core |\n\nIntro paragraph.\n",
    )
    .facts;
    assert_eq!(f.len(), 2);
    assert_eq!(f[0].text, "A | Core");
    assert!(f[1].text.contains("Intro paragraph"));
}

#[test]
fn tasks_reader() {
    let t = studio("work/tasks/T-20260115-001.md");
    let ls = lines(&t);
    let doc = parse_task("work/tasks/T-20260115-001.md", &t);
    assert_eq!(doc.id, TASK);
    assert!(doc
        .title
        .starts_with("T-20260115-001 — Fixture context drip"));
    assert_eq!(doc.fields.len(), 5);
    assert_eq!(doc.fields[0].0, "Project(s)");
    assert!(doc.fields[0].1.contains("alpha"));
    assert_eq!(doc.fields[2].0, "Owner (agent)");
    let heads: Vec<_> = doc.sections.iter().map(|s| s.heading.as_str()).collect();
    assert_eq!(heads, ["Request", "Scope", "Acceptance"]);
    for (_, _, l) in &doc.fields {
        assert!(ls[*l as usize - 1].trim().starts_with("- **"));
    }
    let f = task_facts(&doc).facts;
    assert_eq!(f.len(), 9);
    assert!(f
        .iter()
        .all(|x| x.receipt.is_valid() && !x.text.contains("/home/")));
    assert!(f.iter().any(|x| x.text.contains("~/Projects/alpha")));
    let only = task_title_candidate(&doc).facts;
    assert_eq!(only.len(), 1);
    assert_eq!(only[0].text, f[0].text);

    let doc = parse_task(
        "work/tasks/T-99999999-999.md",
        "## Only section\nbody line\n",
    );
    assert!(doc.title.is_empty() && doc.fields.is_empty());
    let f = task_facts(&doc).facts;
    assert_eq!(f[0].text, "Only section — body line");
    assert_eq!(f[0].receipt.reference, "work/tasks/T-99999999-999.md:1-2");
}

#[test]
fn repo_reader_takes_first_three_lines() {
    let f = repo_file_facts("a.rs", "\none\n\ntwo\nthree\nfour\n").facts;
    assert_eq!(f[0].text, "one two three");
    assert_eq!(f[0].receipt.reference, "a.rs:2-5");
}

#[test]
fn collects_fixture_with_receipts() {
    let src = Src::studio();
    let c = collect_local(src.path(), "/home/test");
    assert!(c.available);
    assert_eq!(c.display, "studio");
    assert_eq!(c.statuses.len(), 8);
    let ids: Vec<_> = c.tasks.iter().map(|t| t.id.as_str()).collect();
    assert_eq!(ids, ["T-20260114-099", "T-20260115-001", "T-20260115-002"]);
    for s in &c.statuses {
        assert_eq!(s.state, "ok", "{s:?}");
        assert!(is_safe_output(&s.detail));
    }
    let kinds: HashSet<_> = c.source_facts.iter().map(|f| f.kind.as_str()).collect();
    for k in [
        "ledger",
        "decision",
        "feature",
        "knowledge",
        "note",
        "doc",
        "repo",
    ] {
        assert!(kinds.contains(k), "{k}");
    }
    for f in &c.source_facts {
        assert!(f.receipt.is_valid() && is_safe_output(&f.text));
    }
    assert!(c.source_facts.iter().any(|f| f.kind == "note"
        && f.text
            .contains("~/Projects/studio/work/notes/fixture-note.md")));
}

#[test]
fn excluded_files_and_iv_dir_are_skipped() {
    let src = Src::empty();
    src.write(
        "work/notes/fixture-note.md",
        &studio("work/notes/fixture-note.md"),
    );
    src.write("scripts/demo.mjs", &studio("scripts/demo.mjs"));
    for p in [
        "work/secret-notes.md",
        "work/credentials.md",
        "work/tasks/transcript.md",
        ".env.production",
        "server.key",
        "work/.tmp/scratch.md",
        "node_modules/pkg/index.js",
        ".iv/context-pack.md",
        ".iv/context-pack.json",
        "work/.iv/x.md",
    ] {
        src.write(p, "# never\nnever ingested\n");
    }
    let c = collect_local(src.path(), "/home/test");
    assert!(c.tasks.is_empty());
    assert!(c
        .source_facts
        .iter()
        .all(|f| !f.text.contains("never ingested")));
    assert_eq!(
        c.statuses
            .iter()
            .filter(|s| s.state == "unavailable")
            .count(),
        4
    );
    assert!(!file_allowed(".iv-index.json"));
    assert!(!file_allowed(".iv/context-pack.md"));
}

#[test]
fn missing_source_and_display() {
    let src = Src::empty();
    let c = collect_local(&src.out("nope"), "/home/test");
    assert!(!c.available && c.source_facts.is_empty() && c.tasks.is_empty());
    assert_eq!(c.statuses.len(), 8);
    assert!(c
        .statuses
        .iter()
        .all(|s| s.state == "unavailable" && s.detail == "source root not found"));
    assert_eq!(
        display_source("/home/alice/Projects/x", "/home/alice"),
        "~/Projects/x"
    );
    assert_eq!(display_source("/home/alice", "/home/alice"), "~");
    assert_eq!(display_source("/srv/proj", "/home/alice"), "proj");
    assert_eq!(display_source("rel/src", "/home/alice"), "rel/src");
}

#[test]
fn sensitive_named_notes_keep_receipts() {
    let src = Src::empty();
    let names = [
        "token-budget.md",
        "authorization.md",
        "password-policy.md",
        "auth.md",
        "cookie.md",
        "plain.md",
    ];
    for n in names {
        src.write(
            &format!("work/notes/{n}"),
            &format!("# Note {n}\n\nContext drip note about {n} and its budget.\n"),
        );
    }
    let c = collect_local(src.path(), "/home/test");
    assert_eq!(status(&c, "notes").state, "ok");
    assert_eq!(status(&c, "notes").detail, "6 note files, 6 chunks");
    assert_eq!(c.source_facts.len(), 6);
    for f in &c.source_facts {
        assert_eq!(f.receipt.reference, format!("{}:1-3", f.receipt.path));
    }
}

#[test]
fn size_cap_applies_only_to_notes_docs_and_repo_files() {
    let src = Src::empty();
    let pad = "\n".repeat(SMALL_FILE_CAP as usize + 10);
    src.write(
        "work/ledger.md",
        &format!("## Active\n| T-20260115-001 | big |\n{pad}"),
    );
    src.write("work/decisions.md", &format!("## 2026-01-01\n- big\n{pad}"));
    src.write(
        "work/tasks/T-20260115-001.md",
        &format!("# T-20260115-001 big\n{pad}"),
    );
    src.write("work/features/f.md", &format!("# F\nbig\n{pad}"));
    src.write("work/knowledge/k.md", &format!("# K\nbig\n{pad}"));
    src.write("work/notes/n.md", &format!("# N\nbig\n{pad}"));
    src.write("docs/d.md", &format!("# D\nbig\n{pad}"));
    src.write("main.rs", &format!("fn main() {{}}\n{pad}"));
    let c = collect_local(src.path(), "");
    for s in ["ledger", "decisions", "tasks", "features", "knowledge"] {
        assert_eq!(status(&c, s).state, "ok", "{s}");
    }
    for s in ["notes", "docs", "repo"] {
        assert_eq!(status(&c, s).state, "partial", "{s}");
    }
}

#[test]
fn docs_are_capped_at_six_chunks_per_file() {
    let src = Src::empty();
    let body: String = (0..10).map(|i| format!("## H{i}\nbody {i}\n\n")).collect();
    src.write("docs/many.md", &body);
    src.write("work/notes/many.md", &body);
    src.write("work/knowledge/many.md", &body);
    let c = collect_local(src.path(), "");
    let count = |k: &str| c.source_facts.iter().filter(|f| f.kind == k).count();
    assert_eq!(
        (count("doc"), count("note"), count("knowledge")),
        (6, 8, 10)
    );
}

#[test]
fn git_log_parsing_and_ingestion() {
    let log = fixture("gitlog.txt");
    let cs = parse_git_log(&log);
    assert_eq!(cs.len(), 4);
    let sha = "a".repeat(40);
    assert_eq!(
        cs[0],
        (sha.clone(), "feat: fixture context drip slice".to_string())
    );
    assert_eq!(cs[1].1, "fix: fixture follow-up for T-20260115-001");
    assert_eq!(cs[3].1, "feat: related fixture beta T-20260115-002");
    assert!(parse_git_log("garbage line\n\n").is_empty());
    assert!(parse_git_log("aaaaaaa\u{1f}short").is_empty());
    assert!(parse_git_log(&format!("{sha}\n")).is_empty());
    assert_eq!(parse_git_log(&format!("{sha}\u{1f}a\u{1f}b"))[0].1, "a b");

    let src = Src::empty();
    let mut c = collect_local(src.path(), "");
    add_commits(&mut c, &log);
    assert_eq!(c.source_facts.len(), 4);
    assert_eq!(
        c.source_facts[0].text,
        "aaaaaaa feat: fixture context drip slice"
    );
    assert_eq!(c.source_facts[0].receipt.reference, format!("commit:{sha}"));
    assert_eq!(status(&c, "git").detail, "4 commits");

    let many: String = (0..130).map(|i| format!("{i:040x}\u{1f}s{i}\n")).collect();
    let mut c = collect_local(src.path(), "");
    add_commits(&mut c, &many);
    assert_eq!(c.source_facts.len(), 120);
}

#[test]
fn real_git_log_is_ingested() {
    let src = Src::empty();
    git(&src.root, &["init", "-q"]);
    src.write("README.md", "# hi\n");
    git(&src.root, &["add", "-A"]);
    git(&src.root, &["commit", "-qm", "feat: real commit"]);
    let c = collect(src.path(), "", true);
    assert_eq!(status(&c, "git").state, "ok");
    let f = c.source_facts.iter().find(|f| f.kind == "commit").unwrap();
    assert!(f.text.ends_with("feat: real commit"));
    assert!(f.receipt.is_valid());
}

#[test]
fn ranking_signals_and_order() {
    let src = Src::studio();
    let c = src.collected();
    let ctx = context(&c, TASK);
    assert!(ctx.found);
    assert_eq!(ctx.target_path, "work/tasks/T-20260115-001.md");
    for k in ["context", "drip", "receipt"] {
        assert!(ctx.keywords.iter().any(|x| x == k));
    }
    assert_eq!(ctx.ref_ids, ["T-20260115-002"]);
    assert!(!context(&c, "T-20990101-001").found);

    let ranked = rank(c.clone(), TASK);
    assert_eq!(ranked.facts, rank(c.clone(), TASK).facts);
    let f = &ranked.facts;
    assert!(f.len() > 10);
    assert_eq!(f[0].receipt.path, "work/tasks/T-20260115-001.md");
    assert!(f[0].reason.contains("target task file"));
    for (i, x) in f.iter().enumerate() {
        assert_eq!(x.id, format!("F{}", pad4(i as u64 + 1)));
        if i > 0 {
            assert!(f[i - 1].score >= x.score);
        }
        if x.score == 0 {
            assert!(matches!(
                x.omitted_reason.as_str(),
                "duplicate" | "excluded_unnecessary"
            ));
        }
    }
    for r in [
        "ledger row for task",
        "decision mentions task",
        "feature map mentions task",
        "commit mentions task",
        "cross-ref T-20260115-002",
        "keywords:",
        "recent commit",
    ] {
        assert!(f.iter().any(|x| x.reason.contains(r)), "{r}");
    }
    assert!(f.iter().any(|x| x.score == 0));
    let unknown = rank(c, "T-20990101-001");
    assert!(!unknown.ctx.found && !unknown.facts.is_empty());
    assert!(unknown
        .facts
        .iter()
        .all(|x| !x.reason.contains("target task file")));
}

#[test]
fn duplicates_and_token_estimate() {
    let src = Src::empty();
    let mut c = collect_local(src.path(), "");
    for (p, t) in [
        ("a.md", "Same context text"),
        ("b.md", "same  context text"),
    ] {
        c.source_facts
            .push(Candidate::new("note", t, Receipt::file("file", p, 1, 1).unwrap()).unwrap());
    }
    let r = rank(c, "T-20990101-001");
    assert_eq!(r.facts[0].omitted_reason, "excluded_unnecessary");
    assert_eq!(r.facts[1].omitted_reason, "duplicate");
    for (b, t) in [(0, 0), (1, 1), (4, 1), (5, 2), (16, 4)] {
        assert_eq!(estimate_tokens(b), t);
    }
}

#[test]
fn question_ranking() {
    let q = "How does the CONTEXT drip rank receipt-backed facts?";
    let ctx = question_context(q);
    assert!(!ctx.found && ctx.target_path.is_empty() && ctx.ref_ids.is_empty());
    assert_eq!(
        ctx.title,
        "how does the context drip rank receipt-backed facts?"
    );
    assert_eq!(ctx.id, "Q-85e8faee52b57876");
    assert_ne!(question_id("What is the release chain?"), ctx.id);
    assert!(!ctx.keywords.iter().any(|k| k == "how"));
    let src = Src::studio();
    let r = rank_question(src.collected(), q);
    assert!(r.facts.iter().any(|f| f.score > 0));
    for f in &r.facts {
        assert!(
            !f.reason.contains("target task file")
                && !f.reason.contains("mentions T-")
                && !f.reason.contains("cross-ref")
        );
        if f.score > 0 {
            assert!(f.reason.contains("keywords:"));
        }
    }
}

#[test]
fn every_reader_masks_multiline_secrets_before_splitting() {
    use iv::collect::{
        decision_facts, feature_facts, ledger_facts, markdown_facts, parse_task, repo_file_facts,
        task_facts,
    };
    let pem = "-----BEGIN RSA PRIVATE KEY-----\nProc-Type: 4,ENCRYPTED\nDEK-Info: AES-128-CBC,ABCD\n\nPEMBODYLEAK\n-----END RSA PRIVATE KEY-----\n";
    let yaml = "password: |\n  first\n\n  YAMLBODYLEAK\n";
    let bold = "- **Password:** |\n  first\n\n  BOLDBODYLEAK\n";
    let ctrl = "pass\u{1}word: |\n  CTRLLEAK\n";
    let secret = format!("{pem}\n{yaml}\n{bold}\n{ctrl}");
    let doc = format!("# Title\n\n## Active\n{secret}\nafter text\n");
    let batches = [
        markdown_facts("a.md", &doc, "note", 0, false),
        decision_facts(&doc, "work/decisions.md").1,
        feature_facts("f.md", &doc),
        task_facts(&parse_task("T-1.md", &doc)),
        repo_file_facts("k.yaml", &format!("x: 1\n{pem}")),
        repo_file_facts("k.yaml", yaml),
        ledger_facts(
            "## Active\n-----BEGIN PRIVATE KEY-----\n| T-1 | PEMBODYLEAK |\n-----END PRIVATE KEY-----\n| T-2 | kept |\n",
            "work/ledger.md",
        ),
    ];
    for (i, b) in batches.iter().enumerate() {
        assert!(!b.facts.is_empty(), "reader {i}");
        for f in &b.facts {
            assert!(!f.text.contains("LEAK"), "reader {i}: {}", f.text);
        }
    }
    let notes = markdown_facts("a.md", &doc, "note", 0, false);
    let after = notes.facts.iter().find(|f| f.text == "after text").unwrap();
    let line = doc.lines().position(|l| l == "after text").unwrap() as u64 + 1;
    assert_eq!(after.receipt.line_start, line);
    let ledger = &batches[6].facts;
    assert_eq!(ledger.len(), 1);
    assert_eq!(ledger[0].receipt.line_start, 5);
}
