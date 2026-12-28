mod common;
use common::*;
use iv::model::{Pack, SourceStatus};
use iv::output::{write_pack, write_pack_file, write_snapshot, Written};
use iv::pack::{build, build_question, drip, output_is_safe, pack_json, DripResult};
use iv::rank::{estimate_tokens, question_id, rank, rank_question};
use iv::sanitize::is_safe_output;
use iv::serve::drip_response;
use iv::snapshot::{
    build as snapshot, snapshot_is_safe, snapshot_json, Snapshot, MAX_SOURCE_BYTES,
};
use iv::textutil::{fnv1a64, hex16};
use std::fs;
use std::path::Path;

const HOSTILE: &[&str] = &[
    "hunter2",
    "uppertok",
    "uppersec",
    "awsval",
    "ghu_fixture123",
    "re_fixture123",
    "sk-fixture123",
    "ghp_fixture123",
    "fixtureApiKey123",
    "fixturepass",
    "fixturetok",
    "fixturesec",
    "fixtureaws",
    "fixture-owner@example.invalid",
    "+15550100777",
    "ses_fixtureSession123",
    "dottedpw1",
    "dottedsec2",
    "dottedtok3",
    "dottedaws4",
    "dottedspring5",
    "dottedjson6",
];

fn invariants(res: &DripResult) {
    let p = &res.pack;
    let st = &p.stats;
    assert_eq!(p.estimated_tokens, estimate_tokens(res.markdown.len()));
    assert_eq!(p.pack_bytes, res.markdown.len() as u64);
    assert_eq!(st.included + st.omitted, st.candidates);
    assert_eq!(st.candidates, p.facts.len() as u64);
    assert_eq!(p.omitted.len() as u64, st.omitted);
    assert_eq!(
        st.omit_budget
            + st.omit_lower_score
            + st.omit_duplicate
            + st.omit_excluded_unnecessary
            + st.omit_unknown_task,
        st.omitted
    );
    let marker = estimate_tokens(
        format!(
            "# IV context pack — {}\nbudget too small: {} tokens cannot fit the pack header\n",
            p.task, p.budget
        )
        .len(),
    );
    if p.budget >= marker {
        assert!(
            p.estimated_tokens <= p.budget,
            "{} > {}",
            p.estimated_tokens,
            p.budget
        );
    }
    if p.estimated_tokens > p.budget {
        assert!(p.budget_too_small && st.included == 0);
    }
    for f in &p.facts {
        assert!(f.receipt.is_valid());
        assert_eq!(f.included, f.omitted_reason.is_empty());
        assert_eq!(
            f.included,
            res.markdown.contains(&format!("### {} ·", f.id))
        );
    }
    let json = pack_json(res).unwrap();
    assert!(output_is_safe(res, &json));
    assert_eq!(&serde_json::from_str::<Pack>(&json).unwrap(), p);
    if let Some(ex) = &res.explain {
        assert_eq!(ex.omitted_total, st.omitted);
        assert!(ex.omitted_shown.len() <= 8);
        for e in &ex.omitted_shown {
            let f = p.facts.iter().find(|f| f.id == e.id).unwrap();
            assert!(!f.included);
            assert_eq!(
                (f.score, &f.omitted_reason, &f.receipt.reference),
                (e.score, &e.omitted_reason, &e.reference)
            );
        }
    }
}

#[test]
fn fixture_pack_is_deterministic() {
    let s = Src::studio();
    let a = s.task_pack(TASK, 900, false);
    invariants(&a);
    assert!(a.pack.task_found && a.pack.stats.included > 0 && !a.pack.budget_too_small);
    assert!(
        a.markdown.contains("## task")
            && a.markdown
                .contains("receipt: work/tasks/T-20260115-001.md:1")
    );
    assert!(a.pack.facts[0].included && a.pack.facts[0].tokens > 0);
    assert!(a.pack.stats.omit_budget <= 1);
    let b = s.task_pack(TASK, 900, false);
    assert_eq!(a.markdown, b.markdown);
    assert_eq!(a.pack, b.pack);
    let json = pack_json(&a).unwrap();
    assert!(json.starts_with("{\n  \"schema\": 1,\n  \"generator\": \"iv 0.1.0\",\n  \"toolchain\": \"rust 1.85+ (edition 2021)\","));
    assert!(!json.contains("\"explain\""));
}

