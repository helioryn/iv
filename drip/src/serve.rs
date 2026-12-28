use crate::pack::{drip, output_is_safe, pack_json};
use crate::snapshot::{build as build_snapshot, snapshot_is_safe, snapshot_json};
use crate::textutil::expand_home;
use serde_json::{json, Value};
use std::fs;
use std::io::{self, BufRead, Write};
use std::path::Path;

#[derive(Clone, Debug)]
pub struct ServeCtx {
    pub source: String,
    pub home: String,
}

fn error_response(id_raw: &str, code: i64, message: &str) -> String {
    format!(
        "{{\"jsonrpc\":\"2.0\",\"id\":{id_raw},\"error\":{{\"code\":{code},\"message\":{}}}}}",
        serde_json::to_string(message).unwrap_or_else(|_| "\"error\"".into())
    )
}

fn result_response(id_raw: &str, result: &str) -> String {
    format!("{{\"jsonrpc\":\"2.0\",\"id\":{id_raw},\"result\":{result}}}")
}

fn tool_error(id_raw: &str, message: &str) -> String {
    let result = json!({
        "content": [{"type": "text", "text": message}],
        "isError": true
    });
    result_response(id_raw, &result.to_string())
}

fn tool_result(id_raw: &str, texts: &[String], structured: Option<Value>) -> String {
    let content: Vec<Value> = texts
        .iter()
        .map(|t| json!({"type": "text", "text": t}))
        .collect();
    let mut result = json!({
        "content": content,
        "isError": false
    });
    if let Some(s) = structured {
        result
            .as_object_mut()
            .unwrap()
            .insert("structuredContent".into(), s);
    }
    result_response(id_raw, &result.to_string())
}

fn tools_list() -> Value {
    json!({
        "tools": [
            {
                "name": "iv_drip",
                "description": "Build a receipt-backed IV context pack for one task or question within a token budget",
                "inputSchema": {
                    "type": "object",
                    "properties": {
                        "task": {"type": "string"},
                        "question": {"type": "string"},
                        "budget": {"type": "integer"},
                        "source": {"type": "string"},
                        "explain": {"type": "boolean"},
                        "snapshot": {"type": "boolean"}
                    }
                }
            },
            {
                "name": "iv_pack",
                "description": "Write the pack markdown as one session-start recipe file",
                "inputSchema": {
                    "type": "object",
                    "properties": {
                        "task": {"type": "string"},
                        "question": {"type": "string"},
                        "budget": {"type": "integer"},
                        "out": {"type": "string"},
                        "source": {"type": "string"},
                        "force": {"type": "boolean"}
                    },
                    "required": ["out", "budget"]
                }
            }
        ]
    })
}

fn arg_str(args: &Value, key: &str) -> Option<String> {
    args.get(key)
        .and_then(|v| v.as_str())
        .map(|s| s.to_string())
}

fn arg_bool(args: &Value, key: &str) -> Result<bool, String> {
    match args.get(key) {
        None => Ok(false),
        Some(v) => v
            .as_bool()
            .ok_or_else(|| format!("iv: {key} must be a boolean")),
    }
}

fn arg_budget(args: &Value) -> Result<u64, String> {
    match args.get("budget") {
        Some(v) if v.is_u64() => Ok(v.as_u64().unwrap()),
        Some(v) if v.is_i64() && v.as_i64().unwrap() >= 0 => Ok(v.as_i64().unwrap() as u64),
        _ => Err("iv: --budget is required and must be a non-negative integer".into()),
    }
}

fn validate_selector(args: &Value) -> Result<(String, String), String> {
    let task = arg_str(args, "task").unwrap_or_default();
    let question = arg_str(args, "question").unwrap_or_default();
    if !task.is_empty() && !question.is_empty() {
        return Err("iv: pass exactly one of --task or --question, not both".into());
    }
    if task.is_empty() && question.is_empty() {
        return Err(
            "iv: --task is required (e.g. --task T-20261224-177) or pass --question \"...\"".into(),
        );
    }
    Ok((task, question))
}

fn resolve_source(ctx: &ServeCtx, args: &Value) -> String {
    match arg_str(args, "source") {
        Some(s) if !s.is_empty() => expand_home(&s, &ctx.home),
        _ => ctx.source.clone(),
    }
}

