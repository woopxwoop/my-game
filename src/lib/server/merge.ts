// Pure merge rules for a sync: no database, no clock (`now` is passed in).

/** One assignment as the Canvas calendar feed describes it right now. */
export type FeedItem = {
	id: string;
	course: string | null;
	title: string;
	dueAt: string;
	allDay: boolean;
	url: string | null;
};

/** One assignment as the board remembers it. */
export type Task = FeedItem & {
	firstSeenAt: string;
	completedAt: string | null;
	discardedAt: string | null;
};

/**
 * Combine what the board already knows about a task with what this sync saw.
 *
 * Completing and discarding happen by hand on the board (there's no Canvas API
 * access), so a sync never changes them: it only posts new tasks and refreshes
 * their details.
 *
 * @param existing  the stored task, or undefined if this sync is the first to see it
 * @param incoming  the task as the feed shows it now (title/due date may have changed)
 * @param now       ISO timestamp of this sync
 */
export function mergeTask(existing: Task | undefined, incoming: FeedItem, now: string): Task {
	return {
		...incoming, // the feed wins for descriptive fields: renames and due-date changes come through
		firstSeenAt: existing?.firstSeenAt ?? now,
		completedAt: existing?.completedAt ?? null,
		discardedAt: existing?.discardedAt ?? null
	};
}
