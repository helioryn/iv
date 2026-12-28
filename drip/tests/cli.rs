mod common;
use common::*;
use iv::output::parse_budget;
use iv::rank::question_id;
use iv::sanitize::is_safe_output;
use std::fs;
use std::path::Path;

fn drip_files(s: &Src, flag: &str, sel: &str, budget: &str) -> (String, String) {
    let out = s.out("pack");
    let o = iv(&[
        "drip",
        "--source",
        s.path(),
        flag,
        sel,
        "--budget",
        budget,
        "--out",
        &out,
    ]);
    assert_eq!(code(&o), 0, "{}", stderr(&o));
    let md = fs::read_to_string(format!("{out}/context-pack.md")).unwrap();
    let js = fs::read_to_string(format!("{out}/context-pack.json")).unwrap();
    assert!(is_safe_output(&md) && is_safe_output(&js));
    (md, js)
}

#[test]
fn usage_errors_and_budget_parsing() {
    assert_eq!(parse_budget("0"), Some(0));
    assert_eq!(parse_budget("999999999999999"), Some(999_999_999_999_999));
    for bad in ["", "-1", "+1", "4.5", "1e3", "1000000000000000"] {
        assert_eq!(parse_budget(bad), None, "{bad}");
    }
    let s = Src::studio();
    let out = s.out("o");
    for args in [
        vec!["drip", "--budget", "10"],
        vec!["drip", "--task", TASK, "--question", "q", "--budget", "10"],
        vec!["drip", "--task", TASK],
        vec!["drip", "--task", TASK, "--budget", "abc"],
        vec!["drip", "--task", TASK, "--budget", "1000000000000000"],
        vec!["pack", "--task", TASK, "--budget", "10"],
        vec!["pack", "--budget", "10", "--out", &out],
        vec!["pack", "--task", TASK, "--out", &out],
    ] {
        let o = iv(&args);
        assert_eq!(code(&o), 2, "{args:?}");
        assert!(stderr(&o).starts_with("iv: "));
    }
    assert!(!Path::new(&out).exists());
}

#[test]
fn drip_summary_and_snapshot() {
    let s = Src::studio();
    let out = s.out("o");
    let o = iv(&[
        "drip",
        "--source",
        s.path(),
        "--task",
        TASK,
        "--budget",
        "900",
        "--out",
        &out,
        "--snapshot",
        "--explain",
    ]);
    assert_eq!(code(&o), 0, "{}", stderr(&o));
    let text = stdout(&o);
    assert!(text.starts_with(&format!(
        "iv: wrote {out}/context-pack.md and {out}/context-pack.json\n"
    )));
    assert!(text.contains(&format!("  task: {TASK} (found)\n")));
    assert!(text.contains("  facts: ") && text.contains("  budget: 900 tokens; estimated "));
    assert!(
        text.contains("  sources: ")
            && text.contains(&format!("  snapshot: {out}/snapshot.json ("))
    );
    assert!(Path::new(&format!("{out}/snapshot.json")).exists());

    let o = iv(&[
        "drip",
        "--source",
        s.path(),
        "--question",
        "-context drip",
        "--budget",
        "1",
        "--out",
        &out,
    ]);
    assert_eq!(code(&o), 0, "{}", stderr(&o));
    let text = stdout(&o);
    assert!(text.contains(&format!(
        "  question: {} (question mode)\n",
        question_id("-context drip")
    )));
    assert!(text.ends_with("  note: budget too small — minimal pack emitted\n"));
}

#[test]
fn e2e_questions() {
    let s = Src::studio();
    let q = "How does the context drip rank receipt-backed facts?";
    let (md, js) = drip_files(&s, "--question", q, "4000");
    assert!(md.contains(&format!("# IV context pack — {}", question_id(q))));
    assert!(md.contains("Question: how does the context drip rank receipt-backed facts?"));
    assert!(js.contains("\"task_found\": false"));

    let jwt = "eyJhbGciOiJIUzI1NiIsInR5cCI6IkpXVCJ9.eyJzdWIiOiIxMjM0NTY3ODkwIiwibmFtZSI6IkpvaG4gRG9lIiwiaWF0IjoxNTE2MjM5MDIyfQ.SflKxwRJSMeKKF2QT4fwpMeJf36POk6yJV_adQssw5c";
    let cases: [(String, &[&str], &str); 5] = [
        (
            "context drip PASSWORD=hunter2 /Users/btaylor/secret".into(),
            &["hunter2", "btaylor"],
            "[redacted]",
        ),
        (
            r"where is C:\Users\btaylor\secrets\api-key.txt used in the drip".into(),
            &["btaylor", "Users"],
            r"~/secrets\api-key.txt",
        ),
        (
            "context drip \u{1b}[31mALERT\u{1b}[0m ranking".into(),
            &["\u{1b}", "\\u001b"],
            "[31malert[0m",
        ),
        (
            format!("context drip ranking {jwt}"),
            &["eyjhbgci", "eyJhbGci", "SflKxwRJSMeKKF2QT4fwpMeJf36POk6yJV"],
            "[redacted]",
        ),
        (
            r"where is \\server\Users\btaylor\share in the drip".into(),
            &["btaylor", "server"],
            "~/share",
        ),
    ];
    for (q, leaks, kept) in cases {
        let (md, js) = drip_files(&s, "--question", &q, "4000");
        for l in leaks {
            assert!(!md.contains(l) && !js.contains(l), "{l} leaked");
        }
        assert!(md.contains(kept), "{kept} missing");
    }
}

