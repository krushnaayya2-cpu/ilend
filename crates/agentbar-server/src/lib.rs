//! The app's local server: the hook program talks to it on 127.0.0.1.
//!
//! * `POST /event`      an activity event. It is redacted and shown; the reply is `{}` at once.
//! * `POST /permission` a permission request. It is shown with Allow/Deny and the reply waits
//!   for a click: `{"decision":"allow"|"deny"|"ask"}`. No click before the timeout, the app
//!   paused, or the request answered in the terminal all mean "ask", so Claude Code shows its
//!   normal prompt. Nothing is ever approved without a click.
//!
//! Every request needs the token from bridge.json, a Host of 127.0.0.1/localhost on our
//! port, and no Origin header (so a web page in a browser can't talk to it).
//!
//! This crate knows nothing about Tauri: the app passes in an `emit` callback.

use agentbar_core::decision::Decision;
use agentbar_core::redact::redact_json;
use serde_json::{json, Value};
use std::io::Read;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::mpsc::{self, RecvTimeoutError, Sender};
use std::sync::{Arc, Mutex};
use std::time::Duration;

const MAX_BODY: usize = 2 * 1024 * 1024;

/// What the server tells the app: `("agent-event", event)` or `("permission-resolved", {id, decision})`.
pub type Emit = Arc<dyn Fn(&str, Value) + Send + Sync>;

struct Pending {
    id: String,
    session: String,
    tool: String,
    input: Value,
    reply: Sender<Decision>,
}

pub struct Hub {
    token: String,
    port: AtomicU64,
    emit: Emit,
    pending: Mutex<Vec<Pending>>,
    next_id: AtomicU64,
    /// Seconds a permission request waits for a click.
    pub timeout: AtomicU64,
    /// Paused: show nothing, answer every permission request with "ask".
    pub paused: AtomicBool,
}

impl Hub {
    pub fn new(token: String, timeout_secs: u64, emit: Emit) -> Arc<Hub> {
        Arc::new(Hub {
            token,
            port: AtomicU64::new(0),
            emit,
            pending: Mutex::new(Vec::new()),
            next_id: AtomicU64::new(1),
            timeout: AtomicU64::new(timeout_secs),
            paused: AtomicBool::new(false),
        })
    }

    pub fn port(&self) -> u16 {
        self.port.load(Ordering::Relaxed) as u16
    }

    /// The user clicked. Returns false if that request is gone (timed out, answered).
    pub fn decide(&self, id: &str, decision: Decision) -> bool {
        let mut list = self.pending.lock().unwrap();
        match list.iter().position(|p| p.id == id) {
            Some(i) => list.remove(i).reply.send(decision).is_ok(),
            None => false,
        }
    }

    /// Answer the oldest waiting request (the keyboard shortcuts).
    pub fn decide_oldest(&self, decision: Decision) -> bool {
        let id = self.pending.lock().unwrap().first().map(|p| p.id.clone());
        id.is_some_and(|id| self.decide(&id, decision))
    }

    pub fn pending_count(&self) -> usize {
        self.pending.lock().unwrap().len()
    }

    /// Something happened that means the request was answered in the terminal.
    fn settle_from_event(&self, ev: &Value) {
        let name = ev["hook_event_name"].as_str().unwrap_or("");
        let session = ev["session_id"].as_str().unwrap_or("");
        let after_tool = matches!(name, "PostToolUse" | "PostToolUseFailure");
        let ends_turn = matches!(name, "Stop" | "UserPromptSubmit" | "SessionEnd");
        if !after_tool && !ends_turn {
            return;
        }
        let mut list = self.pending.lock().unwrap();
        list.retain(|p| {
            let same = p.session == session
                && (ends_turn || (p.tool == ev["tool_name"].as_str().unwrap_or("") && p.input == ev["tool_input"]));
            if same {
                let _ = p.reply.send(Decision::Ask);
            }
            !same
        });
    }

    fn handle_event(&self, mut ev: Value) {
        if self.paused.load(Ordering::Relaxed) {
            return;
        }
        self.settle_from_event(&ev);
        redact_json(&mut ev);
        (self.emit)("agent-event", ev);
    }

    fn handle_permission(&self, mut ev: Value) -> Decision {
        if self.paused.load(Ordering::Relaxed) {
            return Decision::Ask;
        }
        let id = format!("p{}", self.next_id.fetch_add(1, Ordering::Relaxed));
        let (tx, rx) = mpsc::channel();
        self.pending.lock().unwrap().push(Pending {
            id: id.clone(),
            session: ev["session_id"].as_str().unwrap_or("").to_string(),
            tool: ev["tool_name"].as_str().unwrap_or("").to_string(),
            input: ev["tool_input"].clone(),
            reply: tx,
        });
        redact_json(&mut ev);
        if let Some(obj) = ev.as_object_mut() {
            obj.insert("hook_event_name".into(), "PermissionRequest".into());
            obj.insert("request_id".into(), id.clone().into());
        }
        (self.emit)("agent-event", ev);
        let wait = Duration::from_secs(self.timeout.load(Ordering::Relaxed));
        let decision = match rx.recv_timeout(wait) {
            Ok(d) => d,
            Err(RecvTimeoutError::Timeout) | Err(RecvTimeoutError::Disconnected) => Decision::Ask,
        };
        self.pending.lock().unwrap().retain(|p| p.id != id);
        (self.emit)("permission-resolved", json!({ "id": id, "decision": decision.as_str() }));
        decision
    }

