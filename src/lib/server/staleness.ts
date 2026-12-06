// Pure: decides whether the board's copy of Canvas is old enough to re-fetch.

/** How long a sync stays fresh. The feed only changes when a course posts or edits something. */
export const SYNC_MAX_AGE_MS = 10 * 60_000;

/**
 * True if there has never been a sync attempt, or the last one is older than
 * `maxAgeMs`. Uses the last *attempt*, not the last success, so a broken or slow
 * feed is retried every few minutes instead of slowing down every page load.
 */
export function isStale(lastAttemptAt: string | null, now: Date, maxAgeMs = SYNC_MAX_AGE_MS): boolean {
	if (!lastAttemptAt) return true;
	return now.getTime() - Date.parse(lastAttemptAt) >= maxAgeMs;
}
