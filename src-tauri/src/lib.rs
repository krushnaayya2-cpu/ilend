//! AgentBar: a small island at the top of the screen that shows what Claude Code is doing,
//! with Bit the robot, and Allow/Deny buttons for permission requests.
//!
//! The pieces:
//! * `agentbar-server`: the 127.0.0.1 server the hook program talks to.
//! * this file: the window, tray menu, keyboard shortcuts, notifications and settings.
//! * `ui/`: the island itself (HTML/CSS/TypeScript).

mod hooks;
mod logfile;
mod store;

use agentbar_core::bridge::{self, BridgeInfo};
use agentbar_core::decision::Decision;
use agentbar_server::Hub;
use logfile::log;
use serde_json::Value;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use store::{AppSettings, TIMEOUTS};
use tauri::menu::{CheckMenuItem, Menu, MenuItem, PredefinedMenuItem, Submenu};
use tauri::tray::TrayIconBuilder;
use tauri::{AppHandle, Emitter, LogicalSize, Manager, PhysicalPosition, State, WebviewWindow};
use tauri_plugin_autostart::ManagerExt as _;
use tauri_plugin_global_shortcut::{Code, GlobalShortcutExt, Modifiers, ShortcutState};
use tauri_plugin_notification::NotificationExt;
use tauri_plugin_opener::OpenerExt;

const ISLAND: &str = "island";
const SHORTCUTS: [&str; 2] = ["ctrl+shift+y", "ctrl+shift+n"];

struct Shared {
    hub: Arc<Hub>,
    hub_token: String,
    settings: Mutex<AppSettings>,
    /// Island size in logical pixels, as the UI last asked.
    size: Mutex<(f64, f64)>,
    /// The UI wants to be seen (something is going on).
    wants_visible: AtomicBool,
    shortcuts_on: AtomicBool,
    menu: Mutex<Option<MenuHandles>>,
}

struct MenuHandles {
    show: CheckMenuItem<tauri::Wry>,
    pause: CheckMenuItem<tauri::Wry>,
    timeouts: Vec<(u64, CheckMenuItem<tauri::Wry>)>,
    autostart: CheckMenuItem<tauri::Wry>,
}

// --- the window ------------------------------------------------------------------------

fn island(app: &AppHandle) -> Option<WebviewWindow> {
    app.get_webview_window(ISLAND)
}

/// Size the window and put it at the top of the main screen, centred plus the dragged offset.
fn place(app: &AppHandle, shared: &Shared) {
    let Some(win) = island(app) else { return };
    let (w, h) = *shared.size.lock().unwrap();
    let Ok(Some(mon)) = win.primary_monitor() else { return };
    let scale = mon.scale_factor();
    let (mx, my) = (mon.position().x as f64, mon.position().y as f64);
    let mw = mon.size().width as f64;
    let pw = w * scale;
    let mut offset = shared.settings.lock().unwrap().x_offset * scale;
    let max = ((mw - pw) / 2.0).max(0.0);
    offset = offset.clamp(-max, max);
    let _ = win.set_size(LogicalSize::new(w, h));
    let _ = win.set_position(PhysicalPosition::new((mx + (mw - pw) / 2.0 + offset).round() as i32, my as i32));
}

fn update_visibility(app: &AppHandle, shared: &Shared) {
    let Some(win) = island(app) else { return };
    let hidden = shared.settings.lock().unwrap().island_hidden;
    let show = shared.wants_visible.load(Ordering::Relaxed) && !hidden;
    if show == win.is_visible().unwrap_or(false) {
        return;
    }
    if show {
        place(app, shared);
        let _ = win.show();
        let _ = win.set_always_on_top(true);
    } else {
        let _ = win.hide();
    }
}

fn push_settings(app: &AppHandle, shared: &Shared) {
    let s = shared.settings.lock().unwrap().clone();
    shared.hub.timeout.store(s.approval_timeout, Ordering::Relaxed);
    shared.hub.paused.store(s.paused, Ordering::Relaxed);
    let _ = app.emit_to(ISLAND, "settings", s.to_ui());
    s.save();
    write_bridge(shared);
}

