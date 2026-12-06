import { defineEnvVars } from '@sveltejs/kit/env';

export const variables = defineEnvVars({
	CANVAS_FEED_URL: {
		description:
			'Canvas → Calendar → "Calendar Feed" URL. It is a credential: anyone with it can read your calendar.',
		// Optional so the board still loads (with an error banner) before it's set.
		schema: (value) => value || undefined
	},
	DATABASE_PATH: {
		description: 'Where the SQLite file lives.',
		schema: (value) => value || 'data/board.sqlite'
	}
});
