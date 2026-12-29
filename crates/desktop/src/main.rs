//! The desktop app: the board's server, a window showing its page, and a tray icon.
//! Closing the window leaves the server running, so phones can still use the board.
//!
//! On a computer that isn't the host (GATE_URL is set), it only shows the host's board.
#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod board;
mod settings;
mod updates;

use std::error::Error;
use std::path::PathBuf;

use tauri::menu::{CheckMenuItem, Menu, MenuItem, PredefinedMenuItem};
use tauri::tray::{MouseButton, MouseButtonState, TrayIconBuilder, TrayIconEvent};
use tauri::webview::NewWindowResponse;
use tauri::{App, AppHandle, Manager, Url, WebviewUrl, WebviewWindowBuilder, WindowEvent};
use tauri_plugin_autostart::{MacosLauncher, ManagerExt};
use tauri_plugin_dialog::{DialogExt, MessageDialogKind};
use tauri_plugin_opener::OpenerExt;

use crate::board::Board;
use crate::updates::Updates;

const WINDOW: &str = "board";
const SETTINGS: &str = "settings";
/// Passed when started at sign-in: stay in the tray until opened.
const HIDDEN: &str = "--hidden";

const NEW_SETTINGS: &str = "\
# Bulletin Board settings. Change them in the app: Settings, in its window or tray menu.
# After changing this file by hand, quit the app from its tray icon and open it again.

# ---- The computer that hosts the board ----

# Canvas: Calendar > \"Calendar Feed\" URL. Treat it like a password.
CANVAS_FEED_URL=

# Port the board listens on, on this computer only.
PORT=7531

# ---- Your other computers ----

# The host's address, to show its board here instead of starting a new one.
# GATE_URL=https://my-pc.tail1234.ts.net/api/gate

# ---- Play gate (any computer) ----

# Games to close while tasks are due (names from Task Manager > Details).
# BLOCKED_APPS=GenshinImpact.exe,YuanShen.exe
";

fn main() {
    let mut builder = tauri::Builder::default();
    // Development copies run alongside the installed app.
    if !cfg!(debug_assertions) {
        // Must come first: opening the app again shows the copy already running.
        builder = builder.plugin(tauri_plugin_single_instance::init(|app, _, _| {
            show_window(app)
        }));
    }
    builder
        .plugin(tauri_plugin_autostart::init(
            MacosLauncher::LaunchAgent,
            Some(vec![HIDDEN]),
        ))
        .plugin(tauri_plugin_dialog::init())
        .plugin(tauri_plugin_opener::init())
        .plugin(tauri_plugin_updater::Builder::new().build())
        .invoke_handler(tauri::generate_handler![
            settings::load_settings,
            settings::save_settings,
            settings::show_settings_file
        ])
        .setup(start)
        // For both the tray's menu and the window's.
        .on_menu_event(|app, event| match event.id().as_ref() {
            "open" => show_window(app),
            "settings" => show_settings(app),
            updates::MENU_ID => updates::on_menu(app),
            "quit" => app.exit(0),
            _ => {}
        })
        .on_window_event(|window, event| {
            if let WindowEvent::CloseRequested { api, .. } = event
                && window.label() == WINDOW
            {
                api.prevent_close();
                let _ = window.hide();
            }
        })
        .run(tauri::generate_context!())
        .expect("the app's event loop starts");
}

fn start(app: &mut App) -> Result<(), Box<dyn Error>> {
    let folder = board_folder(app.handle())?;
    let board = Board::new(folder.clone(), app.path().resource_dir()?.join("dist"));
    if !board.settings_file().exists() {
        std::fs::create_dir_all(&folder)?;
        std::fs::write(board.settings_file(), NEW_SETTINGS)?;
    }
    let get = board.settings();
    let is_new = get("CANVAS_FEED_URL").is_none() && get("GATE_URL").is_none();
    let started = tauri::async_runtime::block_on(board.start());
    app.manage(board);
    updates::start(app.handle())?;
    add_tray(app)?;

    let handle = app.handle().clone();
    match started {
        Ok(home) => {
            add_window(&handle, home, !is_hidden_start())?;
            if is_new && !is_hidden_start() {
                show_settings(&handle);
            }
        }
        // Not the blocking version: that would freeze the thread that draws it.
        Err(e) => app
            .dialog()
            .message(format!(
                "{e}\n\nCheck the settings. Another copy of the board may be running."
            ))
            .title("Bulletin Board can't start")
            .kind(MessageDialogKind::Error)
            .show(move |_| show_settings(&handle)),
    }
    Ok(())
}

fn is_hidden_start() -> bool {
    std::env::args().any(|arg| arg == HIDDEN)
}

/// Where settings and the database live. Development copies keep away from the real ones.
fn board_folder(app: &AppHandle) -> tauri::Result<PathBuf> {
    match std::env::var_os("BOARD_DIR") {
        Some(dir) => Ok(dir.into()),
        None if cfg!(debug_assertions) => Ok("data/app-dev".into()),
        None => app.path().app_data_dir(),
    }
}

