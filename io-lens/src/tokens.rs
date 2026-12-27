use chrono::{DateTime, NaiveDate, Utc};
use serde::Serialize;
use serde_json::Value;
use std::collections::{BTreeMap, HashMap, HashSet};
use std::ffi::OsStr;
use std::fs::{self, File};
use std::io::{BufRead, BufReader};
use std::path::{Path, PathBuf};
use std::time::SystemTime;

#[derive(Debug, Clone, Default, Serialize)]
pub struct BucketAgg {
    pub bucket: String,
    pub calls: u64,
    pub input: u64,
    pub output: u64,
    pub cache_read: u64,
    pub cache_write: u64,
    pub total: u64,
}

#[derive(Debug, Clone, Default, Serialize)]
pub struct Totals {
    pub calls: u64,
    pub input: u64,
    pub output: u64,
    pub cache_read: u64,
    pub cache_write: u64,
    pub total: u64,
}

#[derive(Debug, Clone, Serialize)]
pub struct TokensReport {
    pub by: String,
    pub buckets: Vec<BucketAgg>,
    pub totals: Totals,
}

#[derive(Debug, Clone, Default)]
struct Usage {
    input: u64,
    output: u64,
    cache_read: u64,
    cache_write: u64,
    total: Option<u64>,
}

impl Usage {
    fn resolved_total(&self) -> u64 {
        self.total
            .unwrap_or(self.input + self.output + self.cache_read + self.cache_write)
    }

}

#[derive(Debug, Clone)]
struct TokenRecord {
    model: String,
    session: String,
    day: String,
    file: String,
    usage: Usage,
}

#[derive(Debug, Clone)]
struct FileAgg {
    len: u64,
    modified: Option<SystemTime>,
    buckets: BTreeMap<String, BucketAgg>,
    seen_ids: HashSet<String>,
    cum_totals: HashMap<String, (u64, u64, u64, u64, u64)>,
}

#[derive(Debug, Default)]
pub struct ScanState {
    files: HashMap<PathBuf, FileAgg>,
}

pub fn collect_tokens(
    paths: &[PathBuf],
    by: &str,
    since: Option<&str>,
) -> Result<TokensReport, String> {
    let mut state = ScanState::default();
    scan_paths(paths, by, since, &mut state)?;
    Ok(build_report(by, &state))
}

pub fn scan_paths(
    paths: &[PathBuf],
    by: &str,
    since: Option<&str>,
    state: &mut ScanState,
) -> Result<(), String> {
    let mut seen_files: HashSet<PathBuf> = HashSet::new();
    let mut expanded: Vec<PathBuf> = Vec::new();
    for p in paths {
        collect_jsonl_files(p, &mut expanded);
    }
    for file in expanded {
        seen_files.insert(file.clone());
        let meta = match fs::metadata(&file) {
            Ok(m) => m,
            Err(_) => continue, // unreadable/missing: skip without failing
        };
        let len = meta.len();
        let modified = meta.modified().ok();
        let unchanged = state
            .files
            .get(&file)
            .is_some_and(|prev| prev.len == len && prev.modified == modified);
        if unchanged {
            continue;
        }
        let agg = scan_file(&file, by, since, modified);
        state.files.insert(file, agg);
    }
    // drop files no longer present (removed between ticks)
    state.files.retain(|k, _| seen_files.contains(k));
    Ok(())
}

fn collect_jsonl_files(path: &Path, out: &mut Vec<PathBuf>) {
    if path.is_file() {
        if is_jsonl(path) {
            out.push(path.to_path_buf());
        }
        return;
    }
    if path.is_dir() {
        let mut entries: Vec<PathBuf> = match fs::read_dir(path) {
            Ok(rd) => rd.filter_map(|e| e.ok().map(|e| e.path())).collect(),
            Err(_) => return,
        };
        entries.sort();
        for entry in entries {
            if entry.is_dir() {
                collect_jsonl_files(&entry, out);
            } else if is_jsonl(&entry) {
                out.push(entry);
            }
        }
    }
    // missing/unreadable paths are skipped gracefully
}

fn is_jsonl(path: &Path) -> bool {
    path.extension() == Some(OsStr::new("jsonl"))
}