#[test]
fn budgets_hold_in_every_mode() {
    let s = Src::studio();
    let c = s.collected();
    let q = "fixture context drip receipts budget";
    let t = rank(c.clone(), TASK);
    let qr = rank_question(c.clone(), q);
    for budget in [
        0, 1, 5, 12, 20, 30, 40, 60, 100, 160, 240, 400, 520, 900, 2000,
    ] {
        for explain in [false, true] {
            invariants(&build(
                TASK,
                budget,
                "studio",
                "studio",
                c.statuses.clone(),
                t.clone(),
                explain,
            ));
            invariants(&build_question(
                q,
                budget,
                "studio",
                "studio",
                c.statuses.clone(),
                qr.clone(),
                explain,
            ));
        }
    }
    let header_only = (40..260)
        .map(|b| build(TASK, b, "studio", "studio", vec![], t.clone(), false))
        .find(|r| r.markdown.contains("no fact fits"));
    let r = header_only.unwrap();
    assert!(r.pack.budget_too_small && r.pack.stats.included == 0);
}

#[test]
fn unknown_task_and_missing_source() {
    let s = Src::studio();
    let r = s.task_pack("T-20990101-001", 400, false);
    invariants(&r);
    assert!(!r.pack.task_found && r.pack.stats.included == 0);
    assert!(r.markdown.contains("(task file not found)"));
    let missing = s.out("missing");
    for (task, q) in [(TASK, ""), ("", "context drip")] {
        let r = drip(&missing, "", task, q, 300, false, true);
        invariants(&r);
        assert_eq!(r.pack.stats.candidates, 0);
        assert!(r
            .pack
            .notes
            .iter()
            .any(|n| n == "source root unavailable; no facts ingested"));
        assert!(!r.pack.notes.iter().any(|n| n.contains("no facts matched")));
    }
    let empty = Src::empty();
    let r = drip(empty.path(), "", "", "context drip", 300, false, false);
    assert!(r.pack.notes.iter().any(|n| n == "no facts ingested"));
}

#[test]
fn dropped_task_candidates_are_reported() {
    let s = Src::studio();
    let mut ranked = rank(s.collected(), TASK);
    ranked.dropped_receipt = 1;
    ranked.dropped_empty = 1;
    let r = build(
        TASK,
        500,
        "s",
        "s",
        vec![SourceStatus::new("tasks", "ok", "3 task files")],
        ranked,
        false,
    );
    assert_eq!(r.pack.source.statuses[0].state, "partial");
    assert!(r.pack.source.statuses[0]
        .detail
        .contains("2 dropped (invalid receipt, empty excerpt)"));
    assert!(r.pack.notes[0].contains("2 task candidate(s) dropped"));
}

#[test]
fn hostile_fixtures_never_survive() {
    assert!(!is_safe_output(&studio("work/notes/hostile-note.md")));
    assert!(!is_safe_output(&studio("config/notifications.json")));
    let s = Src::studio();
    let r = s.task_pack(TASK, 9000, true);
    let json = pack_json(&r).unwrap();
    let snap = snapshot_json(&snapshot(s.path(), &r.pack, false)).unwrap();
    for raw in HOSTILE {
        for text in [&r.markdown, &json, &snap] {
            assert!(!text.contains(raw), "{raw} leaked");
        }
    }
    for m in [
        "[redacted]",
        "[redacted-email]",
        "[redacted-phone]",
        "[redacted-session]",
    ] {
        assert!(r.markdown.contains(m), "{m}");
    }
    assert!(r
        .pack
        .facts
        .iter()
        .any(|f| f.receipt.path == "config/notifications.json" && f.text.contains("[redacted]")));
}

