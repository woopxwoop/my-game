/// <reference types="vitest/config" />
import adapter from '@sveltejs/adapter-node';
import { sveltekit } from '@sveltejs/kit/vite';
import { defineConfig, loadEnv } from 'vite';

// The always-on board (the sign-in task from scripts/install.ps1, or the systemd
// unit in the README) listens on 127.0.0.1:PORT, PORT coming from .env, and
// `tailscale serve` proxies the tailnet to it. The port is baked into the build
// (see csrf below), so rebuild after changing it; the installer does.
// `pnpm dev` uses DEV_PORT, so it can run alongside.
const DEFAULT_PORT = 7531; // keep in sync with scripts/config.ps1 and scripts/gate-watcher.ts

export default defineConfig(({ mode }) => {
	const env = loadEnv(mode, process.cwd(), '');
	const BOARD_PORT = Number(env.PORT) || DEFAULT_PORT;
	const DEV_PORT = Number(env.DEV_PORT) || 5174;

	return {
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
	};
});