fn scan_file(
    path: &Path,
    by: &str,
    since: Option<&str>,
    modified: Option<SystemTime>,
) -> FileAgg {
    let mut agg = FileAgg {
        len: fs::metadata(path).map(|m| m.len()).unwrap_or(0),
        modified,
        buckets: BTreeMap::new(),
        seen_ids: HashSet::new(),
        cum_totals: HashMap::new(),
    };
    let file = match File::open(path) {
        Ok(f) => f,
        Err(_) => return agg,
    };
    let reader = BufReader::new(file);
    let file_name = path
        .file_name()
        .and_then(|s| s.to_str())
        .unwrap_or("unknown")
        .to_string();
    let file_mtime_day = modified.and_then(system_time_day);

    for line_res in reader.lines() {
        let line = match line_res {
            Ok(l) => l,
            Err(_) => continue, // malformed/unreadable line
        };
        let trimmed = line.trim();
        if trimmed.is_empty() {
            continue;
        }
        let value: Value = match serde_json::from_str(trimmed) {
            Ok(v) => v,
            Err(_) => continue, // malformed line
        };
        if let Some(rec) = parse_record_with_seen(
            &value,
            &file_name,
            file_mtime_day.as_deref(),
            &mut agg.seen_ids,
            &mut agg.cum_totals,
        ) {
            if let Some(since_day) = since {
                if rec.day == "unknown" || rec.day.as_str() < since_day {
                    continue;
                }
            }
            add_record(&mut agg.buckets, by, &rec);
        }
    }
    agg
}

fn add_record(buckets: &mut BTreeMap<String, BucketAgg>, by: &str, rec: &TokenRecord) {
    let key = match by {
        "session" => rec.session.clone(),
        "day" => rec.day.clone(),
        "file" => rec.file.clone(),
        _ => rec.model.clone(),
    };
    let entry = buckets.entry(key.clone()).or_insert_with(|| BucketAgg {
        bucket: key,
        ..BucketAgg::default()
    });
    entry.calls += 1;
    entry.input += rec.usage.input;
    entry.output += rec.usage.output;
    entry.cache_read += rec.usage.cache_read;
    entry.cache_write += rec.usage.cache_write;
    entry.total += rec.usage.resolved_total();
}

pub fn build_report_from_state(by: &str, state: &ScanState) -> TokensReport {
    build_report(by, state)
}

fn build_report(by: &str, state: &ScanState) -> TokensReport {
    let mut merged: BTreeMap<String, BucketAgg> = BTreeMap::new();
    for file_agg in state.files.values() {
        for (k, v) in &file_agg.buckets {
            let e = merged.entry(k.clone()).or_insert_with(|| BucketAgg {
                bucket: k.clone(),
                ..BucketAgg::default()
            });
            e.calls += v.calls;
            e.input += v.input;
            e.output += v.output;
            e.cache_read += v.cache_read;
            e.cache_write += v.cache_write;
            e.total += v.total;
        }
    }
    let mut totals = Totals::default();
    for b in merged.values() {
        totals.calls += b.calls;
        totals.input += b.input;
        totals.output += b.output;
        totals.cache_read += b.cache_read;
        totals.cache_write += b.cache_write;
        totals.total += b.total;
    }
    TokensReport {
        by: by.to_string(),
        buckets: merged.into_values().collect(),
        totals,
    }
}

fn parse_record_with_seen(
    v: &Value,
    file_name: &str,
    file_mtime_day: Option<&str>,
    seen_ids: &mut HashSet<String>,
    cum_totals: &mut HashMap<String, (u64, u64, u64, u64, u64)>,
) -> Option<TokenRecord> {
    // Claude-style assistant record
    if let Some(rec) = parse_claude(v, file_name, file_mtime_day, seen_ids) {
        return Some(rec);
    }
    // Codex token_count event
    if let Some(rec) = parse_codex(v, file_name, file_mtime_day, seen_ids, cum_totals) {
        return Some(rec);
    }
    // Generic OpenAI-style usage
    if let Some(rec) = parse_generic(v, file_name, file_mtime_day) {
        return Some(rec);
    }
    None
}