fn write_bridge(shared: &Shared) {
    let s = shared.settings.lock().unwrap();
    let info = BridgeInfo {
        port: shared.hub.port(),
        token: shared.hub_token.clone(),
        approval_timeout: s.approval_timeout,
        pid: std::process::id(),
    };
    if let Err(e) = bridge::write(&bridge::bridge_path(), &info) {
        log(&format!("couldn't write bridge.json: {e}"));
    }
}

// --- keyboard shortcuts: only while a permission request is waiting --------------------

fn sync_shortcuts(app: &AppHandle, shared: &Shared) {
    let want = shared.hub.pending_count() > 0;
    if shared.shortcuts_on.swap(want, Ordering::Relaxed) == want {
        return;
    }
    let gs = app.global_shortcut();
    for s in SHORTCUTS {
        let r = if want { gs.register(s) } else { gs.unregister(s) };
        if let Err(e) = r {
            log(&format!("shortcut {s}: {e}"));
        }
    }
}

// --- commands from the island ---------------------------------------------------------------

#[tauri::command]
fn decide(app: AppHandle, shared: State<Shared>, id: String, decision: String) {
    shared.hub.decide(&id, Decision::parse(&decision));
    sync_shortcuts(&app, &shared);
}

#[tauri::command]
fn set_island_size(app: AppHandle, shared: State<Shared>, width: f64, height: f64) {
    *shared.size.lock().unwrap() = (width.clamp(100.0, 800.0), height.clamp(40.0, 700.0));
    place(&app, &shared);
}

#[tauri::command]
fn move_island(app: AppHandle, shared: State<Shared>, dx: f64) {
    {
        let mut s = shared.settings.lock().unwrap();
        s.x_offset = (s.x_offset + dx).clamp(-4000.0, 4000.0);
    }
    place(&app, &shared);
}

#[tauri::command]
fn set_island_visible(app: AppHandle, shared: State<Shared>, visible: bool) {
    shared.wants_visible.store(visible, Ordering::Relaxed);
    update_visibility(&app, &shared);
}

#[tauri::command]
fn island_ready(app: AppHandle, shared: State<Shared>) {
    let _ = app.emit_to(ISLAND, "settings", shared.settings.lock().unwrap().to_ui());
    place(&app, &shared);
}

// --- events from Claude Code ------------------------------------------------------------------

fn on_server_event(app: &AppHandle, name: &str, payload: Value) {
    let shared = app.state::<Shared>();
    match name {
        "agent-event" => {
            let event = payload["hook_event_name"].as_str().unwrap_or("?").to_string();
            log(&format!("event {event}"));
            if event == "PermissionRequest" {
                sync_shortcuts(app, &shared);
                if shared.settings.lock().unwrap().island_hidden {
                    notify(app, "Claude Code needs you", "Open the terminal to answer, or show the island from the tray.");
                }
            }
            if event == "Stop" && shared.settings.lock().unwrap().notify_done {
                let project = payload["cwd"].as_str().and_then(|c| c.rsplit(['/', '\\']).find(|p| !p.is_empty())).unwrap_or("");
                let text: String = payload["last_assistant_message"].as_str().unwrap_or("Finished.").chars().take(180).collect();
                let title = if project.is_empty() { "Claude Code is done".to_string() } else { format!("Claude Code is done · {project}") };
                notify(app, &title, &text);
            }
        }
        "permission-resolved" => {
            log(&format!("permission {}", payload["decision"].as_str().unwrap_or("?")));
            sync_shortcuts(app, &shared);
        }
        _ => {}
    }
    let _ = app.emit_to(ISLAND, name, payload);
}

fn notify(app: &AppHandle, title: &str, body: &str) {
    // Only when the island isn't on screen: no need to say it twice.
    let on_screen = island(app).and_then(|w| w.is_visible().ok()).unwrap_or(false);
    if !on_screen || title.starts_with("Claude Code is done") {
        let _ = app.notification().builder().title(title).body(body).show();
    }
}

// --- tray -----------------------------------------------------------------------------------------

