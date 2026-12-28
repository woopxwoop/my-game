//! Tasks, and the pure merge rule for a sync: no database, no clock.
use chrono::{DateTime, SecondsFormat, Utc};
use serde::Serialize;

/// One assignment as a source describes it right now.
#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct FeedItem {
    pub id: String,
    pub course: Option<String>,
    pub title: String,
    /// ISO instant, or "YYYY-MM-DD" when `all_day`.
    pub due_at: String,
    pub all_day: bool,
    pub url: Option<String>,
}

/// One assignment as the board remembers it.
#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Task {
    #[serde(flatten)]
    pub item: FeedItem,
    /// When a sync first saw it (the notice was "posted").
    pub first_seen_at: String,
    pub completed_at: Option<String>,
    pub discarded_at: Option<String>,
}

/// Combine what the board knows about a task with what this sync saw.
///
/// The source wins for descriptive fields, so renames and due-date changes come
/// through. Completing and discarding happen by hand, so a sync never changes them.
pub fn merge_task(existing: Option<&Task>, incoming: FeedItem, now: &str) -> Task {
    Task {
        item: incoming,
        first_seen_at: existing.map_or_else(|| now.to_owned(), |t| t.first_seen_at.clone()),
        completed_at: existing.and_then(|t| t.completed_at.clone()),
        discarded_at: existing.and_then(|t| t.discarded_at.clone()),
    }
}

/// How times are stored: "2026-12-06T17:13:29.437Z", the same as the Node version.
pub fn iso(t: DateTime<Utc>) -> String {
    t.to_rfc3339_opts(SecondsFormat::Millis, true)
}

/// Epoch milliseconds of a stored time, or None if it isn't one.
pub fn parse_ms(iso: &str) -> Option<i64> {
    DateTime::parse_from_rfc3339(iso)
        .ok()
        .map(|t| t.timestamp_millis())
}

#[cfg(test)]
pub(crate) fn test_task(id: &str, due_at: &str) -> Task {
    Task {
        item: FeedItem {
            id: id.into(),
            course: None,
            title: id.into(),
            due_at: due_at.into(),
            all_day: !due_at.contains('T'),
            url: None,
        },
        first_seen_at: "2026-12-01T00:00:00Z".into(),
        completed_at: None,
        discarded_at: None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const T1: &str = "2026-12-01T10:00:00.000Z";
    const T2: &str = "2026-12-02T10:00:00.000Z";

    fn stored() -> Task {
        Task {
            first_seen_at: T1.into(),
            ..test_task("a", "2026-12-05T05:59:00Z")
        }
    }

    #[test]
    fn posts_a_new_task_at_the_time_of_the_sync_that_first_saw_it() {
        assert_eq!(merge_task(None, stored().item, T1), stored());
    }

    #[test]
    fn keeps_first_seen_but_takes_renames_and_due_date_changes() {
        let mut moved = stored().item;
        moved.title = "A2 (revised)".into();
        moved.due_at = "2026-12-07T05:59:00Z".into();
        let merged = merge_task(Some(&stored()), moved.clone(), T2);
        assert_eq!(merged.item, moved);
        assert_eq!(merged.first_seen_at, T1);
    }

    #[test]
    fn never_changes_a_completion_or_discard_made_by_hand() {
        let mut t = stored();
        t.completed_at = Some(T2.into());
        t.discarded_at = Some(T2.into());
        assert_eq!(
            merge_task(Some(&t), t.item.clone(), "2026-12-03T00:00:00.000Z"),
            t
        );
    }

    #[test]
    fn writes_times_like_the_node_version() {
        let t = DateTime::from_timestamp_millis(parse_ms(T1).unwrap()).unwrap();
        assert_eq!(iso(t), T1);
    }
}
