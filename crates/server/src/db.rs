//! The SQLite database. Same schema as the Node version, so it opens the same file.
use std::path::Path;
use std::sync::{Mutex, MutexGuard};
use std::time::Duration;

use rusqlite::{Connection, OptionalExtension, Result, Row, named_params, params};

use crate::task::{FeedItem, Task};

const SCHEMA: &str = "
    PRAGMA journal_mode = WAL;

    CREATE TABLE IF NOT EXISTS tasks (
        id            TEXT PRIMARY KEY,   -- the source's id, e.g. event-assignment-3080261
        course        TEXT,
        title         TEXT NOT NULL,
        due_at        TEXT NOT NULL,      -- ISO instant, or YYYY-MM-DD when all_day
        all_day       INTEGER NOT NULL,
        url           TEXT,
        first_seen_at TEXT NOT NULL,      -- when a sync first saw it (the notice was posted)
        completed_at  TEXT,               -- when you marked it done; NULL = not done
        discarded_at  TEXT                -- when you discarded it; NULL = not discarded
    );

    CREATE TABLE IF NOT EXISTS meta (
        key   TEXT PRIMARY KEY,
        value TEXT NOT NULL
    );
";

/// A change you make by hand. Completing and discarding are undone by clearing
/// the time they happened.
#[derive(Debug, Clone, Copy)]
pub enum Mark {
    Completed,
    Discarded,
}

pub struct Db(Mutex<Connection>);

impl Db {
    pub fn open(path: &Path) -> Result<Self> {
        if let Some(dir) = path.parent() {
            // If this fails, opening the file below reports why.
            let _ = std::fs::create_dir_all(dir);
        }
        Self::init(Connection::open(path)?)
    }

    pub fn in_memory() -> Result<Self> {
        Self::init(Connection::open_in_memory()?)
    }

    fn init(conn: Connection) -> Result<Self> {
        conn.busy_timeout(Duration::from_secs(5))?;
        conn.execute_batch(SCHEMA)?;
        // Databases created before discarding existed lack the column.
        if !conn.column_exists(None, "tasks", "discarded_at")? {
            conn.execute("ALTER TABLE tasks ADD COLUMN discarded_at TEXT", [])?;
        }
        Ok(Self(Mutex::new(conn)))
    }

    fn conn(&self) -> MutexGuard<'_, Connection> {
        // A panic elsewhere can't leave the connection half-written: open
        // transactions roll back when dropped.
        self.0.lock().unwrap_or_else(|e| e.into_inner())
    }

    pub fn all_tasks(&self) -> Result<Vec<Task>> {
        self.conn()
            .prepare_cached("SELECT * FROM tasks ORDER BY due_at")?
            .query_map([], from_row)?
            .collect()
    }

    /// Write tasks in one transaction, so a failed sync never leaves half an update.
    pub fn save_tasks(&self, tasks: &[Task]) -> Result<()> {
        let mut conn = self.conn();
        let tx = conn.transaction()?;
        {
            // completed_at and discarded_at only change by hand, never by a sync.
            let mut upsert = tx.prepare_cached(
                "INSERT INTO tasks (id, course, title, due_at, all_day, url, first_seen_at, completed_at, discarded_at)
                 VALUES (:id, :course, :title, :due_at, :all_day, :url, :first_seen_at, :completed_at, :discarded_at)
                 ON CONFLICT (id) DO UPDATE SET
                    course = excluded.course, title = excluded.title, due_at = excluded.due_at,
                    all_day = excluded.all_day, url = excluded.url",
            )?;
            for t in tasks {
                upsert.execute(named_params! {
                    ":id": t.item.id, ":course": t.item.course, ":title": t.item.title,
                    ":due_at": t.item.due_at, ":all_day": t.item.all_day, ":url": t.item.url,
                    ":first_seen_at": t.first_seen_at, ":completed_at": t.completed_at,
                    ":discarded_at": t.discarded_at,
                })?;
            }
        }
        tx.commit()
    }

    /// The counter is derived, not stored: it can't drift from the tasks.
    pub fn completed_count(&self) -> Result<i64> {
        self.conn().query_row(
            "SELECT COUNT(*) FROM tasks WHERE completed_at IS NOT NULL",
            [],
            |r| r.get(0),
        )
    }

    /// Set a mark (`at` = ISO time) or clear it (None). False if there's no such task.
    pub fn set_mark(&self, id: &str, mark: Mark, at: Option<&str>) -> Result<bool> {
        let sql = match mark {
            Mark::Completed => "UPDATE tasks SET completed_at = ? WHERE id = ?",
            Mark::Discarded => "UPDATE tasks SET discarded_at = ? WHERE id = ?",
        };
        Ok(self.conn().execute(sql, params![at, id])? > 0)
    }

    /// Discard several tasks in one transaction. Returns how many were discarded.
    pub fn discard_many(&self, ids: &[String], at: &str) -> Result<usize> {
        let mut conn = self.conn();
        let tx = conn.transaction()?;
        let mut n = 0;
        for id in ids {
            n += tx.execute(
                "UPDATE tasks SET discarded_at = ? WHERE id = ? AND discarded_at IS NULL",
                [at, id],
            )?;
        }
        tx.commit()?;
        Ok(n)
    }

    pub fn meta(&self, key: &str) -> Result<Option<String>> {
        self.conn()
            .query_row("SELECT value FROM meta WHERE key = ?", [key], |r| r.get(0))
            .optional()
    }

    pub fn set_meta(&self, key: &str, value: &str) -> Result<()> {
        self.conn().execute(
            "INSERT INTO meta (key, value) VALUES (?, ?)
             ON CONFLICT (key) DO UPDATE SET value = excluded.value",
            [key, value],
        )?;
        Ok(())
    }
}

