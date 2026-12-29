//! Settings, from environment variables or .env (see .env.example).
use std::collections::HashMap;
use std::path::{Path, PathBuf};

pub const DEFAULT_PORT: u16 = 7531;
pub const DEFAULT_BLOCKED_APPS: &str = "GenshinImpact.exe,YuanShen.exe";
pub const DEFAULT_POLL_SECONDS: u32 = 30;

#[derive(Debug, Clone)]
pub struct Config {
    pub port: u16,
    pub sources: String,
    /// A credential: anyone with it can read your calendar.
    pub canvas_feed_url: Option<String>,
    pub database_path: PathBuf,
    /// The built page (`pnpm build`).
    pub web_dir: PathBuf,
}

impl Config {
    /// Settings for the board in `folder`: its .env (which may be missing), overridden by
    /// real environment variables. Relative paths in them start from `folder`.
    pub fn load(folder: &Path) -> Result<Self, String> {
        let mut config = Self::from_lookup(read_settings(folder))?;
        config.database_path = folder.join(config.database_path);
        config.web_dir = folder.join(config.web_dir);
        Ok(config)
    }

    fn from_lookup(get: impl Fn(&str) -> Option<String>) -> Result<Self, String> {
        let port = match get("PORT") {
            Some(p) => p
                .parse()
                .map_err(|_| format!("PORT must be a number from 1 to 65535, not \"{p}\""))?,
            None => DEFAULT_PORT,
        };
        Ok(Self {
            port,
            sources: get("SOURCES").unwrap_or_else(|| "canvas".into()),
            canvas_feed_url: get("CANVAS_FEED_URL"),
            database_path: get("DATABASE_PATH")
                .unwrap_or_else(|| "data/board.sqlite".into())
                .into(),
            web_dir: get("WEB_DIR").unwrap_or_else(|| "dist".into()).into(),
        })
    }
}

/// Looks settings up in real environment variables, then in `folder`'s .env (which may be
/// missing). Empty ones count as unset.
pub fn read_settings(folder: &Path) -> impl Fn(&str) -> Option<String> + use<> {
    let file = std::fs::read_to_string(folder.join(".env")).unwrap_or_default();
    let file = parse_env(&file);
    move |key| non_empty(std::env::var(key).ok()).or_else(|| non_empty(file.get(key).cloned()))
}

fn non_empty(value: Option<String>) -> Option<String> {
    value.map(|v| v.trim().to_owned()).filter(|v| !v.is_empty())
}

/// KEY=VALUE lines. Comments and blank lines are skipped, surrounding quotes removed.
fn parse_env(text: &str) -> HashMap<String, String> {
    text.trim_start_matches('\u{feff}')
        .lines()
        .filter(|line| !line.trim_start().starts_with('#'))
        .filter_map(|line| line.split_once('='))
        .map(|(key, value)| (key.trim().to_owned(), unquote(value.trim()).to_owned()))
        .collect()
}

fn unquote(value: &str) -> &str {
    for quote in ['"', '\''] {
        // The value ends at the closing quote; anything after it is a comment.
        if let Some((inner, _)) = value.strip_prefix(quote).and_then(|v| v.split_once(quote)) {
            return inner;
        }
    }
    value.split('#').next().unwrap_or_default().trim_end()
}

/// Change settings in the text of a .env file, leaving comments and other settings as they
/// are. None removes a setting. A new one goes under its commented-out example, if any.
pub fn edit_env(text: &str, changes: &[(&str, Option<String>)]) -> Result<String, String> {
    let newline = if text.contains("\r\n") { "\r\n" } else { "\n" };
    let text = text.trim_start_matches('\u{feff}');
    let mut lines: Vec<String> = text.lines().map(str::to_owned).collect();
    let is = |line: &str, key: &str| line.split_once('=').is_some_and(|(k, _)| k.trim() == key);

    for (key, value) in changes {
        let place = lines.iter().position(|line| is(line, key));
        lines.retain(|line| !is(line, key));
        let Some(value) = value else { continue };
        if value.contains(['"', '\n', '\r']) {
            return Err(format!("{key} can't contain quotes or line breaks"));
        }
        let example = || {
            let commented = |line: &String| {
                line.trim_start()
                    .strip_prefix('#')
                    .is_some_and(|rest| is(rest, key))
            };
            lines.iter().position(commented).map(|i| i + 1)
        };
        let place = place.or_else(example).unwrap_or(lines.len());
        // Unquoted, a # would start a comment.
        let quote = if value.contains(['#', '\'']) {
            "\""
        } else {
            ""
        };
        lines.insert(place, format!("{key}={quote}{value}{quote}"));
    }
    Ok(lines.join(newline) + newline)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn config(text: &str) -> Result<Config, String> {
        let file = parse_env(text);
        Config::from_lookup(|key| non_empty(file.get(key).cloned()))
    }

    #[test]
    fn reads_an_env_file() {
        let c = config(
            "\u{feff}SOURCES=canvas, other\r\n# PORT=1\r\nPORT=8000 # mine\r\nCANVAS_FEED_URL=\"https://x/feed?a=b#c\"\r\n",
        )
        .unwrap();
        assert_eq!((c.sources.as_str(), c.port), ("canvas, other", 8000));
        assert_eq!(c.canvas_feed_url.as_deref(), Some("https://x/feed?a=b#c"));
    }

    #[test]
    fn falls_back_to_defaults_when_unset_or_empty() {
        let c = config("CANVAS_FEED_URL=\nPORT=").unwrap();
        assert_eq!((c.sources.as_str(), c.port), ("canvas", DEFAULT_PORT));
        assert_eq!(c.canvas_feed_url, None);
        assert_eq!(c.database_path, Path::new("data/board.sqlite"));
    }

    #[test]
    fn edits_only_what_changed() {
        let text = "# Mine\r\nPORT=1\r\n# GATE_URL=example\r\n\r\nSOURCES=canvas\r\nPORT=2\r\n";
        let set = |v: &str| Some(v.to_owned());
        let changes = [
            ("PORT", set("8000")),
            ("GATE_URL", set("https://x/#y")),
            ("SOURCES", None),
            ("NEW", set("a")),
        ];
        let edited = edit_env(text, &changes).unwrap();
        assert_eq!(
            edited,
            "# Mine\r\nPORT=8000\r\n# GATE_URL=example\r\nGATE_URL=\"https://x/#y\"\r\n\r\nNEW=a\r\n"
        );
        assert_eq!(parse_env(&edited)["GATE_URL"], "https://x/#y");
        assert!(edit_env(text, &[("PORT", set("1\nSOURCES=x"))]).is_err());
    }

    #[test]
    fn rejects_a_bad_port() {
        assert!(config("PORT=seventy").is_err());
    }
}
