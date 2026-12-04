//! Local hook server on 127.0.0.1. Receives hook events from the bridge,
//! turns them into activity items for the bar, and holds PermissionRequest
//! hooks open until the user clicks Allow or Deny.

use std::collections::HashMap;
use std::sync::mpsc;
use std::sync::Mutex;
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use serde::Serialize;
use serde_json::{json, Value};
use tauri::{AppHandle, Emitter, Manager};
use tauri_plugin_notification::NotificationExt;

use crate::bridge::PORT;
use crate::settings::SettingsStore;

pub struct Decision {
    pub allow: bool,
    pub reason: Option<String>,
}

struct Pending {
    session: String,
    tx: mpsc::Sender<Decision>,
}

#[derive(Default)]
pub struct Approvals {
    pending: Mutex<HashMap<String, Pending>>,
}

impl Approvals {
    pub fn resolve(&self, id: &str, decision: Decision) -> bool {
        match self.pending.lock().unwrap().remove(id) {
            Some(p) => p.tx.send(decision).is_ok(),
            None => false,
        }
    }

    /// Drop every pending approval of a session (the user answered in the
    /// terminal instead, or the turn moved on). Returns the dropped ids.
    fn clear_session(&self, session: &str) -> Vec<String> {
        let mut map = self.pending.lock().unwrap();
        let ids: Vec<String> = map
            .iter()
            .filter(|(_, p)| p.session == session)
            .map(|(id, _)| id.clone())
            .collect();
        for id in &ids {
            map.remove(id);
        }
        ids
    }
}

#[derive(Serialize, Clone)]
pub struct Activity {
    pub id: String,
    pub agent: String,
    pub session: String,
    pub project: String,
    pub event: String,
    pub kind: String,
    pub tool: String,
    pub summary: String,
    pub detail: String,
    pub ts: u64,
}

fn now_ms() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_millis() as u64)
        .unwrap_or(0)
}

pub fn start(app: AppHandle) {
    std::thread::spawn(move || {
        let server = match tiny_http::Server::http(("127.0.0.1", PORT)) {
            Ok(s) => s,
            Err(e) => {
                let _ = app.emit("ilend://server-error", e.to_string());
                return;
            }
        };
        for mut req in server.incoming_requests() {
            let app = app.clone();
            std::thread::spawn(move || {
                let url = req.url().to_string();
                let reply = if req.method() == &tiny_http::Method::Get && url == "/health" {
                    "{\"app\":\"ilend\"}".to_string()
                } else if let Some(agent) = url.strip_prefix("/hook/") {
                    let mut body = String::new();
                    let _ = req.as_reader().read_to_string(&mut body);
                    let input: Value = serde_json::from_str(&body).unwrap_or(Value::Null);
                    handle_hook(&app, agent, &input)
                } else {
                    let _ = req.respond(tiny_http::Response::empty(404));
                    return;
                };
                let header =
                    tiny_http::Header::from_bytes(&b"Content-Type"[..], &b"application/json"[..])
                        .unwrap();
                let _ = req.respond(tiny_http::Response::from_string(reply).with_header(header));
            });
        }
    });
}


fn handle_hook(app: &AppHandle, agent: &str, input: &Value) -> String {
    let event = s(input, "hook_event_name");
    let session = s(input, "session_id");
    let cwd = s(input, "cwd");
    let project = cwd
        .replace('\\', "/")
        .trim_end_matches('/')
        .rsplit('/')
        .next()
        .unwrap_or("")
        .to_string();
    let tool = s(input, "tool_name");
    let tool_input = input.get("tool_input").cloned().unwrap_or(Value::Null);
    let (kind, summary, detail) = describe(&event, &tool, &tool_input, input);

    let activity = Activity {
        id: format!("{}-{}", now_ms(), rand_suffix()),
        agent: agent.to_string(),
        session: session.clone(),
        project,
        event: event.clone(),
        kind,
        tool,
        summary,
        detail,
        ts: now_ms(),
    };

    let approvals = app.state::<Approvals>();
    // Anything after the permission prompt means it was answered elsewhere.
    if matches!(
        event.as_str(),
        "PostToolUse"
            | "PostToolUseFailure"
            | "PermissionDenied"
            | "Stop"
            | "UserPromptSubmit"
            | "SessionEnd"
    ) {
        for id in approvals.clear_session(&session) {
            let _ = app.emit("ilend://approval-closed", id);
        }
    }

    let _ = app.emit("ilend://activity", &activity);

    let settings = app.state::<SettingsStore>().get();
    match event.as_str() {
        "PermissionRequest" => {
            let (tx, rx) = mpsc::channel();
            approvals.pending.lock().unwrap().insert(
                activity.id.clone(),
                Pending { session: session.clone(), tx },
            );
            let _ = app.emit("ilend://approval", &activity);
            if settings.notifications {
                notify(app, &format!("{} needs your OK", agent_label(agent)), &activity.summary);
            }
            let wait = Duration::from_secs(settings.approval_timeout_secs.clamp(10, 580));
            let decision = rx.recv_timeout(wait);
            approvals.pending.lock().unwrap().remove(&activity.id);
            let _ = app.emit("ilend://approval-closed", activity.id.clone());
            match decision {
                Ok(d) if d.allow => json!({
                    "hookSpecificOutput": {
                        "hookEventName": "PermissionRequest",
                        "decision": { "behavior": "allow" }
                    }
                })
                .to_string(),
                Ok(d) => json!({
                    "hookSpecificOutput": {
                        "hookEventName": "PermissionRequest",
                        "decision": {
                            "behavior": "deny",
                            "message": d.reason.unwrap_or_else(|| "Denied by the user from Ilend.".into())
                        }
                    }
                })
                .to_string(),
                // Timed out or cleared: no decision, the normal prompt applies.
                Err(_) => "{}".into(),
            }
        }
        "Stop" => {
            if settings.notifications {
                notify(app, &format!("{} finished", agent_label(agent)), &activity.summary);
            }
            "{}".into()
        }
        "Notification" => {
            let ntype = s(input, "notification_type");
            // permission_prompt is already handled by PermissionRequest.
            if settings.notifications && ntype != "permission_prompt" {
                notify(app, &format!("{} is waiting", agent_label(agent)), &activity.summary);
            }
            "{}".into()
        }
        _ => "{}".into(),
    }
}