fn parse_claude(
    v: &Value,
    file_name: &str,
    file_mtime_day: Option<&str>,
    seen_ids: &mut HashSet<String>,
) -> Option<TokenRecord> {
    let msg = v.get("message")?;
    let usage_val = msg.get("usage")?;
    // must look like a token usage object
    if !usage_val.is_object() {
        return None;
    }
    // Identify as Claude/assistant: prefer explicit assistant markers.
    let type_ok = match v.get("type").and_then(|t| t.as_str()) {
        Some("assistant") => true,
        Some(_) => false,
        None => {
            // no top-level type: accept if message.role is assistant or model exists
            match msg.get("role").and_then(|r| r.as_str()) {
                Some("assistant") => true,
                Some(_) => false,
                None => msg.get("model").is_some(),
            }
        }
    };
    if !type_ok {
        return None;
    }

    let input = get_u64(usage_val, "input_tokens");
    let output = get_u64(usage_val, "output_tokens");
    let cache_write = get_u64(usage_val, "cache_creation_input_tokens");
    let cache_read = get_u64(usage_val, "cache_read_input_tokens");
    // accept if we see any of these fields (even if zero) or total-like presence
    let has_usage_field = usage_val.get("input_tokens").is_some()
        || usage_val.get("output_tokens").is_some()
        || usage_val.get("cache_creation_input_tokens").is_some()
        || usage_val.get("cache_read_input_tokens").is_some();
    if !has_usage_field {
        return None;
    }

    // dedupe by message.id
    if let Some(id) = msg.get("id").and_then(|x| x.as_str()) {
        let key = format!("msg:{}", id);
        if !seen_ids.insert(key) {
            return None;
        }
    }

    let model = msg
        .get("model")
        .and_then(|x| x.as_str())
        .unwrap_or("unknown")
        .to_string();
    let session = v
        .get("sessionId")
        .or_else(|| v.get("session_id"))
        .and_then(|x| x.as_str())
        .unwrap_or(file_name)
        .to_string();
    let day = extract_day(v.get("timestamp")).unwrap_or_else(|| file_mtime_day.unwrap_or("unknown").to_string());

    Some(TokenRecord {
        model,
        session,
        day,
        file: file_name.to_string(),
        usage: Usage {
            input,
            output,
            cache_read,
            cache_write,
            total: None,
        },
    })
}

fn parse_codex(
    v: &Value,
    file_name: &str,
    file_mtime_day: Option<&str>,
    seen_ids: &mut HashSet<String>,
    cum_totals: &mut HashMap<String, (u64, u64, u64, u64, u64)>,
) -> Option<TokenRecord> {
    // Find an info/usage container that holds last_token_usage or total_token_usage.
    let info = find_codex_info(v)?;
    let (usage_val, is_delta) = if let Some(last) = info.get("last_token_usage") {
        (last, true)
    } else if let Some(total) = info.get("total_token_usage") {
        (total, false)
    } else {
        return None;
    };
    if !usage_val.is_object() {
        return None;
    }

    let input = get_u64(usage_val, "input_tokens");
    let output = get_u64(usage_val, "output_tokens");
    let cache_read = get_u64(usage_val, "cached_input_tokens")
        + get_u64(usage_val, "cache_read_input_tokens");
    let cache_write = get_u64(usage_val, "cache_creation_input_tokens");
    let total = usage_val.get("total_tokens").and_then(|x| x.as_u64());

    let has_any = usage_val.get("input_tokens").is_some()
        || usage_val.get("output_tokens").is_some()
        || usage_val.get("total_tokens").is_some()
        || usage_val.get("cached_input_tokens").is_some()
        || usage_val.get("prompt_tokens").is_some()
        || usage_val.get("completion_tokens").is_some();
    if !has_any {
        return None;
    }

    let model = extract_model(v).unwrap_or_else(|| "unknown".to_string());
    let session = v
        .get("session_id")
        .or_else(|| v.get("sessionId"))
        .and_then(|x| x.as_str())
        .unwrap_or(file_name)
        .to_string();
    let day = extract_day(v.get("timestamp"))
        .or_else(|| extract_day(v.get("time")))
        .unwrap_or_else(|| file_mtime_day.unwrap_or("unknown").to_string());

    let (input, output, cache_read, cache_write, total) = if !is_delta {
        // cumulative-only: emit delta from previous cumulative snapshot for this session/file
        let cum_key = format!("{}|{}", file_name, session);
        let prev = cum_totals.get(&cum_key).copied().unwrap_or((0, 0, 0, 0, 0));
        let cur = (
            input,
            output,
            cache_read,
            cache_write,
            total.unwrap_or(input + output + cache_read + cache_write),
        );
        // if cumulative went backwards (reset/rotation), treat current as fresh delta
        let (d_in, d_out, d_cr, d_cw, d_tot) = if cur.0 >= prev.0 && cur.1 >= prev.1 && cur.4 >= prev.4 {
            (
                cur.0 - prev.0,
                cur.1 - prev.1,
                cur.2.saturating_sub(prev.2),
                cur.3.saturating_sub(prev.3),
                cur.4 - prev.4,
            )
        } else {
            cur
        };
        cum_totals.insert(cum_key, cur);
        // skip no-op cumulative snapshots
        if d_in == 0 && d_out == 0 && d_cr == 0 && d_cw == 0 && d_tot == 0 {
            return None;
        }
        (d_in, d_out, d_cr, d_cw, Some(d_tot))
    } else {
        // delta events: count each. But if an explicit id exists, dedupe by it.
        if let Some(id) = v.get("id").and_then(|x| x.as_str()) {
            let key = format!("codex-id:{}", id);
            if !seen_ids.insert(key) {
                return None;
            }
        }
        // also handle message.id style
        if let Some(id) = v
            .get("message")
            .and_then(|m| m.get("id"))
            .and_then(|x| x.as_str())
        {
            let key = format!("msg:{}", id);
            if !seen_ids.insert(key) {
                return None;
            }
        }
        (input, output, cache_read, cache_write, total)
    };

    Some(TokenRecord {
        model,
        session,
        day,
        file: file_name.to_string(),
        usage: Usage {
            input,
            output,
            cache_read,
            cache_write,
            total,
        },
    })
}

