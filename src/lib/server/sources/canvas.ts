import { CANVAS_FEED_URL } from '$app/env/private';
import { fetchFeed } from '../canvas/feed.ts';
import type { Source } from './source.ts';

/** Canvas assignments, from the calendar feed URL in CANVAS_FEED_URL. */
export const canvas: Source = {
	id: 'canvas',
	name: 'Canvas',
	problem: () => (CANVAS_FEED_URL ? null : 'CANVAS_FEED_URL is not set in .env'),
	fetch: () => fetchFeed(CANVAS_FEED_URL!),
	secrets: () => (CANVAS_FEED_URL ? [CANVAS_FEED_URL] : [])
};