fn build_tray(app: &AppHandle) -> tauri::Result<()> {
    let shared = app.state::<Shared>();
    let s = shared.settings.lock().unwrap().clone();
    let show = CheckMenuItem::with_id(app, "show", "Show the island", true, !s.island_hidden, None::<&str>)?;
    let pause = CheckMenuItem::with_id(app, "pause", "Pause (Claude Code asks in the terminal)", true, s.paused, None::<&str>)?;
    let sounds = CheckMenuItem::with_id(app, "sounds", "Sounds", true, s.sounds, None::<&str>)?;
    let notify_done = CheckMenuItem::with_id(app, "notify", "Notify me when Claude is done", true, s.notify_done, None::<&str>)?;
    let system_theme = CheckMenuItem::with_id(app, "theme", "Follow Windows light/dark", true, s.theme == "system", None::<&str>)?;
    let timeouts: Vec<(u64, CheckMenuItem<tauri::Wry>)> = TIMEOUTS
        .iter()
        .map(|&t| {
            let label = if t < 60 { format!("{t} seconds") } else { format!("{} minute{}", t / 60, if t >= 120 { "s" } else { "" }) };
            CheckMenuItem::with_id(app, format!("timeout-{t}"), label, true, s.approval_timeout == t, None::<&str>).map(|i| (t, i))
        })
        .collect::<Result<_, _>>()?;
    let refs: Vec<&dyn tauri::menu::IsMenuItem<tauri::Wry>> = timeouts.iter().map(|(_, i)| i as _).collect();
    let timeout_menu = Submenu::with_items(app, "Wait for my answer", true, &refs)?;
    let autostart_on = app.autolaunch().is_enabled().unwrap_or(false);
    let autostart = CheckMenuItem::with_id(app, "autostart", "Start with Windows", true, autostart_on, None::<&str>)?;
    let connect = MenuItem::with_id(app, "hooks-install", "Connect to Claude Code…", true, None::<&str>)?;
    let disconnect = MenuItem::with_id(app, "hooks-remove", "Disconnect from Claude Code…", true, None::<&str>)?;
    let log_item = MenuItem::with_id(app, "log", "Open the log folder", true, None::<&str>)?;
    let quit = MenuItem::with_id(app, "quit", "Quit AgentBar", true, None::<&str>)?;
    let sep = || PredefinedMenuItem::separator(app);
    let menu = Menu::with_items(
        app,
        &[&show, &pause, &sep()?, &sounds, &notify_done, &system_theme, &timeout_menu, &autostart, &sep()?, &connect,
          &disconnect, &log_item, &sep()?, &quit],
    )?;
    *shared.menu.lock().unwrap() = Some(MenuHandles { show, pause, timeouts, autostart });

    let mut tray = TrayIconBuilder::with_id("main");
    if let Some(icon) = app.default_window_icon() {
        tray = tray.icon(icon.clone());
    }
    tray.tooltip("AgentBar")
        .menu(&menu)
        .on_menu_event(|app, event| on_menu(app, event.id().as_ref()))
        .build(app)?;
    Ok(())
}

fn on_menu(app: &AppHandle, id: &str) {
    let shared = app.state::<Shared>();
    let toggle = |f: &dyn Fn(&mut AppSettings)| {
        f(&mut shared.settings.lock().unwrap());
        push_settings(app, &shared);
    };
    match id {
        "show" => {
            toggle(&|s| s.island_hidden = !s.island_hidden);
            update_visibility(app, &shared);
        }
        "pause" => toggle(&|s| s.paused = !s.paused),
        "sounds" => toggle(&|s| s.sounds = !s.sounds),
        "notify" => toggle(&|s| s.notify_done = !s.notify_done),
        "theme" => toggle(&|s| s.theme = if s.theme == "system" { "dark".into() } else { "system".into() }),
        "autostart" => {
            let al = app.autolaunch();
            let r = if al.is_enabled().unwrap_or(false) { al.disable() } else { al.enable() };
            if let Err(e) = r {
                log(&format!("autostart: {e}"));
            }
        }
        "hooks-install" | "hooks-remove" => {
            let app = app.clone();
            let install = id == "hooks-install";
            std::thread::spawn(move || hooks::change(&app, install));
        }
        "log" => {
            let _ = app.opener().open_path(bridge::app_dir().to_string_lossy(), None::<&str>);
        }
        "quit" => app.exit(0),
        t if t.starts_with("timeout-") => {
            if let Ok(secs) = t["timeout-".len()..].parse::<u64>() {
                toggle(&|s| s.approval_timeout = secs);
            }
        }
        _ => {}
    }
    sync_menu(app, &shared);
}

