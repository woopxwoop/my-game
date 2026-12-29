//! Pure rules for what the board shows. No database, no clock (`now` is passed in).
use std::cmp::Reverse;

use chrono::{DateTime, Duration, Local, NaiveDate, TimeZone, Utc};
use serde::Serialize;

use crate::task::{Task, parse_ms};

/// The moment a task is due, as epoch ms.
///
/// Timed dues are UTC instants. All-day dues ("2026-12-10") mean the end of that
/// day in the server's local timezone, not midnight UTC. An unreadable date counts
/// as never due, so the task stays visible instead of vanishing as missed.
pub fn due_time(t: &Task) -> i64 {
    let due = &t.item.due_at;
    if !t.item.all_day {
        return parse_ms(due).unwrap_or(i64::MAX);
    }
    let Some(end) = NaiveDate::parse_from_str(due, "%Y-%m-%d")
        .ok()
        .and_then(|d| d.and_hms_milli_opt(23, 59, 59, 999))
    else {
        return i64::MAX;
    };
    Local
        .from_local_datetime(&end)
        .earliest()
        // Some timezones skip midnight when the clocks change.
        .or_else(|| {
            Local
                .from_local_datetime(&(end + Duration::hours(1)))
                .earliest()
        })
        .map_or(i64::MAX, |t| t.timestamp_millis())
}

/// Past due, never marked done, and not discarded. These leave the board but stay
/// in the database, so a penalty can be applied to them later.
pub fn is_missed(t: &Task, now: DateTime<Utc>) -> bool {
    t.completed_at.is_none() && t.discarded_at.is_none() && due_time(t) < now.timestamp_millis()
}

/// Missed before the board ever saw it (the feed reached back past its due date on
/// the first sync). Not your fault, so a future penalty should skip these.
pub fn missed_before_tracking(t: &Task) -> bool {
    parse_ms(&t.first_seen_at).is_some_and(|seen| seen > due_time(t))
}

#[derive(Debug, Serialize)]
pub struct BoardView {
    /// Soonest due first.
    pub open: Vec<Task>,
    /// Newest first.
    pub completed: Vec<Task>,
    /// Only discards still before their due date: restoring one puts it back on the
    /// board. Older discards stay in the database but aren't listed.
    pub discarded: Vec<Task>,
}

pub fn board_view(tasks: Vec<Task>, now: DateTime<Utc>) -> BoardView {
    let (mut completed, rest): (Vec<_>, Vec<_>) =
        tasks.into_iter().partition(|t| t.completed_at.is_some());
    let (mut discarded, mut open): (Vec<_>, Vec<_>) =
        rest.into_iter().partition(|t| t.discarded_at.is_some());

    open.retain(|t| !is_missed(t, now));
    discarded.retain(|t| due_time(t) >= now.timestamp_millis());
    open.sort_by_key(due_time);
    discarded.sort_by_key(due_time);
    completed.sort_by_key(|t| Reverse(t.completed_at.as_deref().and_then(parse_ms)));

    BoardView {
        open,
        completed,
        discarded,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::task::test_task;

    fn at(iso: &str) -> DateTime<Utc> {
        iso.parse().unwrap()
    }
    fn ids(tasks: &[Task]) -> Vec<&str> {
        tasks.iter().map(|t| t.item.id.as_str()).collect()
    }

    const DUE: &str = "2026-12-05T05:59:00Z";

    #[test]
    fn reads_timed_dues_as_utc_instants() {
        assert_eq!(due_time(&test_task("x", DUE)), at(DUE).timestamp_millis());
    }

    #[test]
    fn all_day_dues_end_with_the_local_day() {
        let due = Local
            .timestamp_millis_opt(due_time(&test_task("x", "2026-12-10")))
            .unwrap();
        assert_eq!(
            due.format("%Y-%m-%d %H:%M:%S%.3f").to_string(),
            "2026-12-10 23:59:59.999"
        );
    }

    #[test]
    fn missed_means_past_due_and_neither_done_nor_discarded() {
        let now = at("2026-12-06T00:00:00Z");
        let t = test_task("x", DUE);
        assert!(is_missed(&t, now));
        assert!(!is_missed(&test_task("x", "2026-12-07T05:59:00Z"), now));

        let stamp = Some("2026-12-05T12:00:00Z".to_owned());
        assert!(!is_missed(
            &Task {
                completed_at: stamp.clone(),
                ..t.clone()
            },
            now
        ));
        assert!(!is_missed(
            &Task {
                discarded_at: stamp,
                ..t
            },
            now
        ));
    }

    #[test]
    fn flags_tasks_first_seen_after_they_were_due() {
        let t = test_task("x", DUE);
        assert!(!missed_before_tracking(&t));
        let first_seen_at = "2026-12-10T00:00:00Z".into();
        assert!(missed_before_tracking(&Task { first_seen_at, ..t }));
    }

    #[test]
    fn drops_missed_tasks_and_sorts_by_real_due_time() {
        // Midday dues so the order holds in any timezone. Sorting the strings would
        // put "2026-12-08" before "2026-12-08T12:00:00Z".
        let tasks = vec![
            test_task("allday", "2026-12-08"),
            test_task("missed", "2026-12-01T05:59:00Z"),
            test_task("timed", "2026-12-08T09:00:00Z"),
        ];
        let view = board_view(tasks, at("2026-12-03T00:00:00Z"));
        assert_eq!(ids(&view.open), ["timed", "allday"]);
    }

    #[test]
    fn lists_done_tasks_newest_first() {
        let done = |id, when: &str| Task {
            completed_at: Some(when.into()),
            ..test_task(id, DUE)
        };
        let tasks = vec![
            done("a", "2026-12-01T00:00:00Z"),
            done("b", "2026-12-02T00:00:00Z"),
        ];
        let view = board_view(tasks, at("2026-12-03T00:00:00Z"));
        assert_eq!(ids(&view.completed), ["b", "a"]);
    }

    #[test]
    fn lists_only_discards_that_are_not_yet_due() {
        let discarded = |id, due| Task {
            discarded_at: Some("2026-11-30T00:00:00Z".into()),
            ..test_task(id, due)
        };
        let tasks = vec![
            discarded("upcoming", "2026-12-08T05:59:00Z"),
            discarded("past", "2026-12-01T05:59:00Z"),
        ];
        let view = board_view(tasks, at("2026-12-03T00:00:00Z"));
        assert!(view.open.is_empty());
        assert_eq!(ids(&view.discarded), ["upcoming"]);
    }
}
