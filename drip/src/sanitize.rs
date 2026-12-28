use crate::textutil::ascii_lower;

fn strip_control_bytes(text: &str) -> String {
    text.chars()
        .filter(|c| {
            let u = *c as u32;
            !(u < 32 && *c != '\t' && *c != '\n' && *c != '\r') && *c != '\u{7f}'
        })
        .collect()
}

fn scrub_home_paths(text: &str) -> String {
    let mut out = String::new();
    let mut rest = text.to_string();
    loop {
        let home = rest.find("/home/");
        let users = rest.find("/Users/");
        let at = match (home, users) {
            (Some(h), Some(u)) => h.min(u),
            (Some(h), None) => h,
            (None, Some(u)) => u,
            (None, None) => break,
        };
        out.push_str(&rest[..at]);
        out.push_str("~/");
        let prefix_len = if rest[at..].starts_with("/home/") {
            6
        } else {
            7
        };
        let after = at + prefix_len;
        if let Some(slash) = rest[after..].find('/') {
            rest = rest[after + slash + 1..].to_string();
        } else {
            rest = rest[after..].to_string();
        }
    }
    out.push_str(&rest);
    out
}

fn scrub_windows_home_paths(text: &str) -> String {
    let mut out = String::new();
    let lower = ascii_lower(text);
    let mut i = 0;
    let bytes = text.as_bytes();
    while i < bytes.len() {
        if i + 3 < bytes.len()
            && bytes[i].is_ascii_alphabetic()
            && bytes[i + 1] == b':'
            && (bytes[i + 2] == b'\\' || bytes[i + 2] == b'/')
        {
            let rest_low = &lower[i + 3..];
            if rest_low.starts_with("users\\") || rest_low.starts_with("users/") {
                out.push_str("~/");
                let after = i + 3 + 6;
                if after < bytes.len() {
                    if let Some(rel) = text[after..].find(['\\', '/']) {
                        i = after + rel + 1;
                        continue;
                    }
                }
                i = bytes.len();
                continue;
            }
        }
        out.push(text[i..].chars().next().unwrap());
        i += text[i..].chars().next().unwrap().len_utf8();
    }
    out
}

fn is_id_char(b: u8) -> bool {
    b.is_ascii_alphanumeric() || b == b'_'
}

fn redact_sessions(text: &str) -> String {
    let mut out = String::new();
    let b = text.as_bytes();
    let mut i = 0;
    while i < b.len() {
        if i + 4 <= b.len() && &b[i..i + 4] == b"ses_" {
            let left_ok = i == 0 || !is_id_char(b[i - 1]);
            let mut j = i + 4;
            while j < b.len() && is_id_char(b[j]) {
                j += 1;
            }
            if left_ok && j - (i + 4) >= 6 {
                out.push_str("[redacted-session]");
                i = j;
                continue;
            }
        }
        out.push(text[i..].chars().next().unwrap());
        i += text[i..].chars().next().unwrap().len_utf8();
    }
    out
}

fn redact_jwts(text: &str) -> String {
    let mut out = String::new();
    for part in split_keep_ws(text) {
        if part.starts_with("eyJ") && part.matches('.').count() >= 2 && part.len() > 20 {
            out.push_str("[redacted-jwt]");
        } else {
            out.push_str(&part);
        }
    }
    out
}

fn split_keep_ws(text: &str) -> Vec<String> {
    let mut out = Vec::new();
    let mut cur = String::new();
    let mut in_ws = false;
    for c in text.chars() {
        let ws = c.is_whitespace();
        if cur.is_empty() {
            in_ws = ws;
            cur.push(c);
        } else if ws == in_ws {
            cur.push(c);
        } else {
            out.push(std::mem::take(&mut cur));
            in_ws = ws;
            cur.push(c);
        }
    }
    if !cur.is_empty() {
        out.push(cur);
    }
    out
}

fn is_email_local(b: u8) -> bool {
    b.is_ascii_alphanumeric() || matches!(b, b'.' | b'_' | b'+' | b'-')
}

fn is_email_domain(b: u8) -> bool {
    b.is_ascii_alphanumeric() || b == b'.' || b == b'-'
}

