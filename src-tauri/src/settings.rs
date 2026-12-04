use std::path::PathBuf;
use std::sync::Mutex;

use serde::{Deserialize, Serialize};

#[derive(Serialize, Deserialize, Clone)]
#[serde(default)]
pub struct Settings {
    /// Play Ilend's chime when the AI finishes or needs a decision.
    pub sound: bool,
    /// Show Windows toast notifications.
    pub notifications: bool,
    /// Glow the bar in a colour for the current state.
    pub glow: bool,
    /// Which CLI answers "ask about this window": "claude" or "codex".
    pub ask_provider: String,
    /// How long an approval waits in the bar before falling back to the
    /// terminal prompt.
    pub approval_timeout_secs: u64,
    /// Name the robot answers to.
    pub mascot_name: String,
}

impl Default for Settings {
    fn default() -> Self {
        Self {
            sound: true,
            notifications: true,
            glow: true,
            ask_provider: "claude".into(),
            approval_timeout_secs: 300,
            mascot_name: "Pip".into(),
        }
    }
}

pub struct SettingsStore {
    path: PathBuf,
    value: Mutex<Settings>,
}

impl SettingsStore {
    pub fn load(dir: PathBuf) -> Self {
        let path = dir.join("settings.json");
        let value = std::fs::read_to_string(&path)
            .ok()
            .and_then(|t| serde_json::from_str(&t).ok())
            .unwrap_or_default();
        Self { path, value: Mutex::new(value) }
    }

    pub fn get(&self) -> Settings {
        self.value.lock().unwrap().clone()
    }

    pub fn set(&self, s: Settings) -> Result<(), String> {
        if let Some(dir) = self.path.parent() {
            std::fs::create_dir_all(dir).map_err(|e| e.to_string())?;
        }
        let text = serde_json::to_string_pretty(&s).map_err(|e| e.to_string())?;
        std::fs::write(&self.path, text).map_err(|e| e.to_string())?;
        *self.value.lock().unwrap() = s;
        Ok(())
    }
}