fn find_codex_info(v: &Value) -> Option<&Value> {
    // direct: {"type":"token_count","info":{...}}
    if is_token_count_event(v) {
        if let Some(info) = v.get("info") {
            if info.get("last_token_usage").is_some() || info.get("total_token_usage").is_some() {
                return Some(info);
            }
        }
        // sometimes the payload is flat
        if v.get("last_token_usage").is_some() || v.get("total_token_usage").is_some() {
            return Some(v);
        }
    }
    // nested: {"payload":{"type":"token_count","info":{...}}}
    if let Some(payload) = v.get("payload") {
        if is_token_count_event(payload) {
            if let Some(info) = payload.get("info") {
                if info.get("last_token_usage").is_some() || info.get("total_token_usage").is_some() {
                    return Some(info);
                }
            }
            if payload.get("last_token_usage").is_some() || payload.get("total_token_usage").is_some() {
                return Some(payload);
            }
        }
        // also payload.info without explicit type
        if let Some(info) = payload.get("info") {
            if info.get("last_token_usage").is_some() || info.get("total_token_usage").is_some() {
                return Some(info);
            }
        }
    }
    // generic: info at top level
    if let Some(info) = v.get("info") {
        if info.get("last_token_usage").is_some() || info.get("total_token_usage").is_some() {
            return Some(info);
        }
    }
    None
}

fn is_token_count_event(v: &Value) -> bool {
    matches!(
        v.get("type").and_then(|t| t.as_str()),
        Some("token_count") | Some("token_count_event") | Some("event_msg")
    ) && (v.get("type").and_then(|t| t.as_str()) == Some("token_count")
        || v.get("type").and_then(|t| t.as_str()) == Some("token_count_event")
        || v.get("payload").and_then(|p| p.get("type")).and_then(|t| t.as_str()) == Some("token_count")
        || v.get("info").is_some())
}

fn parse_generic(v: &Value, file_name: &str, file_mtime_day: Option<&str>) -> Option<TokenRecord> {
    // Look for usage object with prompt_tokens/completion_tokens or input_tokens/output_tokens
    let usage_val = find_generic_usage(v)?;
    let (input, output, cache_read, cache_write, total) = extract_generic_usage(usage_val)?;

    let model = extract_model(v).unwrap_or_else(|| "unknown".to_string());
    let session = v
        .get("session_id")
        .or_else(|| v.get("sessionId"))
        .or_else(|| v.get("session"))
        .and_then(|x| x.as_str())
        .unwrap_or(file_name)
        .to_string();
    let day = extract_day(v.get("timestamp"))
        .or_else(|| extract_day(v.get("created_at")))
        .or_else(|| extract_day(v.get("time")))
        .unwrap_or_else(|| file_mtime_day.unwrap_or("unknown").to_string());

    Some(TokenRecord {
        model,
        session,
        day,
        file: file_name.to_string(),
        usage: Usage {
            input,
            output,
            cache_read,
            cache_write,
            total,
        },
    })
}

