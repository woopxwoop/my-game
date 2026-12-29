//! Canvas assignments, from the calendar feed (Canvas → Calendar → "Calendar Feed").
//! The feed URL is itself the credential, so treat it like an API key.
use std::collections::HashMap;
use std::sync::LazyLock;
use std::time::Duration;

use chrono::{NaiveDate, NaiveDateTime};
use regex::Regex;
use url::Url;

use crate::sources::{FetchFuture, Source};
use crate::task::FeedItem;

pub struct Canvas {
    pub feed_url: Option<String>,
}

impl Source for Canvas {
    fn id(&self) -> &'static str {
        "canvas"
    }
    fn name(&self) -> &'static str {
        "Canvas"
    }
    fn problem(&self) -> Option<String> {
        self.feed_url.is_none().then(|| {
            "no calendar feed URL yet. Add it in the app's settings (CANVAS_FEED_URL in .env)."
                .into()
        })
    }
    fn fetch(&self) -> FetchFuture<'_> {
        Box::pin(async { fetch_feed(self.feed_url.as_deref().unwrap_or_default()).await })
    }
    fn secrets(&self) -> Vec<&str> {
        self.feed_url.as_deref().into_iter().collect()
    }
}

async fn fetch_feed(url: &str) -> Result<Vec<FeedItem>, String> {
    let describe = |e: reqwest::Error| {
        if e.is_timeout() {
            "the calendar feed took too long to answer".to_owned()
        } else {
            e.without_url().to_string()
        }
    };
    let client = reqwest::Client::builder()
        // Canvas answers 403 to requests without a User-Agent.
        .user_agent("calendar-reader/1.0")
        .timeout(Duration::from_secs(15))
        .build()
        .map_err(describe)?;
    let res = client.get(url).send().await.map_err(describe)?;
    if !res.status().is_success() {
        return Err(format!("Canvas feed HTTP {}", res.status().as_u16()));
    }
    let body = res.bytes().await.map_err(describe)?;
    assignments_from_ics(&String::from_utf8_lossy(&body))
}

struct Prop {
    params: String,
    value: String,
}
type Event = HashMap<String, Prop>;

fn regex(pattern: &str) -> Regex {
    Regex::new(pattern).expect("valid pattern")
}

/// Minimal iCalendar (RFC 5545) reader: enough for Canvas feeds.
fn parse_ics(ics: &str) -> Vec<Event> {
    // Long lines are "folded": a line break + one space/tab continues the previous line.
    static FOLD: LazyLock<Regex> = LazyLock::new(|| regex(r"\r?\n[ \t]"));

    let unfolded = FOLD.replace_all(ics, "");
    let mut events = Vec::new();
    let mut current: Option<Event> = None;
    for line in unfolded.lines() {
        if line == "BEGIN:VEVENT" {
            current = Some(Event::new());
        } else if line == "END:VEVENT" {
            events.extend(current.take());
        } else if let Some(event) = &mut current {
            // NAME;PARAM=x;PARAM=y:value  (value may itself contain ':')
            let Some((head, value)) = line.split_once(':') else {
                continue;
            };
            let (name, params) = head.split_once(';').unwrap_or((head, ""));
            event.insert(
                name.to_uppercase(),
                Prop {
                    params: params.into(),
                    value: unescape(value),
                },
            );
        }
    }
    events
}

/// `\n` → newline, and `\,` `\;` `\\` → the character itself.
fn unescape(value: &str) -> String {
    let mut out = String::with_capacity(value.len());
    let mut chars = value.chars().peekable();
    while let Some(c) = chars.next() {
        match (c, chars.peek()) {
            ('\\', Some('n' | 'N')) => {
                chars.next();
                out.push('\n');
            }
            ('\\', Some(&next @ (',' | ';' | '\\'))) => {
                chars.next();
                out.push(next);
            }
            _ => out.push(c),
        }
    }
    out
}

/// DTSTART → (due_at, all_day). Canvas emits UTC instants or bare dates.
fn parse_date(Prop { params, value }: &Prop) -> Result<(String, bool), String> {
    if let Ok(date) = NaiveDate::parse_from_str(value, "%Y%m%d") {
        return Ok((date.format("%Y-%m-%d").to_string(), true));
    }
    // Floating / TZID times would need a timezone table; fail loudly rather than guess.
    NaiveDateTime::parse_from_str(value, "%Y%m%dT%H%M%SZ")
        .map(|t| (t.format("%Y-%m-%dT%H:%M:%SZ").to_string(), false))
        .map_err(|_| format!("unsupported DTSTART: {params} {value}"))
}

/// "A2 [FA26 ECE 353 001]" → ("A2", "ECE 353"). Term and section are optional.
fn split_summary(summary: &str) -> (String, Option<String>) {
    static COURSE: LazyLock<Regex> = LazyLock::new(|| {
        regex(r"^(.*?)\s*\[(?:[A-Z]{2}[0-9]{2}\s+)?([A-Z][A-Z ]*[0-9]{3}[A-Z]?)(?:\s+[0-9]{3})?\]$")
    });
    match COURSE.captures(summary) {
        Some(m) => (clean_title(&m[1]), Some(m[2].to_owned())),
        None => (clean_title(summary), None),
    }
}

