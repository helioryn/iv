mod common;
use common::*;
use iv::rank::question_id;
use iv::serve::{handle_line, serve_io, ServeCtx};
use serde_json::{json, Value};
use std::fs;
use std::io::Write;
use std::process::{Command, Stdio};

fn ctx(source: &str) -> ServeCtx {
    ServeCtx {
        source: source.into(),
        home: String::new(),
    }
}

fn rpc(c: &ServeCtx, line: &str) -> Value {
    serde_json::from_str(&handle_line(line, c).unwrap()).unwrap()
}

fn call(c: &ServeCtx, name: &str, args: Value) -> Value {
    let req = json!({"jsonrpc":"2.0","id":1,"method":"tools/call","params":{"name":name,"arguments":args}});
    rpc(c, &req.to_string())["result"].clone()
}

fn text(r: &Value) -> &str {
    r["content"][0]["text"].as_str().unwrap()
}

#[test]
fn handshake_ping_and_notifications() {
    let c = ctx("/nonexistent");
    for (req, want) in [
        ("2024-11-05", "2024-11-05"),
        ("2025-03-26", "2025-03-26"),
        ("1999-01-01", "2025-03-26"),
    ] {
        let r = rpc(
            &c,
            &json!({"jsonrpc":"2.0","id":1,"method":"initialize","params":{"protocolVersion":req}})
                .to_string(),
        );
        assert_eq!(r["result"]["protocolVersion"], want);
        assert_eq!(r["result"]["serverInfo"]["name"], "iv");
    }
    assert!(handle_line("  ", &c).is_none());
    assert!(handle_line(
        r#"{"jsonrpc":"2.0","method":"notifications/initialized"}"#,
        &c
    )
    .is_none());
    assert_eq!(
        rpc(&c, r#"{"jsonrpc":"2.0","id":7,"method":"ping"}"#)["id"],
        7
    );
    assert_eq!(
        rpc(&c, r#"{"jsonrpc":"2.0","id":"a","method":"ping"}"#)["id"],
        "a"
    );
}

#[test]
fn tools_list_schema() {
    let r = rpc(
        &ctx("/x"),
        r#"{"jsonrpc":"2.0","id":1,"method":"tools/list"}"#,
    );
    let tools = r["result"]["tools"].as_array().unwrap();
    assert_eq!(tools.len(), 2);
    assert_eq!(tools[0]["name"], "iv_drip");
    assert_eq!(tools[1]["name"], "iv_pack");
    assert_eq!(tools[0]["inputSchema"]["required"], json!(["budget"]));
    assert_eq!(
        tools[1]["inputSchema"]["required"],
        json!(["budget", "out"])
    );
    for t in tools {
        assert!(!t["description"].as_str().unwrap().is_empty());
        let props = t["inputSchema"]["properties"].as_object().unwrap();
        assert_eq!(props["budget"]["minimum"], 0);
        for (k, p) in props {
            assert!(p["description"].is_string(), "{k}");
            if p["type"] == "boolean" {
                assert_eq!(p["default"], false);
            }
        }
    }
}

#[test]
fn protocol_error_codes() {
    let c = ctx("/x");
    for (line, want) in [
        ("{nope", -32700),
        ("[]", -32600),
        (r#"{"id":1}"#, -32600),
        (r#"{"jsonrpc":"1.0","id":1,"method":"ping"}"#, -32600),
        (r#"{"jsonrpc":"2.0","id":1,"method":"nope"}"#, -32601),
        (r#"{"jsonrpc":"2.0","id":1,"method":"tools/call"}"#, -32602),
        (
            r#"{"jsonrpc":"2.0","id":1,"method":"tools/call","params":{}}"#,
            -32602,
        ),
        (
            r#"{"jsonrpc":"2.0","id":1,"method":"tools/call","params":{"name":"x","arguments":{}}}"#,
            -32602,
        ),
        (
            r#"{"jsonrpc":"2.0","id":1,"method":"tools/call","params":{"name":"iv_drip"}}"#,
            -32602,
        ),
        (
            r#"{"jsonrpc":"2.0","id":1,"method":"tools/call","params":{"name":"iv_drip","arguments":[]}}"#,
            -32602,
        ),
    ] {
        assert_eq!(rpc(&c, line)["error"]["code"], want, "{line}");
    }
    assert_eq!(
        rpc(&c, r#"{"jsonrpc":"2.0","id":1,"method":"nope"}"#)["error"]["message"],
        "Method not found: nope"
    );
}

#[test]
fn argument_validation() {
    let c = ctx("/nonexistent");
    let budget = "iv: --budget is required and must be a non-negative integer";
    for (args, want) in [
        (
            json!({"task":"T-1","question":"q","budget":1}),
            "exactly one",
        ),
        (json!({"budget":1}), "--task is required"),
        (
            json!({"task":"  ","question":" ","budget":1}),
            "--task is required",
        ),
        (json!({"task":"T-1"}), budget),
        (json!({"task":"T-1","budget":-5}), budget),
        (json!({"task":"T-1","budget":4.5}), budget),
        (json!({"task":"T-1","budget":"4000"}), budget),
        (
            json!({"task":"T-1","budget":1_000_000_000_000_000u64}),
            budget,
        ),
        (
            json!({"task":5,"question":"q","budget":1}),
            "task must be a string",
        ),
        (
            json!({"task":"T-1","question":null,"budget":1}),
            "question must be a string",
        ),
        (
            json!({"task":"T-1","source":[],"budget":1}),
            "source must be a string",
        ),
        (
            json!({"task":"T-1","explain":"yes","budget":1}),
            "explain must be a boolean",
        ),
    ] {
        let r = call(&c, "iv_drip", args.clone());
        assert_eq!(r["isError"], true, "{args}");
        assert!(text(&r).contains(want), "{args}: {}", text(&r));
    }
    let r = call(&c, "iv_pack", json!({"task":"T-1","budget":100}));
    assert!(text(&r).contains("--out FILE is required"));
    let r = call(&c, "iv_pack", json!({"task":"T-1","budget":100,"out":3}));
    assert!(text(&r).contains("out must be a string"));
}

#[test]
fn iv_drip_results() {
    let s = Src::studio();
    let c = ctx(s.path());
    let r = call(
        &c,
        "iv_drip",
        json!({"task":format!("  {TASK} "),"question":"  ","budget":4000}),
    );
    assert_eq!(r["isError"], false);
    assert!(text(&r).contains("receipt: work/tasks/T-20260115-001.md:1"));
    assert_eq!(r["structuredContent"]["task"], TASK);

    let q = "How does the context drip rank receipt-backed facts?";
    let other = ctx("/nonexistent");
    let r = call(
        &other,
        "iv_drip",
        json!({"question":q,"budget":4000,"explain":true,"snapshot":true,"source":s.path()}),
    );
    assert_eq!(r["isError"], false);
    assert!(text(&r).contains("## explain"));
    let snap: Value = serde_json::from_str(r["content"][1]["text"].as_str().unwrap()).unwrap();
    assert_eq!(snap["mode"], "question");
    assert_eq!(snap["task"], question_id(q));
    assert!(r["structuredContent"]["explain"].is_object());

    let r = call(
        &c,
        "iv_drip",
        json!({"question":"context drip PASSWORD=hunter2","budget":4000}),
    );
    assert!(!r.to_string().contains("hunter2") && text(&r).contains("[redacted]"));
}

#[test]
fn iv_pack_writes_refuses_and_forces() {
    let s = Src::studio();
    let c = ctx(s.path());
    let out = s.out("AGENTS.md");
    let args = json!({"task":TASK,"budget":4000,"out":out});
    let r = call(&c, "iv_pack", args.clone());
    assert_eq!(r["isError"], false);
    assert!(text(&r).contains(&format!("iv: wrote {out} (session-start recipe)")));
    let written = fs::read_to_string(&out).unwrap();
    assert_eq!(
        written,
        text(&call(&c, "iv_drip", json!({"task":TASK,"budget":4000})))
    );
    fs::write(&out, "keep").unwrap();
    let r = call(&c, "iv_pack", args.clone());
    assert!(text(&r).contains("already exists (pass --force to overwrite)"));
    assert_eq!(fs::read_to_string(&out).unwrap(), "keep");
    let mut forced = args;
    forced["force"] = json!(true);
    assert_eq!(call(&c, "iv_pack", forced)["isError"], false);
    assert_eq!(fs::read_to_string(&out).unwrap(), written);
}

#[cfg(unix)]
#[test]
fn gate_refusal_over_mcp() {
    let s = Src::studio();
    let bad = s.tmp.path().join("g\nbearer FAKEVALUE123");
    fs::rename(&s.root, &bad).unwrap();
    let c = ctx(bad.to_str().unwrap());
    let out = s.out("r.md");
    for (tool, args) in [
        ("iv_drip", json!({"task":TASK,"budget":900})),
        ("iv_drip", json!({"task":TASK,"budget":900,"snapshot":true})),
        ("iv_pack", json!({"task":TASK,"budget":900,"out":out})),
    ] {
        let r = call(&c, tool, args);
        assert_eq!(r["isError"], true);
        assert!(text(&r).contains("failed safety check"));
        assert!(!r.to_string().contains("FAKEVALUE123"));
        assert!(r.get("structuredContent").is_none());
    }
    assert!(!std::path::Path::new(&out).exists());
}

#[test]
fn framing_survives_invalid_utf8() {
    let mut input = b"\n\xff\xfe\n{\"jsonrpc\":\"2.0\",\"method\":\"n\"}\r\n".to_vec();
    input.extend_from_slice(b"{\"jsonrpc\":\"2.0\",\"id\":1,\"method\":\"ping\"}\r\n{\"jsonrpc\":\"2.0\",\"id\":2,\"method\":\"ping\"}");
    let mut out = Vec::new();
    serve_io(&input[..], &mut out, &ctx("/x")).unwrap();
    let out = String::from_utf8(out).unwrap();
    let lines: Vec<Value> = out
        .lines()
        .map(|l| serde_json::from_str(l).unwrap())
        .collect();
    assert_eq!(lines.len(), 3);
    assert_eq!(lines[0]["error"]["code"], -32700);
    assert_eq!(lines[1]["id"], 1);
    assert_eq!(lines[2]["id"], 2);
    assert!(out.ends_with('\n'));
}

#[test]
fn serve_process_prints_startup_line() {
    let s = Src::studio();
    let mut child = Command::new(BIN)
        .args(["serve", "--source", s.path()])
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .unwrap();
    child
        .stdin
        .take()
        .unwrap()
        .write_all(b"{\"jsonrpc\":\"2.0\",\"id\":1,\"method\":\"ping\"}\n")
        .unwrap();
    let o = child.wait_with_output().unwrap();
    assert_eq!(code(&o), 0);
    assert_eq!(
        stderr(&o),
        format!(
            "iv: serving the drip over MCP on stdio (protocol 2025-03-26; source {})\n",
            s.path()
        )
    );
    assert_eq!(stdout(&o).lines().count(), 1);
}
