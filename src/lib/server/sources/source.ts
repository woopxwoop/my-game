// A task source: a service the board pulls tasks from (Canvas, and later others).
// Which ones are used is set with SOURCES in .env. To add one: write a module
// like ./canvas.ts that exports a `Source`, then list it in ./registry.ts.
import type { FeedItem } from '../merge.ts';

export type Source = {
	/** What goes in SOURCES, e.g. "canvas". Lowercase, no spaces. */
	id: string;
	/** Shown in sync errors, e.g. "Canvas". */
	name: string;
	/**
	 * Why it can't sync (e.g. "CANVAS_FEED_URL is not set in .env"), or null if
	 * it's ready. Checked before every sync.
	 */
	problem(): string | null;
	/**
	 * The tasks the service lists right now. Ids must be stable across syncs and
	 * unique across sources (prefix them, e.g. "renshuu-…"), since they're how a
	 * task you've marked done is recognised next time.
	 */
	fetch(): Promise<FeedItem[]>;
	/** Credentials to scrub from error messages before they reach the page. */
	secrets(): string[];
};

/**
 * Turn the SOURCES setting ("canvas, other") into sources, in the order given.
 * Unknown names are reported rather than ignored, so a typo doesn't silently
 * leave a service off the board.
 */
export function selectSources(setting: string, available: readonly Source[]) {
	const ids = [...new Set(setting.split(',').map((s) => s.trim().toLowerCase()).filter(Boolean))];
	const sources: Source[] = [];
	const errors: string[] = [];
	for (const id of ids) {
		const source = available.find((s) => s.id === id);
		if (source) sources.push(source);
		else errors.push(`Unknown source "${id}" in SOURCES (available: ${available.map((s) => s.id).join(', ')})`);
	}
	if (ids.length === 0) errors.push('SOURCES is empty: nothing to sync');
	return { sources, errors };
}

/** Replace every secret in a message with a placeholder. */
export function scrub(message: string, secrets: string[]): string {
	return secrets.filter(Boolean).reduce((m, s) => m.replaceAll(s, '<hidden>'), message);
}
