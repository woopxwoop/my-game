//! Task sources: services the board pulls tasks from. SOURCES in .env picks which
//! ones sync. To add one, implement `Source` and list it in `all_sources`.
use std::future::Future;
use std::pin::Pin;

use crate::canvas::Canvas;
use crate::config::Config;
use crate::task::FeedItem;

pub type FetchFuture<'a> = Pin<Box<dyn Future<Output = Result<Vec<FeedItem>, String>> + Send + 'a>>;

pub trait Source: Send + Sync {
    /// What goes in SOURCES, e.g. "canvas". Lowercase, no spaces.
    fn id(&self) -> &'static str;
    /// Shown in sync errors, e.g. "Canvas".
    fn name(&self) -> &'static str;
    /// Why it can't sync (e.g. a missing setting), or None if it's ready.
    fn problem(&self) -> Option<String>;
    /// The tasks the service lists right now. Ids must be stable across syncs and
    /// unique across sources (prefix them, e.g. "renshuu-…"), since they're how a
    /// task you've marked done is recognised next time.
    fn fetch(&self) -> FetchFuture<'_>;
    /// Credentials to scrub from error messages before they reach the page.
    fn secrets(&self) -> Vec<&str>;
}

/// Every source the board knows.
pub fn all_sources(config: &Config) -> Vec<Box<dyn Source>> {
    vec![Box::new(Canvas {
        feed_url: config.canvas_feed_url.clone(),
    })]
}

/// Turn the SOURCES setting ("canvas, other") into sources, in the order given.
/// Unknown names are reported rather than ignored, so a typo doesn't silently leave
/// a service off the board.
pub fn select_sources(
    setting: &str,
    mut available: Vec<Box<dyn Source>>,
) -> (Vec<Box<dyn Source>>, Vec<String>) {
    let known: Vec<_> = available.iter().map(|s| s.id()).collect();
    let known = known.join(", ");
    let mut ids: Vec<String> = Vec::new();
    for id in setting.split(',').map(|s| s.trim().to_lowercase()) {
        if !id.is_empty() && !ids.contains(&id) {
            ids.push(id);
        }
    }

    let mut selected = Vec::new();
    let mut errors = Vec::new();
    for id in &ids {
        match available.iter().position(|s| s.id() == id) {
            Some(i) => selected.push(available.swap_remove(i)),
            None => errors.push(format!(
                "Unknown source \"{id}\" in SOURCES (available: {known})"
            )),
        }
    }
    if ids.is_empty() {
        errors.push("SOURCES is empty: nothing to sync".into());
    }
    (selected, errors)
}

/// Replace every secret in a message with a placeholder.
pub fn scrub(message: &str, secrets: &[&str]) -> String {
    secrets
        .iter()
        .filter(|s| !s.is_empty())
        .fold(message.to_owned(), |m, s| m.replace(s, "<hidden>"))
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;

    /// A source that answers with whatever it's given.
    pub struct Fake(pub &'static str, pub Result<Vec<FeedItem>, String>);
    impl Source for Fake {
        fn id(&self) -> &'static str {
            self.0
        }
        fn name(&self) -> &'static str {
            self.0
        }
        fn problem(&self) -> Option<String> {
            None
        }
        fn fetch(&self) -> FetchFuture<'_> {
            Box::pin(async { self.1.clone() })
        }
        fn secrets(&self) -> Vec<&str> {
            vec!["hunter2"]
        }
    }

    fn select(setting: &str) -> (Vec<&'static str>, Vec<String>) {
        let available: Vec<Box<dyn Source>> = vec![
            Box::new(Fake("canvas", Ok(vec![]))),
            Box::new(Fake("other", Ok(vec![]))),
        ];
        let (sources, errors) = select_sources(setting, available);
        (sources.iter().map(|s| s.id()).collect(), errors)
    }

    #[test]
    fn picks_sources_in_order_ignoring_case_spaces_and_repeats() {
        assert_eq!(
            select(" Other, canvas ,other"),
            (vec!["other", "canvas"], vec![])
        );
    }

    #[test]
    fn reports_unknown_names_and_an_empty_setting() {
        let unknown = "Unknown source \"canavs\" in SOURCES (available: canvas, other)";
        assert_eq!(
            select("canvas,canavs"),
            (vec!["canvas"], vec![unknown.to_owned()])
        );
        assert_eq!(select(" , ").1, ["SOURCES is empty: nothing to sync"]);
    }

    #[test]
    fn hides_every_secret() {
        assert_eq!(
            scrub("GET k=1 failed (k=1)", &["k=1", ""]),
            "GET <hidden> failed (<hidden>)"
        );
    }
}
