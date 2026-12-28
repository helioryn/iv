pub fn ascii_lower(s: &str) -> String {
    s.chars()
        .map(|c| {
            if c.is_ascii_uppercase() {
                c.to_ascii_lowercase()
            } else {
                c
            }
        })
        .collect()
}

fn is_word_byte(b: u8) -> bool {
    b.is_ascii_alphanumeric() || b == b'_'
}

pub fn contains_token_ci(haystack: &str, token: &str) -> bool {
    let h = ascii_lower(haystack);
    let t = ascii_lower(token);
    if t.is_empty() || t.len() > h.len() {
        return false;
    }
    let hb = h.as_bytes();
    let tb = t.as_bytes();
    let last = hb.len() - tb.len();
    for i in 0..=last {
        if hb[i..i + tb.len()] == *tb {
            let left_ok = i == 0 || !is_word_byte(hb[i - 1]);
            let right = i + tb.len();
            let right_ok = right >= hb.len() || !is_word_byte(hb[right]);
            if left_ok && right_ok {
                return true;
            }
        }
    }
    false
}

pub fn limit(s: &str, max: usize) -> String {
    if s.len() <= max {
        return s.to_string();
    }
    let mut cut = max;
    while cut > 0 && !s.is_char_boundary(cut) {
        cut -= 1;
    }
    format!("{}...", &s[..cut])
}

pub fn collapse_ws(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    let mut pending = false;
    for c in s.chars() {
        if c == ' ' || c == '\t' || c == '\n' || c == '\r' {
            if !out.is_empty() {
                pending = true;
            }
        } else {
            if pending {
                out.push(' ');
                pending = false;
            }
            out.push(c);
        }
    }
    out
}

pub fn basename(path: &str) -> String {
    path.rsplit('/').next().unwrap_or(path).to_string()
}

pub fn basename_no_md(path: &str) -> String {
    let name = basename(path);
    name.strip_suffix(".md").unwrap_or(&name).to_string()
}

pub fn expand_home(path: &str, home: &str) -> String {
    if path == "~" {
        return home.to_string();
    }
    if let Some(rest) = path.strip_prefix("~/") {
        return format!("{home}/{rest}");
    }
    path.to_string()
}

pub fn pad4(n: u64) -> String {
    format!("{n:04}")
}

fn is_stopword(w: &str) -> bool {
    if w.len() < 2 {
        return true;
    }
    matches!(
        w,
        "the"
            | "and"
            | "for"
            | "with"
            | "from"
            | "that"
            | "this"
            | "into"
            | "over"
            | "under"
            | "onto"
            | "via"
            | "each"
            | "not"
            | "are"
            | "was"
            | "were"
            | "has"
            | "have"
            | "had"
            | "its"
            | "our"
            | "your"
            | "their"
            | "all"
            | "any"
            | "only"
            | "when"
            | "then"
            | "than"
            | "also"
            | "more"
            | "most"
            | "less"
            | "new"
            | "one"
            | "two"
            | "but"
            | "can"
            | "will"
            | "should"
            | "would"
            | "could"
            | "about"
            | "after"
            | "before"
            | "every"
            | "other"
            | "some"
            | "such"
            | "them"
            | "they"
            | "these"
            | "those"
            | "what"
            | "which"
            | "while"
            | "within"
            | "without"
            | "per"
            | "out"
            | "off"
            | "yes"
            | "use"
            | "using"
            | "used"
            | "add"
            | "added"
            | "run"
            | "runs"
            | "make"
            | "made"
            | "keep"
            | "keeps"
            | "kept"
            | "still"
            | "just"
            | "now"
            | "here"
            | "there"
            | "how"
            | "why"
            | "who"
            | "may"
            | "might"
            | "must"
            | "need"
            | "needs"
            | "needed"
            | "where"
            | "to"
            | "of"
            | "on"
            | "in"
            | "by"
            | "is"
            | "it"
            | "as"
            | "at"
            | "be"
            | "or"
            | "an"
            | "if"
            | "no"
            | "so"
            | "we"
            | "do"
            | "up"
            | "id"
            | "ids"
            | "a"
            | "i"
    )
}

pub fn keywords(text: &str, max: usize) -> Vec<String> {
    let mut out = Vec::new();
    let mut seen = std::collections::HashSet::new();
    let mut cur = String::new();
    let bytes = text.as_bytes();
    for i in 0..=bytes.len() {
        let is_word = i < bytes.len() && is_word_byte(bytes[i]);
        if is_word {
            let b = bytes[i];
            cur.push(if b.is_ascii_uppercase() {
                (b + 32) as char
            } else {
                b as char
            });
        } else if !cur.is_empty() {
            let w = std::mem::take(&mut cur);
            let all_digits = w.bytes().all(|b| b.is_ascii_digit());
            if !all_digits && !is_stopword(&w) && out.len() < max && seen.insert(w.clone()) {
                out.push(w);
            }
        }
    }
    out
}

pub fn task_ids(text: &str, exclude: &str) -> Vec<String> {
    let mut out = Vec::new();
    let mut seen = std::collections::HashSet::new();
    let b = text.as_bytes();
    let mut i = 0;
    while i + 4 < b.len() {
        if b[i] == b'T' && b[i + 1] == b'-' && b[i + 2].is_ascii_digit() {
            let left_ok = i == 0 || !is_word_byte(b[i - 1]);
            let mut j = i + 2;
            let mut digits = 0;
            while j < b.len() && digits < 8 && b[j].is_ascii_digit() {
                digits += 1;
                j += 1;
            }
            if left_ok && digits == 8 && j < b.len() && b[j] == b'-' {
                j += 1;
                let num_start = j;
                while j < b.len() && j - num_start < 4 && b[j].is_ascii_digit() {
                    j += 1;
                }
                let right_ok = j > num_start && (j >= b.len() || !is_word_byte(b[j]));
                if right_ok {
                    let id = text[i..j].to_string();
                    if id != exclude && seen.insert(id.clone()) {
                        out.push(id);
                    }
                }
            }
        }
        i += 1;
    }
    out
}

pub fn fnv1a64(bytes: &[u8]) -> u64 {
    let mut h = 0xcbf29ce484222325u64;
    for b in bytes {
        h ^= u64::from(*b);
        h = h.wrapping_mul(0x100000001b3);
    }
    h
}

pub fn hex16(n: u64) -> String {
    format!("{n:016x}")
}