#[test]
fn question_packs() {
    let s = Src::studio();
    let q = "How does the context drip rank receipt-backed facts?";
    let r = s.question_pack(q, 2000, false);
    invariants(&r);
    assert_eq!(r.pack.task, question_id(q));
    assert!(!r.pack.task_found && r.pack.stats.included > 0);
    assert_eq!(r.pack.task_title, q.to_lowercase());
    assert!(r
        .markdown
        .contains(&format!("Question: {}\n", q.to_lowercase())));

    let none = s.question_pack("zebra xylophone quixotic jamboree waltz", 2000, true);
    invariants(&none);
    assert_eq!(none.pack.stats.included, 0);
    assert!(none
        .markdown
        .contains("Note: no facts matched the question"));
    assert_eq!(
        none.explain.unwrap().omitted_total,
        none.pack.stats.candidates
    );

    let long = "context drip ".repeat(100);
    let r = s.question_pack(&long, 2000, false);
    invariants(&r);
    let header = r
        .markdown
        .lines()
        .nth(1)
        .unwrap()
        .strip_prefix("Question: ")
        .unwrap();
    assert_eq!(header.len(), 203);
    assert!(header.ends_with("..."));
    assert_eq!(header, r.pack.task_title);
}

#[test]
fn explain_output() {
    let s = Src::studio();
    let off = s.task_pack(TASK, 1200, false);
    let on = s.task_pack(TASK, 1200, true);
    invariants(&on);
    assert!(on.markdown.contains("## explain"));
    assert!(on.pack.stats.included <= off.pack.stats.included);
    let ex = on.explain.as_ref().unwrap();
    assert!(ex.logic.contains("ranked by task signals"));
    assert_eq!(ex.omitted_shown[0].omitted_reason, "budget");
    let json = pack_json(&on).unwrap();
    assert!(json.find("\"omitted\": [").unwrap() < json.find("\"explain\": {").unwrap());
    let q = s.question_pack(
        "explain password=hunter2 and ghp_abcdef123456 for the context drip",
        1200,
        true,
    );
    invariants(&q);
    assert!(q
        .explain
        .as_ref()
        .unwrap()
        .logic
        .contains("keyword overlap with the question"));
    assert!(!q.markdown.contains("hunter2") && !pack_json(&q).unwrap().contains("ghp_"));
}

