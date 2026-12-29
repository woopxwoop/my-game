//! The board this app shows: its own server, or another computer's (GATE_URL is set).
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};
use std::time::Duration;

use board_server::config::{Config, edit_env, read_settings};
use board_server::{server, sync::Syncer};
use tauri::Url;
use tokio::sync::oneshot;
use tokio::task::JoinHandle;

pub struct Board {
    folder: PathBuf,
    web_dir: PathBuf,
    /// The page's address. The window only shows this site.
    home: Mutex<Option<Url>>,
    running: tokio::sync::Mutex<Option<Running>>,
}

struct Running {
    stop: oneshot::Sender<()>,
    task: JoinHandle<Result<(), String>>,
    syncer: Arc<Syncer>,
}

impl Board {
    pub fn new(folder: PathBuf, web_dir: PathBuf) -> Self {
        Self {
            folder,
            web_dir,
            home: Mutex::default(),
            running: Default::default(),
        }
    }

    pub fn settings_file(&self) -> PathBuf {
        self.folder.join(".env")
    }

    pub fn settings(&self) -> impl Fn(&str) -> Option<String> + use<> {
        read_settings(&self.folder)
    }

    pub fn is_home(&self, url: &Url) -> bool {
        let home = self.home.lock().unwrap_or_else(|e| e.into_inner());
        home.as_ref()
            .is_some_and(|home| home.origin() == url.origin())
    }

    /// Start with the settings as they are now, replacing whatever was running. Returns
    /// the page's address.
    pub async fn start(&self) -> Result<Url, String> {
        let mut running = self.running.lock().await;
        if let Some(old) = running.take() {
            old.stop().await;
        }
        let home = match self.settings()("GATE_URL") {
            Some(gate_url) => Url::parse(&gate_url)
                .and_then(|url| url.join("/"))
                .map_err(|e| format!("The board's address (GATE_URL) isn't valid: {e}"))?,
            None => {
                let (home, server) = serve(&self.folder, &self.web_dir).await?;
                *running = Some(server);
                home
            }
        };
        *self.home.lock().unwrap_or_else(|e| e.into_inner()) = Some(home.clone());
        Ok(home)
    }

    /// Save these settings and restart with them. If that fails, the old ones are put back.
    pub async fn change_settings(&self, changes: &[(&str, Option<String>)]) -> Result<Url, String> {
        let file = self.settings_file();
        let old = std::fs::read_to_string(&file)
            .map_err(|e| format!("Can't read {}: {e}", file.display()))?;
        write(&file, &edit_env(&old, changes)?)?;
        match self.start().await {
            Ok(home) => Ok(home),
            Err(e) => {
                write(&file, &old)?;
                // If the old ones don't work either, there's still only one thing to fix.
                let _ = self.start().await;
                Err(format!("{e}\nNothing was changed."))
            }
        }
    }

    /// Sync now. Returns what went wrong, if anything did.
    pub async fn sync(&self) -> Option<String> {
        let syncer = self.running.lock().await.as_ref()?.syncer.clone();
        match syncer.sync().await {
            Ok(Ok(())) => syncer.last_error(),
            Ok(Err(e)) => Some(e.to_string()),
            Err(e) => Some(e.to_string()),
        }
    }
}

async fn serve(folder: &Path, web_dir: &Path) -> Result<(Url, Running), String> {
    let mut config = Config::load(folder)?;
    config.web_dir = web_dir.to_owned();
    let server = server::start(&config).await?;
    let home = format!("http://localhost:{}/", config.port);
    let home = home.parse().map_err(|e| format!("{home}: {e}"))?;

    let (stop, stopped) = oneshot::channel();
    let syncer = server.syncer();
    let task = tokio::spawn(server.run(async {
        let _ = stopped.await;
    }));
    Ok((home, Running { stop, task, syncer }))
}

impl Running {
    /// Lets requests in progress finish, so no window is left talking to the old server.
    async fn stop(mut self) {
        let _ = self.stop.send(());
        let patience = Duration::from_secs(3);
        if tokio::time::timeout(patience, &mut self.task)
            .await
            .is_err()
        {
            self.task.abort();
            let _ = self.task.await;
        }
    }
}

/// Never leaves half a file behind.
fn write(file: &Path, text: &str) -> Result<(), String> {
    let new = file.with_extension("new");
    std::fs::write(&new, text)
        .and_then(|()| std::fs::rename(&new, file))
        .map_err(|e| format!("Can't save {}: {e}", file.display()))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn free_port() -> u16 {
        let listener = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
        listener.local_addr().unwrap().port()
    }
    fn answers(port: u16) -> bool {
        std::net::TcpStream::connect(("127.0.0.1", port)).is_ok()
    }

    #[tokio::test]
    async fn applies_changes_and_undoes_ones_that_fail() {
        let folder = std::env::temp_dir().join(format!("board-app-{}", std::process::id()));
        std::fs::create_dir_all(&folder).unwrap();
        let (first, second) = (free_port(), free_port());
        std::fs::write(folder.join(".env"), format!("# mine\nPORT={first}\n")).unwrap();
        let board = Board::new(folder.clone(), folder.clone());
        let port = |p: u16| [("PORT", Some(p.to_string()))];

        let home = board.start().await.unwrap();
        assert!(answers(first) && board.is_home(&home));
        // The same port again: the old server has to let go of it first.
        board.change_settings(&port(first)).await.unwrap();
        board.change_settings(&port(second)).await.unwrap();
        assert!(answers(second) && !answers(first) && !board.is_home(&home));
        assert!(board.sync().await.unwrap().contains("Canvas"));

        let taken = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
        let taken = (taken.local_addr().unwrap().port(), taken);
        assert!(board.change_settings(&port(taken.0)).await.is_err());
        assert!(answers(second), "still running as before");
        let file = std::fs::read_to_string(folder.join(".env")).unwrap();
        assert_eq!(file, format!("# mine\nPORT={second}\n"));

        let gate_url = Some("https://pc.x.ts.net/api/gate".to_owned());
        let home = board
            .change_settings(&[("GATE_URL", gate_url)])
            .await
            .unwrap();
        assert_eq!(home.as_str(), "https://pc.x.ts.net/");
        assert!(!answers(second), "another computer hosts it now");
        std::fs::remove_dir_all(&folder).unwrap();
    }
}