fn find_generic_usage(v: &Value) -> Option<&Value> {
    // direct usage field
    if let Some(u) = v.get("usage") {
        if is_generic_usage_obj(u) {
            return Some(u);
        }
    }
    // sometimes response.usage
    if let Some(resp) = v.get("response") {
        if let Some(u) = resp.get("usage") {
            if is_generic_usage_obj(u) {
                return Some(u);
            }
        }
    }
    // the object itself may be a usage-like record
    if is_generic_usage_obj(v) && v.get("model").is_some() {
        return Some(v);
    }
    None
}

fn is_generic_usage_obj(v: &Value) -> bool {
    v.is_object()
        && (v.get("prompt_tokens").is_some()
            || v.get("completion_tokens").is_some()
            || (v.get("input_tokens").is_some() && v.get("output_tokens").is_some())
            || v.get("total_tokens").is_some())
}

fn extract_generic_usage(v: &Value) -> Option<(u64, u64, u64, u64, Option<u64>)> {
    let input = if v.get("prompt_tokens").is_some() {
        get_u64(v, "prompt_tokens")
    } else {
        get_u64(v, "input_tokens")
    };
    let output = if v.get("completion_tokens").is_some() {
        get_u64(v, "completion_tokens")
    } else {
        get_u64(v, "output_tokens")
    };
    let cache_read = get_u64(v, "cached_input_tokens") + get_u64(v, "cache_read_input_tokens");
    let cache_write = get_u64(v, "cache_creation_input_tokens");
    let total = v.get("total_tokens").and_then(|x| x.as_u64());
    let has_any = v.get("prompt_tokens").is_some()
        || v.get("completion_tokens").is_some()
        || v.get("input_tokens").is_some()
        || v.get("output_tokens").is_some()
        || v.get("total_tokens").is_some();
    if !has_any {
        return None;
    }
    Some((input, output, cache_read, cache_write, total))
}

fn extract_model(v: &Value) -> Option<String> {
    v.get("model")
        .and_then(|x| x.as_str())
        .or_else(|| {
            v.get("message")
                .and_then(|m| m.get("model"))
                .and_then(|x| x.as_str())
        })
        .or_else(|| {
            v.get("response")
                .and_then(|r| r.get("model"))
                .and_then(|x| x.as_str())
        })
        .map(|s| s.to_string())
}

fn get_u64(v: &Value, key: &str) -> u64 {
    v.get(key).and_then(|x| x.as_u64()).unwrap_or(0)
}

fn extract_day(ts: Option<&Value>) -> Option<String> {
    let s = ts?.as_str()?;
    // try RFC3339 / ISO
    if let Ok(dt) = DateTime::parse_from_rfc3339(s) {
        return Some(dt.with_timezone(&Utc).format("%Y-%m-%d").to_string());
    }
    // try naive "YYYY-MM-DDTHH:MM:SSZ" / common formats
    if s.len() >= 10 {
        let prefix = &s[0..10];
        if NaiveDate::parse_from_str(prefix, "%Y-%m-%d").is_ok() {
            return Some(prefix.to_string());
        }
    }
    None
}

fn system_time_day(t: SystemTime) -> Option<String> {
    let dt: DateTime<Utc> = t.into();
    Some(dt.format("%Y-%m-%d").to_string())
}

pub fn render_text(report: &TokensReport) -> String {
    let mut lines: Vec<String> = Vec::new();
    let bucket_header = match report.by.as_str() {
        "session" => "SESSION",
        "day" => "DAY",
        "file" => "FILE",
        _ => "MODEL",
    };
    let mut bucket_w = bucket_header.len();
    for b in &report.buckets {
        if b.bucket.len() > bucket_w {
            bucket_w = b.bucket.len();
        }
    }
    if "TOTAL".len() > bucket_w {
        bucket_w = "TOTAL".len();
    }
    // cap bucket width to keep table readable
    if bucket_w > 60 {
        bucket_w = 60;
    }

    lines.push(format!(
        "{:<bw$} {:>7} {:>12} {:>12} {:>12} {:>12} {:>12}",
        bucket_header,
        "CALLS",
        "INPUT",
        "OUTPUT",
        "CACHE_READ",
        "CACHE_WRITE",
        "TOTAL",
        bw = bucket_w
    ));
    for b in &report.buckets {
        let name = truncate(&b.bucket, bucket_w);
        lines.push(format!(
            "{:<bw$} {:>7} {:>12} {:>12} {:>12} {:>12} {:>12}",
            name,
            b.calls,
            b.input,
            b.output,
            b.cache_read,
            b.cache_write,
            b.total,
            bw = bucket_w
        ));
    }
    lines.push(format!(
        "{:<bw$} {:>7} {:>12} {:>12} {:>12} {:>12} {:>12}",
        "TOTAL",
        report.totals.calls,
        report.totals.input,
        report.totals.output,
        report.totals.cache_read,
        report.totals.cache_write,
        report.totals.total,
        bw = bucket_w
    ));
    lines.join("\n")
}

