//! agentbar-hook: the tiny program Claude Code runs for each hook event.
//!
//! It reads the event JSON from stdin and hands it to the AgentBar app on this PC
//! (127.0.0.1, with the token from bridge.json). For `PermissionRequest` it waits for
//! your click and prints the decision in Claude Code's format.
//!
//! It never gets in Claude Code's way: if the app isn't running, or anything goes
//! wrong, it exits 0 and prints nothing, and Claude Code carries on as normal
//! (for a permission request, that means its usual terminal prompt).

use agentbar_core::bridge::{self, BridgeInfo};
use agentbar_core::decision::{hook_output, Decision};
use std::io::{Read, Write};
use std::net::{SocketAddr, TcpStream};
use std::time::Duration;

const MAX_INPUT: u64 = 2 * 1024 * 1024;

fn main() {
    let event_arg = std::env::args().nth(1).unwrap_or_default();
    let mut input = String::new();
    let _ = std::io::stdin().take(MAX_INPUT).read_to_string(&mut input);
    if let Some(out) = run(&event_arg, &input, &bridge::bridge_path()) {
        let mut stdout = std::io::stdout();
        let _ = stdout.write_all(out.as_bytes());
        let _ = stdout.flush();
    }
    std::process::exit(0);
}

/// Returns what to print on stdout (None = nothing).
fn run(event_arg: &str, input: &str, bridge_file: &std::path::Path) -> Option<String> {
    let mut event: serde_json::Value = serde_json::from_str(input).ok()?;
    let name = event
        .get("hook_event_name")
        .and_then(|v| v.as_str())
        .map(String::from)
        .unwrap_or_else(|| event_arg.to_string());
    if let Some(obj) = event.as_object_mut() {
        obj.entry("hook_event_name").or_insert_with(|| name.clone().into());
    }
    let info = bridge::read(bridge_file)?;
    let body = event.to_string();
    if name == "PermissionRequest" {
        let wait = Duration::from_secs(info.approval_timeout + 5);
        let reply = post(&info, "/permission", &body, wait)?;
        let decision = serde_json::from_str::<serde_json::Value>(&reply)
            .ok()
            .and_then(|v| v.get("decision").and_then(|d| d.as_str()).map(Decision::parse))
            .unwrap_or(Decision::Ask);
        hook_output("PermissionRequest", decision)
    } else {
        let _ = post(&info, "/event", &body, Duration::from_secs(2));
        None
    }
}

