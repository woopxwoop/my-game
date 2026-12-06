import { describe, expect, it } from 'vitest';
import { boardView, dueTime, isMissed, missedBeforeTracking } from './board.ts';
import type { Task } from './merge.ts';

const task = (over: Partial<Task>): Task => ({
	id: 'x',
	course: null,
	title: 'x',
	dueAt: '2026-12-05T05:59:00Z',
	allDay: false,
	url: null,
	firstSeenAt: '2026-12-01T00:00:00Z',
	completedAt: null,
	discardedAt: null,
	...over
});

describe('dueTime', () => {
	it('reads timed dues as UTC instants', () => {
		expect(dueTime(task({ dueAt: '2026-12-05T05:59:00Z' }))).toBe(Date.UTC(2026, 11, 5, 5, 59));
	});

	it('treats an all-day due as the end of that local day', () => {
		expect(new Date(dueTime(task({ dueAt: '2026-12-10', allDay: true }))).toString()).toBe(
			new Date(2026, 11, 10, 23, 59, 59, 999).toString()
		);
	});
});

describe('isMissed', () => {
	const now = new Date('2026-12-06T00:00:00Z');

	it('is past due and not done', () => {
		expect(isMissed(task({}), now)).toBe(true);
	});

	it('is never a done task, even a late one', () => {
		expect(isMissed(task({ completedAt: '2026-12-05T12:00:00Z' }), now)).toBe(false);
	});

	it('is not a task still before its due time', () => {
		expect(isMissed(task({ dueAt: '2026-12-07T05:59:00Z' }), now)).toBe(false);
	});

	it('is never a discarded task', () => {
		expect(isMissed(task({ discardedAt: '2026-12-02T00:00:00Z' }), now)).toBe(false);
	});
});

describe('missedBeforeTracking', () => {
	it('flags tasks first seen after they were already due', () => {
		expect(missedBeforeTracking(task({ firstSeenAt: '2026-12-10T00:00:00Z' }))).toBe(true);
		expect(missedBeforeTracking(task({}))).toBe(false);
	});
});

describe('boardView', () => {
	const now = new Date('2026-12-03T00:00:00Z');

	it('drops missed tasks and sorts open ones by real due time', () => {
		const lateNight = task({ id: 'timed', dueAt: '2026-12-08T05:55:00Z' }); // Dec 7, 11:55 PM in Wisconsin
		const allDayNextDay = task({ id: 'allday', dueAt: '2026-12-08', allDay: true });
		const missed = task({ id: 'missed', dueAt: '2026-12-01T05:59:00Z' });

		// Plain string sorting would put "2026-12-08" before "2026-12-08T05:55:00Z".
		const { open } = boardView([allDayNextDay, missed, lateNight], now);
		expect(open.map((t) => t.id)).toEqual(['timed', 'allday']);
	});

	it('keeps done tasks on the completed list, newest first', () => {
		const a = task({ id: 'a', completedAt: '2026-12-01T00:00:00Z' });
		const b = task({ id: 'b', completedAt: '2026-12-02T00:00:00Z' });
		expect(boardView([a, b], now).completed.map((t) => t.id)).toEqual(['b', 'a']);
	});

	it('moves discarded tasks off the board, listing only those not yet due', () => {
		const upcoming = task({ id: 'upcoming', dueAt: '2026-12-08T05:59:00Z', discardedAt: '2026-12-02T00:00:00Z' });
		const past = task({ id: 'past', dueAt: '2026-12-01T05:59:00Z', discardedAt: '2026-11-30T00:00:00Z' });
		const view = boardView([upcoming, past], now);
		expect(view.open).toEqual([]);
		expect(view.discarded.map((t) => t.id)).toEqual(['upcoming']);
	});
});