fn truncate(s: &str, max: usize) -> String {
    if s.chars().count() <= max {
        return s.to_string();
    }
    if max <= 3 {
        return s.chars().take(max).collect();
    }
    let mut out: String = s.chars().take(max - 3).collect();
    out.push_str("...");
    out
}

pub fn render_json(report: &TokensReport) -> String {
    serde_json::to_string(report).unwrap_or_else(|_| "{}".to_string())
}

pub fn validate_by(by: &str) -> Result<(), String> {
    match by {
        "model" | "session" | "day" | "file" => Ok(()),
        _ => Err(format!(
            "invalid --by value '{}': expected model|session|day|file",
            by
        )),
    }
}

pub fn validate_since(since: &str) -> Result<(), String> {
    if NaiveDate::parse_from_str(since, "%Y-%m-%d").is_ok() {
        Ok(())
    } else {
        Err(format!(
            "invalid --since value '{}': expected YYYY-MM-DD",
            since
        ))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::Write;
    use tempfile::TempDir;

    fn write_file(dir: &Path, name: &str, content: &str) -> PathBuf {
        let p = dir.join(name);
        let mut f = fs::File::create(&p).unwrap();
        f.write_all(content.as_bytes()).unwrap();
        p
    }

    #[test]
    fn claude_format_and_dedupe_by_message_id() {
        let dir = TempDir::new().unwrap();
        let content = r#"
{"type":"assistant","message":{"model":"claude-sonnet","id":"msg_1","usage":{"input_tokens":100,"output_tokens":50,"cache_creation_input_tokens":10,"cache_read_input_tokens":5}},"sessionId":"sess-a","timestamp":"2026-03-01T10:00:00Z"}
{"type":"assistant","message":{"model":"claude-sonnet","id":"msg_1","usage":{"input_tokens":100,"output_tokens":50,"cache_creation_input_tokens":10,"cache_read_input_tokens":5}},"sessionId":"sess-a","timestamp":"2026-03-01T10:00:01Z"}
{"type":"assistant","message":{"model":"claude-sonnet","id":"msg_2","usage":{"input_tokens":20,"output_tokens":10,"cache_creation_input_tokens":0,"cache_read_input_tokens":0}},"sessionId":"sess-a","timestamp":"2026-03-01T10:00:02Z"}
{"type":"user","message":{"role":"user","content":"hi"}}
"#;
        let p = write_file(dir.path(), "claude.jsonl", content);
        let report = collect_tokens(&[p], "model", None).unwrap();
        assert_eq!(report.buckets.len(), 1);
        let b = &report.buckets[0];
        assert_eq!(b.bucket, "claude-sonnet");
        assert_eq!(b.calls, 2, "duplicate msg_1 should be deduped");
        assert_eq!(b.input, 120);
        assert_eq!(b.output, 60);
        assert_eq!(b.cache_write, 10);
        assert_eq!(b.cache_read, 5);
        assert_eq!(b.total, 195);
        assert_eq!(report.totals.calls, 2);
        assert_eq!(report.totals.total, 195);
    }

    #[test]
    fn codex_format_last_and_total_usage() {
        let dir = TempDir::new().unwrap();
        // both last_token_usage (delta) and total_token_usage (cumulative) present -> use last_token_usage
        let content = r#"
{"type":"event_msg","payload":{"type":"token_count","info":{"last_token_usage":{"input_tokens":100,"cached_input_tokens":20,"output_tokens":30,"total_tokens":150},"total_token_usage":{"input_tokens":1000,"cached_input_tokens":200,"output_tokens":300,"total_tokens":1500}}},"timestamp":"2026-03-02T00:00:00Z","session_id":"s1"}
{"type":"event_msg","payload":{"type":"token_count","info":{"last_token_usage":{"input_tokens":50,"cached_input_tokens":5,"output_tokens":10,"total_tokens":65},"total_token_usage":{"input_tokens":1050,"cached_input_tokens":205,"output_tokens":310,"total_tokens":1565}}},"timestamp":"2026-03-02T00:01:00Z","session_id":"s1"}
"#;
        let p = write_file(dir.path(), "codex.jsonl", content);
        let report = collect_tokens(&[p], "model", None).unwrap();
        assert_eq!(report.totals.calls, 2);
        assert_eq!(report.totals.input, 150);
        assert_eq!(report.totals.output, 40);
        assert_eq!(report.totals.cache_read, 25);
        assert_eq!(report.totals.total, 215);
    }

    #[test]
    fn codex_cumulative_only_no_double_count() {
        let dir = TempDir::new().unwrap();
        // only total_token_usage (cumulative) present -> delta from previous
        let content = r#"
{"type":"token_count","info":{"total_token_usage":{"input_tokens":100,"cached_input_tokens":0,"output_tokens":20,"total_tokens":120}},"timestamp":"2026-03-02T00:00:00Z","session_id":"s1"}
{"type":"token_count","info":{"total_token_usage":{"input_tokens":100,"cached_input_tokens":0,"output_tokens":20,"total_tokens":120}},"timestamp":"2026-03-02T00:00:10Z","session_id":"s1"}
{"type":"token_count","info":{"total_token_usage":{"input_tokens":160,"cached_input_tokens":0,"output_tokens":35,"total_tokens":195}},"timestamp":"2026-03-02T00:01:00Z","session_id":"s1"}
"#;
        let p = write_file(dir.path(), "codex-cum.jsonl", content);
        let report = collect_tokens(&[p], "session", None).unwrap();
        assert_eq!(report.totals.calls, 2, "same cumulative should not double count");
        assert_eq!(report.totals.input, 160);
        assert_eq!(report.totals.output, 35);
        assert_eq!(report.totals.total, 195);
    }

    #[test]
    fn generic_prompt_completion() {
        let dir = TempDir::new().unwrap();
        let content = r#"
{"model":"gpt-4o","usage":{"prompt_tokens":300,"completion_tokens":100,"total_tokens":400},"timestamp":"2026-03-03T12:00:00Z","session_id":"chat-1"}
{"model":"gpt-4o","usage":{"prompt_tokens":10,"completion_tokens":5,"total_tokens":15},"timestamp":"2026-03-03T12:01:00Z","session_id":"chat-1"}
"#;
        let p = write_file(dir.path(), "generic.jsonl", content);
        let report = collect_tokens(&[p], "model", None).unwrap();
        assert_eq!(report.buckets.len(), 1);
        let b = &report.buckets[0];
        assert_eq!(b.bucket, "gpt-4o");
        assert_eq!(b.calls, 2);
        assert_eq!(b.input, 310);
        assert_eq!(b.output, 105);
        assert_eq!(b.total, 415);
    }

    #[test]
    fn malformed_lines_skipped() {
        let dir = TempDir::new().unwrap();
        let content = r#"
not json at all
{"broken":
{"type":"assistant","message":{"model":"m1","id":"ok1","usage":{"input_tokens":1,"output_tokens":2}},"sessionId":"s","timestamp":"2026-03-04T00:00:00Z"}

{"usage":"not-an-object"}
"#;
        let p = write_file(dir.path(), "bad.jsonl", content);
        let report = collect_tokens(&[p], "model", None).unwrap();
        assert_eq!(report.totals.calls, 1);
        assert_eq!(report.totals.input, 1);
        assert_eq!(report.totals.output, 2);
    }

    #[test]
    fn missing_and_unreadable_path_handled_gracefully() {
        let dir = TempDir::new().unwrap();
        let missing = dir.path().join("nope.jsonl");
        let missing_dir = dir.path().join("nope_dir");
        let report = collect_tokens(&[missing, missing_dir], "model", None).unwrap();
        assert_eq!(report.totals.calls, 0);
        assert!(report.buckets.is_empty());
    }

    #[test]
    fn json_output_is_valid() {
        let dir = TempDir::new().unwrap();
        let content = r#"{"type":"assistant","message":{"model":"m1","id":"id1","usage":{"input_tokens":1,"output_tokens":2,"cache_creation_input_tokens":3,"cache_read_input_tokens":4}},"sessionId":"s1","timestamp":"2026-03-05T00:00:00Z"}"#;
        let p = write_file(dir.path(), "one.jsonl", content);
        let report = collect_tokens(&[p], "model", None).unwrap();
        let json = render_json(&report);
        let v: serde_json::Value = serde_json::from_str(&json).expect("valid json");
        assert_eq!(v["by"], "model");
        assert!(v["buckets"].is_array());
        assert_eq!(v["totals"]["calls"], 1);
        assert_eq!(v["totals"]["input"], 1);
        assert_eq!(v["totals"]["output"], 2);
        assert_eq!(v["totals"]["cache_read"], 4);
        assert_eq!(v["totals"]["cache_write"], 3);
        assert_eq!(v["totals"]["total"], 10);
    }

    #[test]
    fn totals_math() {
        let dir = TempDir::new().unwrap();
        let content = r#"
{"type":"assistant","message":{"model":"a","id":"1","usage":{"input_tokens":10,"output_tokens":20,"cache_creation_input_tokens":1,"cache_read_input_tokens":2}},"sessionId":"s","timestamp":"2026-03-06T00:00:00Z"}
{"type":"assistant","message":{"model":"b","id":"2","usage":{"input_tokens":30,"output_tokens":40,"cache_creation_input_tokens":3,"cache_read_input_tokens":4}},"sessionId":"s","timestamp":"2026-03-06T00:00:00Z"}
"#;
        let p = write_file(dir.path(), "math.jsonl", content);
        let report = collect_tokens(&[p], "model", None).unwrap();
        assert_eq!(report.totals.calls, 2);
        assert_eq!(report.totals.input, 40);
        assert_eq!(report.totals.output, 60);
        assert_eq!(report.totals.cache_write, 4);
        assert_eq!(report.totals.cache_read, 6);
        assert_eq!(report.totals.total, 110);
    }

    #[test]
    fn group_by_session_day_file() {
        let dir = TempDir::new().unwrap();
        let content = r#"
{"type":"assistant","message":{"model":"m1","id":"1","usage":{"input_tokens":1,"output_tokens":1}},"sessionId":"sA","timestamp":"2026-03-07T00:00:00Z"}
{"type":"assistant","message":{"model":"m1","id":"2","usage":{"input_tokens":2,"output_tokens":2}},"sessionId":"sB","timestamp":"2026-03-08T00:00:00Z"}
"#;
        let p = write_file(dir.path(), "grp.jsonl", content);

        let by_session = collect_tokens(std::slice::from_ref(&p), "session", None).unwrap();
        assert_eq!(by_session.buckets.len(), 2);
        assert_eq!(by_session.buckets[0].bucket, "sA");
        assert_eq!(by_session.buckets[1].bucket, "sB");

        let by_day = collect_tokens(std::slice::from_ref(&p), "day", None).unwrap();
        assert_eq!(by_day.buckets.len(), 2);
        assert_eq!(by_day.buckets[0].bucket, "2026-03-07");
        assert_eq!(by_day.buckets[1].bucket, "2026-03-08");

        let by_file = collect_tokens(&[p], "file", None).unwrap();
        assert_eq!(by_file.buckets.len(), 1);
        assert_eq!(by_file.buckets[0].bucket, "grp.jsonl");
    }

    #[test]
    fn since_filter() {
        let dir = TempDir::new().unwrap();
        let content = r#"
{"type":"assistant","message":{"model":"m1","id":"1","usage":{"input_tokens":1,"output_tokens":1}},"sessionId":"s","timestamp":"2026-03-01T00:00:00Z"}
{"type":"assistant","message":{"model":"m1","id":"2","usage":{"input_tokens":2,"output_tokens":2}},"sessionId":"s","timestamp":"2026-03-05T00:00:00Z"}
{"type":"assistant","message":{"model":"m1","id":"3","usage":{"input_tokens":4,"output_tokens":4}},"sessionId":"s","timestamp":"2026-03-10T00:00:00Z"}
"#;
        let p = write_file(dir.path(), "since.jsonl", content);
        let report = collect_tokens(&[p], "model", Some("2026-03-05")).unwrap();
        assert_eq!(report.totals.calls, 2);
        assert_eq!(report.totals.input, 6);
    }

    #[test]
    fn empty_input() {
        let dir = TempDir::new().unwrap();
        let p = write_file(dir.path(), "empty.jsonl", "");
        let report = collect_tokens(&[p], "model", None).unwrap();
        assert_eq!(report.totals.calls, 0);
        assert!(report.buckets.is_empty());
    }
}