fn call_drip(id_raw: &str, args: &Value, ctx: &ServeCtx) -> String {
    let explain = match arg_bool(args, "explain") {
        Ok(v) => v,
        Err(m) => return tool_error(id_raw, &m),
    };
    let snapshot = match arg_bool(args, "snapshot") {
        Ok(v) => v,
        Err(m) => return tool_error(id_raw, &m),
    };
    let (task, question) = match validate_selector(args) {
        Ok(v) => v,
        Err(m) => return tool_error(id_raw, &m),
    };
    let budget = match arg_budget(args) {
        Ok(v) => v,
        Err(m) => return tool_error(id_raw, &m),
    };
    let source = resolve_source(ctx, args);
    let res = drip(&source, &ctx.home, &task, &question, budget, explain, true);
    let json_text = match pack_json(&res) {
        Ok(t) => t,
        Err(_) => return tool_error(id_raw, "iv: JSON error"),
    };
    if !output_is_safe(&res, &json_text) {
        return tool_error(
            id_raw,
            "iv: refusing to return pack: output failed safety check",
        );
    }
    let mut texts = vec![res.markdown.clone()];
    if snapshot {
        let snap = build_snapshot(&source, &res.pack, !question.is_empty());
        let snap_text = match snapshot_json(&snap) {
            Ok(t) => t,
            Err(_) => return tool_error(id_raw, "iv: JSON error"),
        };
        if !snapshot_is_safe(&snap, &snap_text) {
            return tool_error(
                id_raw,
                "iv: refusing to return pack: snapshot failed safety check",
            );
        }
        texts.push(snap_text.trim().to_string());
    }
    let structured = serde_json::from_str(&json_text).unwrap_or(Value::Null);
    tool_result(id_raw, &texts, Some(structured))
}

fn write_pack_file(markdown: &str, out_file: &str, force: bool) -> Result<u8, String> {
    if !force && Path::new(out_file).exists() {
        return Ok(2);
    }
    if let Some(parent) = Path::new(out_file).parent() {
        if !parent.as_os_str().is_empty() {
            fs::create_dir_all(parent).map_err(|e| format!("iv: io error: {e}"))?;
        }
    }
    fs::write(out_file, markdown).map_err(|e| format!("iv: io error: {e}"))?;
    Ok(0)
}

fn call_pack(id_raw: &str, args: &Value, ctx: &ServeCtx) -> String {
    let force = match arg_bool(args, "force") {
        Ok(v) => v,
        Err(m) => return tool_error(id_raw, &m),
    };
    let out = match arg_str(args, "out") {
        Some(s) => s,
        None => return tool_error(id_raw, "iv: out must be a string"),
    };
    if out.trim().is_empty() {
        return tool_error(
            id_raw,
            "iv: --out FILE is required for pack (the one recipe file to write, e.g. --out AGENTS.md)",
        );
    }
    let (task, question) = match validate_selector(args) {
        Ok(v) => v,
        Err(m) => return tool_error(id_raw, &m),
    };
    let budget = match arg_budget(args) {
        Ok(v) => v,
        Err(m) => return tool_error(id_raw, &m),
    };
    let source = resolve_source(ctx, args);
    let res = drip(&source, &ctx.home, &task, &question, budget, false, true);
    let json_text = match pack_json(&res) {
        Ok(t) => t,
        Err(_) => return tool_error(id_raw, "iv: JSON error"),
    };
    if !output_is_safe(&res, &json_text) {
        return tool_error(
            id_raw,
            "iv: refusing to write recipe: output failed safety check",
        );
    }
    let out_file = expand_home(&out, &ctx.home);
    match write_pack_file(&res.markdown, &out_file, force) {
        Ok(1) => tool_error(
            id_raw,
            "iv: refusing to write recipe: output failed safety check",
        ),
        Ok(2) => tool_error(
            id_raw,
            &format!("iv: refusing to write recipe: {out_file} already exists (pass --force to overwrite)"),
        ),
        Ok(_) => {
            let pack = &res.pack;
            let mut msg = format!("iv: wrote {out_file} (session-start recipe)\n");
            if !question.is_empty() {
                msg.push_str(&format!("  question: {} (question mode)\n", pack.task));
            } else {
                let found = if pack.task_found { "found" } else { "not found" };
                msg.push_str(&format!("  task: {} ({found})\n", pack.task));
            }
            msg.push_str(&format!(
                "  facts: {} included, {} omitted of {}\n",
                pack.stats.included, pack.stats.omitted, pack.stats.candidates
            ));
            msg.push_str(&format!(
                "  budget: {} tokens; estimated {} tokens ({} bytes)\n",
                pack.budget, pack.estimated_tokens, pack.pack_bytes
            ));
            tool_result(id_raw, &[msg], None)
        }
        Err(m) => tool_error(id_raw, &m),
    }
}

