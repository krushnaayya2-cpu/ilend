//! Adds or removes Ilend's hooks in Claude Code (~/.claude/settings.json)
//! and Codex (~/.codex/hooks.json). Only entries that run Ilend's own
//! `--hook` bridge are touched; everything else in those files is kept.

use std::path::{Path, PathBuf};

use serde::Serialize;
use serde_json::{json, Map, Value};

const CLAUDE_EVENTS: &[(&str, bool, u64)] = &[
    // (event, takes a tool matcher, timeout seconds)
    ("UserPromptSubmit", false, 10),
    ("PreToolUse", true, 10),
    ("PermissionRequest", true, 600),
    ("PostToolUse", true, 10),
    ("PostToolUseFailure", true, 10),
    ("Notification", false, 10),
    ("Stop", false, 10),
    ("SubagentStop", false, 10),
    ("SessionEnd", false, 5),
];

const CODEX_EVENTS: &[(&str, bool, u64)] = &[
    ("UserPromptSubmit", false, 10),
    ("PreToolUse", true, 10),
    ("PermissionRequest", true, 600),
    ("PostToolUse", true, 10),
    ("Stop", false, 10),
    ("SessionEnd", false, 3),
];

#[derive(Serialize)]
pub struct HookStatus {
    pub claude: bool,
    pub codex: bool,
    pub claude_path: String,
    pub codex_path: String,
}

fn claude_settings() -> Option<PathBuf> {
    let base = std::env::var_os("CLAUDE_CONFIG_DIR")
        .map(PathBuf::from)
        .or_else(|| dirs::home_dir().map(|h| h.join(".claude")))?;
    Some(base.join("settings.json"))
}

fn codex_hooks() -> Option<PathBuf> {
    let base = std::env::var_os("CODEX_HOME")
        .map(PathBuf::from)
        .or_else(|| dirs::home_dir().map(|h| h.join(".codex")))?;
    Some(base.join("hooks.json"))
}

fn exe() -> Result<String, String> {
    std::env::current_exe()
        .map_err(|e| e.to_string())
        .map(|p| p.to_string_lossy().to_string())
}

fn is_ours(hook: &Value) -> bool {
    let cmd = hook.get("command").and_then(|c| c.as_str()).unwrap_or("");
    let args = hook
        .get("args")
        .and_then(|a| a.as_array())
        .map(|a| a.iter().filter_map(|x| x.as_str()).collect::<Vec<_>>().join(" "))
        .unwrap_or_default();
    let all = format!("{cmd} {args}").to_lowercase();
    all.contains("ilend") && all.contains("--hook")
}

fn read_json(path: &Path) -> Result<Value, String> {
    match std::fs::read_to_string(path) {
        Ok(t) if t.trim().is_empty() => Ok(json!({})),
        Ok(t) => serde_json::from_str(&t).map_err(|e| format!("{} is not valid JSON: {e}", path.display())),
        Err(_) => Ok(json!({})),
    }
}

fn write_json(path: &Path, v: &Value) -> Result<(), String> {
    if let Some(dir) = path.parent() {
        std::fs::create_dir_all(dir).map_err(|e| e.to_string())?;
    }
    if path.exists() {
        let _ = std::fs::copy(path, path.with_extension("json.ilend-backup"));
    }
    let text = serde_json::to_string_pretty(v).map_err(|e| e.to_string())?;
    std::fs::write(path, text + "\n").map_err(|e| e.to_string())
}

/// Removes our handlers from every event; drops groups and events left empty.
fn strip_ours(root: &mut Value) {
    let Some(hooks) = root.get_mut("hooks").and_then(|h| h.as_object_mut()) else { return };
    for groups in hooks.values_mut() {
        if let Some(arr) = groups.as_array_mut() {
            for g in arr.iter_mut() {
                if let Some(hs) = g.get_mut("hooks").and_then(|h| h.as_array_mut()) {
                    hs.retain(|h| !is_ours(h));
                }
            }
            arr.retain(|g| {
                g.get("hooks").and_then(|h| h.as_array()).map(|h| !h.is_empty()).unwrap_or(true)
            });
        }
    }
    hooks.retain(|_, v| v.as_array().map(|a| !a.is_empty()).unwrap_or(true));
}

fn has_ours(root: &Value) -> bool {
    root.get("hooks")
        .and_then(|h| h.as_object())
        .map(|h| {
            h.values().filter_map(|g| g.as_array()).flatten().any(|g| {
                g.get("hooks").and_then(|x| x.as_array()).map(|x| x.iter().any(is_ours)).unwrap_or(false)
            })
        })
        .unwrap_or(false)
}

