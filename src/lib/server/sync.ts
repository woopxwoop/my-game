import { CANVAS_FEED_URL } from '$app/env/private';
import { fetchFeed } from './canvas/feed.ts';
import { allTasks, getMeta, saveTasks, setMeta } from './db.ts';
import { mergeTask } from './merge.ts';
import { isStale } from './staleness.ts';

export type SyncResult = { ok: true; at: string } | { ok: false; error: string };

// One sync at a time: two page loads arriving together share the same fetch.
let inFlight: Promise<SyncResult> | null = null;

/**
 * Pull Canvas and merge it into the board. Tasks that drop out of the feed
 * (the feed only covers a window of dates) are kept, not deleted.
 * Records the attempt and its error (if any) in `meta`, so the page can show
 * the last result without syncing again.
 */
export function sync(now = new Date()): Promise<SyncResult> {
	inFlight ??= runSync(now).finally(() => (inFlight = null));
	return inFlight;
}

/** Sync only if the last attempt is older than the freshness window. */
export async function syncIfStale(now = new Date()): Promise<void> {
	if (isStale(getMeta('last_sync_attempt_at'), now)) await sync(now);
}

async function runSync(now: Date): Promise<SyncResult> {
	const at = now.toISOString();
	setMeta('last_sync_attempt_at', at);
	const result = await fetchAndMerge(at);
	setMeta('last_sync_error', result.ok ? '' : result.error);
	return result;
}

async function fetchAndMerge(at: string): Promise<SyncResult> {
	const url = CANVAS_FEED_URL;
	if (!url) return { ok: false, error: 'CANVAS_FEED_URL is not set in .env' };

	try {
		const feed = await fetchFeed(url);
		const known = new Map(allTasks().map((t) => [t.id, t]));
		saveTasks(feed.map((item) => mergeTask(known.get(item.id), item, at)));
		setMeta('last_synced_at', at);
		return { ok: true, at };
	} catch (e) {
		// Never leak the feed URL (it's a credential) into the page.
		const message = e instanceof Error ? e.message.replaceAll(url, '<CANVAS_FEED_URL>') : 'unknown error';
		return { ok: false, error: message };
	}
}
