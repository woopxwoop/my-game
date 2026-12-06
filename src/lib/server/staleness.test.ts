import { describe, expect, it } from 'vitest';
import { isStale } from './staleness.ts';

const now = new Date('2026-12-01T12:00:00Z');

describe('isStale', () => {
	it('is stale when there has never been a sync', () => {
		expect(isStale(null, now)).toBe(true);
	});

	it('is fresh inside the window', () => {
		expect(isStale('2026-12-01T11:55:00Z', now, 10 * 60_000)).toBe(false);
	});

	it('is stale once the window has passed', () => {
		expect(isStale('2026-12-01T11:50:00Z', now, 10 * 60_000)).toBe(true);
	});
});
