/// <reference types="vitest/config" />
import adapter from '@sveltejs/adapter-static';
import { sveltekit } from '@sveltejs/kit/vite';
import { defineConfig, loadEnv } from 'vite';

// The page is built to static files in dist/, which the Rust server (crates/server)
// serves along with the API. `pnpm dev` serves the page itself and passes /api on to
// a Rust server on DEV_API_PORT, so it can run alongside the installed board.
export default defineConfig(({ mode }) => {
	const env = loadEnv(mode, process.cwd(), '');
	const DEV_PORT = Number(env.DEV_PORT) || 5174;
	const DEV_API_PORT = Number(env.DEV_API_PORT) || 7632;

	return {
		plugins: [
			sveltekit({
				compilerOptions: {
					// Force runes mode for the project, except for libraries. Can be removed in svelte 6.
					runes: ({ filename }) =>
						filename.split(/[/\\]/).includes('node_modules') ? undefined : true
				},
				// Not build/: boards installed from the Node version still run from there.
				adapter: adapter({ pages: 'dist', assets: 'dist' })
			})
		],
		// Vite rejects unknown Host headers, so tailnet names (<machine>.<tailnet>.ts.net)
		// are allowed in case you serve the dev server.
		server: {
			host: '127.0.0.1',
			port: DEV_PORT,
			allowedHosts: ['.ts.net'],
			// Rust build output: thousands of files that never affect the page.
			watch: { ignored: ['**/target/**'] },
			// Keep the Host header: the server refuses requests whose Origin doesn't match it.
			proxy: { '/api': { target: `http://127.0.0.1:${DEV_API_PORT}`, changeOrigin: false } }
		},
		test: {
			include: ['src/**/*.test.ts']
		}
	};
});
