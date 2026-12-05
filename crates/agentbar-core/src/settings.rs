//! Adding AgentBar's hooks to Claude Code's settings.json, and taking them out again.
//!
//! Every existing setting and hook is kept. AgentBar's own entries are recognised by
//! their command (the `agentbar-hook` program), so "remove" takes out exactly those.
//! The hooks use the exec form (`command` + `args`), so no shell is involved.

use serde_json::{json, Map, Value};
use std::path::{Path, PathBuf};

/// Events shown as activity. They run with `"async": true`, so Claude Code never waits for them.
pub const ACTIVITY_EVENTS: [&str; 9] = [
    "SessionStart",
    "UserPromptSubmit",
    "PreToolUse",
    "PostToolUse",
    "PostToolUseFailure",
    "Notification",
    "Stop",
    "SubagentStop",
    "SessionEnd",
];
/// The one event that waits for your click.
pub const PERMISSION_EVENT: &str = "PermissionRequest";

/// `~/.claude/settings.json`.
pub fn claude_settings_path() -> Option<PathBuf> {
    let home = std::env::var_os("USERPROFILE").or_else(|| std::env::var_os("HOME"))?;
    Some(PathBuf::from(home).join(".claude").join("settings.json"))
}

fn is_ours(handler: &Value) -> bool {
    handler
        .get("command")
        .and_then(Value::as_str)
        .map(|c| {
            let name = c.rsplit(['/', '\\']).next().unwrap_or(c).to_ascii_lowercase();
            name == crate::HOOK_BIN || name == format!("{}.exe", crate::HOOK_BIN)
        })
        .unwrap_or(false)
}

/// settings.json without any AgentBar hooks (empty groups and events are dropped).
pub fn remove_hooks(settings: &Value) -> Value {
    let mut out = settings.clone();
    let Some(hooks) = out.get_mut("hooks").and_then(Value::as_object_mut) else {
        return out;
    };
    let mut empty_events = vec![];
    for (event, groups) in hooks.iter_mut() {
        let Some(groups) = groups.as_array_mut() else { continue };
        for group in groups.iter_mut() {
            if let Some(handlers) = group.get_mut("hooks").and_then(Value::as_array_mut) {
                handlers.retain(|h| !is_ours(h));
            }
        }
        groups.retain(|g| g.get("hooks").and_then(Value::as_array).map(|h| !h.is_empty()).unwrap_or(true));
        if groups.is_empty() {
            empty_events.push(event.clone());
        }
    }
    for e in empty_events {
        hooks.remove(&e);
    }
    if hooks.is_empty() {
        if let Some(obj) = out.as_object_mut() {
            obj.remove("hooks");
        }
    }
    out
}

/// settings.json with AgentBar's hooks added (replacing any older AgentBar entries).
pub fn install_hooks(settings: &Value, hook_exe: &str, approval_timeout: u64) -> Value {
    let mut out = remove_hooks(settings);
    if !out.is_object() {
        out = json!({});
    }
    let obj = out.as_object_mut().expect("object");
    let hooks = obj.entry("hooks").or_insert_with(|| Value::Object(Map::new()));
    if !hooks.is_object() {
        *hooks = Value::Object(Map::new());
    }
    let hooks = hooks.as_object_mut().expect("object");
    let mut add = |event: &str, handler: Value| {
        let groups = hooks.entry(event.to_string()).or_insert_with(|| Value::Array(vec![]));
        if let Some(groups) = groups.as_array_mut() {
            groups.push(json!({ "hooks": [handler] }));
        }
    };
    for event in ACTIVITY_EVENTS {
        add(event, json!({
            "type": "command", "command": hook_exe, "args": [event], "async": true, "timeout": 10
        }));
    }
    add(PERMISSION_EVENT, json!({
        "type": "command", "command": hook_exe, "args": [PERMISSION_EVENT],
        // a little longer than the island's own wait, so the island always answers first
        "timeout": approval_timeout + 15
    }));
    out
}

pub fn has_hooks(settings: &Value) -> bool {
    settings
        .get("hooks")
        .and_then(Value::as_object)
        .map(|h| {
            h.values().filter_map(Value::as_array).flatten().any(|g| {
                g.get("hooks").and_then(Value::as_array).map(|hs| hs.iter().any(is_ours)).unwrap_or(false)
            })
        })
        .unwrap_or(false)
}

pub fn read_settings(path: &Path) -> Result<Value, String> {
    match std::fs::read_to_string(path) {
        Ok(text) if text.trim().is_empty() => Ok(json!({})),
        Ok(text) => serde_json::from_str(&text)
            .map_err(|e| format!("{} isn't valid JSON ({e}); fix it first, nothing was changed", path.display())),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(json!({})),
        Err(e) => Err(format!("can't read {}: {e}", path.display())),
    }
}

/// Copy settings.json to settings.json.agentbar-backup-<unix time> (if it exists).
pub fn backup(path: &Path) -> std::io::Result<Option<PathBuf>> {
    if !path.exists() {
        return Ok(None);
    }
    let secs = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_secs()).unwrap_or(0);
    let name = format!("{}.agentbar-backup-{secs}", path.file_name().and_then(|n| n.to_str()).unwrap_or("settings.json"));
    let dest = path.with_file_name(name);
    std::fs::copy(path, &dest)?;
    Ok(Some(dest))
}

