import { describe, expect, it } from 'vitest';
import { scrub, selectSources, type Source } from './source.ts';

const fake = (id: string): Source => ({
	id,
	name: id,
	problem: () => null,
	fetch: async () => [],
	secrets: () => []
});
const available = [fake('canvas'), fake('other')];

describe('selectSources', () => {
	it('picks the listed sources in order, ignoring case, spaces and repeats', () => {
		const { sources, errors } = selectSources(' Other, canvas ,other', available);
		expect(sources.map((s) => s.id)).toEqual(['other', 'canvas']);
		expect(errors).toEqual([]);
	});

	it('reports unknown names instead of dropping them', () => {
		const { sources, errors } = selectSources('canvas,canavs', available);
		expect(sources.map((s) => s.id)).toEqual(['canvas']);
		expect(errors).toEqual(['Unknown source "canavs" in SOURCES (available: canvas, other)']);
	});

	it('reports an empty setting', () => {
		expect(selectSources(' , ', available).errors).toEqual(['SOURCES is empty: nothing to sync']);
	});
});

describe('scrub', () => {
	it('hides every secret', () => {
		expect(scrub('GET https://x/feed?k=1 failed (https://x/feed?k=1)', ['https://x/feed?k=1', ''])).toBe(
			'GET <hidden> failed (<hidden>)'
		);
	});
});