#[test]
fn gate_checks_every_field() {
    let s = Src::studio();
    let res = s.task_pack(TASK, 900, true);
    let clean = pack_json(&res).unwrap();
    assert!(output_is_safe(&res, &clean));
    const L: &str = "g\nbearer FAKEVALUE123";
    type Tamper = fn(&mut DripResult);
    let tampers: [Tamper; 24] = [
        |r| r.pack.task = L.into(),
        |r| r.pack.task_title = L.into(),
        |r| r.pack.source.name = L.into(),
        |r| r.pack.source.display = L.into(),
        |r| r.pack.notes.push(L.into()),
        |r| r.pack.source.statuses[0].source = L.into(),
        |r| r.pack.source.statuses[0].detail = L.into(),
        |r| r.pack.source.statuses[0].state = L.into(),
        |r| r.pack.facts[0].kind = L.into(),
        |r| r.pack.facts[0].id = L.into(),
        |r| r.pack.facts[0].text = L.into(),
        |r| r.pack.facts[0].reason = L.into(),
        |r| r.pack.facts[0].receipt.reference = "x.md:9".into(),
        |r| r.pack.omitted[0].reason = L.into(),
        |r| r.pack.omitted[0].id = L.into(),
        |r| r.pack.omitted[0].reference = "/home/a/b.md:1".into(),
        |r| r.explain.as_mut().unwrap().logic = L.into(),
        |r| r.explain.as_mut().unwrap().omitted_shown[0].id = L.into(),
        |r| r.explain.as_mut().unwrap().omitted_shown[0].kind = L.into(),
        |r| r.explain.as_mut().unwrap().omitted_shown[0].reason = L.into(),
        |r| r.explain.as_mut().unwrap().omitted_shown[0].omitted_reason = L.into(),
        |r| {
            r.explain.as_mut().unwrap().omitted_shown[0].reference =
                "/home/someone/notes.md:1".into()
        },
        |r| r.markdown.push_str("PASSWORD=hunter2"),
        |r| r.pack.facts[0].text = "db.password=hunter2".into(),
    ];
    let dir = s.out("bad");
    let file = s.out("bad.md");
    for (i, t) in tampers.iter().enumerate() {
        let mut bad = res.clone();
        t(&mut bad);
        assert!(!output_is_safe(&bad, &clean), "tamper {i}");
        assert_eq!(write_pack(&bad, &dir).unwrap(), Written::Refused);
        assert_eq!(
            write_pack_file(&bad, &file, true).unwrap(),
            Written::Refused
        );
        let resp: serde_json::Value =
            serde_json::from_str(&drip_response("1", &bad, None)).unwrap();
        assert_eq!(resp["result"]["isError"], true);
        assert!(resp["result"].get("structuredContent").is_none());
        assert_eq!(
            resp["result"]["content"][0]["text"],
            "iv: refusing to return pack: output failed safety check"
        );
    }
    assert!(!Path::new(&dir).exists() && !Path::new(&file).exists());
    assert!(!output_is_safe(&res, &format!("{clean} PASSWORD=hunter2")));
}

fn mirror(snap: &Snapshot, p: &Pack) {
    assert_eq!(snap.schema, 1);
    assert_eq!(snap.pack_schema, p.schema);
    assert_eq!(
        (
            &snap.generator,
            &snap.toolchain,
            &snap.task,
            &snap.task_title
        ),
        (&p.generator, &p.toolchain, &p.task, &p.task_title)
    );
    assert_eq!(
        (snap.budget, &snap.source, &snap.stats),
        (p.budget, &p.source, &p.stats)
    );
    assert_eq!(snap.facts.len(), p.facts.len());
    for (a, b) in snap.facts.iter().zip(&p.facts) {
        assert_eq!(
            (&a.id, &a.kind, &a.receipt, a.score),
            (&b.id, &b.kind, &b.receipt, b.score)
        );
        assert_eq!(
            (&a.reason, &a.excerpt, a.included, &a.omitted_reason),
            (&b.reason, &b.text, b.included, &b.omitted_reason)
        );
        assert!(a.evidence.len() <= 8);
        assert!(a.evidence.iter().all(|l| l.len() <= 243 && l.trim() == l));
    }
    assert!(snapshot_is_safe(snap, &snapshot_json(snap).unwrap()));
}

#[test]
fn snapshot_contents() {
    let s = Src::studio();
    let r = s.task_pack(TASK, 900, false);
    let snap = snapshot(s.path(), &r.pack, false);
    mirror(&snap, &r.pack);
    assert_eq!(snap.mode, "task");
    assert_eq!(snap.commits.len(), 4);
    assert!(snap
        .commits
        .iter()
        .any(|c| c.subject == "feat: fixture context drip slice"));
    for f in &snap.files {
        let t = studio(&f.path);
        assert!(f.available);
        assert_eq!(f.bytes, t.len() as u64);
        assert_eq!(f.lines, t.lines().count() as u64);
        assert_eq!(f.fnv64, hex16(fnv1a64(t.as_bytes())));
    }
    for f in &snap.facts {
        if f.receipt.kind == "commit" {
            assert!(f.evidence.is_empty());
            assert_eq!(f.evidence_note, "commit receipt (see commits)");
        } else {
            assert!(!f.evidence.is_empty());
        }
    }
    let title = snap
        .facts
        .iter()
        .find(|f| f.receipt.reference == "work/tasks/T-20260115-001.md:1")
        .unwrap();
    assert_eq!(
        title.evidence,
        ["# T-20260115-001 — Fixture context drip: build the receipt-backed context pack"]
    );
    assert_eq!(title.evidence_note, "");
    let json = snapshot_json(&snap).unwrap();
    assert_eq!(serde_json::from_str::<Snapshot>(&json).unwrap(), snap);
    assert_eq!(snapshot(s.path(), &r.pack, false), snap);

    let q = s.question_pack("context drip password=hunter2", 1200, false);
    let qs = snapshot(s.path(), &q.pack, true);
    mirror(&qs, &q.pack);
    assert_eq!(qs.mode, "question");
    assert!(qs.task_title.contains("[redacted]"));
}

