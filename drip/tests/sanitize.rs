use iv::sanitize::{is_safe_output, is_safe_reference, is_safe_relative, scrub};

const CASES: &[(&str, &str)] = &[
    (
        "read /home/alice/Projects/studio/work/ledger.md now",
        "read ~/Projects/studio/work/ledger.md now",
    ),
    ("/Users/bob/x and /home/carol/y", "~/x and ~/y"),
    ("/home/onlyuser", "~/onlyuser"),
    ("no paths here", "no paths here"),
    (
        "session ses_d58e1a1f3ffeG9VSjpz69xIjGL launched",
        "session [redacted-session] launched",
    ),
    ("key ghp_ABCdef123 here", "key [redacted] here"),
    ("Authorization: Bearer abc.def", "[redacted]"),
    ("token=abc123 next", "[redacted] next"),
    ("password=hunter2", "[redacted]"),
    ("api_key=zzz", "[redacted]"),
    ("AKIA123456", "[redacted]"),
    ("-----BEGIN PRIVATE KEY-----", "-----[redacted]"),
    ("PASSWORD=hunter2 next", "[redacted] next"),
    ("TOKEN=uppertok", "[redacted]"),
    ("SECRET=uppersec", "[redacted]"),
    ("AWS_SECRET_ACCESS_KEY=awsval next", "[redacted] next"),
    ("key ghu_zzz here", "key [redacted] here"),
    ("sk-1234567890abcdef", "[redacted]"),
    ("re_ResendKey123", "[redacted]"),
    ("\"api_key\": \"abc def\", ok", "[redacted], ok"),
    ("api_key: abc123 next", "[redacted] next"),
    (
        "{\"token\": \"xyz\", \"name\": \"ok\"}",
        "{[redacted], \"name\": \"ok\"}",
    ),
    ("{\"api_key\": \"secret-value\"}", "{[redacted]}"),
    ("password = hunter2", "[redacted]"),
    (
        "risk-free task-pack score_value",
        "risk-free task-pack score_value",
    ),
    (
        "\"tokens\": 84, \"estimated_tokens\": 100",
        "\"tokens\": 84, \"estimated_tokens\": 100",
    ),
    (
        "contact llo@example.com now",
        "contact [redacted-email] now",
    ),
    ("mail hello@helioryn.com.", "mail [redacted-email]."),
    ("phone +19074447150.", "phone [redacted-phone]."),
    ("call (907) 444-7150 today", "call [redacted-phone] today"),
    ("digits 907-444-7150 end", "digits [redacted-phone] end"),
    (
        "release helioryn/emmaus@v1.2.0 and backstage@2ba723c",
        "release helioryn/emmaus@v1.2.0 and backstage@2ba723c",
    ),
    (
        "2026-12-24 and T-20261224-177 and 192.168.1.1 and v1.2.3",
        "2026-12-24 and T-20261224-177 and 192.168.1.1 and v1.2.3",
    ),
    (
        "where is C:\\Users\\btaylor\\secrets\\api-key.txt used in the drip",
        "where is ~/secrets\\api-key.txt used in the drip",
    ),
    ("D:\\Users\\alice\\docs\\x.md", "~/docs\\x.md"),
    ("C:/Users/bob/work/y", "~/work/y"),
    ("c:\\users\\carol\\z", "~/z"),
    ("C:\\Users\\dave", "~/dave"),
    ("C:\\\\Users\\\\btaylor\\\\x", "~/x"),
    (
        "ratios 1:2 and C:Users\\x stay",
        "ratios 1:2 and C:Users\\x stay",
    ),
    (
        "where is \\\\server\\Users\\btaylor\\share in the drip",
        "where is ~/share in the drip",
    ),
    ("//nas/Users/alice/docs/x", "~/docs/x"),
    ("\\\\nas/Users\\bob\\y", "~/y"),
    ("\\\\server\\Users\\dave", "~/dave"),
    ("\\\\srv\\users\\Erin\\f.md", "~/f.md"),
    ("note \\\\srv\\Users\\eve\\f.md end", "note ~/f.md end"),
    ("\\\\\\\\server\\\\Users\\\\btaylor\\\\share", "~/share"),
    ("\\\\server\\public\\docs", "\\\\server\\public\\docs"),
    (
        "see https://example.com/guide now",
        "see https://example.com/guide now",
    ),
    ("//cdn.example.com/lib.js", "//cdn.example.com/lib.js"),
    ("eyJ is not a token", "eyJ is not a token"),
    ("eyJhbGciOiJIUzI1NiJ9", "eyJhbGciOiJIUzI1NiJ9"),
    (
        "eyJhbGciOiJIUzI1NiJ9.eyJzdWIiOiIxIn0",
        "eyJhbGciOiJIUzI1NiJ9.eyJzdWIiOiIxIn0",
    ),
    (
        "drip \u{1b}[31mALERT\u{1b}[0m done",
        "drip [31mALERT[0m done",
    ),
    ("a\u{07}b\u{00}c\u{7f}d", "abcd"),
    ("a\u{b}b\u{c}c", "abc"),
    ("keep\ttabs\nand\r\nnewlines", "keep\ttabs\nand\r\nnewlines"),
    ("café — naïve ☃", "café — naïve ☃"),
    ("Authorization: Basic dXNlcjpwYXNz", "[redacted]"),
    (
        "Authorization: Digest username=\"x\", response=\"deadbeef\"",
        "[redacted]",
    ),
    (
        "Cookie: session=abc123; sid=def456\nnext line",
        "[redacted]\nnext line",
    ),
    ("set-cookie: sid=ghi789\nok", "[redacted]\nok"),
    ("proxy-authorization: Basic abc", "[redacted]"),
    ("x-api-key: abcdef123456", "[redacted]"),
    (
        "this is a secret: not really?",
        "this is a secret: not really?",
    ),
    ("token_count: 7", "token_count: 7"),
    ("auth: ok", "auth: ok"),
    ("auth: none", "auth: none"),
    ("re_export the module", "re_export the module"),
    ("re_short", "re_short"),
    ("re_ResendKey123", "[redacted]"),
    ("re_abcdefghijklmnop", "[redacted]"),
    ("responses_notes.md", "responses_notes.md"),
    (
        "work/notes/responses_notes.md:1-3",
        "work/notes/responses_notes.md:1-3",
    ),
    ("ses_abc", "ses_abc"),
    (
        "session ses_d5adb6ccbffdMTYlPA8YiTmTH1 ended",
        "session [redacted-session] ended",
    ),
    (
        "receipt: work/notes/token-budget.md:1-3",
        "receipt: work/notes/token-budget.md:1-3",
    ),
    (r#"{"token_count": 7}"#, r#"{"token_count": 7}"#),
    (r#"{"token_budget": 4000}"#, r#"{"token_budget": 4000}"#),
    (r#"{"secret_count": 2}"#, r#"{"secret_count": 2}"#),
    (r#"{"token_limit": 5}"#, r#"{"token_limit": 5}"#),
    (r#"{"token_usage": 5}"#, r#"{"token_usage": 5}"#),
    ("db.password=hunter2", "[redacted]"),
    ("app.secret: mysecret", "[redacted]"),
    ("jwt.token=abc123", "[redacted]"),
    ("x.password=hunter2", "[redacted]"),
    ("aws.secret.access_key = zzz", "[redacted]"),
    ("spring.datasource.password=supersecret", "[redacted]"),
    ("foo.bar.api_key=leakme", "[redacted]"),
    (r#"{"db.password": "dottedpw"}"#, "{[redacted]}"),
    (r#"{"aws.secret": "dottedsecret"}"#, "{[redacted]}"),
    ("pkg@1.0.200", "pkg@1.0.200"),
    ("C:\\Users\\name and more text", "~/name and more text"),
    ("x-api-key: abc def ghi\nnext", "[redacted]\nnext"),
    ("www-authenticate: Basic realm=x", "[redacted]"),
    ("x-auth-token: abc def", "[redacted]"),
    (
        "password:\n  continued\n\n  more\nnext: ok",
        "[redacted]\nnext: ok",
    ),
    (
        "-----BEGIN OPENSSH PRIVATE KEY-----\nAAAA\n-----END OPENSSH PRIVATE KEY----- tail",
        "-----[redacted]tail",
    ),
    ("-----BEGIN EC PRIVATE KEY-----\nAAAA", "-----[redacted]"),
    (
        "-----BEGIN ENCRYPTED PRIVATE KEY-----\nAAAA\n-----END ENCRYPTED PRIVATE KEY-----\nz",
        "-----[redacted]\nz",
    ),
    ("call (907)444-7150", "call [redacted-phone]"),
    ("call 907.444.7150", "call [redacted-phone]"),
    ("call +1 (907) 444-7150", "call [redacted-phone]"),
    (
        "gho_a ghs_b ghr_c github_pat_d xoxb-e",
        "[redacted] [redacted] [redacted] [redacted] [redacted]",
    ),
    ("bearer abcdef", "[redacted]"),
    ("passwd=x1", "[redacted]"),
    ("apikey: x1", "[redacted]"),
    ("access_key: x1", "[redacted]"),
    ("private_key: x1", "[redacted]"),
    ("credential: x1", "[redacted]"),
    ("auth: x1", "[redacted]"),
    ("password=\"a\\\"b\" rest", "[redacted] rest"),
    ("password='open\nrest", "[redacted]\nrest"),
    ("token-count: 3", "token-count: 3"),
    ("password: n/a", "password: n/a"),
];

#[test]
fn scrub_cases() {
    for (raw, want) in CASES {
        let got = scrub(raw);
        assert_eq!(&got, want, "scrubbing {raw:?}");
        assert!(is_safe_output(&got), "unsafe result {got:?}");
        if raw != want
            && !raw
                .chars()
                .any(|c| (c as u32) < 32 && !matches!(c, '\t' | '\n' | '\r') || c == '\u{7f}')
        {
            assert!(!is_safe_output(raw), "gate accepted {raw:?}");
        }
    }
}

#[test]
fn gate_cases() {
    for s in [
        "work/ledger.md:50 is clean",
        "2026-12-24 T-20261224-177 repo@v1.2.0",
        "ratios 1:2 and C:Users\\x stay",
        "\\\\server\\public\\docs",
        "https://example.com/guide",
        "eyJhbGciOiJIUzI1NiJ9",
        "this is a secret: not really?",
        "token_count: 7",
        "auth: ok",
        "re_export",
        "responses_notes.md",
        "ses_abc",
        "receipt: work/notes/token-budget.md:1-3",
        "receipt: work/notes/authorization.md:1-3",
        "receipt: work/notes/password-policy.md:1-3",
        "receipt: docs/token-budget.md:1-3",
        "receipt: work/knowledge/token-notes.md:1-3",
        "receipt: config/token.json:1-3",
        r#"{\"token_count\": 7}"#,
        r#"{\"token_budget\": 4000}"#,
        r#"{\"secret_count\": 2}"#,
        r#"{\"token_limit\": 5}"#,
        r#"{\"token_usage\": 5}"#,
        r#"{\"max_tokens\": 4000}"#,
        "receipt: config/token.json:1",
        "receipt: docs/guide.md:1-3",
        "receipt: token-budget.md:1-3",
    ] {
        assert!(is_safe_output(s), "{s:?}");
    }
    for s in [
        "/home/alice/x",
        "/Users/alice/x",
        "ses_abc123",
        "ghp_123",
        "token=zzz",
        "llo@helioryn.com",
        "hello@helioryn.com",
        "+19074447150",
        "(907) 444-7150",
        "C:\\Users\\btaylor\\secrets\\api-key.txt",
        "D:/Users/alice/x",
        "C:\\\\Users\\\\btaylor\\\\x",
        "\\\\server\\Users\\btaylor\\share",
        "//nas/Users/alice/docs/x",
        "\\\\\\\\server\\\\Users\\\\btaylor\\\\share",
        "re_ResendKey123",
        "re_abcdefghijklmnop",
        "ses_d5adb6ccbffdMTYlPA8YiTmTH1",
        r#"{\"api_key\": \"secret123\"}"#,
    ] {
        assert!(!is_safe_output(s), "{s:?}");
        assert!(is_safe_output(&scrub(s)), "{s:?}");
    }
}
#[test]
fn yaml_pem_and_jwt_blocks() {
    let pem = "-----BEGIN PRIVATE KEY-----\nMIIEvQIBADANBgkqhkiG9w0BAQEFAASCBKcwggSj\nMIIEvQIBADANBgkqhkiG9w0BAQEFAASCBKcwggSj\n-----END PRIVATE KEY-----\nafter";
    let rsa = "-----BEGIN RSA PRIVATE KEY-----\nMIIEvQIBADAN\n-----END RSA PRIVATE KEY-----";
    for (raw, want) in [
        (
            "PASSWORD: |\n  blockline1secret\n  blockline2secret\nnext: ok",
            "[redacted]\nnext: ok",
        ),
        (
            "PASSWORD: >\n  foldedsecret\nnext: ok",
            "[redacted]\nnext: ok",
        ),
        (pem, "-----[redacted]\nafter"),
        (rsa, "-----[redacted]"),
    ] {
        assert_eq!(scrub(raw), want);
        assert!(!is_safe_output(raw));
        assert!(is_safe_output(want));
    }
    let jwt = "eyJhbGciOiJIUzI1NiIsInR5cCI6IkpXVCJ9.eyJzdWIiOiIxMjM0NTY3ODkwIiwibmFtZSI6IkpvaG4gRG9lIiwiaWF0IjoxNTE2MjM5MDIyfQ.SflKxwRJSMeKKF2QT4fwpMeJf36POk6yJV_adQssw5c";
    for (pre, post) in [
        ("auth ", " here"),
        ("\"", "\""),
        ("(", ")"),
        ("value=", ";"),
        ("", ""),
        ("x/", ""),
    ] {
        let raw = format!("{pre}{jwt}{post}");
        assert!(!is_safe_output(&raw), "{raw}");
        assert_eq!(scrub(&raw), format!("{pre}[redacted]{post}"));
    }
    assert_eq!(scrub(&format!("x{jwt}")), format!("x{jwt}"));
}

#[test]
fn relative_and_reference_rules() {
    assert!(is_safe_relative("work/tasks/T-1.md"));
    assert!(is_safe_relative("docs/FORMAT.md"));
    for bad in [
        "",
        "/home/llo/x.md",
        "~/x.md",
        "work/../secret.md",
        "C:\\Users\\x",
        "https://x/y",
        "C:x",
    ] {
        assert!(!is_safe_relative(bad), "{bad}");
    }
    for ok in [
        "work/notes/token-budget.md:1-3",
        "work/notes/authorization.md:1",
        "work/notes/password-policy.md:2",
        "work/notes/responses_notes.md:1-3",
        "config/token.json:1",
    ] {
        assert!(is_safe_reference(ok), "{ok}");
    }
    for bad in [
        "/home/a/b",
        "ses_d5adb6ccbffdMTYlPA8YiTmTH1.md:1",
        "a\nb",
        "a\tb",
        "me@example.com.md",
        "ghp_abc.md",
    ] {
        assert!(!is_safe_reference(bad), "{bad:?}");
    }
}

#[test]
fn scrub_is_idempotent_and_safe_over_hostile_mixes() {
    let alphabet = [
        "/home/u/",
        "/Users/v/",
        "ses_",
        "ghp_",
        "ghu_",
        "token=",
        "Bearer ",
        "AKIA",
        "sk-ant-",
        "re_",
        "PASSWORD=",
        "\"api_key\": \"",
        "llo@example.com",
        "+19074447150",
        "907-444-7150",
        "abc",
        "/",
        " ",
        "\n",
        "[redacted]",
        "work/",
        ".md:4",
        "tokens: 10",
        "C:\\Users\\u\\",
        "eyJ",
        "\u{1b}",
        "\\\\server\\Users\\u\\",
        "//h/Users/u/",
    ];
    for seed in 0..500u64 {
        let state = seed + 7;
        let mut buf = String::new();
        for i in 0..24 {
            let n = (state * 1103515245 + 12345 + i) % 1_000_003;
            buf.push_str(alphabet[(n % alphabet.len() as u64) as usize]);
        }
        let once = scrub(&buf);
        assert_eq!(once, scrub(&once), "{buf:?}");
        assert!(is_safe_output(&once), "{buf:?}");
    }
    assert!(is_safe_output(&scrub("password=\"\\é")));
}

#[test]
fn multiline_mask_ignores_control_bytes() {
    use iv::sanitize::mask_multiline_secrets;
    for raw in [
        "pass\u{0}word: |\n  LEAKED\n",
        "-----BEGIN PRI\u{7f}VATE KEY-----\nLEAKED\n-----END PRIVATE KEY-----\n",
        "x\u{1}BEGIN PRIVATE KEY\nLEAKED\nEND PRIVATE KEY\n",
    ] {
        let out = mask_multiline_secrets(raw);
        assert!(!out.contains("LEAKED"), "{out:?}");
        assert_eq!(out.lines().count(), raw.lines().count());
    }
}

#[test]
fn nested_home_components_pass_the_gate() {
    for raw in [
        "/home/alice/home/x",
        "/home/alice/Users/bob/home/y",
        "/Users/a/home/b",
        r"C:\Users\alice/home/x",
        r"\\srv\Users\alice/Users/b/c",
    ] {
        let out = scrub(raw);
        assert!(is_safe_output(&out), "{raw} -> {out}");
        assert_eq!(scrub(&out), out);
    }
    assert_eq!(scrub("/home/alice/home/x/y"), "~/y");
}

#[test]
fn literal_tilde_home_keeps_one_tilde() {
    assert_eq!(scrub("~/home/x/y"), "~/y");
    assert_eq!(scrub("~/Users/x/home/z/y"), "~/y");
    assert_eq!(scrub(r"C:\Users\alice/home/x/y"), "~/y");
    for raw in ["~/home/x", "~~/home/x/y", "a ~/home/"] {
        let out = scrub(raw);
        assert!(is_safe_output(&out), "{raw} -> {out}");
        assert_eq!(scrub(&out), out);
    }
}

#[test]
fn nested_blocks_are_masked_in_linear_time() {
    let mut raw = String::from("password:\n");
    for i in 1..1500 {
        raw.push_str(&" ".repeat(i));
        raw.push_str("token: |\n");
    }
    raw.push_str(&" ".repeat(1500));
    raw.push_str("hunter2\nnext: fine\n");
    let out = iv::sanitize::mask_multiline_secrets(&raw);
    assert!(!out.contains("hunter2"));
    assert!(out.ends_with("next: fine\n"));
    assert_eq!(out.lines().count(), raw.lines().count());
}

#[test]
fn later_key_on_the_same_line_extends_the_block() {
    let raw = "xx token: | **password:** |\n a\n hunter2value\nnext: fine\n";
    let out = iv::sanitize::mask_multiline_secrets(raw);
    assert!(!out.contains("hunter2value"), "{out}");
    assert!(out.ends_with("next: fine\n"));

    let mut long = "token: | ".repeat(20000);
    long.push_str("\n  body\nnext: fine\n");
    let out = iv::sanitize::mask_multiline_secrets(&long);
    assert!(!out.contains("body"));
}

#[test]
fn unterminated_pem_masks_the_rest_of_the_file() {
    let cases = [
        "-----BEGIN RSA PRIVATE KEY-----\n> MIIEowIBAAKCAQEA\nThis is ordinary prose.\n",
        "-----BEGIN RSA PRIVATE KEY-----\n# MIIEowIBAAKCAQEA\nThis is ordinary prose.\n",
        "-----BEGIN RSA PRIVATE KEY-----\n// MIIEowIBAAKCAQEA\nThis is ordinary prose.\n",
        "-----BEGIN RSA PRIVATE KEY-----\n...\nMIIEowIBAAKCAQEA\nThis is ordinary prose.\n",
        "-----BEGIN RSA PRIVATE KEY-----\nMIIE owIB AAKA CQEA\nThis is ordinary prose.\n",
    ];
    for raw in cases {
        let out = iv::sanitize::mask_multiline_secrets(raw);
        assert!(!out.contains("MIIE"), "{raw} -> {out}");
        assert!(!out.contains("ordinary prose"), "{raw} -> {out}");
        assert_eq!(out.lines().count(), raw.lines().count());
        let scrubbed = scrub(raw);
        assert!(!scrubbed.contains("MIIE"), "{raw} -> {scrubbed}");
        assert!(!scrubbed.contains("ordinary prose"), "{raw} -> {scrubbed}");
    }
}

#[test]
fn quoted_multiline_keys_stay_masked() {
    let raw = "\"password\": |\n  hunter2value\nnext: fine\n";
    let out = iv::sanitize::mask_multiline_secrets(raw);
    assert!(!out.contains("hunter2value"), "{out}");
    assert!(out.ends_with("next: fine\n"), "{out}");
}

fn streamed(raw: &str) -> String {
    let mut t = iv::sanitize::RedactedTail::new(4096);
    for chunk in raw.as_bytes().chunks(997) {
        t.push(chunk);
    }
    t.finish()
}

#[test]
fn redacted_tail_masks_secrets_across_chunks() {
    let body = "MIIEowIBAAKCAQEAkeymaterialkeymaterial\n".repeat(1500);
    for head in [
        "-----BEGIN RSA PRIVATE KEY-----",
        "x\u{1}BEGIN PRIVATE KEY",
        "-----BEGIN PRI\u{7f}VATE KEY-----",
    ] {
        let end = if head.contains("RSA") {
            "END RSA PRIVATE KEY"
        } else {
            "END PRIVATE KEY"
        };
        let out = streamed(&format!("{head}\n{body}-----{end}-----\nafter\n"));
        assert!(!out.contains("keymaterial"), "head={head:?} out={out}");
        assert!(out.ends_with("after\n"), "head={head:?} out={out}");
        assert!(!streamed(&format!("{head}\n{body}")).contains("keymaterial"));
    }
    let yaml = format!("password: |\n{}\nafter\n", "  hunter2value\n".repeat(4000));
    let out = streamed(&yaml);
    assert!(!out.contains("hunter2value"), "{out}");
    assert!(out.ends_with("after\n"));
    let gap = format!(
        "{}password: |\n\n\n  hunter2value\nafter\n",
        "line of text\n".repeat(1300)
    );
    assert!(!streamed(&gap).contains("hunter2value"));
    let words = format!(
        "xbegin private key\n{}end private key\n",
        "plain words here\n".repeat(2000)
    );
    assert!(streamed(&words).ends_with("end private key\n"));
}

#[test]
fn redacted_tail_strips_terminal_colors() {
    assert_eq!(
        streamed("\u{1b}[91m\u{1b}[1mError:\u{1b}[0m bad\n").trim(),
        "Error: bad"
    );
    let out = streamed("x\u{1b}[1mBEGIN PRIVATE KEY\u{1b}[0m\nMIIEkeymaterial\nEND PRIVATE KEY\n");
    assert!(!out.contains("keymaterial"), "ansi-pem {out}");
    let split = streamed("pass\u{1b}[31mword=hunter2value\u{1b}[0m\n");
    assert!(!split.contains("hunter2value"), "{split}");
    assert!(!split.contains("pass word"), "{split}");
}

#[test]
fn redacted_tail_keeps_nested_pem_closed_when_shrinking() {
    let nested = format!(
        "password: |\n{}\n-----BEGIN RSA PRIVATE KEY-----\n{}\n",
        "  hunter2value\n".repeat(80),
        "MIIEowIBAAKCAQEAkeymaterialkeymaterial\n".repeat(400)
    );
    let out = streamed(&nested);
    assert!(!out.contains("keymaterial"), "{out}");
    assert!(!out.contains("hunter2value"), "{out}");
}

#[test]
fn block_and_bold_keys_on_one_line_do_not_panic() {
    for raw in [
        "token: | **token:** |\n",
        "token: | **token:** |\n  secretvalue\nnext: fine\n",
        "xx token: | **password:** |\n a\n hunter2value\nnext: fine\n",
    ] {
        let out = iv::sanitize::mask_multiline_secrets(raw);
        assert!(!out.contains("secretvalue"), "{out}");
        assert!(!out.contains("hunter2value"), "{out}");
    }
}

#[test]
fn overlapping_keys_never_panic() {
    let keys = ["token", "password", "secret", "api_key"];
    let mut state = 0xC0FFEE_u64;
    let mut next = || {
        state = state.wrapping_mul(6364136223846793005).wrapping_add(1);
        state
    };
    for _ in 0..400 {
        let mut raw = String::new();
        let lines = 1 + (next() % 6) as usize;
        for _ in 0..lines {
            let parts = 1 + (next() % 4) as usize;
            for p in 0..parts {
                if p > 0 {
                    raw.push(' ');
                }
                let key = keys[(next() as usize) % keys.len()];
                if next() % 2 == 0 {
                    raw.push_str("**");
                    raw.push_str(key);
                    raw.push_str(":**");
                } else {
                    raw.push_str(key);
                    raw.push(':');
                }
                match next() % 3 {
                    0 => raw.push_str(" |"),
                    1 => raw.push_str(" value"),
                    _ => raw.push_str(" |"),
                }
            }
            raw.push('\n');
            if next() % 2 == 0 {
                raw.push_str("  bodyvalue\n");
            }
        }
        let masked = std::panic::catch_unwind(|| iv::sanitize::mask_multiline_secrets(&raw));
        assert!(masked.is_ok(), "panic on {raw:?}");
    }
}
