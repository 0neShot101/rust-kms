<script lang="ts">
	import type { Family, FilterBarProps } from '#lib/types/filter.ts';

	let { query = $bindable(), family = $bindable(), counts, label }: FilterBarProps = $props();

	const id = $props.id();

	const families: { value: Family; name: string }[] = [
		{ value: 'all', name: 'All' },
		{ value: 'windows', name: 'Windows' },
		{ value: 'office', name: 'Office' }
	];
</script>

<div class="bar">
	<div class="families" role="group" aria-label="Product family">
		{#each families as { value, name } (value)}
			<button
				type="button"
				aria-pressed={family === value}
				onclick={() => (family = value)}
			>
				{name}
				<span class="count">{counts[value]}</span>
			</button>
		{/each}
	</div>

	<label class="visually-hidden" for={id}>{label}</label>
	<input {id} type="search" placeholder={label} autocomplete="off" bind:value={query} />
</div>

<style>
	.bar {
		display: flex;
		flex-wrap: wrap;
		gap: 12px 24px;
		align-items: center;
		justify-content: space-between;
	}

	.families {
		display: flex;
		gap: 20px;
	}

	button {
		padding: 6px 0;
		border: 0;
		border-bottom: 2px solid transparent;
		background: none;
		color: var(--muted);
		font: inherit;
		text-align: left;
		cursor: pointer;
	}

	button:hover {
		color: var(--text);
	}

	button[aria-pressed='true'] {
		border-color: var(--accent);
		color: var(--text);
		font-weight: 600;
	}

	.count {
		display: inline-block;
		min-width: 3ch;
		margin-left: 4px;
		color: var(--muted);
		font-weight: 400;
	}

	input {
		width: min(100%, 320px);
		padding: 7px 10px;
		border: 1px solid var(--field);
		border-radius: 4px;
		background: var(--page);
		color: var(--text);
		font: inherit;
	}

	input::placeholder {
		color: var(--muted);
		opacity: 1;
	}

	@media (pointer: coarse) {
		button,
		input {
			min-width: 44px;
			min-height: 44px;
		}

		input {
			width: 100%;
		}
	}
</style>
