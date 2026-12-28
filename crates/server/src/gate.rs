//! Pure rules for the play gate: are games locked right now? The board decides; a
//! watcher on each device (scripts/gate-watcher.ts) enforces it.
use chrono::{DateTime, Local, TimeZone, Utc};
use serde::Serialize;

use crate::board::{board_view, due_time};
use crate::task::Task;

/// Does this open task keep games locked? Yes if it's due today, by the server's
/// local calendar: finish today's board, then play.
///
/// Missed tasks are already off the board, so a forgotten one can't lock you out
/// forever.
fn blocks_play(t: &Task, now: DateTime<Utc>) -> bool {
    Local
        .timestamp_millis_opt(due_time(t))
        .single()
        .is_some_and(|due| due.date_naive() == now.with_timezone(&Local).date_naive())
}

/// Only what a watcher needs to show.
#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Blocking {
    pub id: String,
    pub title: String,
    pub course: Option<String>,
    pub due_at: String,
    pub all_day: bool,
}

#[derive(Debug, Serialize)]
pub struct GateStatus {
    pub locked: bool,
    /// The tasks keeping it locked, soonest due first.
    pub blocking: Vec<Blocking>,
}

pub fn gate_status(tasks: Vec<Task>, now: DateTime<Utc>) -> GateStatus {
    let blocking: Vec<_> = board_view(tasks, now)
        .open
        .into_iter()
        .filter(|t| blocks_play(t, now))
        .map(|t| Blocking {
            id: t.item.id,
            title: t.item.title,
            course: t.item.course,
            due_at: t.item.due_at,
            all_day: t.item.all_day,
        })
        .collect();
    GateStatus {
        locked: !blocking.is_empty(),
        blocking,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::task::{iso, test_task};

    /// Local times, so the tests mean the same thing in any timezone.
    fn local(day: u32, h: u32, m: u32) -> DateTime<Utc> {
        Local
            .with_ymd_and_hms(2026, 12, day, h, m, 0)
            .unwrap()
            .with_timezone(&Utc)
    }
    fn locked(tasks: Vec<Task>) -> bool {
        gate_status(tasks, local(6, 12, 0)).locked
    }

    #[test]
    fn locks_on_tasks_due_later_today() {
        assert!(locked(vec![test_task("a", &iso(local(6, 23, 59)))]));
        assert!(locked(vec![test_task("a", "2026-12-06")]));
    }

    #[test]
    fn ignores_tasks_due_tomorrow_or_later_even_just_after_midnight() {
        assert!(!locked(vec![
            test_task("a", &iso(local(7, 0, 1))),
            test_task("b", "2026-12-07"),
            test_task("c", &iso(local(20, 9, 0))),
        ]));
    }

    #[test]
    fn never_locks_on_done_discarded_or_missed_tasks() {
        let stamp = Some(iso(local(6, 8, 0)));
        let today = || test_task("a", "2026-12-06");
        assert!(!locked(vec![]));
        assert!(!locked(vec![
            Task {
                completed_at: stamp.clone(),
                ..today()
            },
            Task {
                discarded_at: stamp,
                ..today()
            },
            test_task("missed", &iso(local(6, 9, 0))),
        ]));
    }

    #[test]
    fn sends_only_the_fields_a_watcher_needs() {
        let mut t = test_task("a", "2026-12-06");
        t.item.url = Some("https://canvas/secret".into());
        let json = serde_json::to_value(gate_status(vec![t], local(6, 12, 0))).unwrap();
        assert_eq!(
            json,
            serde_json::json!({ "locked": true, "blocking": [
                { "id": "a", "title": "a", "course": null, "dueAt": "2026-12-06", "allDay": true }
            ]})
        );
    }
}
