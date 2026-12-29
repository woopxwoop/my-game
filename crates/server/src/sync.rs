//! Pulls every source into the board, when the board's copy is old enough.
use std::collections::HashMap;
use std::sync::Arc;
use std::sync::atomic::{AtomicU64, Ordering};

use chrono::{DateTime, Duration, Utc};
use futures_util::future::join_all;
use tokio::task::JoinHandle;

use crate::db::Db;
use crate::sources::{Source, scrub};
use crate::task::{iso, merge_task, parse_ms};

pub const LAST_ATTEMPT: &str = "last_sync_attempt_at";
pub const LAST_SYNCED: &str = "last_synced_at";
/// Empty when the last sync worked.
pub const LAST_ERROR: &str = "last_sync_error";

/// How long a sync stays fresh.
const MAX_AGE: Duration = Duration::minutes(10);

/// True if there has never been a sync attempt, or the last one is too old. Uses the
/// last *attempt*, not the last success, so a broken or slow feed is retried every
/// few minutes instead of slowing down every page load.
fn is_stale(last_attempt: Option<&str>, now: DateTime<Utc>) -> bool {
    last_attempt
        .and_then(parse_ms)
        .is_none_or(|at| now.timestamp_millis() - at >= MAX_AGE.num_milliseconds())
}

pub struct Syncer {
    db: Arc<Db>,
    sources: Vec<Box<dyn Source>>,
    /// Problems with the SOURCES setting, reported on every sync.
    setup_errors: Vec<String>,
    running: tokio::sync::Mutex<()>,
    finished: AtomicU64,
}

impl Syncer {
    pub fn new(db: Arc<Db>, sources: Vec<Box<dyn Source>>, setup_errors: Vec<String>) -> Arc<Self> {
        Arc::new(Self {
            db,
            sources,
            setup_errors,
            running: Default::default(),
            finished: AtomicU64::new(0),
        })
    }

    /// Sync now, or join the sync already running. It runs as its own task, so a
    /// caller that gives up waiting doesn't cancel it halfway.
    pub fn sync(self: &Arc<Self>) -> JoinHandle<rusqlite::Result<()>> {
        let this = self.clone();
        let finished = this.finished.load(Ordering::Acquire);
        tokio::spawn(async move {
            let _running = this.running.lock().await;
            if this.finished.load(Ordering::Acquire) != finished {
                return Ok(()); // the sync we were waiting for has just finished
            }
            let result = this.run(Utc::now()).await;
            this.finished.fetch_add(1, Ordering::Release);
            result
        })
    }

    /// What went wrong in the last sync, if anything did.
    pub fn last_error(&self) -> Option<String> {
        let error = self.db.meta(LAST_ERROR).ok()??;
        (!error.is_empty()).then_some(error)
    }

    /// Sync only if the last attempt is too old.
    pub fn sync_if_stale(
        self: &Arc<Self>,
    ) -> rusqlite::Result<Option<JoinHandle<rusqlite::Result<()>>>> {
        let last = self.db.meta(LAST_ATTEMPT)?;
        Ok(is_stale(last.as_deref(), Utc::now()).then(|| self.sync()))
    }

    /// One failing source doesn't stop the others: what did arrive is merged. Tasks
    /// that drop out of a feed (feeds only cover a window of dates) are kept.
    async fn run(&self, now: DateTime<Utc>) -> rusqlite::Result<()> {
        let at = iso(now);
        self.db.set_meta(LAST_ATTEMPT, &at)?;

        let results = join_all(self.sources.iter().map(|source| async move {
            let result = match source.problem() {
                Some(problem) => Err(problem),
                None => source.fetch().await,
            };
            // Never leak a credential (e.g. the Canvas feed URL) into the page.
            result.map_err(|e| format!("{}: {}", source.name(), scrub(&e, &source.secrets())))
        }))
        .await;

        let mut errors = self.setup_errors.clone();
        let mut items = Vec::new();
        let mut any_ok = false;
        for result in results {
            match result {
                Ok(found) => {
                    any_ok = true;
                    items.extend(found);
                }
                Err(e) => errors.push(e),
            }
        }
        if any_ok {
            let known: HashMap<_, _> = self
                .db
                .all_tasks()?
                .into_iter()
                .map(|t| (t.item.id.clone(), t))
                .collect();
            let merged: Vec<_> = items
                .into_iter()
                .map(|item| merge_task(known.get(&item.id), item, &at))
                .collect();
            self.db.save_tasks(&merged)?;
            self.db.set_meta(LAST_SYNCED, &at)?;
        }
        self.db.set_meta(LAST_ERROR, &errors.join(" · "))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::sources::FetchFuture;
    use crate::sources::tests::Fake;
    use crate::task::test_task;

    #[test]
    fn goes_stale_after_ten_minutes() {
        let now = "2026-12-01T12:00:00Z".parse().unwrap();
        assert!(is_stale(None, now));
        assert!(!is_stale(Some("2026-12-01T11:55:00Z"), now));
        assert!(is_stale(Some("2026-12-01T11:50:00Z"), now));
    }

    #[tokio::test]
    async fn merges_what_arrived_and_reports_what_failed_without_secrets() {
        let db = Arc::new(Db::in_memory().unwrap());
        let sources: Vec<Box<dyn Source>> = vec![
            Box::new(Fake("bad", Err("hunter2 refused".into()))),
            Box::new(Fake("good", Ok(vec![test_task("a", "2026-12-05").item]))),
        ];
        let syncer = Syncer::new(db.clone(), sources, vec![]);
        syncer.sync().await.unwrap().unwrap();

        assert_eq!(db.all_tasks().unwrap().len(), 1);
        assert_eq!(
            db.meta(LAST_ERROR).unwrap().as_deref(),
            Some("bad: <hidden> refused")
        );
        assert!(db.meta(LAST_SYNCED).unwrap().is_some());
        assert!(syncer.sync_if_stale().unwrap().is_none(), "just synced");
    }

    struct Slow(Arc<AtomicU64>);
    impl Source for Slow {
        fn id(&self) -> &'static str {
            "slow"
        }
        fn name(&self) -> &'static str {
            "slow"
        }
        fn problem(&self) -> Option<String> {
            None
        }
        fn fetch(&self) -> FetchFuture<'_> {
            Box::pin(async {
                self.0.fetch_add(1, Ordering::SeqCst);
                tokio::time::sleep(std::time::Duration::from_millis(50)).await;
                Ok(vec![])
            })
        }
        fn secrets(&self) -> Vec<&str> {
            vec![]
        }
    }

    #[tokio::test]
    async fn simultaneous_syncs_share_one_fetch() {
        let fetches = Arc::new(AtomicU64::new(0));
        let db = Arc::new(Db::in_memory().unwrap());
        let syncer = Syncer::new(db, vec![Box::new(Slow(fetches.clone()))], vec![]);
        let (a, b) = tokio::join!(syncer.sync(), syncer.sync());
        a.unwrap().unwrap();
        b.unwrap().unwrap();
        assert_eq!(fetches.load(Ordering::SeqCst), 1);

        syncer.sync().await.unwrap().unwrap();
        assert_eq!(
            fetches.load(Ordering::SeqCst),
            2,
            "a later sync fetches again"
        );
    }
}