#[test]
fn snapshot_truncation_and_line_counts() {
    let s = Src::empty();
    let mut body = String::from("# Long evidence note\n");
    for i in 2..=12 {
        body.push_str(&format!("longevidence line {i}\n"));
    }
    s.write("work/notes/long.md", &body);
    s.write("work/notes/nonl.md", "longevidence no newline");
    let r = drip(s.path(), "", "", "longevidence", 1200, false, false);
    let snap = snapshot(s.path(), &r.pack, true);
    mirror(&snap, &r.pack);
    let f = snap
        .facts
        .iter()
        .find(|f| f.receipt.path == "work/notes/long.md")
        .unwrap();
    assert_eq!(f.evidence.len(), 8);
    assert_eq!(f.evidence_note, "truncated to 8 of 12 cited lines");
    assert_eq!(f.evidence[7], "longevidence line 8");
    let lines = |p: &str| snap.files.iter().find(|f| f.path == p).unwrap().lines;
    assert_eq!(lines("work/notes/long.md"), 12);
    assert_eq!(lines("work/notes/nonl.md"), 1);
}

#[test]
fn snapshot_only_reads_bounded_regular_files_inside_root() {
    let s = Src::studio();
    let r = s.task_pack(TASK, 900, false);
    let gone = snapshot(&s.out("missing-root"), &r.pack, false);
    mirror(&gone, &r.pack);
    assert!(gone
        .files
        .iter()
        .all(|f| !f.available && f.bytes == 0 && f.lines == 0 && f.fnv64.is_empty()));
    assert!(gone
        .facts
        .iter()
        .filter(|f| f.receipt.kind != "commit")
        .all(|f| f.evidence.is_empty()
            && f.evidence_note == "source lines unavailable at snapshot time"));

    let big = "x".repeat(MAX_SOURCE_BYTES as usize + 1);
    s.write("docs/guide.md", &big);
    fs::write(s.root.join("scripts/demo.mjs"), [0xff, 0xfe]).unwrap();
    let snap = snapshot(s.path(), &r.pack, false);
    let g = snap
        .files
        .iter()
        .find(|f| f.path == "docs/guide.md")
        .unwrap();
    assert!(!g.available && g.bytes == big.len() as u64 && g.lines == 0);
    assert!(
        !snap
            .files
            .iter()
            .find(|f| f.path == "scripts/demo.mjs")
            .unwrap()
            .available
    );

    #[cfg(unix)]
    {
        use std::os::unix::fs::symlink;
        let outside = s.tmp.path().join("outside");
        fs::create_dir(&outside).unwrap();
        fs::write(outside.join("ledger.md"), "outside content\n".repeat(100)).unwrap();
        fs::remove_file(s.root.join("work/ledger.md")).unwrap();
        symlink(outside.join("ledger.md"), s.root.join("work/ledger.md")).unwrap();
        fs::rename(s.root.join("work/tasks"), outside.join("tasks")).unwrap();
        symlink(outside.join("tasks"), s.root.join("work/tasks")).unwrap();
        let snap = snapshot(s.path(), &r.pack, false);
        for f in &snap.files {
            if f.path == "work/ledger.md" || f.path.starts_with("work/tasks/") {
                assert!(!f.available, "{}", f.path);
            }
        }
        assert!(!snapshot_json(&snap).unwrap().contains("outside content"));
    }

    let mut escape = r.pack.clone();
    escape.facts[0].receipt.path = "../outside/ledger.md".into();
    let snap = snapshot(s.path(), &escape, false);
    assert!(!snap.files[0].available);
    assert!(!snapshot_is_safe(&snap, "{}"));
}

