<script lang="ts">
	import FilterBar from '#lib/components/FilterBar.svelte';
	import ProductTable from '#lib/components/ProductTable.svelte';
	import { countFamilies, isInFamily, matches } from '#lib/filter.ts';
	import type { Family } from '#lib/types/filter.ts';

	import type { PageProps } from './$types';

	let { data }: PageProps = $props();

	let query = $state('');
	let family = $state<Family>('all');

	const searched = $derived(
		data.products.filter((product) =>
			matches(query, [product.name, product.group, product.key])
		)
	);
	const counts = $derived(countFamilies(searched.map((product) => product.group)));
	const found = $derived(searched.filter((product) => isInFamily(family, product.group)));
</script>

<svelte:head>
	<title>Products - rust-kms</title>
</svelte:head>

<h1>Products</h1>

<div class="list">
	<FilterBar bind:query bind:family {counts} label="Search products or keys" />

	{#if found.length === 0}
		<p>No product matches this search.</p>
	{:else}
		<ProductTable products={found} />
	{/if}
</div>

<style>
	.list {
		display: grid;
		gap: 16px;
		max-width: 760px;
	}
</style>