/// A minimal HTTP/1.1 POST to the app; returns the response body.
fn post(info: &BridgeInfo, path: &str, body: &str, wait: Duration) -> Option<String> {
    let addr = SocketAddr::from(([127, 0, 0, 1], info.port));
    let mut stream = TcpStream::connect_timeout(&addr, Duration::from_millis(400)).ok()?;
    stream.set_read_timeout(Some(wait)).ok()?;
    stream.set_write_timeout(Some(Duration::from_secs(2))).ok()?;
    let request = format!(
        "POST {path} HTTP/1.1\r\nHost: 127.0.0.1:{port}\r\n{header}: {token}\r\nContent-Type: application/json\r\n\
         Content-Length: {len}\r\nConnection: close\r\n\r\n{body}",
        port = info.port,
        header = agentbar_core::TOKEN_HEADER,
        token = info.token,
        len = body.len(),
    );
    stream.write_all(request.as_bytes()).ok()?;
    let mut response = String::new();
    stream.read_to_string(&mut response).ok()?;
    let (head, rest) = response.split_once("\r\n\r\n")?;
    if !head.starts_with("HTTP/1.1 200") && !head.starts_with("HTTP/1.0 200") {
        return None;
    }
    Some(rest.to_string())
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::net::TcpListener;
    use std::sync::mpsc;

    /// A stand-in for the app: answers every request with `reply` after `delay`.
    fn fake_app(reply: &'static str, delay: Duration) -> (BridgeInfo, mpsc::Receiver<String>) {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let port = listener.local_addr().unwrap().port();
        let (tx, rx) = mpsc::channel();
        std::thread::spawn(move || {
            for stream in listener.incoming() {
                let mut s = stream.unwrap();
                let mut buf = vec![0u8; 65536];
                let n = s.read(&mut buf).unwrap_or(0);
                let _ = tx.send(String::from_utf8_lossy(&buf[..n]).to_string());
                std::thread::sleep(delay);
                let _ = write!(s, "HTTP/1.1 200 OK\r\nContent-Length: {}\r\n\r\n{}", reply.len(), reply);
            }
        });
        (BridgeInfo { port, token: "t0k3n".into(), approval_timeout: 1, pid: 0 }, rx)
    }

    fn bridge_file(info: &BridgeInfo) -> std::path::PathBuf {
        let p = std::env::temp_dir().join(format!("agentbar-hook-test-{}.json", bridge::new_token()));
        bridge::write(&p, info).unwrap();
        p
    }

    const REQ: &str = r#"{"session_id":"s1","cwd":"/p","hook_event_name":"PermissionRequest","tool_name":"Bash","tool_input":{"command":"rm -rf node_modules"}}"#;

    #[test]
    fn allow_click_becomes_allow_json() {
        let (info, rx) = fake_app(r#"{"decision":"allow"}"#, Duration::ZERO);
        let out = run("PermissionRequest", REQ, &bridge_file(&info)).unwrap();
        let v: serde_json::Value = serde_json::from_str(&out).unwrap();
        assert_eq!(v["hookSpecificOutput"]["decision"]["behavior"], "allow");
        let sent = rx.recv().unwrap();
        assert!(sent.starts_with("POST /permission"));
        assert!(sent.contains("X-AgentBar-Token: t0k3n"));
        assert!(sent.contains("rm -rf node_modules"));
    }

    #[test]
    fn deny_click_becomes_deny_json() {
        let (info, _rx) = fake_app(r#"{"decision":"deny"}"#, Duration::ZERO);
        let out = run("PermissionRequest", REQ, &bridge_file(&info)).unwrap();
        assert!(out.contains(r#""behavior":"deny""#));
    }

    #[test]
    fn ask_prints_nothing() {
        let (info, _rx) = fake_app(r#"{"decision":"ask"}"#, Duration::ZERO);
        assert_eq!(run("PermissionRequest", REQ, &bridge_file(&info)), None);
    }

    #[test]
    fn no_answer_in_time_falls_back_to_the_terminal() {
        let (info, _rx) = fake_app(r#"{"decision":"allow"}"#, Duration::from_secs(10));
        let t = std::time::Instant::now();
        assert_eq!(run("PermissionRequest", REQ, &bridge_file(&info)), None);
        assert!(t.elapsed() < Duration::from_secs(9), "waited {:?}", t.elapsed());
    }

    #[test]
    fn app_not_running_is_silent_and_fast() {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let port = listener.local_addr().unwrap().port();
        drop(listener); // nothing listens there now
        let info = BridgeInfo { port, token: "x".into(), approval_timeout: 60, pid: 0 };
        let t = std::time::Instant::now();
        assert_eq!(run("PermissionRequest", REQ, &bridge_file(&info)), None);
        assert!(t.elapsed() < Duration::from_secs(1));
        let missing = std::env::temp_dir().join("agentbar-no-such-bridge.json");
        assert_eq!(run("PreToolUse", "{}", &missing), None);
    }

    #[test]
    fn activity_events_are_forwarded_and_print_nothing() {
        let (info, rx) = fake_app("{}", Duration::ZERO);
        let ev = r#"{"session_id":"s1","cwd":"/p","tool_name":"Read","tool_input":{"file_path":"/p/README.md"}}"#;
        assert_eq!(run("PreToolUse", ev, &bridge_file(&info)), None);
        let sent = rx.recv().unwrap();
        assert!(sent.starts_with("POST /event"));
        assert!(sent.contains(r#""hook_event_name":"PreToolUse""#), "event name filled in from the argument");
    }

    #[test]
    fn garbage_input_is_ignored() {
        let (info, _rx) = fake_app(r#"{"decision":"allow"}"#, Duration::ZERO);
        assert_eq!(run("PermissionRequest", "not json", &bridge_file(&info)), None);
    }
}