#[test]
fn e2e_token_paths() {
    let s = Src::fixture("e2e/token-paths");
    let (md, js) = drip_files(&s, "--task", "T-20260901-001", "6000");
    assert!(!md.contains("[redacted]") && !js.contains("[redacted]"));
    assert!(md.contains("Keep the token budget under control"));
    assert!(md.contains("receipt: work/notes/token-budget.md:1-3"));
    for p in [
        "work/notes/token-budget.md",
        "work/notes/authorization.md",
        "work/notes/password-policy.md",
        "work/notes/responses_notes.md",
        "docs/token-budget.md",
        "work/knowledge/token-notes.md",
        "config/token.json",
    ] {
        assert!(js.contains(&format!("\"reference\": \"{p}:1-3\"")), "{p}");
    }
    for p in [
        "work/features/token.md",
        "work/tasks/T-20260901-002-token.md",
    ] {
        assert!(js.contains(&format!("\"path\": \"{p}\"")), "{p}");
    }
}

#[test]
fn e2e_counter_keys() {
    let s = Src::fixture("e2e/token-counters");
    let (md, js) = drip_files(&s, "--task", "T-20260901-003", "4000");
    assert!(!md.contains("[redacted]") && !js.contains("[redacted]"));
    for (k, v) in [
        ("token_count", 7),
        ("token_budget", 4000),
        ("secret_count", 2),
        ("token_limit", 5),
        ("token_usage", 5),
    ] {
        assert!(md.contains(k));
        assert!(js.contains(&format!("\\\"{k}\\\": {v}")), "{k}");
    }
}

#[test]
fn e2e_dotted_keys() {
    let s = Src::fixture("e2e/dotted-keys");
    let (md, js) = drip_files(&s, "--task", "T-20260901-005", "4000");
    assert!(md.contains("[redacted]"));
    for l in [
        "dottedpw1",
        "dottedsec2",
        "dottedtok3",
        "dottedtok4",
        "dottedaws5",
        "dottedspring6",
        "dottedapi7",
        "dottedjson8",
        "dottedjson9",
    ] {
        assert!(!md.contains(l) && !js.contains(l), "{l} leaked");
    }
}

#[cfg(unix)]
#[test]
fn cli_gate_refuses_unsafe_source_name() {
    let s = Src::studio();
    let bad = s.tmp.path().join("g\nbearer FAKEVALUE123");
    fs::rename(&s.root, &bad).unwrap();
    let bad = bad.to_str().unwrap();
    let out = s.out("o");
    for (extra, msg) in [
        (
            vec!["drip"],
            "iv: refusing to write pack: output failed safety check",
        ),
        (
            vec!["drip", "--snapshot"],
            "iv: refusing to write pack: snapshot failed safety check",
        ),
        (
            vec!["pack"],
            "iv: refusing to write recipe: output failed safety check",
        ),
    ] {
        let mut args = extra;
        args.extend([
            "--source", bad, "--task", TASK, "--budget", "900", "--out", &out,
        ]);
        let o = iv(&args);
        assert_eq!(code(&o), 1);
        assert_eq!(stderr(&o).trim(), msg);
        assert!(!Path::new(&out).exists());
    }
}

#[test]
fn pack_recipe_overwrite_force_and_identity() {
    let s = Src::studio();
    let (md, _) = drip_files(&s, "--task", TASK, "4000");
    let file = s.out("nested/AGENTS.md");
    let args = [
        "pack",
        "--source",
        s.path(),
        "--task",
        TASK,
        "--budget",
        "4000",
        "--out",
        &file,
    ];
    let o = iv(&args);
    assert_eq!(code(&o), 0, "{}", stderr(&o));
    assert!(stdout(&o).starts_with(&format!("iv: wrote {file} (session-start recipe)\n")));
    assert_eq!(fs::read_to_string(&file).unwrap(), md);

    fs::write(&file, "keep me").unwrap();
    let o = iv(&args);
    assert_eq!(code(&o), 1);
    assert!(stderr(&o).contains("already exists (pass --force to overwrite)"));
    assert_eq!(fs::read_to_string(&file).unwrap(), "keep me");

    let mut forced = args.to_vec();
    forced.push("--force");
    assert_eq!(code(&iv(&forced)), 0);
    assert_eq!(fs::read_to_string(&file).unwrap(), md);

    let q = "context drip PASSWORD=hunter2";
    let (qmd, _) = drip_files(&s, "--question", q, "2000");
    let o = iv(&[
        "pack",
        "--source",
        s.path(),
        "--question",
        q,
        "--budget",
        "2000",
        "--out",
        &file,
        "--force",
    ]);
    assert_eq!(code(&o), 0);
    assert_eq!(fs::read_to_string(&file).unwrap(), qmd);
    assert!(!qmd.contains("hunter2"));
}

#[test]
fn committed_recipe_examples_regenerate() {
    let s = Src::studio();
    let q = "How does the context drip rank receipt-backed facts?";
    for (flag, sel, example) in [
        ("--task", TASK, "opencode/AGENTS.md"),
        ("--task", TASK, "codex/AGENTS.md"),
        ("--question", q, "claude-code/CLAUDE.md"),
    ] {
        let file = s.out("recipe.md");
        let o = iv(&[
            "pack",
            "--source",
            s.path(),
            flag,
            sel,
            "--budget",
            "4000",
            "--out",
            &file,
            "--force",
        ]);
        assert_eq!(code(&o), 0, "{}", stderr(&o));
        let want = fs::read_to_string(repo().join("examples/recipes").join(example)).unwrap();
        assert_eq!(fs::read_to_string(&file).unwrap(), want, "{example}");
    }
}
