/// <reference types="vitest/config" />
import adapter from '@sveltejs/adapter-node';
import { sveltekit } from '@sveltejs/kit/vite';
import { defineConfig } from 'vite';

// The always-on board (`pnpm start`, or the task scripts/install.ps1 sets up)
// listens on 127.0.0.1:5173, and `tailscale serve` proxies the tailnet to it.
// `pnpm dev` uses 5174 so it can run alongside.
const BOARD_PORT = 5173;
const DEV_PORT = 5174;

export default defineConfig({
	plugins: [
		sveltekit({
			compilerOptions: {
				// Force runes mode for the project, except for libraries. Can be removed in svelte 6.
				runes: ({ filename }) =>
					filename.split(/[/\\]/).includes('node_modules') ? undefined : true
			},

			// A long-running Node server: the app is self-hosted, not serverless.
			adapter: adapter(),

			// The production server assumes it's reached over HTTPS (through
			// `tailscale serve`), so a button pressed on http://localhost would fail
			// the CSRF origin check. Only this machine can send these origins.
			csrf: {
				trustedOrigins: [`http://localhost:${BOARD_PORT}`, `http://127.0.0.1:${BOARD_PORT}`]
			}
		})
	],
	// Pinned to IPv4: `tailscale serve` proxies to 127.0.0.1, and "localhost" can
	// bind to ::1 only. Vite rejects unknown Host headers, so tailnet names
	// (<machine>.<tailnet>.ts.net) are allowed in case you serve the dev server.
	server: { host: '127.0.0.1', port: DEV_PORT, allowedHosts: ['.ts.net'] },
	preview: { host: '127.0.0.1', allowedHosts: ['.ts.net'] },
	test: {
		include: ['src/**/*.test.ts']
	}
});