    fn allowed(&self, req: &tiny_http::Request) -> bool {
        let header = |name: &str| {
            req.headers().iter().find(|h| h.field.as_str().as_str().eq_ignore_ascii_case(name)).map(|h| h.value.as_str().to_string())
        };
        let port = self.port();
        let host_ok = header("Host").is_some_and(|h| h == format!("127.0.0.1:{port}") || h == format!("localhost:{port}"));
        let token_ok = header(agentbar_core::TOKEN_HEADER).is_some_and(|t| same(t.as_bytes(), self.token.as_bytes()));
        host_ok && token_ok && header("Origin").is_none()
    }
}

/// Constant-time compare.
fn same(a: &[u8], b: &[u8]) -> bool {
    a.len() == b.len() && a.iter().zip(b).fold(0u8, |acc, (x, y)| acc | (x ^ y)) == 0
}

/// Listen on 127.0.0.1 (port 0 = any free port) and serve in background threads.
pub fn start(hub: Arc<Hub>, port: u16) -> std::io::Result<u16> {
    let server = tiny_http::Server::http(("127.0.0.1", port)).map_err(std::io::Error::other)?;
    let port = server.server_addr().to_ip().map(|a| a.port()).unwrap_or(port);
    hub.port.store(port as u64, Ordering::Relaxed);
    std::thread::Builder::new().name("agentbar-server".into()).spawn(move || {
        for req in server.incoming_requests() {
            let hub = hub.clone();
            // one thread per request: permission requests wait for a click
            let _ = std::thread::Builder::new().name("agentbar-request".into()).spawn(move || serve(&hub, req));
        }
    })?;
    Ok(port)
}

