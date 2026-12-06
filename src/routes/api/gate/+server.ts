import { json } from '@sveltejs/kit';
import { allTasks } from '#lib/server/db.ts';
import { gateStatus } from '#lib/server/gate.ts';
import { syncIfStale } from '#lib/server/sync.ts';
import type { RequestHandler } from './$types';

// Polled by the device watchers (scripts/gate-watcher.ts). Syncs like a page load
// does, so a newly posted assignment locks things within the freshness window.
export const GET: RequestHandler = async () => {
	await syncIfStale();
	return json(gateStatus(allTasks(), new Date()));
};
