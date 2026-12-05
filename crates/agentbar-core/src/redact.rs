//! Hide things that look like secrets before they are shown or logged.

/// Replace API keys, tokens and passwords with "[hidden]".
pub fn redact(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    let mut words = text.split_inclusive(|c: char| c.is_whitespace() || c == '"' || c == '\'');
    let mut hide_next = false;
    for w in &mut words {
        let (body, sep) = split_trailing(w);
        if hide_next && matches!(body.to_ascii_lowercase().as_str(), "bearer" | "basic" | "token") {
            out.push_str(w); // "Authorization: Bearer <token>": the token is the next word
            continue;
        }
        if hide_next && !body.is_empty() {
            out.push_str("[hidden]");
            out.push_str(sep);
            hide_next = false;
            continue;
        }
        let lower = body.to_ascii_lowercase();
        if let Some(eq) = body.find(['=', ':']) {
            let key = lower[..eq].trim_start_matches(['-', '$']);
            if is_secret_name(key) && eq + 1 < body.len() {
                out.push_str(&body[..=eq]);
                out.push_str("[hidden]");
                out.push_str(sep);
                continue;
            }
            if is_secret_name(key) && eq + 1 == body.len() {
                hide_next = true; // "password: hunter2"
            }
        }
        if looks_like_key(body) {
            out.push_str("[hidden]");
        } else {
            out.push_str(body);
        }
        out.push_str(sep);
        if matches!(lower.as_str(), "bearer" | "--password" | "-p" | "--token") {
            hide_next = true;
        }
    }
    hide_embedded(&out)
}

const PREFIXES: [&str; 9] = ["sk-", "sk_live_", "ghp_", "gho_", "github_pat_", "xoxb-", "xoxp-", "AKIA", "AIza"];

/// Keys inside other text, e.g. "https://ghp_...@github.com".
fn hide_embedded(text: &str) -> String {
    let mut out = text.to_string();
    for p in PREFIXES {
        let mut from = 0;
        while let Some(pos) = out[from..].find(p).map(|i| i + from) {
            let end = out[pos..]
                .find(|c: char| !(c.is_ascii_alphanumeric() || c == '-' || c == '_'))
                .map(|i| i + pos)
                .unwrap_or(out.len());
            let boundary = pos == 0 || !out[..pos].ends_with(|c: char| c.is_ascii_alphanumeric());
            if boundary && end - pos >= p.len() + 12 {
                out.replace_range(pos..end, "[hidden]");
                from = pos + "[hidden]".len();
            } else {
                from = pos + p.len();
            }
        }
    }
    out
}

fn split_trailing(w: &str) -> (&str, &str) {
    let end = w.trim_end_matches(|c: char| c.is_whitespace() || c == '"' || c == '\'').len();
    (&w[..end], &w[end..])
}

pub fn is_secret_name(key: &str) -> bool {
    ["password", "passwd", "pwd", "secret", "token", "api_key", "apikey", "api-key", "authorization",
     "access_key", "private_key", "client_secret"]
        .iter()
        .any(|s| key.ends_with(s))
}

fn looks_like_key(w: &str) -> bool {
    let w = w.trim_matches(|c: char| !c.is_ascii_alphanumeric() && c != '-' && c != '_');
    PREFIXES.iter().any(|p| w.starts_with(p) && w.len() >= p.len() + 12)
        || (w.len() >= 32 && w.chars().all(|c| c.is_ascii_alphanumeric() || c == '-' || c == '_')
            && w.chars().any(|c| c.is_ascii_digit()) && w.chars().any(|c| c.is_ascii_uppercase())
            && w.chars().any(|c| c.is_ascii_lowercase()))
}

#[cfg(test)]
mod tests {
    use super::redact;

    #[test]
    fn hides_keys_tokens_and_passwords() {
        let s = redact("curl -H 'Authorization: Bearer abc123xyz' https://x ANTHROPIC_API_KEY=sk-ant-api03-ABCDEFGHIJKLMNOP");
        assert!(!s.contains("abc123xyz"), "{s}");
        assert!(!s.contains("sk-ant-api03-ABCDEFGHIJKLMNOP"), "{s}");
        assert!(s.contains("ANTHROPIC_API_KEY=[hidden]"), "{s}");
        assert_eq!(redact("mysql -u root --password hunter2"), "mysql -u root --password [hidden]");
        assert_eq!(redact("password: hunter2 ok"), "password: [hidden] ok");
        assert!(!redact("git push https://ghp_0123456789abcdefghij@github.com").contains("ghp_0123"));
    }

    #[test]
    fn leaves_normal_text_alone() {
        for s in ["npm test", "Editing src/app.ts", "cargo build --release", "git commit -m \"Fix tokenizer\""] {
            assert_eq!(redact(s), s);
        }
    }
}

/// Redact every string inside a JSON value, and hide values whose key looks secret
/// (`"password": "…"`, `"api_key": "…"`).
pub fn redact_json(v: &mut serde_json::Value) {
    use serde_json::Value;
    match v {
        Value::String(s) => *s = redact(s),
        Value::Array(items) => items.iter_mut().for_each(redact_json),
        Value::Object(map) => {
            for (k, val) in map.iter_mut() {
                if val.is_string() && is_secret_name(&k.to_ascii_lowercase()) {
                    *val = Value::String("[hidden]".into());
                } else {
                    redact_json(val);
                }
            }
        }
        _ => {}
    }
}

#[cfg(test)]
mod json_tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn hides_secret_keys_and_nested_strings() {
        let mut v = json!({"tool_input": {"command": "curl -H 'Authorization: Bearer abc123def456ghi789' x", "password": "p@ss",
            "list": ["API_KEY=sk-1234567890abcdef1234"]}, "session_id": "s1"});
        redact_json(&mut v);
        let s = v.to_string();
        assert!(!s.contains("abc123def456ghi789") && !s.contains("p@ss") && !s.contains("sk-1234567890abcdef1234"), "{s}");
        assert_eq!(v["session_id"], "s1");
    }
}
