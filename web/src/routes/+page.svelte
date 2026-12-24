<script lang="ts">
	import { invalidate } from '$app/navigation';
	import ClientTable from '#lib/components/ClientTable.svelte';
	import FilterBar from '#lib/components/FilterBar.svelte';
	import { countFamilies, isInFamily, matches } from '#lib/filter.ts';
	import type { Family } from '#lib/types/filter.ts';

	import type { PageProps } from './$types';

	const REFRESH_MS = 10_000;
	const MAX_ROWS = 200;

	let { data }: PageProps = $props();

	let query = $state('');
	let family = $state<Family>('all');

	const searched = $derived(
		data.clients.filter((client) =>
			matches(query, [
				client.machine,
				client.id,
				client.product,
				client.status,
				client.address,
				client.epid
			])
		)
	);
	const counts = $derived(countFamilies(searched.map((client) => client.application)));
	const found = $derived(searched.filter((client) => isInFamily(family, client.application)));

	$effect(() => {
		const timer = setInterval(() => invalidate('app:clients'), REFRESH_MS);

		return () => clearInterval(timer);
	});
</script>

<svelte:head>
	<title>Clients - rust-kms</title>
</svelte:head>

<h1>Clients</h1>

{#if data.clients.length === 0}
	<p>
		No machine has asked for activation yet. Point a KMS client at this server and it will
		appear here within ten seconds.
	</p>
{:else}
	<p class="secondary">
		Machines report their status before the server answers. One that was just activated shows
		"Activated" from its next request on.
	</p>

	<FilterBar bind:query bind:family {counts} label="Search clients" />

	{#if found.length === 0}
		<p>No client matches this search.</p>
	{:else}
		<ClientTable clients={found.slice(0, MAX_ROWS)} />
	{/if}

	{#if found.length > MAX_ROWS}
		<p class="secondary">
			Showing the {MAX_ROWS} most recent of {found.length} clients. Search to narrow the list.
		</p>
	{/if}
{/if}
