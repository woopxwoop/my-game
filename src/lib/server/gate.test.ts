import { describe, expect, it } from 'vitest';
import { gateStatus } from './gate.ts';
import type { Task } from './merge.ts';

const now = new Date('2026-12-06T18:00:00Z');

const task = (over: Partial<Task>): Task => ({
	id: 'x',
	course: null,
	title: 'x',
	dueAt: '2026-12-07T05:59:00Z', // due a few hours after `now`
	allDay: false,
	url: null,
	firstSeenAt: '2026-12-01T00:00:00Z',
	completedAt: null,
	discardedAt: null,
	...over
});

// These hold whatever rule blocksPlay() uses: only open tasks can lock.
describe('gateStatus', () => {
	it('is unlocked with no tasks', () => {
		expect(gateStatus([], now)).toEqual({ locked: false, blocking: [] });
	});

	it('never locks on done, discarded or missed tasks', () => {
		const tasks = [
			task({ id: 'done', completedAt: '2026-12-06T12:00:00Z' }),
			task({ id: 'discarded', discardedAt: '2026-12-06T12:00:00Z' }),
			task({ id: 'missed', dueAt: '2026-12-05T05:59:00Z' })
		];
		expect(gateStatus(tasks, now).locked).toBe(false);
	});

	// Built from local times so the test means the same thing in any timezone.
	const noon = new Date(2026, 11, 6, 12, 0);
	const at = (h: number, m: number, day = 6) => new Date(2026, 11, day, h, m).toISOString();

	it('locks on tasks due later today', () => {
		expect(gateStatus([task({ dueAt: at(23, 59) })], noon).locked).toBe(true);
		expect(gateStatus([task({ dueAt: '2026-12-06', allDay: true })], noon).locked).toBe(true);
	});

	it('ignores tasks due tomorrow or later, even just after midnight', () => {
		const tasks = [
			task({ id: 'a', dueAt: at(0, 1, 7) }),
			task({ id: 'b', dueAt: '2026-12-07', allDay: true }),
			task({ id: 'c', dueAt: at(9, 0, 20) })
		];
		expect(gateStatus(tasks, noon)).toEqual({ locked: false, blocking: [] });
	});

	it('lists only the fields a watcher needs', () => {
		const { blocking } = gateStatus([task({ id: 'a', title: 'Essay', url: 'https://canvas/secret' })], now);
		for (const b of blocking) expect(Object.keys(b).sort()).toEqual(['allDay', 'course', 'dueAt', 'id', 'title']);
	});
});
