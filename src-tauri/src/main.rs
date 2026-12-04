#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod bridge;
mod capture;
mod install;
mod server;
mod settings;

use std::sync::Mutex;

use tauri::menu::{Menu, MenuItem, PredefinedMenuItem};
use tauri::tray::{MouseButton, MouseButtonState, TrayIconBuilder, TrayIconEvent};
use tauri::{AppHandle, Emitter, Manager, PhysicalPosition, PhysicalSize, State};

use capture::Capture;
use server::{Approvals, Decision};
use settings::{Settings, SettingsStore};

#[derive(Default)]
struct LastCapture(Mutex<Option<Capture>>);

#[tauri::command]
fn resolve_approval(id: String, allow: bool, reason: Option<String>, approvals: State<Approvals>) -> bool {
    approvals.resolve(&id, Decision { allow, reason })
}

/// Resizes the bar (logical px) and keeps it centred at the top of its screen.
#[tauri::command]
fn set_bar_size(app: AppHandle, width: f64, height: f64) -> Result<(), String> {
    let win = app.get_webview_window("bar").ok_or("no bar window")?;
    let mon = win
        .current_monitor()
        .ok()
        .flatten()
        .or_else(|| win.primary_monitor().ok().flatten())
        .ok_or("no monitor")?;
    let scale = mon.scale_factor();
    let size = PhysicalSize::new((width * scale).round() as u32, (height * scale).round() as u32);
    let pos = PhysicalPosition::new(
        mon.position().x + (mon.size().width as i32 - size.width as i32) / 2,
        mon.position().y,
    );
    win.set_size(size).map_err(|e| e.to_string())?;
    win.set_position(pos).map_err(|e| e.to_string())?;
    Ok(())
}

#[tauri::command]
fn get_settings(store: State<SettingsStore>) -> Settings {
    store.get()
}

#[tauri::command]
fn save_settings(settings: Settings, store: State<SettingsStore>) -> Result<(), String> {
    store.set(settings)
}

#[tauri::command]
fn hooks_status() -> Result<install::HookStatus, String> {
    install::status()
}

#[tauri::command]
fn install_hooks() -> Result<install::HookStatus, String> {
    install::install()
}

#[tauri::command]
fn uninstall_hooks() -> Result<install::HookStatus, String> {
    install::uninstall()
}

/// Called when the robot is dropped outside the bar: screenshot the window
/// under the mouse pointer.
#[tauri::command]
async fn capture_under_cursor(app: AppHandle) -> Result<Capture, String> {
    let p = app.cursor_position().map_err(|e| e.to_string())?;
    let (x, y) = (p.x.round() as i32, p.y.round() as i32);
    let cap = tauri::async_runtime::spawn_blocking(move || capture::capture_at(x, y))
        .await
        .map_err(|e| e.to_string())??;
    *app.state::<LastCapture>().0.lock().unwrap() = Some(cap.clone());
    Ok(cap)
}

#[tauri::command]
async fn ask_about_capture(app: AppHandle, question: String) -> Result<String, String> {
    let cap = app
        .state::<LastCapture>()
        .0
        .lock()
        .unwrap()
        .clone()
        .ok_or("Drag the robot onto a window first.")?;
    let provider = app.state::<SettingsStore>().get().ask_provider;
    tauri::async_runtime::spawn_blocking(move || capture::ask(&provider, &question, &cap))
        .await
        .map_err(|e| e.to_string())?
}

fn toggle_bar(app: &AppHandle) {
    if let Some(w) = app.get_webview_window("bar") {
        if w.is_visible().unwrap_or(false) {
            let _ = w.hide();
        } else {
            let _ = w.show();
        }
    }
}

fn main() {
    let args: Vec<String> = std::env::args().collect();
    if args.get(1).map(|a| a == "--hook").unwrap_or(false) {
        let agent = args.get(2).map(String::as_str).unwrap_or("claude");
        std::process::exit(bridge::run(agent));
    }

    tauri::Builder::default()
        .plugin(tauri_plugin_single_instance::init(|app, _args, _cwd| {
            if let Some(w) = app.get_webview_window("bar") {
                let _ = w.show();
            }
        }))
        .plugin(tauri_plugin_notification::init())
        .manage(Approvals::default())
        .manage(LastCapture::default())
        .setup(|app| {
            let dir = app.path().app_config_dir()?;
            app.manage(SettingsStore::load(dir));

            let show = MenuItem::with_id(app, "toggle", "Show / hide bar", true, None::<&str>)?;
            let hooks = MenuItem::with_id(app, "install", "Connect Claude Code and Codex", true, None::<&str>)?;
            let unhook = MenuItem::with_id(app, "uninstall", "Disconnect hooks", true, None::<&str>)?;
            let quit = MenuItem::with_id(app, "quit", "Quit Ilend", true, None::<&str>)?;
            let sep = PredefinedMenuItem::separator(app)?;
            let menu = Menu::with_items(app, &[&show, &hooks, &unhook, &sep, &quit])?;
            TrayIconBuilder::with_id("ilend")
                .icon(app.default_window_icon().cloned().ok_or("no icon")?)
                .tooltip("Ilend")
                .menu(&menu)
                .show_menu_on_left_click(false)
                .on_menu_event(|app, e| match e.id.as_ref() {
                    "toggle" => toggle_bar(app),
                    "install" => {
                        let r = install::install().map(|_| "Hooks connected".to_string());
                        let _ = app.emit("ilend://toast", r.unwrap_or_else(|e| e));
                    }
                    "uninstall" => {
                        let r = install::uninstall().map(|_| "Hooks removed".to_string());
                        let _ = app.emit("ilend://toast", r.unwrap_or_else(|e| e));
                    }
                    "quit" => app.exit(0),
                    _ => {}
                })
                .on_tray_icon_event(|tray, e| {
                    if let TrayIconEvent::Click { button: MouseButton::Left, button_state: MouseButtonState::Up, .. } = e {
                        toggle_bar(tray.app_handle());
                    }
                })
                .build(app)?;

            server::start(app.handle().clone());
            Ok(())
        })
        .invoke_handler(tauri::generate_handler![
            resolve_approval,
            set_bar_size,
            get_settings,
            save_settings,
            hooks_status,
            install_hooks,
            uninstall_hooks,
            capture_under_cursor,
            ask_about_capture
        ])
        .run(tauri::generate_context!())
        .expect("error while running Ilend");
}
