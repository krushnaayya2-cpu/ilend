//! Installing and removing AgentBar's hooks in ~/.claude/settings.json, always after you
//! have seen the change and said yes. A backup is written first.

use crate::logfile::log;
use crate::store::MAX_TIMEOUT;
use agentbar_core::settings::{self as claude, diff, install_hooks, remove_hooks};
use std::path::PathBuf;
use tauri::AppHandle;
use tauri_plugin_dialog::{DialogExt, MessageDialogButtons, MessageDialogKind};

/// agentbar-hook(.exe) next to AgentBar.exe (the installer puts it there).
pub fn hook_exe() -> Option<PathBuf> {
    let dir = std::env::current_exe().ok()?.parent()?.to_path_buf();
    let name = format!("{}{}", agentbar_core::HOOK_BIN, std::env::consts::EXE_SUFFIX);
    let p = dir.join(name);
    p.exists().then_some(p)
}

pub fn installed() -> bool {
    claude::claude_settings_path()
        .and_then(|p| claude::read_settings(&p).ok())
        .is_some_and(|s| claude::has_hooks(&s))
}

fn shorten(text: &str, lines: usize) -> String {
    let all: Vec<&str> = text.lines().collect();
    if all.len() <= lines {
        return text.to_string();
    }
    format!("{}\n… and {} more lines", all[..lines].join("\n"), all.len() - lines)
}

fn tell(app: &AppHandle, title: &str, text: &str, kind: MessageDialogKind) {
    app.dialog().message(text).title(title).kind(kind).blocking_show();
}

/// Show the change and apply it if the user agrees. Blocks: call from a background thread.
pub fn change(app: &AppHandle, install: bool) {
    let title = if install { "Connect AgentBar to Claude Code" } else { "Disconnect AgentBar from Claude Code" };
    let Some(path) = claude::claude_settings_path() else {
        return tell(app, title, "Couldn't find your user folder.", MessageDialogKind::Error);
    };
    let before = match claude::read_settings(&path) {
        Ok(v) => v,
        Err(e) => return tell(app, title, &format!("Couldn't read {}:\n{e}\n\nNothing was changed.", path.display()), MessageDialogKind::Error),
    };
    let after = if install {
        let Some(exe) = hook_exe() else {
            return tell(app, title, "agentbar-hook.exe is missing next to AgentBar. Please reinstall AgentBar.", MessageDialogKind::Error);
        };
        install_hooks(&remove_hooks(&before), &exe.to_string_lossy(), MAX_TIMEOUT)
    } else {
        remove_hooks(&before)
    };
    if after == before {
        let msg = if install { "AgentBar is already connected." } else { "AgentBar's hooks aren't in your settings." };
        return tell(app, title, msg, MessageDialogKind::Info);
    }
    let intro = if install {
        "AgentBar will add these hooks to your Claude Code settings so it can show what Claude is doing \
         and let you answer permission requests here. Your other settings stay as they are, and a backup is made first."
    } else {
        "AgentBar will take its hooks out of your Claude Code settings. Everything else stays as it is, and a backup is made first."
    };
    let text = format!("{intro}\n\n{}\n\n{}", path.display(), shorten(&diff(&before, &after), 40));
    let yes = app
        .dialog()
        .message(text)
        .title(title)
        .buttons(MessageDialogButtons::OkCancelCustom(if install { "Connect" } else { "Disconnect" }.into(), "Cancel".into()))
        .blocking_show();
    if !yes {
        return;
    }
    match claude::write_settings(&path, &after) {
        Ok(backup) => {
            log(&format!("hooks {} (backup: {})", if install { "installed" } else { "removed" },
                backup.map(|b| b.display().to_string()).unwrap_or_else(|| "none".into())));
            let done = if install {
                "Connected. Start (or restart) Claude Code and AgentBar will show what it's doing."
            } else {
                "Disconnected. Restart Claude Code for it to take effect."
            };
            tell(app, title, done, MessageDialogKind::Info);
        }
        Err(e) => tell(app, title, &format!("Couldn't save the settings:\n{e}"), MessageDialogKind::Error),
    }
}

/// Take AgentBar's hooks out without asking (the user is uninstalling AgentBar).
pub fn remove_silently() {
    let Some(path) = claude::claude_settings_path() else { return };
    let Ok(before) = claude::read_settings(&path) else { return };
    let after = remove_hooks(&before);
    if after != before {
        match claude::write_settings(&path, &after) {
            Ok(_) => log("hooks removed by the uninstaller"),
            Err(e) => log(&format!("uninstall: couldn't remove hooks: {e}")),
        }
    }
    agentbar_core::bridge::remove(&agentbar_core::bridge::bridge_path());
}
