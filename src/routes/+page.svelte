<script lang="ts">
	import { onMount } from 'svelte';
	import { discardTasks, getBoard, markTask, refresh, type Board } from '#lib/api.ts';

	let data = $state.raw<Board | null>(null);
	let error = $state<string | null>(null);
	let busy = $state(false);
	let refreshing = $state(false);

	/** Do something on the server (if given), then show the board as it is now. */
	async function run(change?: () => Promise<unknown>): Promise<boolean> {
		busy = true;
		try {
			await change?.();
			data = await getBoard();
			error = null;
			return true;
		} catch (e) {
			error = e instanceof Error ? e.message : String(e);
			return false;
		} finally {
			busy = false;
		}
	}
	onMount(() => void run());

	const fmt = (iso: string, allDay = false) =>
		allDay
			? new Date(iso + 'T00:00:00').toLocaleDateString(undefined, { weekday: 'short', month: 'short', day: 'numeric' })
			: new Date(iso).toLocaleString(undefined, { weekday: 'short', month: 'short', day: 'numeric', hour: 'numeric', minute: '2-digit' });

	// Bulk discard: ids ticked on the board. Ignore any that have since left the board.
	let selected = $state<string[]>([]);
	const selectedOpen = $derived(selected.filter((id) => data?.open.some((t) => t.id === id)));
</script>

<svelte:head><title>Bulletin Board</title></svelte:head>

<main>
	<header>
		<h1>Bulletin Board</h1>
		{#if data}<p class="counter" aria-label="Completed assignments">{data.count} done</p>{/if}
		<button
			disabled={busy}
			onclick={async () => {
				refreshing = true;
				await run(refresh);
				refreshing = false;
			}}>{refreshing ? 'Syncing…' : 'Refresh'}</button
		>
	</header>

	<p class="status">
		{#if error}
			<span class="error" role="alert">{error}</span>
		{:else if !data}
			Loading…
		{:else if data.syncError}
			<span class="error">Sync failed: {data.syncError}</span>
		{:else if data.lastSyncedAt}
			Synced {fmt(data.lastSyncedAt)}
		{/if}
	</p>

	{#if data}
		<section>
			<h2>Open ({data.open.length})</h2>
			{#if data.open.length === 0}
				<p class="empty">Nothing on the board.</p>
			{:else}
				<div class="bulk">
					<button
						class="secondary"
						disabled={busy || selectedOpen.length === 0}
						onclick={async () => {
							if (await run(() => discardTasks(selectedOpen))) selected = [];
						}}
					>
						Discard selected{selectedOpen.length ? ` (${selectedOpen.length})` : ''}
					</button>
					{#if selectedOpen.length > 0}
						<button class="secondary" onclick={() => (selected = [])}>Clear selection</button>
					{/if}
				</div>
				<ul>
					{#each data.open as t (t.id)}
						<li>
							<input
								type="checkbox"
								value={t.id}
								bind:group={selected}
								aria-label="Select {t.title}"
							/>
							{#if t.course}<span class="course">{t.course}</span>{/if}
							{#if t.url}<a href={t.url} target="_blank" rel="noreferrer">{t.title}</a>{:else}{t.title}{/if}
							<span class="due">due {fmt(t.dueAt, t.allDay)}</span>
							<button disabled={busy} onclick={() => run(() => markTask(t.id, 'done'))}>Done</button>
							<button class="secondary" title="Not a real task: remove it without counting it" disabled={busy} onclick={() => run(() => markTask(t.id, 'discard'))}>Discard</button>
						</li>
					{/each}
				</ul>
			{/if}
		</section>

		<section>
			<h2>Completed ({data.completed.length})</h2>
			{#if data.completed.length === 0}
				<p class="empty">Nothing stamped yet.</p>
			{:else}
				<ul>
					{#each data.completed as t (t.id)}
						<li class="done">
							{#if t.course}<span class="course">{t.course}</span>{/if}
							{t.title}
							<span class="due">done {fmt(t.completedAt!)}</span>
							<button class="secondary" disabled={busy} onclick={() => run(() => markTask(t.id, 'undo'))}>Undo</button>
						</li>
					{/each}
				</ul>
			{/if}
		</section>

		{#if data.discarded.length > 0}
			<details>
				<summary>Discarded ({data.discarded.length})</summary>
				<ul>
					{#each data.discarded as t (t.id)}
						<li class="done">
							{#if t.course}<span class="course">{t.course}</span>{/if}
							{t.title}
							<span class="due">due {fmt(t.dueAt, t.allDay)}</span>
							<button class="secondary" disabled={busy} onclick={() => run(() => markTask(t.id, 'restore'))}>Restore</button>
						</li>
					{/each}
				</ul>
			</details>
		{/if}
	{/if}
</main>

<style>
	main {
		max-width: 40rem;
		margin: 2rem auto;
		padding: 0 1rem;
		font-family: system-ui, sans-serif;
	}
	header {
		display: flex;
		align-items: center;
		gap: 1rem;
	}
	h1 {
		margin: 0;
		flex: 1;
	}
	.counter {
		margin: 0;
		font-weight: 600;
		font-variant-numeric: tabular-nums;
	}
	.status {
		color: #666;
		font-size: 0.875rem;
	}
	.error {
		color: #b00020;
	}
	ul {
		list-style: none;
		padding: 0;
	}
	li {
		display: flex;
		gap: 0.5rem;
		align-items: baseline;
		padding: 0.5rem 0;
		border-bottom: 1px solid #ddd;
	}
	.course {
		font-size: 0.75rem;
		font-weight: 600;
		color: #555;
		white-space: nowrap;
	}
	.due {
		margin-left: auto;
		font-size: 0.875rem;
		color: #666;
		white-space: nowrap;
	}
	.done {
		color: #888;
	}
	.empty {
		color: #888;
	}
	.secondary {
		font-size: 0.75rem;
	}
	.bulk {
		display: flex;
		gap: 0.5rem;
	}
	summary {
		cursor: pointer;
		font-weight: 600;
		margin: 1rem 0;
	}
</style>