fn redact_emails(text: &str) -> String {
    let mut out = String::new();
    let b = text.as_bytes();
    let mut i = 0;
    let mut seg = 0;
    while i < b.len() {
        if b[i] == b'@' {
            let mut left = i;
            while left > seg && is_email_local(b[left - 1]) {
                left -= 1;
            }
            let mut right = i + 1;
            while right < b.len() && is_email_domain(b[right]) {
                right += 1;
            }
            while right > i + 1 && b[right - 1] == b'.' {
                right -= 1;
            }
            if left < i && right > i + 1 && text[i + 1..right].contains('.') {
                out.push_str(&text[seg..left]);
                out.push_str("[redacted-email]");
                seg = right;
                i = right;
                continue;
            }
        }
        i += 1;
    }
    out.push_str(&text[seg..]);
    out
}

fn phone_match_end(text: &str, i: usize) -> Option<usize> {
    let b = text.as_bytes();
    if i > 0 && (b[i - 1].is_ascii_alphanumeric() || b[i - 1] == b'_') {
        return None;
    }
    if b[i] == b'+' {
        if i + 1 >= b.len() || !b[i + 1].is_ascii_digit() {
            return None;
        }
        let mut j = i + 1;
        let mut digits = 0;
        let mut last = i + 1;
        while j < b.len() {
            if b[j].is_ascii_digit() {
                digits += 1;
                j += 1;
                last = j;
            } else if matches!(b[j], b'-' | b'.' | b' ' | b'(' | b')') {
                j += 1;
            } else {
                break;
            }
        }
        if (10..=15).contains(&digits) {
            return Some(last);
        }
        return None;
    }
    None
}

fn redact_phones(text: &str) -> String {
    let mut out = String::new();
    let mut i = 0;
    let mut seg = 0;
    while i < text.len() {
        if let Some(end) = phone_match_end(text, i) {
            out.push_str(&text[seg..i]);
            out.push_str("[redacted-phone]");
            seg = end;
            i = end;
        } else {
            i += 1;
        }
    }
    out.push_str(&text[seg..]);
    out
}

fn redact_prefixes() -> &'static [&'static str] {
    &[
        "ghp_",
        "gho_",
        "ghs_",
        "ghu_",
        "ghr_",
        "github_pat_",
        "xoxb-",
        "akia",
        "begin rsa private key",
        "begin ec private key",
        "begin openssh private key",
        "begin encrypted private key",
        "begin private key",
        "sk-",
        "re_",
        "bearer ",
    ]
}

fn is_wordish(b: u8) -> bool {
    b.is_ascii_alphanumeric() || b == b'_'
}

fn is_delim(b: u8) -> bool {
    matches!(
        b,
        b' ' | b'\t'
            | b'\n'
            | b'\r'
            | b'"'
            | b'\''
            | b'`'
            | b')'
            | b']'
            | b'}'
            | b','
            | b';'
            | b'<'
            | b'>'
            | b'('
            | b'['
    )
}

fn skip_token(text: &str, at: usize) -> usize {
    let b = text.as_bytes();
    let mut i = at;
    while i < b.len() && !is_delim(b[i]) {
        i += 1;
    }
    i
}

fn prefix_match_ok(text: &str, pos: usize, prefix: &str) -> bool {
    let b = text.as_bytes();
    if pos > 0 && is_wordish(b[pos - 1]) {
        return false;
    }
    if prefix == "re_" {
        let start = pos + prefix.len();
        let end = skip_token(text, start);
        let tail = end - start;
        if tail >= 16 {
            return true;
        }
        return tail >= 8
            && text.as_bytes()[start..end]
                .iter()
                .any(|c| c.is_ascii_digit());
    }
    true
}

fn redact_prefix_ci(text: &str, prefix: &str) -> String {
    let low = ascii_lower(text);
    let mut out = String::new();
    let mut seg = 0;
    let mut from = 0;
    while let Some(rel) = low[from..].find(prefix) {
        let pos = from + rel;
        if !prefix_match_ok(text, pos, prefix) {
            from = pos + 1;
            continue;
        }
        out.push_str(&text[seg..pos]);
        out.push_str("[redacted]");
        let end = skip_token(text, pos + prefix.len());
        seg = end;
        from = end;
    }
    out.push_str(&text[seg..]);
    out
}

