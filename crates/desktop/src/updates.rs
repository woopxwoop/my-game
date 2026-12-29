//! Updates from the repo's GitHub releases. New versions are found and downloaded in the
//! background; a menu item then offers to install them. Never by itself, because Windows
//! asks for administrator rights, and that shouldn't appear out of nowhere.
use std::time::Duration;

use tauri::menu::MenuItem;
use tauri::{AppHandle, Manager, Wry};
use tauri_plugin_dialog::{
    DialogExt, MessageDialogBuilder, MessageDialogButtons, MessageDialogKind,
};
use tauri_plugin_updater::{Update, UpdaterExt};
use tokio::sync::{Mutex, oneshot};

pub const MENU_ID: &str = "update";
const CHECK: &str = "Check for updates";

const FIRST_CHECK: Duration = Duration::from_secs(20);
const CHECK_EVERY: Duration = Duration::from_secs(6 * 60 * 60);
/// After a failed check, e.g. because the network isn't up yet after signing in.
const RETRY_AFTER: Duration = Duration::from_secs(10 * 60);

pub struct Updates {
    /// Shown in both the window's and the tray's menu.
    pub menu_item: MenuItem<Wry>,
    ready: Mutex<Option<Ready>>,
}

/// Downloaded, with its signature checked.
#[derive(Clone)]
struct Ready {
    update: Update,
    installer: Vec<u8>,
}

/// Start checking in the background.
pub fn start(app: &AppHandle) -> tauri::Result<()> {
    let menu_item = MenuItem::with_id(app, MENU_ID, CHECK, true, None::<&str>)?;
    app.manage(Updates {
        menu_item,
        ready: Mutex::default(),
    });
    let app = app.clone();
    tauri::async_runtime::spawn(async move {
        tokio::time::sleep(FIRST_CHECK).await;
        loop {
            let result = app.state::<Updates>().find(&app).await;
            let wait = if result.is_ok() {
                CHECK_EVERY
            } else {
                RETRY_AFTER
            };
            tokio::time::sleep(wait).await;
        }
    });
    Ok(())
}

/// The menu item was chosen: install the update that's ready, or look for one.
pub fn on_menu(app: &AppHandle) {
    let app = app.clone();
    tauri::async_runtime::spawn(async move {
        let updates = app.state::<Updates>();
        let _ = updates.menu_item.set_enabled(false);
        if let Err(e) = updates.chosen(&app).await {
            message(&app, e, MessageDialogKind::Warning).show(|_| {});
        }
        let _ = updates.menu_item.set_enabled(true);
    });
}

fn message(app: &AppHandle, text: String, kind: MessageDialogKind) -> MessageDialogBuilder<Wry> {
    app.dialog()
        .message(text)
        .title("Bulletin Board")
        .kind(kind)
}

impl Updates {
    async fn chosen(&self, app: &AppHandle) -> Result<(), String> {
        let ready = self.ready.lock().await.clone();
        let ready = match ready {
            Some(ready) => ready,
            None => {
                let _ = self.menu_item.set_text("Checking for updates…");
                let found = self.find(app).await;
                if !matches!(found, Ok(Some(_))) {
                    let _ = self.menu_item.set_text(CHECK);
                }
                let Some(ready) = found.map_err(|e| format!("Couldn't check for updates: {e}"))?
                else {
                    let version = &app.package_info().version;
                    let text = format!("You have the latest version, {version}.");
                    message(app, text, MessageDialogKind::Info).show(|_| {});
                    return Ok(());
                };
                if !ask_to_install(app, &ready.update.version).await {
                    return Ok(());
                }
                ready
            }
        };
        install(ready)
            .await
            .map_err(|e| format!("The update wasn't installed: {e}\n\nThe board is still running."))
    }

    /// Look for a newer version and download it.
    async fn find(&self, app: &AppHandle) -> tauri_plugin_updater::Result<Option<Ready>> {
        let mut ready = self.ready.lock().await;
        let updater = app
            .updater_builder()
            // The default removes the tray icon before Windows asks for permission, which
            // would leave the app without one if you decline.
            .on_before_exit(|| {})
            .build()?;
        let Some(update) = updater.check().await? else {
            return Ok(None);
        };
        if let Some(ready) = ready.as_ref()
            && ready.update.version == update.version
        {
            return Ok(Some(ready.clone()));
        }
        let installer = update.download(|_, _| {}, || {}).await?;
        let text = format!("Install update {}", update.version);
        let _ = self.menu_item.set_text(text);
        *ready = Some(Ready { update, installer });
        Ok(ready.clone())
    }
}

async fn ask_to_install(app: &AppHandle, version: &str) -> bool {
    let text = format!(
        "Version {version} is ready. The app closes, updates and opens again.\n\n\
         Windows will ask for administrator rights."
    );
    let (answer, answered) = oneshot::channel();
    message(app, text, MessageDialogKind::Info)
        .buttons(MessageDialogButtons::OkCancelCustom(
            "Install".into(),
            "Later".into(),
        ))
        .show(|yes| {
            let _ = answer.send(yes);
        });
    answered.await.unwrap_or(false)
}

/// Only returns if it failed, e.g. because you declined. Otherwise the installer takes
/// over: it replaces the app and opens it again.
async fn install(Ready { update, installer }: Ready) -> Result<(), String> {
    // Its own thread, because this waits for your answer to Windows' question.
    tauri::async_runtime::spawn_blocking(move || update.install(installer))
        .await
        .map_err(|e| e.to_string())?
        .map_err(|e| e.to_string())
}
