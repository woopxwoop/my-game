//! The settings window: turns .env into a form and back.
use board_server::config::{DEFAULT_BLOCKED_APPS, DEFAULT_POLL_SECONDS, DEFAULT_PORT};
use serde::{Deserialize, Serialize};
use tauri::{AppHandle, State, Url};
use tauri_plugin_opener::OpenerExt;

use crate::board::Board;

/// Stands for "block nothing" in the file, where an empty setting means the default.
const NO_APPS: &str = "none";

/// Numbers are text here so a mistake can be explained instead of refused by the parser.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Form {
    hosts: bool,
    canvas_feed_url: String,
    port: String,
    host_address: String,
    /// One per line.
    blocked_apps: String,
    poll_seconds: String,
}

type Changes = Vec<(&'static str, Option<String>)>;

impl Form {
    pub fn read(get: impl Fn(&str) -> Option<String>) -> Self {
        let gate_url = get("GATE_URL");
        let blocked = get("BLOCKED_APPS").unwrap_or_else(|| DEFAULT_BLOCKED_APPS.into());
        let blocked: Vec<_> = blocked
            .split(',')
            .map(str::trim)
            .filter(|name| !name.is_empty() && *name != NO_APPS)
            .collect();
        Self {
            hosts: gate_url.is_none(),
            canvas_feed_url: get("CANVAS_FEED_URL").unwrap_or_default(),
            port: get("PORT").unwrap_or_else(|| DEFAULT_PORT.to_string()),
            host_address: gate_url
                .map(|url| url.trim_end_matches("/api/gate").to_owned())
                .unwrap_or_default(),
            blocked_apps: blocked.join("\n"),
            poll_seconds: get("POLL_SECONDS").unwrap_or_else(|| DEFAULT_POLL_SECONDS.to_string()),
        }
    }

    /// What to change in the file. Host settings are left alone on other computers, so
    /// switching back finds them again.
    fn changes(&self) -> Result<Changes, String> {
        let mut changes: Changes = vec![
            ("BLOCKED_APPS", Some(self.apps()?)),
            (
                "POLL_SECONDS",
                Some(number("Check every", &self.poll_seconds, 5, 3600)?),
            ),
        ];
        if self.hosts {
            changes.extend([
                ("GATE_URL", None),
                ("CANVAS_FEED_URL", self.feed_url()?),
                ("PORT", Some(number("Port", &self.port, 1024, 65535)?)),
            ]);
        } else {
            changes.push(("GATE_URL", Some(self.gate_url()?)));
        }
        Ok(changes)
    }

    fn feed_url(&self) -> Result<Option<String>, String> {
        let url = self.canvas_feed_url.trim();
        if url.is_empty() {
            return Ok(None);
        }
        web_address(url)
            .map(|url| Some(url.into()))
            .ok_or_else(|| "The Canvas URL should start with https://".into())
    }

    fn gate_url(&self) -> Result<String, String> {
        let address = self.host_address.trim();
        let address = if address.contains("://") {
            address.to_owned()
        } else {
            format!("https://{address}")
        };
        web_address(&address)
            .and_then(|url| url.join("/api/gate").ok())
            .map(Into::into)
            .ok_or_else(|| {
                "The board's address should look like https://my-pc.tail1234.ts.net".into()
            })
    }

    fn apps(&self) -> Result<String, String> {
        let mut apps = Vec::new();
        for name in self.blocked_apps.split(['\n', ',']).map(str::trim) {
            if name.is_empty() {
                continue;
            }
            if name.contains(['\\', '/', '"', ':', '*', '?']) {
                return Err(format!("\"{name}\" should be just a name, like Game.exe"));
            }
            let has_exe = name.to_lowercase().ends_with(".exe");
            apps.push(if has_exe {
                name.to_owned()
            } else {
                format!("{name}.exe")
            });
        }
        Ok(if apps.is_empty() {
            NO_APPS.into()
        } else {
            apps.join(",")
        })
    }
}

fn web_address(text: &str) -> Option<Url> {
    let url = Url::parse(text).ok()?;
    (matches!(url.scheme(), "http" | "https") && url.has_host()).then_some(url)
}

fn number(name: &str, text: &str, min: u32, max: u32) -> Result<String, String> {
    match text.trim().parse::<u32>() {
        Ok(n) if (min..=max).contains(&n) => Ok(n.to_string()),
        _ => Err(format!("{name} should be a number from {min} to {max}")),
    }
}

#[tauri::command]
pub fn load_settings(board: State<'_, Board>) -> Form {
    Form::read(board.settings())
}

/// Saves and applies the settings. Returns why tasks didn't sync with them, if so.
#[tauri::command]
pub async fn save_settings(
    app: AppHandle,
    board: State<'_, Board>,
    settings: Form,
) -> Result<Option<String>, String> {
    let home = board.change_settings(&settings.changes()?).await?;
    crate::show_board(&app, home).map_err(|e| e.to_string())?;
    Ok(board.sync().await)
}

#[tauri::command]
pub fn show_settings_file(app: AppHandle, board: State<'_, Board>) {
    let _ = app.opener().reveal_item_in_dir(board.settings_file());
}

#[cfg(test)]
mod tests {
    use super::*;

    fn read(pairs: &[(&str, &str)]) -> Form {
        Form::read(|key| {
            let found = pairs.iter().find(|(k, _)| *k == key);
            found.map(|(_, v)| (*v).to_owned())
        })
    }
    fn change(form: &Form, key: &str) -> Option<Option<String>> {
        let changes = form.changes().unwrap();
        changes.into_iter().find(|(k, _)| *k == key).map(|(_, v)| v)
    }

    #[test]
    fn starts_from_the_defaults() {
        let form = read(&[]);
        assert!(form.hosts);
        assert_eq!(form.port, "7531");
        assert_eq!(form.blocked_apps, "GenshinImpact.exe\nYuanShen.exe");
        assert_eq!(change(&form, "CANVAS_FEED_URL"), Some(None));
    }

    #[test]
    fn another_computer_keeps_its_host_settings_untouched() {
        let mut form = read(&[("CANVAS_FEED_URL", "https://c/x.ics")]);
        form.hosts = false;
        for address in [
            "my-pc.ts.net",
            " https://my-pc.ts.net/ ",
            "https://my-pc.ts.net/api/gate",
        ] {
            form.host_address = address.into();
            let expected = Some(Some("https://my-pc.ts.net/api/gate".into()));
            assert_eq!(change(&form, "GATE_URL"), expected, "{address}");
        }
        assert_eq!(change(&form, "CANVAS_FEED_URL"), None);
        assert_eq!(
            read(&[("GATE_URL", "https://my-pc.ts.net/api/gate")]).host_address,
            "https://my-pc.ts.net"
        );
    }

    #[test]
    fn tidies_game_names_and_can_block_nothing() {
        let mut form = read(&[]);
        form.blocked_apps = " Game.exe\n\nOther ,Third.EXE".into();
        assert_eq!(form.apps().unwrap(), "Game.exe,Other.exe,Third.EXE");
        form.blocked_apps = " \n".into();
        assert_eq!(form.apps().unwrap(), NO_APPS);
        assert_eq!(read(&[("BLOCKED_APPS", NO_APPS)]).blocked_apps, "");
        form.blocked_apps = r"C:\Games\Game.exe".into();
        assert!(form.changes().is_err());
    }

    #[test]
    fn explains_mistakes() {
        let wrong = |edit: fn(&mut Form)| {
            let mut form = read(&[]);
            edit(&mut form);
            form.changes().unwrap_err()
        };
        assert!(wrong(|f| f.port = "80".into()).contains("1024 to 65535"));
        assert!(wrong(|f| f.poll_seconds = "often".into()).contains("Check every"));
        assert!(wrong(|f| f.canvas_feed_url = "my calendar".into()).contains("https://"));
        assert!(wrong(|f| f.hosts = false).contains("address"));
    }
}
