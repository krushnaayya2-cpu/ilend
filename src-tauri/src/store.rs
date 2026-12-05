//! AgentBar's own settings, in %APPDATA%\AgentBar\settings.json.

use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use std::path::PathBuf;

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(default)]
pub struct AppSettings {
    pub sounds: bool,
    pub volume: f64,
    /// Seconds a permission request waits for a click before Claude Code asks in the terminal.
    pub approval_timeout: u64,
    pub paused: bool,
    /// "dark" or "system".
    pub theme: String,
    /// The user hid the island from the tray.
    pub island_hidden: bool,
    /// Windows notification when Claude Code finishes.
    pub notify_done: bool,
    /// How far the island was dragged from the centre (logical pixels).
    pub x_offset: f64,
    /// We already offered to install the hooks once.
    pub offered_hooks: bool,
}

impl Default for AppSettings {
    fn default() -> Self {
        AppSettings {
            sounds: true,
            volume: 0.5,
            approval_timeout: 60,
            paused: false,
            theme: "dark".into(),
            island_hidden: false,
            notify_done: true,
            x_offset: 0.0,
            offered_hooks: false,
        }
    }
}

/// The timeouts offered in the tray. The hook is installed with room for the longest.
pub const TIMEOUTS: [u64; 4] = [30, 60, 120, 300];
pub const MAX_TIMEOUT: u64 = 300;

fn path() -> PathBuf {
    agentbar_core::bridge::app_dir().join("settings.json")
}

impl AppSettings {
    pub fn load() -> AppSettings {
        let mut s: AppSettings = std::fs::read_to_string(path())
            .ok()
            .and_then(|t| serde_json::from_str(&t).ok())
            .unwrap_or_default();
        s.approval_timeout = s.approval_timeout.clamp(10, MAX_TIMEOUT);
        s.volume = s.volume.clamp(0.0, 1.0);
        s
    }

    pub fn save(&self) {
        let p = path();
        if let Some(dir) = p.parent() {
            let _ = std::fs::create_dir_all(dir);
        }
        let _ = std::fs::write(p, serde_json::to_vec_pretty(self).unwrap_or_default());
    }

    /// The shape the island expects (ui/src/bridge.ts `Settings`).
    pub fn to_ui(&self) -> Value {
        json!({
            "sounds": self.sounds,
            "volume": self.volume,
            "approvalTimeout": self.approval_timeout,
            "paused": self.paused,
            "theme": self.theme,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn missing_fields_use_defaults_and_bad_values_are_clamped() {
        let s: AppSettings = serde_json::from_str(r#"{"sounds": false, "approval_timeout": 99999}"#).unwrap();
        assert!(!s.sounds && s.notify_done);
        let ui = s.to_ui();
        assert_eq!(ui["approvalTimeout"], 99999);
        let dir = std::env::temp_dir().join(format!("agentbar-store-{}", std::process::id()));
        std::env::set_var("AGENTBAR_HOME", &dir);
        s.save();
        let back = AppSettings::load();
        assert_eq!(back.approval_timeout, MAX_TIMEOUT);
        let _ = std::fs::remove_dir_all(dir);
    }
}