fn notify(app: &AppHandle, title: &str, body: &str) {
    let _ = app.notification().builder().title(title).body(body).show();
}

fn agent_label(agent: &str) -> &'static str {
    match agent {
        "codex" => "Codex",
        _ => "Claude",
    }
}

fn rand_suffix() -> u32 {
    use std::sync::atomic::{AtomicU32, Ordering};
    static N: AtomicU32 = AtomicU32::new(0);
    N.fetch_add(1, Ordering::Relaxed)
}

fn s(v: &Value, key: &str) -> String {
    v.get(key).and_then(|x| x.as_str()).unwrap_or("").to_string()
}

fn base(path: &str) -> String {
    path.replace('\\', "/").rsplit('/').next().unwrap_or(path).to_string()
}

fn first_line(text: &str, max: usize) -> String {
    let line = text.lines().next().unwrap_or("").trim();
    if line.chars().count() > max {
        format!("{}…", line.chars().take(max).collect::<String>())
    } else {
        line.to_string()
    }
}

/// Returns (kind, summary, detail) for an event.
pub fn describe(event: &str, tool: &str, ti: &Value, input: &Value) -> (String, String, String) {
    let k = |x: &str| x.to_string();
    match event {
        "UserPromptSubmit" => (k("prompt"), first_line(&s(input, "prompt"), 90), s(input, "prompt")),
        "Stop" | "SubagentStop" => {
            let msg = s(input, "last_assistant_message");
            let summary = if msg.is_empty() { k("Done") } else { first_line(&msg, 110) };
            (k("done"), summary, msg)
        }
        "Notification" => (k("attention"), first_line(&s(input, "message"), 110), s(input, "message")),
        "SessionEnd" => (k("session"), k("Session ended"), String::new()),
        "PostToolUseFailure" => {
            let (_, sum, det) = describe_tool(tool, ti);
            (k("error"), format!("Failed: {sum}"), det)
        }
        _ if !tool.is_empty() => {
            let (kind, sum, det) = describe_tool(tool, ti);
            (kind, sum, det)
        }
        _ => (k("other"), k(event), String::new()),
    }
}

fn describe_tool(tool: &str, ti: &Value) -> (String, String, String) {
    let g = |key: &str| s(ti, key);
    let k = |x: &str| x.to_string();
    match tool {
        "Bash" | "shell" | "exec_command" | "local_shell" | "PowerShell" => {
            let cmd = g("command");
            (k("command"), format!("$ {}", first_line(&cmd, 100)), cmd)
        }
        "Read" | "NotebookRead" => (k("read"), format!("Read {}", base(&g("file_path"))), g("file_path")),
        "Edit" | "MultiEdit" | "NotebookEdit" => {
            let p = if g("file_path").is_empty() { g("notebook_path") } else { g("file_path") };
            (k("edit"), format!("Edit {}", base(&p)), p)
        }
        "Write" => (k("edit"), format!("Write {}", base(&g("file_path"))), g("file_path")),
        "apply_patch" => {
            let patch = g("command");
            let files: Vec<String> = patch
                .lines()
                .filter_map(|l| {
                    l.strip_prefix("*** Update File: ")
                        .or_else(|| l.strip_prefix("*** Add File: "))
                        .or_else(|| l.strip_prefix("*** Delete File: "))
                })
                .map(base)
                .collect();
            let sum = if files.is_empty() { k("Patch files") } else { format!("Edit {}", files.join(", ")) };
            (k("edit"), first_line(&sum, 100), patch)
        }
        "Grep" => (k("search"), format!("Search \"{}\"", first_line(&g("pattern"), 60)), g("path")),
        "Glob" => (k("search"), format!("Find {}", g("pattern")), g("path")),
        "WebFetch" => (k("web"), format!("Fetch {}", first_line(&g("url"), 80)), g("prompt")),
        "WebSearch" => (k("web"), format!("Search web: {}", first_line(&g("query"), 70)), g("query")),
        "Task" | "Agent" => (
            k("agent"),
            format!("Agent: {}", first_line(&g("description"), 80)),
            g("prompt"),
        ),
        "TodoWrite" => (k("other"), k("Update todo list"), String::new()),
        other => {
            let detail = serde_json::to_string_pretty(ti).unwrap_or_default();
            let name = other.trim_start_matches("mcp__").replace("__", " · ");
            (k("other"), name, detail)
        }
    }
}