/// Show the board at `home`, after its settings changed.
fn show_board(app: &AppHandle, home: Url) -> tauri::Result<()> {
    match app.get_webview_window(WINDOW) {
        Some(window) => window.navigate(home),
        // The board couldn't start before.
        None => add_window(app, home, true),
    }
}

fn add_window(app: &AppHandle, home: Url, visible: bool) -> tauri::Result<()> {
    let (for_links, for_new_windows) = (app.clone(), app.clone());
    let settings = MenuItem::with_id(app, "settings", "Settings", true, None::<&str>)?;
    WebviewWindowBuilder::new(app, WINDOW, WebviewUrl::External(home))
        .title("Bulletin Board")
        .menu(Menu::with_items(
            app,
            &[&settings, &app.state::<Updates>().menu_item],
        )?)
        .inner_size(760.0, 800.0)
        .min_inner_size(340.0, 400.0)
        .visible(visible)
        // The window only ever shows the board. Links open in the normal browser.
        .on_navigation(move |url| {
            let ours = for_links.state::<Board>().is_home(url);
            if !ours {
                open_in_browser(&for_links, url);
            }
            ours
        })
        .on_new_window(move |url, _| {
            open_in_browser(&for_new_windows, &url);
            NewWindowResponse::Deny
        })
        .build()?;
    Ok(())
}

fn show_settings(app: &AppHandle) {
    if let Some(window) = app.get_webview_window(SETTINGS) {
        let _ = window.unminimize();
        let _ = window.set_focus();
        return;
    }
    // Its own thread: on Windows, making a window inside an event handler can hang.
    let app = app.clone();
    std::thread::spawn(move || {
        let page = WebviewUrl::App("settings.html".into());
        let window = WebviewWindowBuilder::new(&app, SETTINGS, page)
            .title("Bulletin Board settings")
            .inner_size(520.0, 700.0)
            .min_inner_size(360.0, 400.0)
            .build();
        if let Err(e) = window {
            app.dialog()
                .message(format!("Couldn't open the settings: {e}"))
                .kind(MessageDialogKind::Error)
                .show(|_| {});
        }
    });
}

/// Task links come from outside (Canvas), so only ever open web pages.
fn open_in_browser(app: &AppHandle, url: &Url) {
    if matches!(url.scheme(), "http" | "https") {
        let _ = app.opener().open_url(url.as_str(), None::<&str>);
    }
}

fn add_tray(app: &App) -> Result<(), Box<dyn Error>> {
    let open = MenuItem::with_id(app, "open", "Open", true, None::<&str>)?;
    let at_sign_in = CheckMenuItem::with_id(
        app,
        "at-sign-in",
        "Start at sign-in",
        // A development copy would replace the installed app's setting.
        !cfg!(debug_assertions),
        app.autolaunch().is_enabled().unwrap_or(false),
        None::<&str>,
    )?;
    let settings = MenuItem::with_id(app, "settings", "Settings", true, None::<&str>)?;
    let quit = MenuItem::with_id(app, "quit", "Quit", true, None::<&str>)?;
    let menu = Menu::with_items(
        app,
        &[
            &open,
            &settings,
            &PredefinedMenuItem::separator(app)?,
            &at_sign_in,
            &app.state::<Updates>().menu_item,
            &PredefinedMenuItem::separator(app)?,
            &quit,
        ],
    )?;

    let icon = app.default_window_icon().ok_or("the app has no icon")?;
    TrayIconBuilder::new()
        .icon(icon.clone())
        .tooltip("Bulletin Board")
        .menu(&menu)
        .show_menu_on_left_click(false)
        .on_tray_icon_event(|tray, event| {
            if let TrayIconEvent::Click {
                button: MouseButton::Left,
                button_state: MouseButtonState::Up,
                ..
            } = event
            {
                show_window(tray.app_handle());
            }
        })
        .on_menu_event(move |app, event| {
            if event.id() == "at-sign-in" {
                toggle_start_at_sign_in(app, &at_sign_in);
            }
        })
        .build(app)?;
    Ok(())
}

fn show_window(app: &AppHandle) {
    if let Some(window) = app.get_webview_window(WINDOW) {
        let _ = window.show();
        let _ = window.unminimize();
        let _ = window.set_focus();
    }
}

fn toggle_start_at_sign_in(app: &AppHandle, item: &CheckMenuItem<tauri::Wry>) {
    let autostart = app.autolaunch();
    let result = if autostart.is_enabled().unwrap_or(false) {
        autostart.disable()
    } else {
        autostart.enable()
    };
    if let Err(e) = result {
        app.dialog()
            .message(format!("Couldn't change this setting: {e}"))
            .kind(MessageDialogKind::Error)
            .show(|_| {});
    }
    // Show what is really set, whether or not that worked.
    let _ = item.set_checked(autostart.is_enabled().unwrap_or(false));
}
