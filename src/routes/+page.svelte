<script lang="ts">
	import { enhance } from '$app/forms';
	import type { PageProps } from './$types';

	let { data }: PageProps = $props();
	let refreshing = $state(false);

	const fmt = (iso: string, allDay = false) =>
		allDay
			? new Date(iso + 'T00:00:00').toLocaleDateString(undefined, { weekday: 'short', month: 'short', day: 'numeric' })
			: new Date(iso).toLocaleString(undefined, { weekday: 'short', month: 'short', day: 'numeric', hour: 'numeric', minute: '2-digit' });

	// Bulk discard: ids ticked on the board. Ignore any that have since left the board.
	let selected = $state<string[]>([]);
	const selectedOpen = $derived(selected.filter((id) => data.open.some((t) => t.id === id)));
</script>

<svelte:head><title>Bulletin Board</title></svelte:head>

<main>
	<header>
		<h1>Bulletin Board</h1>
		<p class="counter" aria-label="Completed assignments">{data.count} done</p>
		<form
			method="POST"
			action="?/refresh"
			use:enhance={() => {
				refreshing = true;
				return async ({ update }) => {
					await update();
					refreshing = false;
				};
			}}
		>
			<button disabled={refreshing}>{refreshing ? 'Syncing…' : 'Refresh'}</button>
		</form>
	</header>

	<p class="status">
		{#if data.syncError}
			<span class="error">Sync failed: {data.syncError}</span>
		{:else if data.lastSyncedAt}
			Synced {fmt(data.lastSyncedAt)}
		{/if}
	</p>

	<section>
		<h2>Open ({data.open.length})</h2>
		{#if data.open.length === 0}
			<p class="empty">Nothing on the board.</p>
		{:else}
			<!-- The checkboxes below join this form through their form="bulk" attribute,
			     since forms can't nest inside each row's own Done/Discard forms. -->
			<form
				id="bulk"
				class="bulk"
				method="POST"
				action="?/discardMany"
				use:enhance={() =>
					async ({ update }) => {
						await update();
						selected = [];
					}}
			>
				<button class="secondary" disabled={selectedOpen.length === 0}>
					Discard selected{selectedOpen.length ? ` (${selectedOpen.length})` : ''}
				</button>
				{#if selectedOpen.length > 0}
					<button type="button" class="secondary" onclick={() => (selected = [])}>Clear selection</button>
				{/if}
			</form>
			<ul>
				{#each data.open as t (t.id)}
					<li>
						<input
							type="checkbox"
							name="id"
							value={t.id}
							form="bulk"
							bind:group={selected}
							aria-label="Select {t.title}"
						/>
						{#if t.course}<span class="course">{t.course}</span>{/if}
						{#if t.url}<a href={t.url} target="_blank" rel="noreferrer">{t.title}</a>{:else}{t.title}{/if}
						<span class="due">due {fmt(t.dueAt, t.allDay)}</span>
						<form method="POST" action="?/done" use:enhance>
							<input type="hidden" name="id" value={t.id} />
							<button>Done</button>
						</form>
						<form method="POST" action="?/discard" use:enhance>
							<input type="hidden" name="id" value={t.id} />
							<button class="secondary" title="Not a real task: remove it without counting it">Discard</button>
						</form>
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
						<form method="POST" action="?/undo" use:enhance>
							<input type="hidden" name="id" value={t.id} />
							<button class="secondary">Undo</button>
						</form>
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
						<form method="POST" action="?/restore" use:enhance>
							<input type="hidden" name="id" value={t.id} />
							<button class="secondary">Restore</button>
						</form>
					</li>
				{/each}
			</ul>
		</details>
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
	form {
		margin: 0;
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
