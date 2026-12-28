mod common;
use common::*;
use iv::collect::{collect_local, Collected};
use iv::index::{stamp, Index, IndexEntry, CACHE_FILE};
use iv::model::{Candidate, Receipt};
use std::fs;

const ALPHA: &str = "work/notes/alpha.md";

fn seed() -> Src {
    let s = Src::empty();
    s.write(ALPHA, "# Alpha\n\nAlpha original content for cache test.\n");
    s.write("docs/guide.md", "# Guide\n\nGuide content stays stable.\n");
    s.write(
        "work/ledger.md",
        "## Active\n| T-20260115-001 | ledger original |\n",
    );
    s.write(
        "work/decisions.md",
        "## 2026-01-15 — Alpha decision\n\n- Decision: Use cache.\n",
    );
    s.write("work/features/f.md", "# F\nfeature original\n");
    s.write("work/knowledge/k.md", "# K\nknowledge original\n");
    s.write("main.rs", "fn original() {}\n");
    s
}

fn has(c: &Collected, needle: &str) -> bool {
    c.source_facts.iter().any(|f| f.text.contains(needle))
}

fn collect(s: &Src) -> Collected {
    collect_local(s.path(), "/home/test")
}

fn tamper(s: &Src, rel: &str, f: impl FnOnce(&mut IndexEntry)) {
    let mut idx = Index::try_load(&s.root).unwrap();
    f(idx.entries.get_mut(rel).unwrap());
    assert!(idx.save(&s.root));
}

#[test]
fn load_save_round_trip() {
    let s = seed();
    assert!(Index::try_load(&s.root).is_none());
    fs::write(s.root.join(CACHE_FILE), "{not json at all").unwrap();
    assert!(Index::try_load(&s.root).is_none());
    let mut idx = Index::default();
    idx.insert(IndexEntry {
        path: ALPHA.into(),
        mtime_ns: 123456789,
        size: 42,
        dropped_receipt: 1,
        dropped_empty: 2,
        meta: 7,
        limit: 8,
        facts: vec![Candidate::new(
            "note",
            "Alpha fact one",
            Receipt::file("file", ALPHA, 1, 2).unwrap(),
        )
        .unwrap()],
    });
    assert!(idx.save(&s.root));
    assert_eq!(Index::try_load(&s.root).unwrap(), idx);
    assert!(idx.hit(ALPHA, (123456789, 42)).is_some());
    assert!(idx.hit(ALPHA, (123456789, 43)).is_none());
    assert!(idx.hit("missing.md", (123456789, 42)).is_none());
    assert!(stamp(&s.root, ALPHA).unwrap().1 > 0);
    assert!(stamp(&s.root, "missing.md").is_none());
    let leftovers = fs::read_dir(&s.root)
        .unwrap()
        .filter(|e| {
            e.as_ref()
                .unwrap()
                .file_name()
                .to_string_lossy()
                .contains(".tmp-")
        })
        .count();
    assert_eq!(leftovers, 0);
}

#[test]
fn cache_hit_reuses_every_cached_reader() {
    let s = seed();
    let cold = collect(&s);
    assert!(has(&cold, "Alpha original content"));
    let mut idx = Index::try_load(&s.root).unwrap();
    assert_eq!(idx.entries.len(), 7);
    for e in idx.entries.values_mut() {
        e.facts[0].text = format!("SENTINEL {}", e.path);
    }
    assert!(idx.save(&s.root));
    let warm = collect(&s);
    assert_eq!(
        warm.source_facts
            .iter()
            .filter(|f| f.text.starts_with("SENTINEL"))
            .count(),
        7
    );
    assert!(!has(&warm, "Alpha original content"));
    assert_eq!(warm.statuses, cold.statuses);
}

#[test]
fn cache_miss_reparses_changed_file() {
    let s = seed();
    collect(&s);
    let before = Index::load(&s.root).entries[ALPHA].size;
    s.write(
        ALPHA,
        "# Alpha\n\nAlpha changed content that is longer than before.\n",
    );
    let warm = collect(&s);
    assert!(has(&warm, "Alpha changed content") && !has(&warm, "Alpha original content"));
    let after = &Index::load(&s.root).entries[ALPHA];
    assert_ne!(after.size, before);
    assert!(after.facts[0].text.contains("Alpha changed content"));
}

