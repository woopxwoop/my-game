//! The desktop app: the board's server, a window showing its page, and a tray icon.
//! Closing the window leaves the server running, so phones can still use the board.
#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

use std::error::Error;
use std::path::{Path, PathBuf};

use board_server::{config::Config, server};
use tauri::menu::{CheckMenuItem, Menu, MenuItem, PredefinedMenuItem};
use tauri::tray::{MouseButton, MouseButtonState, TrayIconBuilder, TrayIconEvent};
use tauri::webview::NewWindowResponse;
use tauri::{App, AppHandle, Manager, Url, WebviewUrl, WebviewWindowBuilder, WindowEvent};
use tauri_plugin_autostart::{MacosLauncher, ManagerExt};
use tauri_plugin_dialog::{DialogExt, MessageDialogKind};
use tauri_plugin_opener::OpenerExt;

const WINDOW: &str = "board";
/// Passed when started at sign-in: stay in the tray until opened.
const HIDDEN: &str = "--hidden";

const NEW_SETTINGS: &str = "\
# Bulletin Board settings. Quit the app from its tray icon and open it again after
# changing anything.

# Canvas: Calendar > \"Calendar Feed\" URL. Treat it like a password.
CANVAS_FEED_URL=

# Port the board listens on, on this computer only.
PORT=7531
";

fn main() {
    tauri::Builder::default()
        // Must come first: opening the app again shows the copy already running.
        .plugin(tauri_plugin_single_instance::init(|app, _, _| {
            show_window(app)
        }))
        .plugin(tauri_plugin_autostart::init(
            MacosLauncher::LaunchAgent,
            Some(vec![HIDDEN]),
        ))
        .plugin(tauri_plugin_dialog::init())
        .plugin(tauri_plugin_opener::init())
        .setup(|app| {
            if let Err(e) = start(app) {
                // Not the blocking version: that would freeze the thread that draws it.
                let handle = app.handle().clone();
                app.dialog()
                    .message(e.to_string())
                    .title("Bulletin Board can't start")
                    .kind(MessageDialogKind::Error)
                    .show(move |_| handle.exit(1));
            }
            Ok(())
        })
        .on_window_event(|window, event| {
            if let WindowEvent::CloseRequested { api, .. } = event {
                api.prevent_close();
                let _ = window.hide();
            }
        })
        .run(tauri::generate_context!())
        .expect("the app's event loop starts");
}

fn start(app: &mut App) -> Result<(), Box<dyn Error>> {
    let folder = board_folder(app.handle())?;
    let settings = folder.join(".env");
    if !settings.exists() {
        std::fs::create_dir_all(&folder)?;
        std::fs::write(&settings, NEW_SETTINGS)?;
    }

    let mut config = Config::load(&folder)?;
    config.web_dir = app.path().resource_dir()?.join("dist");
    let port = config.port;
    let server = tauri::async_runtime::block_on(server::start(&config)).map_err(|e| {
        format!(
            "{e}\n\nIf another copy of the board is running, stop it, or change PORT in\n{}",
            settings.display()
        )
    })?;
    tauri::async_runtime::spawn(server.run(std::future::pending()));

    add_window(app, port)?;
    add_tray(app, settings)?;
    Ok(())
}

/// Where settings and the database live. BOARD_DIR overrides it, for development.
fn board_folder(app: &AppHandle) -> tauri::Result<PathBuf> {
    match std::env::var_os("BOARD_DIR") {
        Some(dir) => Ok(dir.into()),
        None => app.path().app_data_dir(),
    }
}

fn add_window(app: &App, port: u16) -> Result<(), Box<dyn Error>> {
    let home: Url = format!("http://localhost:{port}/").parse()?;
    let origin = home.origin();
    let (for_links, for_new_windows) = (app.handle().clone(), app.handle().clone());
    WebviewWindowBuilder::new(app, WINDOW, WebviewUrl::External(home))
        .title("Bulletin Board")
        .inner_size(760.0, 800.0)
        .min_inner_size(340.0, 400.0)
        .visible(!std::env::args().any(|arg| arg == HIDDEN))
        // The window only ever shows the board. Links open in the normal browser.
        .on_navigation(move |url| {
            let ours = url.origin() == origin;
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

/// Task links come from outside (Canvas), so only ever open web pages.
fn open_in_browser(app: &AppHandle, url: &Url) {
    if matches!(url.scheme(), "http" | "https") {
        let _ = app.opener().open_url(url.as_str(), None::<&str>);
    }
}

fn add_tray(app: &App, settings: PathBuf) -> Result<(), Box<dyn Error>> {
    let open = MenuItem::with_id(app, "open", "Open", true, None::<&str>)?;
    let at_sign_in = CheckMenuItem::with_id(
        app,
        "at-sign-in",
        "Start at sign-in",
        true,
        app.autolaunch().is_enabled().unwrap_or(false),
        None::<&str>,
    )?;
    let show_settings =
        MenuItem::with_id(app, "settings", "Show settings file", true, None::<&str>)?;
    let quit = MenuItem::with_id(app, "quit", "Quit", true, None::<&str>)?;
    let menu = Menu::with_items(
        app,
        &[
            &open,
            &PredefinedMenuItem::separator(app)?,
            &at_sign_in,
            &show_settings,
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
        .on_menu_event(move |app, event| match event.id().as_ref() {
            "open" => show_window(app),
            "at-sign-in" => toggle_start_at_sign_in(app, &at_sign_in),
            "settings" => show_file(app, &settings),
            "quit" => app.exit(0),
            _ => {}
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

fn show_file(app: &AppHandle, path: &Path) {
    let _ = app.opener().reveal_item_in_dir(path);
}