fn from_row(r: &Row) -> Result<Task> {
    Ok(Task {
        item: FeedItem {
            id: r.get("id")?,
            course: r.get("course")?,
            title: r.get("title")?,
            due_at: r.get("due_at")?,
            all_day: r.get("all_day")?,
            url: r.get("url")?,
        },
        first_seen_at: r.get("first_seen_at")?,
        completed_at: r.get("completed_at")?,
        discarded_at: r.get("discarded_at")?,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::task::test_task;

    #[test]
    fn a_sync_updates_details_but_never_your_marks() {
        let db = Db::in_memory().unwrap();
        let mut t = test_task("a", "2026-12-05T05:59:00Z");
        db.save_tasks(std::slice::from_ref(&t)).unwrap();
        assert!(db.set_mark("a", Mark::Completed, Some("done")).unwrap());

        t.item.title = "Renamed".into();
        db.save_tasks(std::slice::from_ref(&t)).unwrap(); // still says "not completed"

        let saved = db.all_tasks().unwrap().remove(0);
        assert_eq!(saved.item, t.item);
        assert_eq!(saved.completed_at.as_deref(), Some("done"));
        assert_eq!(db.completed_count().unwrap(), 1);
    }

    #[test]
    fn discards_many_without_restamping_old_discards() {
        let db = Db::in_memory().unwrap();
        db.save_tasks(&[test_task("a", "2026-12-05"), test_task("b", "2026-12-05")])
            .unwrap();
        db.set_mark("a", Mark::Discarded, Some("first")).unwrap();
        let ids = ["a", "b", "nope"].map(String::from);
        assert_eq!(db.discard_many(&ids, "second").unwrap(), 1);
        let mut marks: Vec<_> = db
            .all_tasks()
            .unwrap()
            .into_iter()
            .map(|t| t.discarded_at.unwrap())
            .collect();
        marks.sort();
        assert_eq!(marks, ["first", "second"]);
        assert!(!db.set_mark("nope", Mark::Discarded, None).unwrap());
    }

    #[test]
    fn upgrades_databases_from_before_discarding() {
        let conn = Connection::open_in_memory().unwrap();
        conn.execute_batch(
            "CREATE TABLE tasks (id TEXT PRIMARY KEY, course TEXT, title TEXT NOT NULL, due_at TEXT NOT NULL,
             all_day INTEGER NOT NULL, url TEXT, first_seen_at TEXT NOT NULL, completed_at TEXT);
             INSERT INTO tasks VALUES ('a', NULL, 'A', '2026-12-05', 1, NULL, 'x', NULL);",
        )
        .unwrap();
        let db = Db::init(conn).unwrap();
        assert_eq!(db.all_tasks().unwrap()[0].discarded_at, None);
    }
}
