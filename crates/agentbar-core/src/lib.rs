//! Shared pieces of AgentBar: the app name, the local bridge file, permission
//! decisions in Claude Code's hook format, the settings.json hook installer, and
//! redaction of secrets.

pub mod bridge;
pub mod decision;
pub mod redact;
pub mod settings;

/// The product name. Change it here (and in src-tauri/tauri.conf.json) to rename the app.
pub const APP_NAME: &str = "AgentBar";
/// Folder under %APPDATA% (or ~/.config) for the bridge file, settings and logs.
pub const APP_DIR: &str = "AgentBar";
/// The hook program's file name (without .exe).
pub const HOOK_BIN: &str = "agentbar-hook";
/// Header that carries the bridge token.
pub const TOKEN_HEADER: &str = "X-AgentBar-Token";
