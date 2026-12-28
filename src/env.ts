// Settings read from .env when the board starts. See .env.example for all of them.
// (PORT and HOST are read by the Node adapter directly.)
import { defineEnvVars } from '@sveltejs/kit/env';

export const variables = defineEnvVars({
	SOURCES: {
		description:
			'Comma-separated services the board pulls tasks from, e.g. "canvas". See src/lib/server/sources/registry.ts.',
		schema: (value) => value?.trim() || 'canvas'
	},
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