/// Make the check marks match the settings (a click flips them on its own, which can be wrong).
fn sync_menu(app: &AppHandle, shared: &Shared) {
    let s = shared.settings.lock().unwrap().clone();
    if let Some(m) = shared.menu.lock().unwrap().as_ref() {
        let _ = m.show.set_checked(!s.island_hidden);
        let _ = m.pause.set_checked(s.paused);
        for (t, item) in &m.timeouts {
            let _ = item.set_checked(*t == s.approval_timeout);
        }
        let _ = m.autostart.set_checked(app.autolaunch().is_enabled().unwrap_or(false));
    }
}

// --- start ----------------------------------------------------------------------------------------

pub fn run() {
    // The uninstaller runs `AgentBar.exe --remove-hooks` so nothing is left in Claude Code's settings.
    if std::env::args().any(|a| a == "--remove-hooks") {
        hooks::remove_silently();
        return;
    }
    tauri::Builder::default()
        .plugin(tauri_plugin_single_instance::init(|app, _args, _cwd| {
            // a second start: just make sure the island can be seen
            let shared = app.state::<Shared>();
            shared.settings.lock().unwrap().island_hidden = false;
            shared.wants_visible.store(true, Ordering::Relaxed);
            push_settings(app, &shared);
            update_visibility(app, &shared);
            sync_menu(app, &shared);
        }))
        .plugin(tauri_plugin_notification::init())
        .plugin(tauri_plugin_dialog::init())
        .plugin(tauri_plugin_opener::init())
        .plugin(tauri_plugin_autostart::init(tauri_plugin_autostart::MacosLauncher::LaunchAgent, Some(vec!["--autostart"])))
        .plugin(
            tauri_plugin_global_shortcut::Builder::new()
                .with_handler(|app, shortcut, event| {
                    if event.state() != ShortcutState::Pressed {
                        return;
                    }
                    let ctrl_shift = Modifiers::CONTROL | Modifiers::SHIFT;
                    let decision = if shortcut.matches(ctrl_shift, Code::KeyY) {
                        Decision::Allow
                    } else if shortcut.matches(ctrl_shift, Code::KeyN) {
                        Decision::Deny
                    } else {
                        return;
                    };
                    let shared = app.state::<Shared>();
                    shared.hub.decide_oldest(decision);
                    sync_shortcuts(app, &shared);
                })
                .build(),
        )
        .invoke_handler(tauri::generate_handler![decide, set_island_size, move_island, set_island_visible, island_ready])
        .setup(|app| {
            let handle = app.handle().clone();
            let settings = AppSettings::load();
            let token = bridge::new_token();
            let emit_handle = handle.clone();
            let hub = Hub::new(token.clone(), settings.approval_timeout,
                Arc::new(move |name: &str, payload: Value| on_server_event(&emit_handle, name, payload)));
            hub.paused.store(settings.paused, Ordering::Relaxed);
            app.manage(Shared {
                hub: hub.clone(),
                hub_token: token,
                settings: Mutex::new(settings.clone()),
                size: Mutex::new((336.0, 80.0)),
                wants_visible: AtomicBool::new(true),
                shortcuts_on: AtomicBool::new(false),
                menu: Mutex::new(None),
            });
            let port = agentbar_server::start(hub, 0)?;
            let shared = app.state::<Shared>();
            write_bridge(&shared);
            log(&format!("AgentBar started on 127.0.0.1:{port}"));
            let first_run = !settings.offered_hooks;
            if first_run && cfg!(not(debug_assertions)) {
                // a tray app is most useful when it's always there; switch it off in the tray menu
                if let Err(e) = handle.autolaunch().enable() {
                    log(&format!("autostart: {e}"));
                }
            }
            build_tray(&handle)?;
            update_visibility(&handle, &shared);
            if first_run && !hooks::installed() {
                shared.settings.lock().unwrap().offered_hooks = true;
                shared.settings.lock().unwrap().save();
                let h = handle.clone();
                std::thread::spawn(move || hooks::change(&h, true));
            }
            Ok(())
        })
        .build(tauri::generate_context!())
        .expect("AgentBar couldn't start")
        .run(|app, event| {
            if let tauri::RunEvent::Exit = event {
                // the hook sees no bridge file and gets out of Claude Code's way
                bridge::remove(&bridge::bridge_path());
                let shared = app.state::<Shared>();
                shared.settings.lock().unwrap().save();
                log("AgentBar stopped");
            }
        });
}
