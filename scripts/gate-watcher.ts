// PC side of the play gate. Asks the board whether games are locked and closes
// them if they are. Windows only. Run with: pnpm gate
//
// Settings (environment variables or .env, all optional):
//   GATE_URL        where the board answers       default http://localhost:<PORT>/api/gate
//   PORT            the board's port, on its host default 7531
//   BLOCKED_APPS    comma-separated .exe names    default GenshinImpact.exe,YuanShen.exe
//   POLL_SECONDS    how often to check            default 30
//
// On the PC hosting the board the default works. On another device (the laptop)
// set GATE_URL to the host's Tailscale address, e.g.
// https://<host>.<tailnet>.ts.net/api/gate (see `tailscale serve status` on the host).
//
// Genshin runs as administrator, so this watcher must too, or Windows refuses to
// close it ("Access is denied"). scripts/install.ps1 registers it
// as a sign-in task with highest privileges.
import { execFile, spawn } from 'node:child_process';
import { promisify } from 'node:util';

const run = promisify(execFile);

const GATE_URL = process.env.GATE_URL || `http://localhost:${process.env.PORT || 7531}/api/gate`;
const BLOCKED = (process.env.BLOCKED_APPS || 'GenshinImpact.exe,YuanShen.exe')
	.split(',')
	.map((s) => s.trim().toLowerCase())
	.filter(Boolean);
const POLL_MS = Number(process.env.POLL_SECONDS || 30) * 1000;

type Gate = { locked: boolean; blocking: { title: string; course: string | null }[] };

// A game that was already running while unlocked gets to finish its session:
// a new assignment appearing mid-game shouldn't close it. Only launches made
// while locked are closed.
const allowed = new Set<number>();

const log = (msg: string) => console.log(`[${new Date().toLocaleTimeString()}] ${msg}`);

async function fetchGate(): Promise<Gate | null> {
	try {
		const res = await fetch(GATE_URL, { signal: AbortSignal.timeout(10_000) });
		if (!res.ok) throw new Error(`HTTP ${res.status}`);
		return (await res.json()) as Gate;
	} catch (e) {
		log(`Can't reach the board (${e instanceof Error ? e.message : e}). Leaving games alone.`);
		return null;
	}
}

/** Running blocked processes, from tasklist's CSV output. */
async function blockedProcesses(): Promise<{ name: string; pid: number }[]> {
	const { stdout } = await run('tasklist', ['/FO', 'CSV', '/NH'], { windowsHide: true });
	return stdout
		.split(/\r?\n/)
		.map((line) => line.match(/^"([^"]+)","(\d+)"/))
		.filter((m): m is RegExpMatchArray => m !== null)
		.map((m) => ({ name: m[1]!, pid: Number(m[2]) }))
		.filter((p) => BLOCKED.includes(p.name.toLowerCase()));
}

/**
 * Pop up a message box without waiting for it. The text goes through an
 * environment variable, never the command line: assignment titles come from
 * Canvas and must not be able to inject PowerShell.
 */
function notify(text: string) {
	const script =
		'Add-Type -AssemblyName PresentationFramework; ' +
		"[System.Windows.MessageBox]::Show($env:GATE_MSG, 'Bulletin Board', 'OK', 'Warning') | Out-Null";
	spawn('powershell', ['-NoProfile', '-Command', script], {
		env: { ...process.env, GATE_MSG: text },
		detached: true,
		stdio: 'ignore',
		windowsHide: true
	}).unref();
}

function lockMessage(gate: Gate): string {
	const n = gate.blocking.length;
	const list = gate.blocking
		.slice(0, 5)
		.map((t) => `• ${t.title}${t.course ? ` (${t.course})` : ''}`)
		.join('\n');
	return `Finish ${n} task${n === 1 ? '' : 's'} first:\n\n${list}${n > 5 ? `\n…and ${n - 5} more` : ''}`;
}

async function tick() {
	const gate = await fetchGate();
	if (!gate) return; // fail open: a down server never locks you out

	const running = await blockedProcesses();
	for (const p of [...allowed]) if (!running.some((r) => r.pid === p)) allowed.delete(p);

	if (!gate.locked) {
		for (const p of running) allowed.add(p.pid);
		return;
	}

	const toClose = running.filter((p) => !allowed.has(p.pid));
	if (toClose.length === 0) return;

	for (const p of toClose) {
		try {
			await run('taskkill', ['/PID', String(p.pid), '/F'], { windowsHide: true });
			log(`Closed ${p.name} (pid ${p.pid}).`);
		} catch (e) {
			const msg = e instanceof Error ? e.message : String(e);
			log(`Couldn't close ${p.name}: ${msg.includes('denied') ? 'access denied, run this as administrator' : msg}`);
		}
	}
	notify(lockMessage(gate));
}

log(`Watching ${BLOCKED.join(', ')} every ${POLL_MS / 1000}s via ${GATE_URL}`);
await tick();
setInterval(() => void tick().catch((e) => log(`Check failed: ${e}`)), POLL_MS);