fn serve(hub: &Hub, mut req: tiny_http::Request) {
    let reply = |req: tiny_http::Request, code: u16, body: String| {
        let header = tiny_http::Header::from_bytes(&b"Content-Type"[..], &b"application/json"[..]).unwrap();
        let _ = req.respond(tiny_http::Response::from_string(body).with_status_code(code).with_header(header));
    };
    if !hub.allowed(&req) {
        return reply(req, 403, "{}".into());
    }
    if *req.method() != tiny_http::Method::Post {
        return reply(req, 405, "{}".into());
    }
    let mut body = Vec::new();
    if req.as_reader().take(MAX_BODY as u64 + 1).read_to_end(&mut body).is_err() || body.len() > MAX_BODY {
        return reply(req, 413, "{}".into());
    }
    let Ok(ev) = serde_json::from_slice::<Value>(&body) else {
        return reply(req, 400, "{}".into());
    };
    if !ev.is_object() {
        return reply(req, 400, "{}".into());
    }
    match req.url() {
        "/event" => {
            reply(req, 200, "{}".into()); // answer first: never slow Claude Code down
            hub.handle_event(ev);
        }
        "/permission" => {
            let d = hub.handle_permission(ev);
            reply(req, 200, json!({ "decision": d.as_str() }).to_string());
        }
        _ => reply(req, 404, "{}".into()),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::Write;
    use std::net::TcpStream;

    type Log = Arc<Mutex<Vec<(String, Value)>>>;

    fn setup(timeout: u64) -> (Arc<Hub>, u16, Log) {
        let log: Log = Arc::default();
        let l = log.clone();
        let hub = Hub::new("secret-token".into(), timeout, Arc::new(move |name, v| l.lock().unwrap().push((name.into(), v))));
        let port = start(hub.clone(), 0).unwrap();
        (hub, port, log)
    }

    fn post(port: u16, path: &str, body: &str, extra: &str, host: Option<&str>) -> (u16, String) {
        let mut s = TcpStream::connect(("127.0.0.1", port)).unwrap();
        let host = host.map(String::from).unwrap_or(format!("127.0.0.1:{port}"));
        write!(s, "POST {path} HTTP/1.1\r\nHost: {host}\r\n{extra}Content-Length: {}\r\nConnection: close\r\n\r\n{body}", body.len()).unwrap();
        let mut out = String::new();
        s.read_to_string(&mut out).unwrap();
        let code = out[9..12].parse().unwrap();
        (code, out.split_once("\r\n\r\n").map(|x| x.1.to_string()).unwrap_or_default())
    }
    const TOKEN: &str = "X-AgentBar-Token: secret-token\r\n";

    fn wait_for(log: &Log, n: usize) {
        for _ in 0..200 {
            if log.lock().unwrap().len() >= n {
                return;
            }
            std::thread::sleep(Duration::from_millis(10));
        }
        panic!("only {:?}", log.lock().unwrap());
    }

    #[test]
    fn rejects_missing_token_wrong_host_and_browsers() {
        let (_hub, port, log) = setup(5);
        let ev = r#"{"hook_event_name":"Stop"}"#;
        assert_eq!(post(port, "/event", ev, "", None).0, 403);
        assert_eq!(post(port, "/event", ev, "X-AgentBar-Token: nope\r\n", None).0, 403);
        assert_eq!(post(port, "/event", ev, TOKEN, Some("evil.example:80")).0, 403);
        assert_eq!(post(port, "/event", ev, &format!("{TOKEN}Origin: https://evil.example\r\n"), None).0, 403);
        assert_eq!(post(port, "/event", "not json", TOKEN, None).0, 400);
        assert_eq!(post(port, "/nope", ev, TOKEN, None).0, 404);
        assert!(log.lock().unwrap().is_empty());
    }

    #[test]
    fn events_are_redacted_and_emitted() {
        let (_hub, port, log) = setup(5);
        let ev = r#"{"hook_event_name":"PreToolUse","session_id":"s","tool_name":"Bash","tool_input":{"command":"export API_KEY=sk-abcdef1234567890abcd"}}"#;
        assert_eq!(post(port, "/event", ev, TOKEN, None), (200, "{}".into()));
        wait_for(&log, 1);
        let (name, v) = log.lock().unwrap()[0].clone();
        assert_eq!(name, "agent-event");
        assert!(!v.to_string().contains("sk-abcdef1234567890abcd"));
    }

    #[test]
    fn click_answers_the_permission_request() {
        let (hub, port, log) = setup(5);
        let h = std::thread::spawn(move || {
            post(port, "/permission", r#"{"session_id":"s","tool_name":"Bash","tool_input":{"command":"npm test"}}"#, TOKEN, None)
        });
        wait_for(&log, 1);
        let ev = log.lock().unwrap()[0].1.clone();
        assert_eq!(ev["hook_event_name"], "PermissionRequest");
        let id = ev["request_id"].as_str().unwrap().to_string();
        assert_eq!(hub.pending_count(), 1);
        assert!(hub.decide(&id, Decision::Allow));
        assert_eq!(h.join().unwrap(), (200, r#"{"decision":"allow"}"#.into()));
        wait_for(&log, 2);
        assert_eq!(log.lock().unwrap()[1].1, json!({"id": id, "decision": "allow"}));
        assert!(!hub.decide(&id, Decision::Deny), "already answered");
    }

    #[test]
    fn shortcut_answers_the_oldest() {
        let (hub, port, log) = setup(5);
        let h = std::thread::spawn(move || post(port, "/permission", r#"{"session_id":"s","tool_name":"Edit"}"#, TOKEN, None));
        wait_for(&log, 1);
        assert!(hub.decide_oldest(Decision::Deny));
        assert_eq!(h.join().unwrap().1, r#"{"decision":"deny"}"#);
        assert!(!hub.decide_oldest(Decision::Deny));
    }

    #[test]
    fn no_click_means_ask_in_the_terminal() {
        let (hub, port, _log) = setup(1);
        let (code, body) = post(port, "/permission", r#"{"session_id":"s","tool_name":"Bash"}"#, TOKEN, None);
        assert_eq!((code, body.as_str()), (200, r#"{"decision":"ask"}"#));
        assert_eq!(hub.pending_count(), 0);
    }

    #[test]
    fn paused_never_shows_and_asks() {
        let (hub, port, log) = setup(5);
        hub.paused.store(true, Ordering::Relaxed);
        assert_eq!(post(port, "/permission", r#"{"session_id":"s"}"#, TOKEN, None).1, r#"{"decision":"ask"}"#);
        post(port, "/event", r#"{"hook_event_name":"Stop"}"#, TOKEN, None);
        std::thread::sleep(Duration::from_millis(50));
        assert!(log.lock().unwrap().is_empty());
    }

    #[test]
    fn answered_in_terminal_clears_the_card() {
        let (hub, port, log) = setup(5);
        let h = std::thread::spawn(move || {
            post(port, "/permission", r#"{"session_id":"s","tool_name":"Bash","tool_input":{"command":"ls"}}"#, TOKEN, None)
        });
        wait_for(&log, 1);
        // a different tool finishing doesn't count
        post(port, "/event", r#"{"hook_event_name":"PostToolUse","session_id":"s","tool_name":"Read","tool_input":{}}"#, TOKEN, None);
        std::thread::sleep(Duration::from_millis(50));
        assert_eq!(hub.pending_count(), 1);
        post(port, "/event", r#"{"hook_event_name":"PostToolUse","session_id":"s","tool_name":"Bash","tool_input":{"command":"ls"}}"#, TOKEN, None);
        assert_eq!(h.join().unwrap().1, r#"{"decision":"ask"}"#);
        assert_eq!(hub.pending_count(), 0);
    }
}
