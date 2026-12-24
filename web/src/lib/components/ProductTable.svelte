<script lang="ts">
	import type { Product } from '#lib/types/api.ts';
	import type { ProductTableProps } from '#lib/types/tables.ts';

	let { products }: ProductTableProps = $props();

	const groups = $derived.by(() => {
		const found = new Map<string, Product[]>();

		for (const product of products) {
			found.set(product.group, [...(found.get(product.group) ?? []), product]);
		}

		return [...found];
	});
</script>

<table>
	<thead>
		<tr>
			<th scope="col">Product</th>
			<th scope="col" class="version">KMS</th>
			<th scope="col" class="setup">Client setup key</th>
		</tr>
	</thead>

	{#each groups as [group, members] (group)}
		<tbody>
			<tr class="group">
				<th scope="rowgroup" colspan="3">{group}</th>
			</tr>

			{#each members as product (product.name)}
				<tr>
					<td>{product.name}</td>

					<td>v{product.protocol}</td>

					<td class="setup">
						{#if product.key === ''}
							<span class="secondary">No published key</span>
						{:else}
							<code>{product.key}</code>
						{/if}
					</td>
				</tr>
			{/each}
		</tbody>
	{/each}
</table>

<style>
	table {
		table-layout: fixed;
	}

	.version {
		width: 96px;
	}

	.setup {
		width: 260px;
	}

	.group:hover {
		background: none;
	}

	.group th {
		padding-top: 28px;
		color: var(--text);
		font-size: 14px;
		white-space: normal;
	}

	code {
		user-select: all;
		white-space: nowrap;
	}

	@media (max-width: 700px) {
		thead {
			display: none;
		}

		table,
		tbody,
		.group,
		.group th {
			display: block;
		}

		tr {
			display: grid;
			grid-template-columns: 1fr auto;
			gap: 0 16px;
			padding: 10px 0;
			border-bottom: 1px solid var(--line);
		}

		.group {
			padding: 0;
		}

		td {
			padding: 0;
			border: 0;
		}

		.group th {
			padding: 24px 0 8px;
			border: 0;
		}

		.setup {
			grid-column: 1 / -1;
			width: auto;
			padding-top: 4px;
		}
	}
</style>
