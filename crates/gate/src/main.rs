//! The play gate: asks the board whether games are locked, and closes them if they are.
//!
//!     board-gate [folder]     folder holding .env and data/ (default: the current one)
//!
//! Settings are in .env (see .env.example). It must run as administrator to close games
//! that do, so it is a separate program: the board itself never needs those rights.
#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

#[cfg(not(windows))]
compile_error!("The play gate only works on Windows.");

mod log;
mod rules;
mod windows;

use std::path::PathBuf;
use std::time::{Duration, Instant};

use board_server::config::{
    DEFAULT_BLOCKED_APPS, DEFAULT_POLL_SECONDS, DEFAULT_PORT, read_settings,
};

use crate::log::Log;
use crate::rules::{Gate, REUSE_ANSWER_FOR, Rules, lock_message};

#[derive(PartialEq)]
struct Settings {
    gate_url: String,
    /// This PC runs the board itself.
    is_host: bool,
    /// Lowercase .exe names.
    blocked: Vec<String>,
    poll: Duration,
}

impl Settings {
    fn from_lookup(get: impl Fn(&str) -> Option<String>) -> Self {
        let gate_url = get("GATE_URL");
        let port = get("PORT").unwrap_or_else(|| DEFAULT_PORT.to_string());
        let seconds = get("POLL_SECONDS").and_then(|s| s.parse().ok());
        Self {
            is_host: gate_url.is_none(),
            gate_url: gate_url.unwrap_or_else(|| format!("http://localhost:{port}/api/gate")),
            blocked: get("BLOCKED_APPS")
                .unwrap_or_else(|| DEFAULT_BLOCKED_APPS.into())
                .split(',')
                .map(|name| name.trim().to_lowercase())
                .filter(|name| !name.is_empty())
                .collect(),
            poll: Duration::from_secs(
                seconds
                    .filter(|s| *s > 0)
                    .unwrap_or(DEFAULT_POLL_SECONDS.into()),
            ),
        }
    }

    fn summary(&self) -> String {
        format!(
            "Watching {} every {}s via {}",
            self.blocked.join(", "),
            self.poll.as_secs(),
            self.gate_url
        )
    }
}

async fn ask(client: &reqwest::Client, url: &str) -> Result<Gate, String> {
    let answer = async {
        client
            .get(url)
            .send()
            .await?
            .error_for_status()?
            .json()
            .await
    };
    answer.await.map_err(|e: reqwest::Error| {
        if e.is_timeout() {
            "it took too long to answer".into()
        } else if e.is_connect() {
            "nothing is answering there".into()
        } else {
            e.without_url().to_string()
        }
    })
}

#[tokio::main(flavor = "current_thread")]
async fn main() -> Result<(), String> {
    let folder: PathBuf = std::env::args_os().nth(1).unwrap_or_default().into();
    let load = || Settings::from_lookup(read_settings(&folder));
    let mut settings = load();
    let mut log = Log::open(&folder.join("data"));
    log.line(&settings.summary());

    let client = reqwest::Client::builder()
        .timeout(Duration::from_secs(10))
        .no_proxy()
        .build()
        .map_err(|e| e.to_string())?;
    let mut rules = Rules::new(settings.is_host);
    let mut outage = Outage::default();

    loop {
        // Read every time, because restarting the gate takes administrator rights.
        let now = load();
        if now != settings {
            log.line(&now.summary());
            if now.gate_url != settings.gate_url {
                rules.board_changed(now.is_host);
                outage = Outage::default();
            }
            settings = now;
        }

        let fresh = ask(&client, &settings.gate_url).await;
        let error = fresh.as_ref().err().cloned();
        let answer = rules.answer(fresh.ok(), Instant::now());
        outage.record(error, answer.as_ref(), &mut log);
        if let Some(gate) = answer {
            enforce(&gate, &mut rules, &settings.blocked, &mut log);
        }
        tokio::time::sleep(settings.poll).await;
    }
}

fn enforce(gate: &Gate, rules: &mut Rules, blocked: &[String], log: &mut Log) {
    let mut running = match windows::processes() {
        Ok(all) => all,
        Err(e) => return log.line(&format!("Can't list running programs: {e}")),
    };
    running.retain(|p| blocked.contains(&p.name.to_lowercase()));

    let to_close = rules.pick_to_close(gate, running);
    for game in &to_close {
        match windows::close(game.pid) {
            Ok(()) => log.line(&format!("Closed {} (pid {}).", game.name, game.pid)),
            Err(e) if e.kind() == std::io::ErrorKind::PermissionDenied => log.line(&format!(
                "Couldn't close {}: access denied, run this as administrator",
                game.name
            )),
            Err(e) => log.line(&format!("Couldn't close {}: {e}", game.name)),
        }
    }
    if !to_close.is_empty() {
        windows::notify(lock_message(gate));
    }
}

/// Logs when the board stops and starts answering, rather than every failed check.
#[derive(Default)]
struct Outage {
    since: Option<Instant>,
    failed_checks: u32,
    gave_up: bool,
}

impl Outage {
    fn record(&mut self, error: Option<String>, answer: Option<&Gate>, log: &mut Log) {
        let Some(error) = error else {
            if let Some(since) = self.since {
                log.line(&format!(
                    "The board answers again, after {}s and {} failed checks.",
                    since.elapsed().as_secs(),
                    self.failed_checks
                ));
                *self = Self::default();
            }
            return;
        };

        self.failed_checks += 1;
        let started = self.since.is_none();
        self.since.get_or_insert_with(Instant::now);
        let now_open = answer.is_none() && !self.gave_up;
        self.gave_up |= answer.is_none();
        if !started && !now_open {
            return;
        }

        let memory = windows::free_memory_mb().map_or("unknown".into(), |mb| format!("{mb} MB"));
        let doing = match answer {
            Some(gate) => format!(
                "Keeping its last answer ({}) for up to {} minutes.",
                if gate.locked { "locked" } else { "unlocked" },
                REUSE_ANSWER_FOR.as_secs() / 60
            ),
            None => "Leaving games alone.".into(),
        };
        log.line(&format!(
            "Can't reach the board: {error}. Free memory: {memory}. {doing}"
        ));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn settings(pairs: &[(&str, &str)]) -> Settings {
        Settings::from_lookup(|key| {
            let found = pairs.iter().find(|(k, _)| *k == key);
            found.map(|(_, v)| (*v).to_owned())
        })
    }

    #[test]
    fn the_host_asks_itself() {
        let s = settings(&[("PORT", "8000"), ("BLOCKED_APPS", " A.exe, ,b.EXE")]);
        assert_eq!(s.gate_url, "http://localhost:8000/api/gate");
        assert!(s.is_host);
        assert_eq!(s.blocked, ["a.exe", "b.exe"]);
    }

    #[test]
    fn other_computers_ask_the_host() {
        let s = settings(&[
            ("GATE_URL", "https://pc.x.ts.net/api/gate"),
            ("POLL_SECONDS", "0"),
        ]);
        assert!(!s.is_host);
        assert_eq!(s.poll, Duration::from_secs(30));
    }
}
