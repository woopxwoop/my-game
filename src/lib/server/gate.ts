// Pure rules for the play gate: are games locked right now? No database, no clock.
// The board decides; a watcher on each device (scripts/gate-watcher.ts on the PC) enforces it.
import { boardView, dueTime } from './board.ts';
import type { Task } from './merge.ts';

/**
 * Does this open task keep games locked?
 *
 * Only called for tasks still on the board: not done, not discarded, not missed.
 * Missed tasks never lock anything, so a forgotten assignment can't lock you out
 * forever.
 */
export function blocksPlay(t: Task, now: Date): boolean {
	// Due today (the server's local calendar day): finish today's board, then play.
	// Overdue tasks are already off the board, so this is "due between now and midnight".
	const due = new Date(dueTime(t));
	return due.toDateString() === now.toDateString();
}

export type GateStatus = {
	locked: boolean;
	/** The tasks keeping it locked, soonest due first. */
	blocking: Pick<Task, 'id' | 'title' | 'course' | 'dueAt' | 'allDay'>[];
};

export function gateStatus(tasks: Task[], now: Date): GateStatus {
	const blocking = boardView(tasks, now).open.filter((t) => blocksPlay(t, now));
	return {
		locked: blocking.length > 0,
		blocking: blocking.map(({ id, title, course, dueAt, allDay }) => ({ id, title, course, dueAt, allDay }))
	};
}
