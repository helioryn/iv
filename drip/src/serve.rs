use crate::output::{parse_budget, recipe_summary, write_pack_file, Written};
use crate::pack::{drip, output_is_safe, pack_json, DripResult};
use crate::snapshot::{build as build_snapshot, snapshot_is_safe, snapshot_json};
use crate::textutil::expand_home;
use serde_json::{json, Value};
use std::io::{self, BufRead, Write};

pub const PROTOCOL_VERSION: &str = "2025-03-26";

#[derive(Clone, Debug)]
pub struct ServeCtx {
    pub source: String,
    pub home: String,
}

fn quote(s: &str) -> String {
    serde_json::to_string(s).unwrap_or_else(|_| "\"error\"".into())
}

fn error_response(id_raw: &str, code: i64, message: &str) -> String {
    format!(
        "{{\"jsonrpc\":\"2.0\",\"id\":{id_raw},\"error\":{{\"code\":{code},\"message\":{}}}}}",
        quote(message)
    )
}

fn result_response(id_raw: &str, result: &str) -> String {
    format!("{{\"jsonrpc\":\"2.0\",\"id\":{id_raw},\"result\":{result}}}")
}

fn tool_result(id_raw: &str, texts: &[&str], is_error: bool, structured: Option<&str>) -> String {
    let content = texts
        .iter()
        .map(|t| format!("{{\"type\":\"text\",\"text\":{}}}", quote(t)))
        .collect::<Vec<_>>()
        .join(",");
    let extra = structured
        .map(|s| format!(",\"structuredContent\":{s}"))
        .unwrap_or_default();
    result_response(
        id_raw,
        &format!("{{\"content\":[{content}],\"isError\":{is_error}{extra}}}"),
    )
}

fn tool_error(id_raw: &str, message: &str) -> String {
    tool_result(id_raw, &[message], true, None)
}

const DRIP_TOOL: &str = r#"{"name":"iv_drip","description":"Drip a budgeted, receipt-backed context pack for one task or question from the source root and return it: the pack markdown as text content and the pack JSON as structured content. Exactly one of task/question. A requested snapshot is returned as an additional text content item; serve never writes files for iv_drip.","inputSchema":{"type":"object","properties":{"task":{"type":"string","description":"Task id to drip (e.g. T-20261224-177)"},"question":{"type":"string","description":"Question to drip an answer pack for"},"budget":{"type":"integer","minimum":0,"description":"Token budget for the pack markdown (required)"},"explain":{"type":"boolean","default":false,"description":"Add the explain section/object to the pack"},"snapshot":{"type":"boolean","default":false,"description":"Also return the frozen source-evidence snapshot JSON as an additional text content item"},"source":{"type":"string","description":"Source root for this call (default: the --source iv serve was launched with)"}},"required":["budget"]}}"#;
const PACK_TOOL: &str = r#"{"name":"iv_pack","description":"Write the pack markdown as one session-start recipe file at the exact out path given (e.g. an AGENTS.md or CLAUDE.md a harness reads at session start). An existing target is refused unless force is set. Returns a confirmation with pack stats, not the pack content. Exactly one of task/question.","inputSchema":{"type":"object","properties":{"task":{"type":"string","description":"Task id to drip (e.g. T-20261224-177)"},"question":{"type":"string","description":"Question to drip an answer pack for"},"budget":{"type":"integer","minimum":0,"description":"Token budget for the pack markdown (required)"},"out":{"type":"string","description":"The one recipe file to write (required)"},"force":{"type":"boolean","default":false,"description":"Overwrite the target file if it already exists (default: refuse)"},"source":{"type":"string","description":"Source root for this call (default: the --source iv serve was launched with)"}},"required":["budget","out"]}}"#;

fn tools_list() -> String {
    format!("{{\"tools\":[{DRIP_TOOL},{PACK_TOOL}]}}")
}

fn arg_str(args: &Value, key: &str) -> Result<String, String> {
    match args.get(key) {
        None => Ok(String::new()),
        Some(v) => v
            .as_str()
            .map(str::to_string)
            .ok_or_else(|| format!("iv: {key} must be a string")),
    }
}

fn arg_bool(args: &Value, key: &str) -> Result<bool, String> {
    match args.get(key) {
        None => Ok(false),
        Some(v) => v
            .as_bool()
            .ok_or_else(|| format!("iv: {key} must be a boolean")),
    }
}

struct ToolArgs {
    task: String,
    question: String,
    budget: u64,
    source: String,
}

fn validate_args(args: &Value, ctx: &ServeCtx) -> Result<ToolArgs, String> {
    let task = arg_str(args, "task")?.trim().to_string();
    let question = arg_str(args, "question")?.trim().to_string();
    let source = arg_str(args, "source")?;
    if !task.is_empty() && !question.is_empty() {
        return Err("iv: pass exactly one of --task or --question, not both".into());
    }
    if task.is_empty() && question.is_empty() {
        return Err(
            "iv: --task is required (e.g. --task T-20261224-177) or pass --question \"...\"".into(),
        );
    }
    let budget = args
        .get("budget")
        .filter(|v| v.is_number())
        .and_then(|v| parse_budget(&v.to_string()))
        .ok_or("iv: --budget is required and must be a non-negative integer")?;
    let source = if source.is_empty() {
        ctx.source.clone()
    } else {
        expand_home(&source, &ctx.home)
    };
    Ok(ToolArgs {
        task,
        question,
        budget,
        source,
    })
}

