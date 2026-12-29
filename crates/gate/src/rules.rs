//! Which games to close, given what the board says. No processes, no network, no
//! clock (`now` is passed in).
use std::collections::HashSet;
use std::time::{Duration, Instant};

use serde::Deserialize;

/// How long the board's last answer stays good when it can't be reached. Outages on a
/// PC that is short of memory have lasted over 10 minutes.
pub const REUSE_ANSWER_FOR: Duration = Duration::from_secs(15 * 60);

/// What /api/gate answers.
#[derive(Debug, Clone, PartialEq, Deserialize)]
pub struct Gate {
    pub locked: bool,
    pub blocking: Vec<Task>,
}

#[derive(Debug, Clone, PartialEq, Deserialize)]
pub struct Task {
    pub title: String,
    pub course: Option<String>,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Process {
    pub pid: u32,
    pub name: String,
}

pub struct Rules {
    /// Reuse the last answer when the board can't be reached. Only for the PC that
    /// hosts the board: there it means the board is slow or restarting. Elsewhere it
    /// can mean being away from home, and games stay unlocked.
    reuse_answers: bool,
    last: Option<(Gate, Instant)>,
    /// Games already running while unlocked get to finish their session: only
    /// launches made while locked are closed.
    allowed: HashSet<u32>,
}

impl Rules {
    pub fn new(reuse_answers: bool) -> Self {
        Self {
            reuse_answers,
            last: None,
            allowed: HashSet::new(),
        }
    }

    /// A different board is being asked: what the old one said no longer counts.
    pub fn board_changed(&mut self, reuse_answers: bool) {
        self.reuse_answers = reuse_answers;
        self.last = None;
    }

    /// The answer to act on: the board's own, or a recent one if it gave none. None
    /// means nobody knows, so leave games alone.
    pub fn answer(&mut self, fresh: Option<Gate>, now: Instant) -> Option<Gate> {
        if let Some(gate) = fresh {
            self.last = Some((gate.clone(), now));
            return Some(gate);
        }
        self.last
            .as_ref()
            .filter(|(_, at)| self.reuse_answers && now.duration_since(*at) < REUSE_ANSWER_FOR)
            .map(|(gate, _)| gate.clone())
    }

    /// Which of the blocked games now running to close.
    pub fn pick_to_close(&mut self, gate: &Gate, running: Vec<Process>) -> Vec<Process> {
        self.allowed
            .retain(|pid| running.iter().any(|p| p.pid == *pid));
        if !gate.locked {
            self.allowed.extend(running.iter().map(|p| p.pid));
            return Vec::new();
        }
        running
            .into_iter()
            .filter(|p| !self.allowed.contains(&p.pid))
            .collect()
    }
}

pub fn lock_message(gate: &Gate) -> String {
    const SHOWN: usize = 5;
    let n = gate.blocking.len();
    let mut text = format!("Finish {n} task{} first:\n", if n == 1 { "" } else { "s" });
    for task in gate.blocking.iter().take(SHOWN) {
        text += &format!("\n• {}", task.title);
        if let Some(course) = &task.course {
            text += &format!(" ({course})");
        }
    }
    if n > SHOWN {
        text += &format!("\n…and {} more", n - SHOWN);
    }
    text
}

#[cfg(test)]
mod tests {
    use super::*;

    fn gate(tasks: usize) -> Gate {
        let task = |i| Task {
            title: format!("T{i}"),
            course: (i == 0).then(|| "ECE 353".into()),
        };
        Gate {
            locked: tasks > 0,
            blocking: (0..tasks).map(task).collect(),
        }
    }
    fn game(pid: u32) -> Process {
        Process {
            pid,
            name: "Game.exe".into(),
        }
    }

    #[test]
    fn closes_launches_made_while_locked_but_not_sessions_from_before() {
        let mut rules = Rules::new(true);
        assert_eq!(rules.pick_to_close(&gate(0), vec![game(1)]), []);
        assert_eq!(
            rules.pick_to_close(&gate(1), vec![game(1), game(2)]),
            [game(2)]
        );
        // Once that session ends, its number is no longer special.
        assert_eq!(rules.pick_to_close(&gate(1), vec![]), []);
        assert_eq!(rules.pick_to_close(&gate(1), vec![game(1)]), [game(1)]);
    }

    #[test]
    fn the_host_reuses_a_recent_answer_then_unlocks() {
        let mut rules = Rules::new(true);
        let start = Instant::now();
        assert_eq!(rules.answer(None, start), None, "nothing to reuse yet");
        rules.answer(Some(gate(1)), start);
        let soon = start + REUSE_ANSWER_FOR - Duration::from_secs(1);
        assert_eq!(rules.answer(None, soon), Some(gate(1)));
        // Reusing an answer doesn't make it newer.
        assert_eq!(rules.answer(None, start + REUSE_ANSWER_FOR), None);
    }

    #[test]
    fn other_computers_unlock_as_soon_as_the_board_is_gone() {
        let mut rules = Rules::new(false);
        let now = Instant::now();
        rules.answer(Some(gate(1)), now);
        assert_eq!(rules.answer(None, now), None);
    }

    #[test]
    fn changing_boards_forgets_the_old_answer_but_not_running_games() {
        let mut rules = Rules::new(true);
        let now = Instant::now();
        rules.answer(Some(gate(0)), now);
        rules.pick_to_close(&gate(0), vec![game(1)]);
        rules.board_changed(true);
        assert_eq!(rules.answer(None, now), None);
        assert_eq!(rules.pick_to_close(&gate(1), vec![game(1)]), []);
    }

    #[test]
    fn says_what_to_finish() {
        assert_eq!(
            lock_message(&gate(1)),
            "Finish 1 task first:\n\n• T0 (ECE 353)"
        );
        let many = lock_message(&gate(7));
        assert!(many.starts_with("Finish 7 tasks first:"));
        assert!(many.ends_with("• T4\n…and 2 more"));
    }

    #[test]
    fn reads_the_boards_answer() {
        let json = r#"{"locked":true,"blocking":[{"id":"a","title":"T","course":null,"dueAt":"2026-12-06","allDay":true}]}"#;
        assert!(serde_json::from_str::<Gate>(json).unwrap().locked);
    }
}