pub fn handle_line(line: &str, ctx: &ServeCtx) -> Option<String> {
    let trimmed = line.trim();
    if trimmed.is_empty() {
        return None;
    }
    let v: Value = match serde_json::from_str(trimmed) {
        Ok(v) => v,
        Err(_) => return Some(error_response("null", -32700, "Parse error")),
    };
    if !v.is_object() {
        return Some(error_response(
            "null",
            -32600,
            "Invalid Request: expected a JSON-RPC object",
        ));
    }
    let is_notification = v.get("id").is_none();
    if is_notification {
        return None;
    }
    let id_raw = v
        .get("id")
        .map(|id| id.to_string())
        .unwrap_or_else(|| "null".into());
    let method = match v.get("method").and_then(|m| m.as_str()) {
        Some(m) => m,
        None => {
            return Some(error_response(
                &id_raw,
                -32600,
                "Invalid Request: method must be a string",
            ))
        }
    };
    if let Some(ver) = v.get("jsonrpc").and_then(|x| x.as_str()) {
        if ver != "2.0" {
            return Some(error_response(
                &id_raw,
                -32600,
                "Invalid Request: jsonrpc must be \"2.0\"",
            ));
        }
    }
    match method {
        "initialize" => {
            let requested = v
                .get("params")
                .and_then(|p| p.get("protocolVersion"))
                .and_then(|x| x.as_str())
                .unwrap_or("");
            let negotiated = if requested == "2025-03-26" || requested == "2024-11-05" {
                requested
            } else {
                "2025-03-26"
            };
            let result = json!({
                "protocolVersion": negotiated,
                "capabilities": {"tools": {}},
                "serverInfo": {"name": "iv", "version": "0.1.0"}
            });
            Some(result_response(&id_raw, &result.to_string()))
        }
        "ping" => Some(result_response(&id_raw, "{}")),
        "tools/list" => Some(result_response(&id_raw, &tools_list().to_string())),
        "tools/call" => {
            let params = match v.get("params") {
                Some(p) => p,
                None => {
                    return Some(error_response(
                        &id_raw,
                        -32602,
                        "Invalid params: tools/call requires params",
                    ))
                }
            };
            let name = match params.get("name").and_then(|n| n.as_str()) {
                Some(n) => n,
                None => {
                    return Some(error_response(
                        &id_raw,
                        -32602,
                        "Invalid params: tools/call requires a string name",
                    ))
                }
            };
            if name != "iv_drip" && name != "iv_pack" {
                return Some(error_response(
                    &id_raw,
                    -32602,
                    &format!("Invalid params: unknown tool {name}"),
                ));
            }
            let args = match params.get("arguments") {
                Some(a) if a.is_object() => a,
                Some(_) => {
                    return Some(error_response(
                        &id_raw,
                        -32602,
                        "Invalid params: arguments must be an object",
                    ))
                }
                None => {
                    return Some(error_response(
                        &id_raw,
                        -32602,
                        "Invalid params: tools/call requires an arguments object",
                    ))
                }
            };
            if name == "iv_drip" {
                Some(call_drip(&id_raw, args, ctx))
            } else {
                Some(call_pack(&id_raw, args, ctx))
            }
        }
        _ => Some(error_response(&id_raw, -32601, "Method not found")),
    }
}

pub fn serve_stdio(ctx: ServeCtx) -> io::Result<()> {
    let stdin = io::stdin();
    let mut stdout = io::stdout();
    for line in stdin.lock().lines() {
        let line = line?;
        if let Some(resp) = handle_line(&line, &ctx) {
            writeln!(stdout, "{resp}")?;
            stdout.flush()?;
        }
    }
    Ok(())
}