fn has_source_extension(low: &str) -> bool {
    const EXTS: &[&str] = &[
        ".md", ".json", ".jsonc", ".txt", ".yml", ".yaml", ".toml", ".js", ".ts", ".mjs", ".cjs",
        ".jsx", ".tsx", ".py", ".sh", ".conf", ".ini", ".xml", ".sql", ".html", ".css", ".blood",
        ".plist", ".swift", ".kt", ".java", ".c", ".h", ".cc", ".rs", ".go", ".rb", ".m",
    ];
    EXTS.iter().any(|e| low.ends_with(e))
}

fn is_file_ref_key(low: &str) -> bool {
    low.contains('/') || low.contains('\\') || has_source_extension(low)
}

fn sensitive_key(key: &str) -> bool {
    let low = ascii_lower(key.trim_matches(|c| c == '"' || c == '\'' || c == '\\'));
    if low.is_empty() || is_file_ref_key(&low) {
        return false;
    }
    if [
        "_count", "-count", "_budget", "-budget", "_limit", "-limit", "_usage", "-usage",
    ]
    .iter()
    .any(|s| low.ends_with(s))
    {
        return false;
    }
    if low.contains("token") && !low.contains("tokens") {
        return true;
    }
    if low.contains("password") || low.contains("passwd") || low.contains("secret") {
        return true;
    }
    if low.contains("api_key") || low.contains("apikey") || low.contains("api-key") {
        return true;
    }
    if low.contains("access_key") || low.contains("access-key") {
        return true;
    }
    if low.contains("private_key") || low.contains("private-key") {
        return true;
    }
    if low.contains("authorization") || low.contains("auth_key") || low.contains("auth-key") {
        return true;
    }
    low == "auth"
        || low == "cookie"
        || low == "set-cookie"
        || low.ends_with("-cookie")
        || low == "www-authenticate"
        || low == "x-auth-token"
        || low.contains("credential")
}

fn is_key_char(b: u8) -> bool {
    is_wordish(b) || b == b'-' || b == b'.'
}

fn benign_value(low: &str) -> bool {
    matches!(
        low,
        "" | "ok"
            | "none"
            | "true"
            | "false"
            | "null"
            | "yes"
            | "no"
            | "pending"
            | "unknown"
            | "unset"
            | "empty"
            | "on"
            | "off"
            | "auto"
            | "default"
            | "enabled"
            | "disabled"
            | "required"
            | "optional"
    )
}

fn assignment_end(text: &str, p: usize) -> Option<(usize, usize)> {
    let b = text.as_bytes();
    if p >= b.len() || (b[p] != b'=' && b[p] != b':') {
        return None;
    }
    let mut q = p;
    while q > 0 && (b[q - 1] == b' ' || b[q - 1] == b'\t') {
        q -= 1;
    }
    if q == 0 {
        return None;
    }
    let (replace_start, key_start, key_end) = if b[q - 1] == b'"' || b[q - 1] == b'\'' {
        let quote = b[q - 1];
        let mut k = q - 1;
        let mut found = false;
        while k > 0 {
            k -= 1;
            if b[k] == quote {
                found = true;
                break;
            }
        }
        if !found {
            return None;
        }
        (k, k + 1, q - 1)
    } else {
        let mut k = q;
        while k > 0 && is_key_char(b[k - 1]) {
            k -= 1;
        }
        if k >= q {
            return None;
        }
        (k, k, q)
    };
    if key_end <= key_start {
        return None;
    }
    let raw_key = &text[key_start..key_end];
    if !sensitive_key(raw_key) {
        return None;
    }
    let mut v = p + 1;
    while v < b.len() && (b[v] == b' ' || b[v] == b'\t') {
        v += 1;
    }
    if v >= b.len() || b[v] == b'\n' || b[v] == b'\r' {
        return Some((replace_start, v));
    }
    if b[v] == b'"' || b[v] == b'\'' {
        let quote = b[v];
        let mut end = v + 1;
        while end < b.len() {
            if b[end] == b'\\' {
                end = (end + 2).min(b.len());
            } else if b[end] == quote || b[end] == b'\n' || b[end] == b'\r' {
                end += 1;
                break;
            } else {
                end += 1;
            }
        }
        return Some((replace_start, end));
    }
    let mut end = v;
    while end < b.len() {
        let c = b[end];
        if c == b'\n' || c == b'\r' {
            break;
        }
        if matches!(c, b' ' | b'\t' | b',' | b';' | b'}' | b')' | b'"' | b'\'') {
            break;
        }
        end += 1;
    }
    let value_low = ascii_lower(text[v..end].trim());
    if benign_value(&value_low) {
        return None;
    }
    Some((replace_start, end))
}

