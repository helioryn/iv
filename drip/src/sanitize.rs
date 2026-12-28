//! Privacy boundary for everything IV emits: home paths (POSIX, Windows and UNC) become `~/...`,
//! session ids, JWTs, credential-like tokens/assignments, email addresses and phone-like
//! numbers are redacted, raw control bytes are stripped, receipts are source-relative.

use crate::textutil::{ascii_lower, collapse_ws};

fn find_from(s: &str, needle: &str, from: usize) -> Option<usize> {
    if from > s.len() {
        return None;
    }
    let mut from = from;
    while !s.is_char_boundary(from) {
        from += 1;
    }
    s[from..].find(needle).map(|i| from + i)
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

fn skip_token(s: &[u8], at: usize) -> usize {
    let mut i = at;
    while i < s.len() && !is_delim(s[i]) {
        i += 1;
    }
    i
}

/// Replace every match found by scanning `needle` occurrences with `replacement`.
fn replace_matches(
    text: &str,
    hay: &str,
    needle: &str,
    replacement: &str,
    matcher: impl Fn(usize) -> Option<usize>,
) -> String {
    let mut out = String::with_capacity(text.len());
    let mut seg = 0;
    let mut from = 0;
    while let Some(pos) = find_from(hay, needle, from) {
        match matcher(pos) {
            Some(end) => {
                out.push_str(&text[seg..pos]);
                out.push_str(replacement);
                seg = end;
                from = end;
            }
            None => from = pos + 1,
        }
    }
    out.push_str(&text[seg..]);
    out
}

fn any_match(hay: &str, needle: &str, matcher: impl Fn(usize) -> bool) -> bool {
    let mut from = 0;
    while let Some(pos) = find_from(hay, needle, from) {
        if matcher(pos) {
            return true;
        }
        from = pos + 1;
    }
    false
}

/// Replace every match found by a byte-by-byte scan.
fn replace_scan(
    text: &str,
    replacement: &str,
    matcher: impl Fn(&[u8], usize) -> Option<usize>,
) -> String {
    let b = text.as_bytes();
    let mut out = String::with_capacity(text.len());
    let mut seg = 0;
    let mut i = 0;
    while i < b.len() {
        match matcher(b, i) {
            Some(end) => {
                out.push_str(&text[seg..i]);
                out.push_str(replacement);
                seg = end;
                i = end;
            }
            None => i += 1,
        }
    }
    out.push_str(&text[seg..]);
    out
}

fn any_scan(text: &str, matcher: impl Fn(&[u8], usize) -> bool) -> bool {
    let b = text.as_bytes();
    (0..b.len()).any(|i| matcher(b, i))
}

// --- home paths ---

fn scrub_home_paths(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    let mut rest = text;
    loop {
        let home = rest.find("/home/");
        let users = rest.find("/Users/");
        let at = match (home, users) {
            (Some(h), Some(u)) => h.min(u),
            (Some(h), None) => h,
            (None, Some(u)) => u,
            (None, None) => break,
        };
        let prefix_len = if rest[at..].starts_with("/home/") {
            6
        } else {
            7
        };
        out.push_str(&rest[..at]);
        out.push_str("~/");
        let after = at + prefix_len;
        rest = match rest[after..].find('/') {
            Some(s) => &rest[after + s + 1..],
            // No trailing slash: keep the rest of the text instead of truncating it.
            None => &rest[after..],
        };
        // `~/home/...` would read as another home path, so drop that component too.
        while let Some(tail) = rest
            .strip_prefix("home/")
            .or_else(|| rest.strip_prefix("Users/"))
        {
            rest = match tail.find('/') {
                Some(s) => &tail[s + 1..],
                None => tail,
            };
        }
    }
    out.push_str(rest);
    // Windows and UNC replacements can leave the same `~/home/...` shape.
    while let Some(at) = ["~/home/", "~/Users/"]
        .iter()
        .filter_map(|p| out.find(p))
        .min()
    {
        let tail_at = at + out[at + 2..].find('/').unwrap_or(0) + 3;
        let tail = &out[tail_at..];
        let cut = tail.find('/').map_or(tail_at, |s| tail_at + s + 1);
        out.replace_range(at + 2..cut, "");
    }
    out
}

fn is_path_sep(b: u8) -> bool {
    b == b'\\' || b == b'/'
}

/// End just past a separator at `pos`: `/`, `\`, or the JSON-escaped `\\`.
fn sep_end(s: &[u8], pos: usize) -> Option<usize> {
    match *s.get(pos)? {
        b'/' => Some(pos + 1),
        b'\\' => {
            if s.get(pos + 1) == Some(&b'\\') {
                Some(pos + 2)
            } else {
                Some(pos + 1)
            }
        }
        _ => None,
    }
}

fn users_at(s: &[u8], at: usize) -> bool {
    s.get(at..at + 5)
        .is_some_and(|w| w.eq_ignore_ascii_case(b"users"))
}

/// Resume index after `Users<sep><user><sep>`, or at the user name when no separator follows.
fn user_component_end(s: &[u8], users_pos: usize) -> Option<usize> {
    if !users_at(s, users_pos) {
        return None;
    }
    let user_start = sep_end(s, users_pos + 5)?;
    let mut j = user_start;
    while j < s.len() && !is_path_sep(s[j]) {
        j += 1;
    }
    Some(sep_end(s, j).unwrap_or(user_start))
}

fn win_home_match(s: &[u8], pos: usize) -> Option<usize> {
    if pos + 3 > s.len() || !s[pos].is_ascii_alphabetic() || s[pos + 1] != b':' {
        return None;
    }
    user_component_end(s, sep_end(s, pos + 2)?)
}

/// End just past a UNC lead: `\\` or `//`, or the doubled JSON-escaped form.
fn unc_prefix_end(s: &[u8], pos: usize) -> Option<usize> {
    let b = *s.get(pos)?;
    if !is_path_sep(b) || s.get(pos + 1) != Some(&b) {
        return None;
    }
    if s.get(pos + 2) == Some(&b) {
        if s.get(pos + 3) == Some(&b) && s.get(pos + 4) != Some(&b) {
            return Some(pos + 4);
        }
        return None;
    }
    Some(pos + 2)
}

fn unc_home_match(s: &[u8], pos: usize) -> Option<usize> {
    if pos > 0 {
        let prev = s[pos - 1];
        if is_wordish(prev) || prev == b':' || is_path_sep(prev) {
            return None;
        }
    }
    let server_start = unc_prefix_end(s, pos)?;
    let mut j = server_start;
    while j < s.len() && !is_path_sep(s[j]) {
        j += 1;
    }
    if j == server_start {
        return None;
    }
    user_component_end(s, sep_end(s, j)?)
}

fn windows_home_match(s: &[u8], pos: usize) -> Option<usize> {
    win_home_match(s, pos).or_else(|| unc_home_match(s, pos))
}

fn scrub_windows_home_paths(text: &str) -> String {
    replace_scan(text, "~/", windows_home_match)
}

pub fn contains_windows_home_path(text: &str) -> bool {
    any_scan(text, |s, i| windows_home_match(s, i).is_some())
}

// --- credential prefixes ---

const PREFIXES: &[&str] = &[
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
];

fn prefix_match_ok(s: &[u8], pos: usize, prefix: &str) -> bool {
    if pos > 0 && is_wordish(s[pos - 1]) {
        return false;
    }
    if prefix == "re_" {
        let start = pos + prefix.len();
        let end = skip_token(s, start);
        let tail = end - start;
        return tail >= 16 || (tail >= 8 && s[start..end].iter().any(u8::is_ascii_digit));
    }
    true
}

/// End of a PEM private-key block: through the matching `END ... PRIVATE KEY` marker line.
fn pem_end(s: &[u8], low: &str, pos: usize, prefix: &str) -> usize {
    let needle = format!("end {}", &prefix[6..]);
    match find_from(low, &needle, pos + prefix.len()) {
        Some(at) => {
            let mut i = at + needle.len();
            while i < s.len() && matches!(s[i], b'-' | b' ' | b'\t') {
                i += 1;
            }
            i
        }
        None => s.len(),
    }
}

fn redact_prefix_ci(text: &str, prefix: &str) -> String {
    let low = ascii_lower(text);
    if !low.contains(prefix) {
        return text.to_string();
    }
    let s = text.as_bytes();
    let pem = prefix.starts_with("begin ") && prefix.ends_with("private key");
    replace_matches(text, &low, prefix, "[redacted]", |pos| {
        if !prefix_match_ok(s, pos, prefix) {
            None
        } else if pem {
            Some(pem_end(s, &low, pos, prefix))
        } else {
            Some(skip_token(s, pos + prefix.len()))
        }
    })
}

fn contains_sensitive_prefix(text: &str) -> bool {
    let low = ascii_lower(text);
    let s = text.as_bytes();
    PREFIXES
        .iter()
        .any(|p| any_match(&low, p, |pos| prefix_match_ok(s, pos, p)))
}

// --- sessions ---

fn session_match_end(s: &[u8], pos: usize) -> Option<usize> {
    if pos > 0 && is_wordish(s[pos - 1]) {
        return None;
    }
    let start = pos + 4;
    let mut i = start;
    while i < s.len() && is_wordish(s[i]) {
        i += 1;
    }
    (i - start >= 6).then_some(i)
}

fn redact_sessions(text: &str) -> String {
    let s = text.as_bytes();
    replace_matches(text, text, "ses_", "[redacted-session]", |p| {
        session_match_end(s, p)
    })
}

pub fn contains_session(text: &str) -> bool {
    let s = text.as_bytes();
    any_match(text, "ses_", |p| session_match_end(s, p).is_some())
}

// --- JWTs ---

fn is_base64url(b: u8) -> bool {
    b.is_ascii_alphanumeric() || b == b'-' || b == b'_'
}

fn jwt_match_end(s: &[u8], pos: usize) -> Option<usize> {
    if pos > 0 {
        let prev = s[pos - 1];
        if is_wordish(prev) || prev == b'-' || prev == b'.' {
            return None;
        }
    }
    let mut i = pos;
    for seg in 0..3 {
        let start = i;
        while i < s.len() && is_base64url(s[i]) {
            i += 1;
        }
        if i - start < 4 {
            return None;
        }
        if seg < 2 {
            if s.get(i) != Some(&b'.') {
                return None;
            }
            i += 1;
        }
    }
    Some(i)
}

fn redact_jwts(text: &str) -> String {
    let s = text.as_bytes();
    replace_matches(text, text, "eyJ", "[redacted]", |p| jwt_match_end(s, p))
}

pub fn contains_jwt(text: &str) -> bool {
    let s = text.as_bytes();
    any_match(text, "eyJ", |p| jwt_match_end(s, p).is_some())
}

// --- emails ---

fn is_email_local(b: u8) -> bool {
    is_wordish(b) || matches!(b, b'.' | b'%' | b'+' | b'-')
}

fn is_email_domain_char(b: u8) -> bool {
    is_wordish(b) || b == b'.' || b == b'-'
}

fn is_email_domain(d: &[u8]) -> bool {
    if d.is_empty() || d[0] == b'.' || d[d.len() - 1] == b'.' || d.contains(&b'@') {
        return false;
    }
    if d.windows(2).any(|w| w == b"..") {
        return false;
    }
    let Some(dot) = d.iter().rposition(|&b| b == b'.') else {
        return false;
    };
    let tld = &d[dot + 1..];
    tld.len() >= 2 && tld.iter().all(u8::is_ascii_alphabetic)
}

fn email_at(s: &[u8], i: usize, floor: usize) -> Option<(usize, usize)> {
    let mut left = i;
    while left > floor && is_email_local(s[left - 1]) {
        left -= 1;
    }
    let mut right = i + 1;
    while right < s.len() && is_email_domain_char(s[right]) {
        right += 1;
    }
    while right > i + 1 && s[right - 1] == b'.' {
        right -= 1;
    }
    (left < i && right > i + 1 && is_email_domain(&s[i + 1..right])).then_some((left, right))
}

fn redact_emails(text: &str) -> String {
    let s = text.as_bytes();
    let mut out = String::with_capacity(text.len());
    let mut seg = 0;
    let mut i = 0;
    while i < s.len() {
        if s[i] == b'@' {
            if let Some((left, right)) = email_at(s, i, seg) {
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

pub fn contains_email(text: &str) -> bool {
    any_scan(text, |s, i| s[i] == b'@' && email_at(s, i, 0).is_some())
}

// --- phones ---

fn digits_at(s: &[u8], at: usize, n: usize) -> bool {
    s.get(at..at + n)
        .is_some_and(|d| d.iter().all(u8::is_ascii_digit))
}

fn phone_sep(b: u8) -> bool {
    matches!(b, b'-' | b'.' | b' ')
}

fn bounded_end(s: &[u8], end: usize) -> Option<usize> {
    if end < s.len() && is_wordish(s[end]) {
        None
    } else {
        Some(end)
    }
}

fn match_3_4(s: &[u8], at: usize) -> Option<usize> {
    if at + 8 > s.len() || !digits_at(s, at, 3) || !phone_sep(s[at + 3]) || !digits_at(s, at + 4, 4)
    {
        return None;
    }
    bounded_end(s, at + 8)
}

fn match_3_3_4(s: &[u8], at: usize) -> Option<usize> {
    if at + 12 > s.len()
        || !digits_at(s, at, 3)
        || !phone_sep(s[at + 3])
        || !digits_at(s, at + 4, 3)
        || !phone_sep(s[at + 7])
        || !digits_at(s, at + 8, 4)
    {
        return None;
    }
    bounded_end(s, at + 12)
}

fn phone_match_end(s: &[u8], i: usize) -> Option<usize> {
    let b = s[i];
    if !(b == b'+' || b == b'(' || b.is_ascii_digit()) {
        return None;
    }
    if i > 0 && is_wordish(s[i - 1]) {
        return None;
    }
    let n = s.len();
    match b {
        b'+' => {
            if !s.get(i + 1).is_some_and(u8::is_ascii_digit) {
                return None;
            }
            let mut j = i + 1;
            let mut digits = 0;
            let mut last_end = i + 1;
            while j < n {
                let c = s[j];
                if c.is_ascii_digit() {
                    digits += 1;
                    j += 1;
                    last_end = j;
                } else if phone_sep(c) || c == b'(' || c == b')' {
                    j += 1;
                } else {
                    break;
                }
            }
            (10..=15).contains(&digits).then_some(last_end)
        }
        b'(' => {
            if i + 5 > n || !digits_at(s, i + 1, 3) || s[i + 4] != b')' {
                return None;
            }
            let k = i + 5;
            let k2 = if s.get(k).is_some_and(|&c| phone_sep(c)) {
                k + 1
            } else {
                k
            };
            match_3_4(s, k2)
        }
        _ => match_3_3_4(s, i),
    }
}

fn redact_phones(text: &str) -> String {
    replace_scan(text, "[redacted-phone]", phone_match_end)
}

pub fn contains_phone(text: &str) -> bool {
    any_scan(text, |s, i| phone_match_end(s, i).is_some())
}

// --- key/value assignments ---

fn is_key_char(b: u8) -> bool {
    is_wordish(b) || b == b'-' || b == b'.'
}

const SOURCE_EXTS: &[&str] = &[
    ".md", ".json", ".jsonc", ".txt", ".yml", ".yaml", ".toml", ".js", ".ts", ".mjs", ".cjs",
    ".jsx", ".tsx", ".py", ".sh", ".conf", ".ini", ".xml", ".sql", ".html", ".css", ".blood",
    ".plist", ".swift", ".kt", ".java", ".c", ".h", ".cc", ".rs", ".go", ".rb", ".m",
];

const COUNTER_SUFFIXES: &[&str] = &[
    "_count", "-count", "_budget", "-budget", "_limit", "-limit", "_usage", "-usage",
];

const SENSITIVE_PARTS: &[&str] = &[
    "password",
    "passwd",
    "secret",
    "api_key",
    "apikey",
    "api-key",
    "access_key",
    "access-key",
    "private_key",
    "private-key",
    "authorization",
    "auth_key",
    "auth-key",
    "credential",
];

fn sensitive_key(low: &str) -> bool {
    if low.is_empty() || low.contains('/') || low.contains('\\') {
        return false;
    }
    if SOURCE_EXTS.iter().any(|e| low.ends_with(e)) {
        return false;
    }
    if COUNTER_SUFFIXES.iter().any(|c| low.ends_with(c)) {
        return false;
    }
    if low.contains("token") && !low.contains("tokens") {
        return true;
    }
    SENSITIVE_PARTS.iter().any(|p| low.contains(p))
        || matches!(low, "auth" | "cookie" | "www-authenticate")
        || low.ends_with("-cookie")
}

fn is_header_key(low: &str) -> bool {
    low.contains("authorization")
        || low.ends_with("-cookie")
        || matches!(
            low,
            "cookie" | "x-api-key" | "www-authenticate" | "x-auth-token"
        )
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
            | "not"
            | "really"
            | "na"
            | "n/a"
            | "unknown"
            | "unset"
            | "empty"
            | "maybe"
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

fn line_end(s: &[u8], mut p: usize) -> usize {
    while p < s.len() && s[p] != b'\n' && s[p] != b'\r' {
        p += 1;
    }
    p
}

fn next_line_start(s: &[u8], mut p: usize) -> usize {
    if s.get(p) == Some(&b'\r') {
        p += 1;
    }
    if s.get(p) == Some(&b'\n') {
        p += 1;
    }
    p
}

/// End of a YAML block scalar or indented continuation following `v`.
fn block_scalar_end(s: &[u8], v: usize, key_indent: usize) -> usize {
    let n = s.len();
    let pos = line_end(s, v);
    if pos >= n {
        return n;
    }
    let mut body_end = v;
    let mut lp = next_line_start(s, pos);
    while lp < n {
        let le = line_end(s, lp);
        let mut k = lp;
        while k < le && (s[k] == b' ' || s[k] == b'\t') {
            k += 1;
        }
        if k < le {
            if k - lp <= key_indent {
                break;
            }
            body_end = le;
        }
        lp = next_line_start(s, le);
    }
    body_end
}

fn assignment_end(text: &str, p: usize) -> Option<(usize, usize)> {
    let s = text.as_bytes();
    let n = s.len();
    let mut q = p;
    while q > 0 && (s[q - 1] == b' ' || s[q - 1] == b'\t') {
        q -= 1;
    }
    if q == 0 {
        return None;
    }
    let last = s[q - 1];
    let (replace_start, key_start, key_end) = if last == b'"' || last == b'\'' {
        let k = s[..q - 1].iter().rposition(|&c| c == last)?;
        (k, k + 1, q - 1)
    } else {
        let mut k = q;
        while k > 0 && is_key_char(s[k - 1]) {
            k -= 1;
        }
        (k, k, q)
    };
    if key_end <= key_start {
        return None;
    }
    let raw_key = text[key_start..key_end].trim_end_matches(['\\', '"']);
    let key_low = ascii_lower(raw_key);
    if !sensitive_key(&key_low) {
        return None;
    }
    let line_start = s[..replace_start]
        .iter()
        .rposition(|&c| c == b'\n')
        .map_or(0, |i| i + 1);
    let key_indent = replace_start - line_start;
    let mut v = p + 1;
    while v < n && (s[v] == b' ' || s[v] == b'\t') {
        v += 1;
    }
    if v >= n || matches!(s[v], b'\n' | b'\r' | b'|' | b'>') {
        return Some((replace_start, block_scalar_end(s, v, key_indent)));
    }
    let first = s[v];
    if first == b'"' || first == b'\'' {
        let mut end = v + 1;
        while end < n {
            let c = s[end];
            if c == b'\\' {
                end = (end + 2).min(n);
            } else if c == first {
                end += 1;
                break;
            } else if c == b'\n' || c == b'\r' {
                break;
            } else {
                end += 1;
            }
        }
        while !text.is_char_boundary(end) {
            end += 1;
        }
        return Some((replace_start, end));
    }
    let header = is_header_key(&key_low);
    let mut end = v;
    while end < n {
        let c = s[end];
        if c == b'\n' || c == b'\r' {
            break;
        }
        if !header && matches!(c, b' ' | b'\t' | b',' | b';' | b'}' | b')' | b'"' | b'\'') {
            break;
        }
        end += 1;
    }
    if benign_value(&ascii_lower(&collapse_ws(&text[v..end]))) {
        return None;
    }
    Some((replace_start, end))
}

fn redact_assignments(text: &str) -> String {
    let s = text.as_bytes();
    let mut out = String::with_capacity(text.len());
    let mut seg = 0;
    let mut i = 0;
    while i < s.len() {
        if s[i] == b'=' || s[i] == b':' {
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

pub fn contains_sensitive_assignment(text: &str) -> bool {
    any_scan(text, |s, i| {
        (s[i] == b'=' || s[i] == b':') && assignment_end(text, i).is_some()
    })
}

fn strip_control_bytes(text: &str) -> String {
    text.chars()
        .filter(|&c| {
            let c = c as u32;
            !((c < 32 && c != 9 && c != 10 && c != 13) || c == 127)
        })
        .collect()
}

fn multiline_spans(text: &str) -> Vec<(usize, usize)> {
    let mut spans: Vec<(usize, usize)> = Vec::new();
    let low = ascii_lower(text);
    let s = text.as_bytes();
    for p in PREFIXES.iter().filter(|p| p.starts_with("begin ")) {
        let mut from = 0;
        while let Some(pos) = find_from(&low, p, from) {
            if prefix_match_ok(s, pos, p) {
                let end = pem_end(s, &low, pos, p);
                spans.push((pos, end));
                from = end;
            } else {
                from = pos + 1;
            }
        }
    }
    for (i, &b) in s.iter().enumerate() {
        if b == b'=' || b == b':' {
            for (start, end) in [assignment_end(text, i), bold_block_end(text, i)]
                .into_iter()
                .flatten()
            {
                if s[start..end].contains(&b'\n') {
                    spans.push((start, end));
                }
            }
        }
    }
    spans.sort_unstable();
    spans
}

/// A markdown bold key (`**Password:** |`) followed by a block scalar or indented continuation.
fn bold_block_end(text: &str, p: usize) -> Option<(usize, usize)> {
    let s = text.as_bytes();
    let after = text[p + 1..].strip_prefix("**")?;
    let key_end = p;
    let mut k = key_end;
    while k > 0 && is_key_char(s[k - 1]) {
        k -= 1;
    }
    if k == key_end || !text[..k].ends_with("**") || !sensitive_key(&ascii_lower(&text[k..key_end]))
    {
        return None;
    }
    let mut v = text.len() - after.len();
    while v < s.len() && (s[v] == b' ' || s[v] == b'\t') {
        v += 1;
    }
    if v >= s.len() || !matches!(s[v], b'\n' | b'\r' | b'|' | b'>') {
        return None;
    }
    let line_start = s[..k]
        .iter()
        .rposition(|&c| c == b'\n')
        .map_or(0, |i| i + 1);
    let indent = s[line_start..]
        .iter()
        .take_while(|&&c| c == b' ' || c == b'\t')
        .count();
    Some((k - 2, block_scalar_end(s, v, indent)))
}

fn apply_mask(text: &str, spans: Vec<(usize, usize)>) -> String {
    let mut out = String::with_capacity(text.len());
    let mut seg = 0;
    for (start, end) in spans {
        if end <= seg {
            continue;
        }
        let start = start.max(seg);
        out.push_str(&text[seg..start]);
        let masked = text[start..end]
            .split('\n')
            .map(|l| if l.trim().is_empty() { l } else { "[redacted]" })
            .collect::<Vec<_>>()
            .join("\n");
        out.push_str(&masked);
        seg = end;
    }
    out.push_str(&text[seg..]);
    out
}

fn is_control(c: char) -> bool {
    let c = c as u32;
    (c < 32 && c != 9 && c != 10 && c != 13) || c == 127
}

/// Strip control bytes and redact secrets that span several lines (PEM bodies, YAML block
/// scalars and indented continuations) while keeping the line count, so readers that split or
/// join lines cannot miss their bodies.
pub fn mask_multiline_secrets(text: &str) -> String {
    let mut base = text.to_string();
    if text.chars().any(is_control) {
        // A control byte may separate a marker from the text before it.
        let spaced: String = text
            .chars()
            .map(|c| if is_control(c) { ' ' } else { c })
            .collect();
        // Control bytes are one byte wide, so the spans index the original text.
        let spans = multiline_spans(&spaced);
        base = strip_control_bytes(&apply_mask(text, spans));
    }
    let spans = multiline_spans(&base);
    if spans.is_empty() {
        base
    } else {
        apply_mask(&base, spans)
    }
}

pub fn scrub(text: &str) -> String {
    let mut s = strip_control_bytes(text);
    s = scrub_windows_home_paths(&s);
    s = scrub_home_paths(&s);
    s = redact_sessions(&s);
    s = redact_jwts(&s);
    s = redact_emails(&s);
    s = redact_phones(&s);
    s = redact_prefix_ci(&s, "bearer ");
    for p in PREFIXES {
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
    !(path.len() >= 2 && path.as_bytes()[1] == b':')
}

pub fn is_safe_output(text: &str) -> bool {
    !(text.contains("/home/")
        || text.contains("/Users/")
        || contains_windows_home_path(text)
        || contains_session(text)
        || contains_jwt(text)
        || contains_email(text)
        || contains_phone(text)
        || contains_sensitive_assignment(text)
        || contains_sensitive_prefix(text))
}

/// Structural safety for receipt references. Deliberately skips the assignment heuristic so
/// paths such as `work/notes/token-budget.md` stay valid citations.
pub fn is_safe_reference(text: &str) -> bool {
    !(text.contains("/home/")
        || text.contains("/Users/")
        || contains_session(text)
        || text.contains(['\n', '\r', '\t'])
        || contains_email(text)
        || contains_sensitive_prefix(text))
}
