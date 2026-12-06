// Pure rules for what the board shows. No database, no clock (`now` is passed in).
import type { Task } from './merge.ts';

/**
 * The moment a task is due, as epoch ms.
 * Timed dues are UTC instants. All-day dues ("2026-12-10") mean the end of
 * that day in the server's local timezone, not midnight UTC.
 */
export function dueTime(t: Pick<Task, 'dueAt' | 'allDay'>): number {
	if (!t.allDay) return Date.parse(t.dueAt);
	const [y, m, d] = t.dueAt.split('-').map(Number) as [number, number, number];
	return new Date(y, m - 1, d, 23, 59, 59, 999).getTime();
}

/**
 * Past due, never marked done, and not discarded. These leave the board but
 * stay in the database, so a penalty can be applied to them later.
 */
export function isMissed(t: Task, now: Date): boolean {
	return !t.completedAt && !t.discardedAt && dueTime(t) < now.getTime();
}

/**
 * Missed before the board ever saw it (the feed reached back past its due date
 * on the first sync). Not your fault, so a future penalty should skip these.
 */
export function missedBeforeTracking(t: Task): boolean {
	return Date.parse(t.firstSeenAt) > dueTime(t);
}

const byDue = (a: Task, b: Task) => dueTime(a) - dueTime(b);

export function boardView(tasks: Task[], now: Date) {
	return {
		open: tasks.filter((t) => !t.completedAt && !t.discardedAt && !isMissed(t, now)).sort(byDue),
		completed: tasks
			.filter((t) => t.completedAt)
			.sort((a, b) => Date.parse(b.completedAt!) - Date.parse(a.completedAt!)),
		// Only discards still before their due date: restoring one puts it back on the board.
		// Older discards stay in the database but aren't listed.
		discarded: tasks.filter((t) => t.discardedAt && !t.completedAt && dueTime(t) >= now.getTime()).sort(byDue)
	};
}