fn add_events(root: &mut Value, events: &[(&str, bool, u64)], make: impl Fn(u64) -> Value) {
    if !root.is_object() {
        *root = json!({});
    }
    let obj = root.as_object_mut().unwrap();
    let hooks = obj.entry("hooks").or_insert_with(|| Value::Object(Map::new()));
    if !hooks.is_object() {
        *hooks = Value::Object(Map::new());
    }
    let hooks = hooks.as_object_mut().unwrap();
    for (event, tool_matcher, timeout) in events {
        let mut group = Map::new();
        if *tool_matcher {
            group.insert("matcher".into(), json!("*"));
        }
        group.insert("hooks".into(), json!([make(*timeout)]));
        let list = hooks.entry(event.to_string()).or_insert_with(|| json!([]));
        if let Some(arr) = list.as_array_mut() {
            arr.push(Value::Object(group));
        }
    }
}

/// Codex runs `command` through a shell. Forward slashes work in cmd,
/// PowerShell and Git Bash alike; quote only when the path has spaces.
fn codex_command(exe: &str) -> String {
    let p = exe.replace('\\', "/");
    if p.contains(' ') {
        format!("\"{p}\" --hook codex")
    } else {
        format!("{p} --hook codex")
    }
}

pub fn install() -> Result<HookStatus, String> {
    let exe = exe()?;

    let cpath = claude_settings().ok_or("Could not find your home folder")?;
    let mut c = read_json(&cpath)?;
    strip_ours(&mut c);
    add_events(&mut c, CLAUDE_EVENTS, |t| {
        // Exec form: no shell, so it behaves the same with or without Git Bash.
        json!({ "type": "command", "command": exe, "args": ["--hook", "claude"], "timeout": t })
    });
    write_json(&cpath, &c)?;

    let xpath = codex_hooks().ok_or("Could not find your home folder")?;
    let mut x = read_json(&xpath)?;
    strip_ours(&mut x);
    let cmd = codex_command(&exe);
    add_events(&mut x, CODEX_EVENTS, |t| {
        json!({ "type": "command", "command": cmd, "timeout": t, "statusMessage": "Ilend" })
    });
    write_json(&xpath, &x)?;

    status()
}

pub fn uninstall() -> Result<HookStatus, String> {
    for path in [claude_settings(), codex_hooks()].into_iter().flatten() {
        if path.exists() {
            let mut v = read_json(&path)?;
            if has_ours(&v) {
                strip_ours(&mut v);
                write_json(&path, &v)?;
            }
        }
    }
    status()
}

pub fn status() -> Result<HookStatus, String> {
    let c = claude_settings().ok_or("no home")?;
    let x = codex_hooks().ok_or("no home")?;
    Ok(HookStatus {
        claude: read_json(&c).map(|v| has_ours(&v)).unwrap_or(false),
        codex: read_json(&x).map(|v| has_ours(&v)).unwrap_or(false),
        claude_path: c.display().to_string(),
        codex_path: x.display().to_string(),
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn install_is_idempotent_and_keeps_user_hooks() {
        let mut v = json!({
            "model": "opus",
            "hooks": { "Stop": [ { "hooks": [ { "type": "command", "command": "say done" } ] } ] }
        });
        for _ in 0..2 {
            strip_ours(&mut v);
            add_events(&mut v, CLAUDE_EVENTS, |t| {
                json!({ "type": "command", "command": "C:\\Ilend\\ilend.exe", "args": ["--hook", "claude"], "timeout": t })
            });
        }
        assert_eq!(v["model"], "opus");
        assert_eq!(v["hooks"]["Stop"].as_array().unwrap().len(), 2);
        assert_eq!(v["hooks"]["PreToolUse"].as_array().unwrap().len(), 1);
        assert!(has_ours(&v));
        strip_ours(&mut v);
        assert!(!has_ours(&v));
        assert_eq!(v["hooks"]["Stop"][0]["hooks"][0]["command"], "say done");
        assert!(v["hooks"].get("PreToolUse").is_none());
    }

    #[test]
    fn codex_command_quotes_spaces() {
        assert_eq!(codex_command("C:\\a\\ilend.exe"), "C:/a/ilend.exe --hook codex");
        assert_eq!(codex_command("C:\\My Apps\\ilend.exe"), "\"C:/My Apps/ilend.exe\" --hook codex");
    }
}