#[test]
fn deleted_files_are_pruned() {
    let s = seed();
    collect(&s);
    fs::remove_file(s.root.join(ALPHA)).unwrap();
    let warm = collect(&s);
    assert!(!has(&warm, "Alpha original"));
    let idx = Index::load(&s.root);
    assert!(!idx.entries.contains_key(ALPHA));
    assert!(idx.entries.contains_key("docs/guide.md"));
}

#[test]
fn missing_and_corrupt_caches_rebuild() {
    let s = seed();
    let cold = collect(&s);
    assert!(Index::try_load(&s.root).is_some());
    fs::write(s.root.join(CACHE_FILE), "<<<this is not json>>>").unwrap();
    let again = collect(&s);
    assert_eq!(again.source_facts, cold.source_facts);
    assert!(Index::try_load(&s.root)
        .unwrap()
        .entries
        .contains_key(ALPHA));
}

#[test]
fn cold_and_warm_packs_are_identical() {
    let s = Src::studio();
    let a = s.task_pack(TASK, 1200, false);
    let b = s.task_pack(TASK, 1200, false);
    assert_eq!(a.markdown, b.markdown);
    assert_eq!(iv::pack_json(&a).unwrap(), iv::pack_json(&b).unwrap());
    let idx = Index::load(&s.root);
    for (rel, e) in &idx.entries {
        let kind = e.facts.first().map(|f| f.kind.clone()).unwrap();
        assert!(e.is_valid_for(rel, &kind, e.limit), "{rel}");
    }
}

#[test]
fn planted_cache_entries_are_rejected() {
    let s = seed();
    let cold = collect(&s);
    type Tamper = fn(&mut IndexEntry);
    let tampers: [Tamper; 8] = [
        |e| e.facts[0].text = "PASSWORD=hunter2".into(),
        |e| e.facts[0].text = "see /home/alice/x".into(),
        |e| e.facts[0].kind = "commit".into(),
        |e| e.facts[0].receipt = Receipt::file("file", "other.md", 1, 1).unwrap(),
        |e| e.facts[0].receipt.reference = "nope".into(),
        |e| e.dropped_receipt = u64::MAX,
        |e| {
            e.dropped_receipt = u64::MAX;
            e.dropped_empty = u64::MAX;
        },
        |e| e.facts[0].text = "line\nbreak".into(),
    ];
    for t in tampers {
        for rel in [
            ALPHA,
            "docs/guide.md",
            "main.rs",
            "work/ledger.md",
            "work/decisions.md",
            "work/features/f.md",
            "work/knowledge/k.md",
        ] {
            tamper(&s, rel, t);
        }
        let c = collect(&s);
        assert_eq!(c.source_facts, cold.source_facts);
        assert_eq!(c.statuses, cold.statuses);
    }
}

#[cfg(unix)]
#[test]
fn symlinked_cache_is_not_followed() {
    let s = seed();
    let target = s.out("victim.txt");
    fs::write(&target, "keep me").unwrap();
    std::os::unix::fs::symlink(&target, s.root.join(CACHE_FILE)).unwrap();
    let c = collect(&s);
    assert!(has(&c, "Alpha original content"));
    assert_eq!(fs::read_to_string(&target).unwrap(), "keep me");
    assert!(fs::symlink_metadata(s.root.join(CACHE_FILE))
        .unwrap()
        .file_type()
        .is_symlink());
}

#[test]
fn cache_stays_out_of_git_status() {
    let s = seed();
    git(&s.root, &["init", "-q"]);
    git(&s.root, &["add", "-A"]);
    git(&s.root, &["commit", "-qm", "init"]);
    collect(&s);
    assert!(s.root.join(CACHE_FILE).exists());
    assert_eq!(git(&s.root, &["status", "--porcelain"]), "");
    assert!(!s.root.join(".gitignore").exists());
    git(&s.root, &["add", "-A"]);
    assert!(!git(&s.root, &["ls-files"]).contains(CACHE_FILE));

    // A linked worktree shares the exclusion.
    let wt = s.out("wt");
    git(&s.root, &["worktree", "add", "-q", &wt]);
    collect_local(&wt, "");
    let wt = std::path::Path::new(&wt);
    assert!(wt.join(CACHE_FILE).exists());
    assert_eq!(git(wt, &["status", "--porcelain"]), "");
}

#[test]
fn cache_is_skipped_when_it_cannot_be_ignored() {
    let s = seed();
    s.write(".gitignore", "!.iv-index.json\n");
    git(&s.root, &["init", "-q"]);
    collect(&s);
    assert!(!s.root.join(CACHE_FILE).exists());
}