fn build_pack(ctx: &ServeCtx, ta: &ToolArgs, explain: bool) -> DripResult {
    drip(
        &ta.source,
        &ctx.home,
        &ta.task,
        &ta.question,
        ta.budget,
        explain,
        true,
    )
}

fn structured_json(res: &DripResult) -> Result<String, serde_json::Error> {
    let mut base = serde_json::to_string(&res.pack)?;
    if let Some(ex) = &res.explain {
        base.pop();
        base.push_str(",\"explain\":");
        base.push_str(&serde_json::to_string(ex)?);
        base.push('}');
    }
    Ok(base)
}

/// Gate a built pack and assemble the `iv_drip` result; a refusal carries no pack content.
pub fn drip_response(id_raw: &str, res: &DripResult, snap_text: Option<&str>) -> String {
    let (Ok(json_text), Ok(structured)) = (pack_json(res), structured_json(res)) else {
        return tool_error(id_raw, "iv: JSON error");
    };
    if !output_is_safe(res, &json_text) {
        return tool_error(
            id_raw,
            "iv: refusing to return pack: output failed safety check",
        );
    }
    let mut texts = vec![res.markdown.as_str()];
    texts.extend(snap_text);
    tool_result(id_raw, &texts, false, Some(&structured))
}

fn call_drip(id_raw: &str, args: &Value, ctx: &ServeCtx) -> Result<String, String> {
    let explain = arg_bool(args, "explain")?;
    let snapshot = arg_bool(args, "snapshot")?;
    let ta = validate_args(args, ctx)?;
    let res = build_pack(ctx, &ta, explain);
    let snap_text = if snapshot {
        let snap = build_snapshot(&ta.source, &res.pack, !ta.question.is_empty());
        let text = snapshot_json(&snap).map_err(|_| "iv: JSON error".to_string())?;
        if !snapshot_is_safe(&snap, &text) {
            return Err("iv: refusing to return pack: snapshot failed safety check".into());
        }
        Some(text.trim().to_string())
    } else {
        None
    };
    Ok(drip_response(id_raw, &res, snap_text.as_deref()))
}

fn call_pack(id_raw: &str, args: &Value, ctx: &ServeCtx) -> Result<String, String> {
    let force = arg_bool(args, "force")?;
    let out = arg_str(args, "out")?;
    let ta = validate_args(args, ctx)?;
    if out.trim().is_empty() {
        return Err(
            "iv: --out FILE is required for pack (the one recipe file to write, e.g. --out AGENTS.md)"
                .into(),
        );
    }
    let out_file = expand_home(&out, &ctx.home);
    let res = build_pack(ctx, &ta, false);
    match write_pack_file(&res, &out_file, force)? {
        Written::Refused => Err("iv: refusing to write recipe: output failed safety check".into()),
        Written::Exists => Err(format!(
            "iv: refusing to write recipe: {out_file} already exists (pass --force to overwrite)"
        )),
        Written::Ok => {
            let msg = recipe_summary(&res.pack, &out_file, !ta.question.is_empty());
            Ok(tool_result(id_raw, &[&msg], false, None))
        }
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
                PROTOCOL_VERSION
            };
            let result = json!({
                "protocolVersion": negotiated,
                "capabilities": {"tools": {}},
                "serverInfo": {"name": "iv", "version": "0.1.0"}
            });
            Some(result_response(&id_raw, &result.to_string()))
        }
        "ping" => Some(result_response(&id_raw, "{}")),
        "tools/list" => Some(result_response(&id_raw, &tools_list())),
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
            let result = if name == "iv_drip" {
                call_drip(&id_raw, args, ctx)
            } else {
                call_pack(&id_raw, args, ctx)
            };
            Some(result.unwrap_or_else(|m| tool_error(&id_raw, &m)))
        }
        _ => Some(error_response(
            &id_raw,
            -32601,
            &format!("Method not found: {method}"),
        )),
    }
}

/// Serve newline-delimited JSON-RPC until EOF. Lines that are not UTF-8 earn a parse error.
pub fn serve_io(mut input: impl BufRead, mut output: impl Write, ctx: &ServeCtx) -> io::Result<()> {
    let mut buf = Vec::new();
    loop {
        buf.clear();
        if input.read_until(b'\n', &mut buf)? == 0 {
            return Ok(());
        }
        let resp = match std::str::from_utf8(&buf) {
            Ok(line) => handle_line(line, ctx),
            Err(_) => Some(error_response("null", -32700, "Parse error")),
        };
        if let Some(resp) = resp {
            writeln!(output, "{resp}")?;
            output.flush()?;
        }
    }
}

pub fn serve_stdio(ctx: ServeCtx) -> io::Result<()> {
    serve_io(io::stdin().lock(), io::stdout().lock(), &ctx)
}
