import { mkdirSync } from 'node:fs';
import { dirname } from 'node:path';
import { DatabaseSync } from 'node:sqlite';
import { DATABASE_PATH } from '$app/env/private';
import type { Task } from './merge.ts';

const path = DATABASE_PATH;
mkdirSync(dirname(path), { recursive: true });

export const db = new DatabaseSync(path);

db.exec(`
	PRAGMA journal_mode = WAL;

	CREATE TABLE IF NOT EXISTS tasks (
		id            TEXT PRIMARY KEY,   -- Canvas feed UID, e.g. "event-assignment-3080261"
		course        TEXT,
		title         TEXT NOT NULL,
		due_at        TEXT NOT NULL,      -- ISO instant, or "YYYY-MM-DD" when all_day
		all_day       INTEGER NOT NULL,
		url           TEXT,
		first_seen_at TEXT NOT NULL,      -- when a sync first saw it (the notice was "posted")
		completed_at  TEXT,               -- when you marked it done; NULL = not done
		discarded_at  TEXT                -- when you discarded it; NULL = not discarded
	);

	CREATE TABLE IF NOT EXISTS meta (
		key   TEXT PRIMARY KEY,
		value TEXT NOT NULL
	);
`);

// Databases created before discarding existed lack the column.
const columns = db.prepare('PRAGMA table_info(tasks)').all() as { name: string }[];
if (!columns.some((c) => c.name === 'discarded_at')) db.exec('ALTER TABLE tasks ADD COLUMN discarded_at TEXT');

type Row = {
	id: string;
	course: string | null;
	title: string;
	due_at: string;
	all_day: number;
	url: string | null;
	first_seen_at: string;
	completed_at: string | null;
	discarded_at: string | null;
};

const fromRow = (r: Row): Task => ({
	id: r.id,
	course: r.course,
	title: r.title,
	dueAt: r.due_at,
	allDay: Boolean(r.all_day),
	url: r.url,
	firstSeenAt: r.first_seen_at,
	completedAt: r.completed_at,
	discardedAt: r.discarded_at
});

export function allTasks(): Task[] {
	return (db.prepare('SELECT * FROM tasks ORDER BY due_at').all() as Row[]).map(fromRow);
}

const upsert = db.prepare(`
	INSERT INTO tasks (id, course, title, due_at, all_day, url, first_seen_at, completed_at, discarded_at)
	VALUES (:id, :course, :title, :dueAt, :allDay, :url, :firstSeenAt, :completedAt, :discardedAt)
	ON CONFLICT (id) DO UPDATE SET
		course = excluded.course, title = excluded.title, due_at = excluded.due_at,
		all_day = excluded.all_day, url = excluded.url
		-- completed_at and discarded_at are only changed by your buttons, never by a sync
`);

/** Write tasks in one transaction, so a failed sync never leaves half an update. */
export function saveTasks(tasks: Task[]) {
	db.exec('BEGIN');
	try {
		for (const t of tasks) upsert.run({ ...t, allDay: t.allDay ? 1 : 0 });
		db.exec('COMMIT');
	} catch (e) {
		db.exec('ROLLBACK');
		throw e;
	}
}

/** The v1 counter is derived, not stored: it can't drift from the tasks. */
export function completedCount(): number {
	const row = db.prepare('SELECT COUNT(*) AS n FROM tasks WHERE completed_at IS NOT NULL').get() as { n: number };
	return row.n;
}

/**
 * Mark a task done (`at` = ISO time) or reopen it (`at` = null).
 * Returns false if there's no such task.
 */
export function setCompleted(id: string, at: string | null): boolean {
	return db.prepare('UPDATE tasks SET completed_at = ? WHERE id = ?').run(at, id).changes > 0;
}

/**
 * Discard a task (`at` = ISO time) or restore it (`at` = null). Discarded tasks
 * stay in the database so the feed can't post them again.
 * Returns false if there's no such task.
 */
export function setDiscarded(id: string, at: string | null): boolean {
	return db.prepare('UPDATE tasks SET discarded_at = ? WHERE id = ?').run(at, id).changes > 0;
}

/** Discard several tasks in one transaction. Returns how many were discarded. */
export function discardMany(ids: string[], at: string): number {
	const stmt = db.prepare('UPDATE tasks SET discarded_at = ? WHERE id = ? AND discarded_at IS NULL');
	db.exec('BEGIN');
	try {
		let n = 0;
		for (const id of ids) n += Number(stmt.run(at, id).changes);
		db.exec('COMMIT');
		return n;
	} catch (e) {
		db.exec('ROLLBACK');
		throw e;
	}
}

export function getMeta(key: string): string | null {
	const row = db.prepare('SELECT value FROM meta WHERE key = ?').get(key) as { value: string } | undefined;
	return row?.value ?? null;
}

export function setMeta(key: string, value: string) {
	db.prepare('INSERT INTO meta (key, value) VALUES (?, ?) ON CONFLICT (key) DO UPDATE SET value = excluded.value').run(key, value);
}