fn redact_assignments(text: &str) -> String {
    let mut out = String::new();
    let mut seg = 0;
    let mut i = 0;
    let b = text.as_bytes();
    while i < b.len() {
        if b[i] == b'=' || b[i] == b':' {
            if let Some((start, end)) = assignment_end(text, i) {
                if start >= seg {
                    out.push_str(&text[seg..start]);
                    out.push_str("[redacted]");
                    seg = end;
                    i = end;
                    continue;
                }
            }
        }
        i += 1;
    }
    out.push_str(&text[seg..]);
    out
}

pub fn scrub(text: &str) -> String {
    let mut s = strip_control_bytes(text);
    s = scrub_windows_home_paths(&s);
    s = scrub_home_paths(&s);
    s = redact_sessions(&s);
    s = redact_jwts(&s);
    s = redact_emails(&s);
    s = redact_phones(&s);
    for p in redact_prefixes() {
        s = redact_prefix_ci(&s, p);
    }
    redact_assignments(&s)
}

pub fn is_safe_relative(path: &str) -> bool {
    if path.is_empty() {
        return false;
    }
    if path.starts_with('/') || path.starts_with('~') || path.starts_with('\\') {
        return false;
    }
    if path.contains("..") || path.contains("://") || path.contains('\\') {
        return false;
    }
    if path.contains("/home/") || path.contains("/Users/") {
        return false;
    }
    if path.len() >= 2 && path.as_bytes()[1] == b':' {
        return false;
    }
    true
}

fn contains_session(text: &str) -> bool {
    redact_sessions(text) != text
}

fn contains_jwt(text: &str) -> bool {
    redact_jwts(text) != text
}

fn contains_email(text: &str) -> bool {
    redact_emails(text) != text
}

fn contains_phone(text: &str) -> bool {
    redact_phones(text) != text
}

fn contains_sensitive_prefix(text: &str) -> bool {
    let low = ascii_lower(text);
    for prefix in redact_prefixes() {
        let mut from = 0;
        while let Some(rel) = low[from..].find(prefix) {
            let pos = from + rel;
            if prefix_match_ok(text, pos, prefix) {
                return true;
            }
            from = pos + 1;
        }
    }
    false
}

fn contains_sensitive_assignment(text: &str) -> bool {
    for (i, b) in text.as_bytes().iter().enumerate() {
        if (*b == b'=' || *b == b':') && assignment_end(text, i).is_some() {
            return true;
        }
    }
    false
}

fn contains_windows_home_path(text: &str) -> bool {
    let low = ascii_lower(text);
    low.contains(":\\users\\") || low.contains(":/users/")
}

pub fn is_safe_output(text: &str) -> bool {
    if text.contains("/home/") || text.contains("/Users/") {
        return false;
    }
    if contains_windows_home_path(text) {
        return false;
    }
    if contains_session(text) || contains_jwt(text) || contains_email(text) || contains_phone(text)
    {
        return false;
    }
    if contains_sensitive_assignment(text) || contains_sensitive_prefix(text) {
        return false;
    }
    true
}

pub fn is_safe_reference(text: &str) -> bool {
    if text.contains("/home/") || text.contains("/Users/") || contains_session(text) {
        return false;
    }
    if text.contains('\n') || text.contains('\r') || text.contains('\t') {
        return false;
    }
    if contains_email(text) || contains_sensitive_prefix(text) {
        return false;
    }
    true
}
