//! The bridge file: how the hook program finds the running app.
//!
//! The app listens on 127.0.0.1 on a free port and writes `{port, token, timeout}` to
//! `%APPDATA%\AgentBar\bridge.json` (or `~/.config/AgentBar/bridge.json`). The hook
//! reads it; no file (or a stale one) means the app isn't running.

use serde::{Deserialize, Serialize};
use std::path::{Path, PathBuf};

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct BridgeInfo {
    pub port: u16,
    pub token: String,
    /// Seconds a permission request waits for a click before falling back to the terminal.
    #[serde(default = "default_timeout")]
    pub approval_timeout: u64,
    #[serde(default)]
    pub pid: u32,
}

fn default_timeout() -> u64 {
    60
}

/// %APPDATA%\AgentBar on Windows, $XDG_CONFIG_HOME or ~/.config/AgentBar elsewhere.
/// `AGENTBAR_HOME` overrides it (used by tests).
pub fn app_dir() -> PathBuf {
    if let Some(dir) = std::env::var_os("AGENTBAR_HOME") {
        return PathBuf::from(dir);
    }
    let base = if cfg!(windows) {
        std::env::var_os("APPDATA").map(PathBuf::from)
    } else {
        std::env::var_os("XDG_CONFIG_HOME")
            .map(PathBuf::from)
            .or_else(|| std::env::var_os("HOME").map(|h| PathBuf::from(h).join(".config")))
    };
    base.unwrap_or_else(std::env::temp_dir).join(crate::APP_DIR)
}

pub fn bridge_path() -> PathBuf {
    app_dir().join("bridge.json")
}

pub fn read(path: &Path) -> Option<BridgeInfo> {
    let text = std::fs::read_to_string(path).ok()?;
    serde_json::from_str(&text).ok()
}

/// Write the bridge file so only the current user can read it.
pub fn write(path: &Path, info: &BridgeInfo) -> std::io::Result<()> {
    if let Some(dir) = path.parent() {
        std::fs::create_dir_all(dir)?;
    }
    let tmp = path.with_extension("tmp");
    std::fs::write(&tmp, serde_json::to_vec_pretty(info).unwrap_or_default())?;
    restrict(&tmp);
    std::fs::rename(&tmp, path)
}

pub fn remove(path: &Path) {
    let _ = std::fs::remove_file(path);
}

#[cfg(unix)]
fn restrict(path: &Path) {
    use std::os::unix::fs::PermissionsExt;
    let _ = std::fs::set_permissions(path, std::fs::Permissions::from_mode(0o600));
}

#[cfg(not(unix))]
fn restrict(_path: &Path) {
    // %APPDATA% is already private to the user on Windows.
}

/// A random token (no external crates: time, process id and address-space noise, hashed).
pub fn new_token() -> String {
    use std::collections::hash_map::RandomState;
    use std::hash::{BuildHasher, Hasher};
    let mut out = String::new();
    for i in 0..4u64 {
        let mut h = RandomState::new().build_hasher();
        h.write_u64(i);
        h.write_u128(std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_nanos()).unwrap_or(0));
        h.write_u32(std::process::id());
        out.push_str(&format!("{:016x}", h.finish()));
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn round_trip_and_private() {
        let dir = std::env::temp_dir().join(format!("agentbar-test-{}", new_token()));
        let p = dir.join("bridge.json");
        let info = BridgeInfo { port: 4321, token: new_token(), approval_timeout: 30, pid: 7 };
        write(&p, &info).unwrap();
        assert_eq!(read(&p), Some(info));
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            assert_eq!(std::fs::metadata(&p).unwrap().permissions().mode() & 0o777, 0o600);
        }
        remove(&p);
        assert_eq!(read(&p), None);
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn tokens_are_long_and_different() {
        let (a, b) = (new_token(), new_token());
        assert_eq!(a.len(), 64);
        assert_ne!(a, b);
    }
}
