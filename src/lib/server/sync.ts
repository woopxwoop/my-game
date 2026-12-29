import { SOURCES } from '$app/env/private';
import { allTasks, getMeta, saveTasks, setMeta } from './db.ts';
import { mergeTask, type FeedItem } from './merge.ts';
import { allSources } from './sources/registry.ts';
import { scrub, selectSources } from './sources/source.ts';
import { isStale } from './staleness.ts';

export type SyncResult = { ok: true; at: string } | { ok: false; error: string };

// One sync at a time: two page loads arriving together share the same fetch.
let inFlight: Promise<SyncResult> | null = null;

/**
 * Pull every source listed in SOURCES and merge them into the board. Tasks that
 * drop out of a feed (feeds only cover a window of dates) are kept, not deleted.
 * Records the attempt and its errors (if any) in `meta`, so the page can show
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

/** One failing source doesn't stop the others: what did arrive is merged. */
async function fetchAndMerge(at: string): Promise<SyncResult> {
	const { sources, errors } = selectSources(SOURCES, allSources);

	const results = await Promise.all(
		sources.map(async (source): Promise<FeedItem[] | null> => {
			const problem = source.problem();
			if (problem) {
				errors.push(`${source.name}: ${problem}`);
				return null;
			}
			try {
				return await source.fetch();
			} catch (e) {
				// Never leak a credential (e.g. the Canvas feed URL) into the page.
				errors.push(`${source.name}: ${scrub(e instanceof Error ? e.message : 'unknown error', source.secrets())}`);
				return null;
			}
		})
	);

	const items = results.filter((r) => r !== null).flat();
	if (results.some((r) => r !== null)) {
		const known = new Map(allTasks().map((t) => [t.id, t]));
		saveTasks(items.map((item) => mergeTask(known.get(item.id), item, at)));
		setMeta('last_synced_at', at);
	}
	return errors.length ? { ok: false, error: errors.join(' · ') } : { ok: true, at };
}