/// "🔥 Lab Activity 6  " → "Lab Activity 6". Drops emoji, including the invisible
/// characters that join and style them.
fn clean_title(title: &str) -> String {
    static EMOJI: LazyLock<Regex> = LazyLock::new(|| {
        regex(
            r"[\p{Extended_Pictographic}\x{1F1E6}-\x{1F1FF}\x{1F3FB}-\x{1F3FF}\x{FE0F}\x{200D}\x{20E3}]",
        )
    });
    EMOJI
        .replace_all(title, "")
        .split_whitespace()
        .collect::<Vec<_>>()
        .join(" ")
}

fn digits_after<'a>(text: &'a str, prefix: &str) -> Option<&'a str> {
    text.strip_prefix(prefix)
        .filter(|id| !id.is_empty() && id.bytes().all(|b| b.is_ascii_digit()))
}

/// The assignment number in "…/calendar?…#assignment_3080261".
fn assignment_of(url: &Url) -> Option<&str> {
    digits_after(url.fragment()?, "assignment_")
}

/// The feed links to the calendar view. For assignments, link straight to the
/// assignment page instead: https://canvas.wisc.edu/courses/516350/assignments/3080261
fn link_of(raw: &str, url: &Url) -> String {
    let context = url
        .query_pairs()
        .find(|(key, _)| key == "include_contexts")
        .map(|(_, value)| value);
    let course = context.as_deref().and_then(|c| digits_after(c, "course_"));
    match (course, assignment_of(url)) {
        (Some(course), Some(assignment)) => format!(
            "{}/courses/{course}/assignments/{assignment}",
            url.origin().ascii_serialization()
        ),
        _ => raw.to_owned(),
    }
}

/// Assignments only: plain calendar events (lectures, office hours) aren't tasks.
pub fn assignments_from_ics(ics: &str) -> Result<Vec<FeedItem>, String> {
    let mut items = Vec::new();
    for event in parse_ics(ics) {
        let (Some(uid), Some(start), Some(summary)) =
            (event.get("UID"), event.get("DTSTART"), event.get("SUMMARY"))
        else {
            continue;
        };
        if !uid.value.starts_with("event-assignment-") {
            continue;
        }
        let raw = event.get("URL").map(|u| u.value.as_str());
        let link = raw.and_then(|raw| Some((raw, Url::parse(raw).ok()?)));

        // Section-specific due dates come through as "event-assignment-override-616754";
        // the URL still names the real assignment, so prefer that.
        let id = match link.as_ref().and_then(|(_, url)| assignment_of(url)) {
            Some(assignment) => format!("event-assignment-{assignment}"),
            None => uid.value.clone(),
        };
        let (title, course) = split_summary(&summary.value);
        let (due_at, all_day) = parse_date(start)?;
        items.push(FeedItem {
            id,
            course,
            title,
            due_at,
            all_day,
            url: link.map(|(raw, url)| link_of(raw, &url)),
        });
    }
    Ok(items)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn ics(events: &[&[&str]]) -> String {
        let mut lines = vec!["BEGIN:VCALENDAR"];
        for event in events {
            lines.push("BEGIN:VEVENT");
            lines.extend(*event);
            lines.push("END:VEVENT");
        }
        lines.push("END:VCALENDAR");
        lines.join("\r\n")
    }

    #[test]
    fn reads_assignments_and_drops_plain_calendar_events() {
        let items = assignments_from_ics(&ics(&[
            &[
                "UID:event-assignment-override-616754",
                "DTSTART:20261205T055900Z",
                "SUMMARY:🔥 Lab Activity 6 [FA26 ECE 353 001]",
                "URL:https://canvas.wisc.edu/calendar?include_contexts=course_516350&month=12#assignment_3080261",
            ],
            &[
                "UID:event-assignment-42",
                "DTSTART;VALUE=DATE:20261210",
                "SUMMARY:A very long assignment title that the feed folds onto a",
                "  second line [MATH 431]",
            ],
            &["UID:event-calendar-event-9", "DTSTART:20261203T150000Z", "SUMMARY:Office hours"],
        ]))
        .unwrap();

        assert_eq!(
            items,
            [
                FeedItem {
                    id: "event-assignment-3080261".into(),
                    course: Some("ECE 353".into()),
                    title: "Lab Activity 6".into(),
                    due_at: "2026-12-05T05:59:00Z".into(),
                    all_day: false,
                    url: Some("https://canvas.wisc.edu/courses/516350/assignments/3080261".into()),
                },
                FeedItem {
                    id: "event-assignment-42".into(),
                    course: Some("MATH 431".into()),
                    title: "A very long assignment title that the feed folds onto a second line"
                        .into(),
                    due_at: "2026-12-10".into(),
                    all_day: true,
                    url: None,
                },
            ]
        );
    }

    #[test]
    fn unescapes_text() {
        assert_eq!(unescape(r"a\, b\; c\\ d\ne"), "a, b; c\\ d\ne");
    }

    #[test]
    fn rejects_times_it_would_have_to_guess() {
        let err = assignments_from_ics(&ics(&[&[
            "UID:event-assignment-1",
            "DTSTART;TZID=America/Chicago:20261205T055900",
            "SUMMARY:A1",
        ]]))
        .unwrap_err();
        assert_eq!(
            err,
            "unsupported DTSTART: TZID=America/Chicago 20261205T055900"
        );
    }
}