#[test]
fn snapshot_masks_multiline_secrets() {
    let s = Src::empty();
    s.write("work/notes/k.md", "# keys\nkeymaterial intro\n-----BEGIN PRIVATE KEY-----\nMIIEvQIBADANBgkqhkiG9w0B\n-----END PRIVATE KEY-----\npassword: |\n  blockbodyvalue\n");
    let r = drip(s.path(), "", "", "keymaterial", 1200, false, false);
    let json = snapshot_json(&snapshot(s.path(), &r.pack, true)).unwrap();
    assert!(json.contains("keymaterial intro"));
    assert!(!json.contains("MIIEvQIBADAN") && !json.contains("blockbodyvalue"));
}

#[test]
fn snapshot_gate_checks_every_field() {
    let s = Src::studio();
    let r = s.task_pack(TASK, 900, false);
    let snap = snapshot(s.path(), &r.pack, false);
    let clean = snapshot_json(&snap).unwrap();
    const L: &str = "g\nbearer FAKEVALUE123";
    type Tamper = fn(&mut Snapshot);
    let tampers: [Tamper; 20] = [
        |s| s.generator = L.into(),
        |s| s.toolchain = L.into(),
        |s| s.mode = L.into(),
        |s| s.task = L.into(),
        |s| s.task_title = L.into(),
        |s| s.source.name = L.into(),
        |s| s.source.display = L.into(),
        |s| s.source.statuses[0].detail = L.into(),
        |s| s.files[0].path = "/home/a/b".into(),
        |s| s.files[0].fnv64 = L.into(),
        |s| s.commits[0].sha = L.into(),
        |s| s.commits[0].subject = L.into(),
        |s| s.facts[0].id = L.into(),
        |s| s.facts[0].kind = L.into(),
        |s| s.facts[0].reason = L.into(),
        |s| s.facts[0].excerpt = L.into(),
        |s| s.facts[0].omitted_reason = L.into(),
        |s| s.facts[0].evidence_note = L.into(),
        |s| s.facts[0].evidence = vec![L.into()],
        |s| s.facts[0].receipt.reference = "work/x.md:2".into(),
    ];
    let dir = s.out("snap");
    for (i, t) in tampers.iter().enumerate() {
        let mut bad = snap.clone();
        t(&mut bad);
        assert!(!snapshot_is_safe(&bad, &clean), "tamper {i}");
        assert_eq!(write_snapshot(&bad, &dir).unwrap(), Written::Refused);
    }
    assert!(!Path::new(&dir).exists());
    assert!(!snapshot_is_safe(
        &snap,
        &format!("{clean} PASSWORD=hunter2")
    ));
    assert_eq!(write_snapshot(&snap, &dir).unwrap(), Written::Ok);
}

#[test]
fn snapshot_masks_secrets_hidden_by_control_bytes() {
    let s = Src::empty();
    s.write(
        "work/notes/k.md",
        "# keys\nctrlintro\npass\u{1}word: |\n  CTRLLEAK\n-----BEGIN PRI\u{2}VATE KEY-----\nPEMLEAK\n-----END PRIVATE KEY-----\n",
    );
    let r = drip(s.path(), "", "", "ctrlintro", 1200, false, false);
    let json = snapshot_json(&snapshot(s.path(), &r.pack, true)).unwrap();
    assert!(json.contains("ctrlintro"));
    assert!(!json.contains("LEAK"));
}
