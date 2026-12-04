//! Hook bridge mode: `ilend.exe --hook <agent>`.
//!
//! Claude Code / Codex run this as a command hook. It forwards the hook JSON
//! (stdin) to the running Ilend app over localhost and prints the app's reply
//! (stdout). If Ilend is not running, it prints nothing and exits 0 so the AI
//! tool carries on exactly as if no hook were installed.

use std::io::{Read, Write};
use std::net::{SocketAddr, TcpStream};
use std::time::Duration;

pub const PORT: u16 = 47821;

pub fn run(agent: &str) -> i32 {
    // Ilend's own "ask about this window" runs set this, so they stay quiet.
    if std::env::var_os("ILEND_SKIP").is_some() {
        return 0;
    }
    let mut input = String::new();
    if std::io::stdin().read_to_string(&mut input).is_err() {
        return 0;
    }
    if let Some(reply) = post(agent, &input) {
        let reply = reply.trim();
        if reply.starts_with('{') {
            let mut out = std::io::stdout();
            let _ = out.write_all(reply.as_bytes());
            let _ = out.flush();
        }
    }
    0
}

fn post(agent: &str, body: &str) -> Option<String> {
    let addr: SocketAddr = ([127, 0, 0, 1], PORT).into();
    let mut stream = TcpStream::connect_timeout(&addr, Duration::from_millis(400)).ok()?;
    // Approval requests can wait for the user for several minutes.
    stream.set_read_timeout(Some(Duration::from_secs(590))).ok()?;
    stream.set_write_timeout(Some(Duration::from_secs(5))).ok()?;
    let agent: String = agent.chars().filter(|c| c.is_ascii_alphanumeric()).collect();
    let req = format!(
        "POST /hook/{agent} HTTP/1.1\r\nHost: 127.0.0.1\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n",
        body.len()
    );
    stream.write_all(req.as_bytes()).ok()?;
    stream.write_all(body.as_bytes()).ok()?;
    let mut resp = Vec::new();
    stream.read_to_end(&mut resp).ok()?;
    let resp = String::from_utf8_lossy(&resp);
    let (head, body) = resp.split_once("\r\n\r\n")?;
    if !head.starts_with("HTTP/1.1 200") && !head.starts_with("HTTP/1.0 200") {
        return None;
    }
    // tiny_http may use chunked encoding for some bodies; we always send a
    // Content-Length, so the body is plain.
    Some(body.to_string())
}