/// Back up, then write the new settings.
pub fn write_settings(path: &Path, settings: &Value) -> std::io::Result<Option<PathBuf>> {
    let saved = backup(path)?;
    if let Some(dir) = path.parent() {
        std::fs::create_dir_all(dir)?;
    }
    let mut text = serde_json::to_string_pretty(settings).unwrap_or_else(|_| "{}".into());
    text.push('\n');
    let tmp = path.with_extension("json.agentbar-tmp");
    std::fs::write(&tmp, text)?;
    std::fs::rename(&tmp, path)?;
    Ok(saved)
}

/// A readable line diff ("+ added", "- removed", "  unchanged") of the pretty JSON.
pub fn diff(before: &Value, after: &Value) -> String {
    let a: Vec<String> = serde_json::to_string_pretty(before).unwrap_or_default().lines().map(String::from).collect();
    let b: Vec<String> = serde_json::to_string_pretty(after).unwrap_or_default().lines().map(String::from).collect();
    // longest common subsequence table
    let (n, m) = (a.len(), b.len());
    let mut lcs = vec![vec![0u32; m + 1]; n + 1];
    for i in (0..n).rev() {
        for j in (0..m).rev() {
            lcs[i][j] = if a[i] == b[j] { lcs[i + 1][j + 1] + 1 } else { lcs[i + 1][j].max(lcs[i][j + 1]) };
        }
    }
    let (mut i, mut j, mut out) = (0, 0, String::new());
    while i < n || j < m {
        if i < n && j < m && a[i] == b[j] {
            out += &format!("  {}\n", a[i]);
            i += 1;
            j += 1;
        } else if j < m && (i == n || lcs[i][j + 1] >= lcs[i + 1][j]) {
            out += &format!("+ {}\n", b[j]);
            j += 1;
        } else {
            out += &format!("- {}\n", a[i]);
            i += 1;
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    const EXE: &str = r"C:\Program Files\AgentBar\agentbar-hook.exe";

    fn theirs() -> Value {
        json!({
            "model": "opus",
            "permissions": { "allow": ["Bash(npm test)"] },
            "hooks": {
                "PreToolUse": [ { "matcher": "Bash", "hooks": [ { "type": "command", "command": "~/bin/guard.sh" } ] } ],
                "Stop": [ { "hooks": [ { "type": "command", "command": "say done" } ] } ]
            }
        })
    }

    #[test]
    fn install_keeps_everything_else() {
        let after = install_hooks(&theirs(), EXE, 60);
        assert_eq!(after["model"], "opus");
        assert_eq!(after["permissions"]["allow"][0], "Bash(npm test)");
        assert_eq!(after["hooks"]["PreToolUse"][0]["hooks"][0]["command"], "~/bin/guard.sh");
        assert_eq!(after["hooks"]["Stop"][0]["hooks"][0]["command"], "say done");
        assert!(has_hooks(&after) && !has_hooks(&theirs()));
        for e in ACTIVITY_EVENTS {
            let h = after["hooks"][e].as_array().unwrap().iter().flat_map(|g| g["hooks"].as_array().unwrap())
                .find(|h| is_ours(h)).unwrap_or_else(|| panic!("{e} missing"));
            assert_eq!(h["async"], true, "{e} must never make Claude Code wait");
            assert_eq!(h["args"][0], e);
        }
        let p = &after["hooks"]["PermissionRequest"][0]["hooks"][0];
        assert!(p.get("async").is_none(), "the permission hook waits for the click");
        assert_eq!(p["timeout"], 75);
    }

    #[test]
    fn install_twice_does_not_duplicate() {
        let once = install_hooks(&theirs(), EXE, 60);
        let twice = install_hooks(&once, EXE, 60);
        assert_eq!(once, twice);
    }

    #[test]
    fn remove_restores_exactly() {
        let after = remove_hooks(&install_hooks(&theirs(), EXE, 60));
        assert_eq!(after, theirs());
        let empty = remove_hooks(&install_hooks(&json!({}), EXE, 60));
        assert_eq!(empty, json!({}));
    }

    #[test]
    fn our_hook_is_recognised_by_its_program_only() {
        assert!(is_ours(&json!({"command": "/usr/local/bin/agentbar-hook"})));
        assert!(is_ours(&json!({"command": r"C:\x\AGENTBAR-HOOK.EXE"})));
        assert!(!is_ours(&json!({"command": "echo agentbar-hook"})));
        assert!(!is_ours(&json!({"command": "my-agentbar-hook-wrapper"})));
    }

    #[test]
    fn diff_shows_added_lines() {
        let d = diff(&theirs(), &install_hooks(&theirs(), EXE, 60));
        assert!(d.lines().any(|l| l.starts_with("+ ") && l.contains("agentbar-hook")));
        assert!(!d.lines().any(|l| l.starts_with("- ")), "nothing of yours is removed:\n{d}");
    }

    #[test]
    fn backup_and_write() {
        let dir = std::env::temp_dir().join(format!("agentbar-settings-{}", crate::bridge::new_token()));
        let path = dir.join(".claude").join("settings.json");
        assert_eq!(read_settings(&path).unwrap(), json!({}));
        assert_eq!(write_settings(&path, &theirs()).unwrap(), None); // nothing to back up yet
        let saved = write_settings(&path, &install_hooks(&theirs(), EXE, 60)).unwrap().unwrap();
        assert_eq!(read_settings(&saved).unwrap(), theirs());
        assert!(has_hooks(&read_settings(&path).unwrap()));
        std::fs::write(&path, "{ broken").unwrap();
        assert!(read_settings(&path).unwrap_err().contains("isn't valid JSON"));
        let _ = std::fs::remove_dir_all(dir);
    }
}
