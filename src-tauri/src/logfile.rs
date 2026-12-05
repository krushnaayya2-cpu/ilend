//! A small log in %APPDATA%\AgentBar\agentbar.log (kept under 1 MB; the old one is agentbar.old.log).
//! Only event names and app messages go here: never tokens, commands or file contents.

use std::io::Write;
use std::sync::Mutex;

static LOCK: Mutex<()> = Mutex::new(());
const MAX: u64 = 1024 * 1024;

pub fn path() -> std::path::PathBuf {
    agentbar_core::bridge::app_dir().join("agentbar.log")
}

pub fn log(msg: &str) {
    let _guard = LOCK.lock();
    let p = path();
    if let Some(dir) = p.parent() {
        let _ = std::fs::create_dir_all(dir);
    }
    if std::fs::metadata(&p).map(|m| m.len() > MAX).unwrap_or(false) {
        let _ = std::fs::rename(&p, p.with_file_name("agentbar.old.log"));
    }
    let secs = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_secs()).unwrap_or(0);
    if let Ok(mut f) = std::fs::OpenOptions::new().create(true).append(true).open(&p) {
        let _ = writeln!(f, "{secs} {msg}");
    }
    if cfg!(debug_assertions) {
        eprintln!("[agentbar] {msg}");
    }
}
