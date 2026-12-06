import { fail } from '@sveltejs/kit';
import { boardView } from '#lib/server/board.ts';
import { allTasks, completedCount, discardMany, getMeta, setCompleted, setDiscarded } from '#lib/server/db.ts';
import { sync, syncIfStale } from '#lib/server/sync.ts';
import type { Actions, PageServerLoad } from './$types';

// The board reads from SQLite. Canvas is only fetched when the last sync attempt
// is over 10 minutes old, or when you press Refresh. Button clicks rerun this
// load, so they stay fast too.
export const load: PageServerLoad = async () => {
	await syncIfStale();
	// Missed tasks (past due, not done) are left out of the board but kept in the database.
	const { open, completed, discarded } = boardView(allTasks(), new Date());

	return {
		open,
		completed,
		discarded,
		count: completedCount(),
		lastSyncedAt: getMeta('last_synced_at'),
		syncError: getMeta('last_sync_error') || null
	};
};

async function taskId(request: Request) {
	const id = (await request.formData()).get('id');
	return typeof id === 'string' && id ? id : null;
}

export const actions: Actions = {
	// Fetch Canvas now, whatever the age of the last sync.
	refresh: async () => {
		await sync();
	},

	// Completion is marked by hand: there's no Canvas API access to verify it.
	done: async ({ request }) => {
		const id = await taskId(request);
		if (!id || !setCompleted(id, new Date().toISOString())) return fail(404, { error: 'No such task' });
	},

	// Undo for a mis-tap: reopens the task, and the counter goes back down.
	undo: async ({ request }) => {
		const id = await taskId(request);
		if (!id || !setCompleted(id, null)) return fail(404, { error: 'No such task' });
	},

	// Not a real task (practice sets, announcements): off the board, not counted, not missed.
	discard: async ({ request }) => {
		const id = await taskId(request);
		if (!id || !setDiscarded(id, new Date().toISOString())) return fail(404, { error: 'No such task' });
	},

	discardMany: async ({ request }) => {
		const ids = (await request.formData()).getAll('id').filter((v): v is string => typeof v === 'string' && v !== '');
		if (ids.length === 0) return fail(400, { error: 'Nothing selected' });
		return { discarded: discardMany(ids, new Date().toISOString()) };
	},

	restore: async ({ request }) => {
		const id = await taskId(request);
		if (!id || !setDiscarded(id, null)) return fail(404, { error: 'No such task' });
	}
};
