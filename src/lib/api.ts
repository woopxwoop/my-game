// The board's API, served by crates/server (see api.rs there for the routes).

export type Task = {
	id: string;
	course: string | null;
	title: string;
	/** ISO instant, or "YYYY-MM-DD" when allDay. */
	dueAt: string;
	allDay: boolean;
	url: string | null;
	firstSeenAt: string;
	completedAt: string | null;
	discardedAt: string | null;
};

export type Board = {
	open: Task[];
	completed: Task[];
	discarded: Task[];
	/** How many tasks have ever been completed. */
	count: number;
	lastSyncedAt: string | null;
	syncError: string | null;
};

export type TaskAction = 'done' | 'undo' | 'discard' | 'restore';

async function request(path: string, init?: RequestInit): Promise<Response> {
	let res: Response;
	try {
		res = await fetch(path, init);
	} catch {
		throw new Error("Can't reach the board. Is its computer on and connected?");
	}
	if (!res.ok) {
		const body: { error?: string } | null = await res.json().catch(() => null);
		throw new Error(body?.error ?? `The board answered with an error (${res.status}).`);
	}
	return res;
}

/** Also syncs first, if the last sync is over 10 minutes old. */
export const getBoard = async (): Promise<Board> => (await request('/api/board')).json();

/** Sync now, whatever the age of the last sync. */
export const refresh = () => request('/api/refresh', { method: 'POST' });

export const markTask = (id: string, action: TaskAction) =>
	request(`/api/tasks/${encodeURIComponent(id)}/${action}`, { method: 'POST' });

export const discardTasks = (ids: string[]) =>
	request('/api/discard', {
		method: 'POST',
		headers: { 'content-type': 'application/json' },
		body: JSON.stringify({ ids })
	});
