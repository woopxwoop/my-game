import { describe, expect, it } from 'vitest';
import { mergeTask, type FeedItem, type Task } from './merge.ts';

const T1 = '2026-12-01T10:00:00.000Z';
const T2 = '2026-12-02T10:00:00.000Z';

const item: FeedItem = {
	id: 'event-assignment-1',
	course: 'ECE 353',
	title: 'A2',
	dueAt: '2026-12-05T05:59:00Z',
	allDay: false,
	url: null
};

describe('mergeTask', () => {
	it('posts a new task at the time of the sync that first saw it', () => {
		expect(mergeTask(undefined, item, T1)).toEqual({ ...item, firstSeenAt: T1, completedAt: null, discardedAt: null });
	});

	it('keeps firstSeenAt, but takes renames and due-date changes from the feed', () => {
		const stored: Task = { ...item, firstSeenAt: T1, completedAt: null, discardedAt: null };
		const moved = { ...item, title: 'A2 (revised)', dueAt: '2026-12-07T05:59:00Z' };
		expect(mergeTask(stored, moved, T2)).toEqual({ ...moved, firstSeenAt: T1, completedAt: null, discardedAt: null });
	});

	it('never changes a completion you marked by hand', () => {
		const done: Task = { ...item, firstSeenAt: T1, completedAt: T2, discardedAt: null };
		expect(mergeTask(done, item, '2026-12-03T00:00:00.000Z').completedAt).toBe(T2);
	});

	it('keeps a discarded task discarded when the feed lists it again', () => {
		const discarded: Task = { ...item, firstSeenAt: T1, completedAt: null, discardedAt: T2 };
		expect(mergeTask(discarded, item, '2026-12-03T00:00:00.000Z').discardedAt).toBe(T2);
	});
});
