<script lang="ts">
	import type { ClientTableProps } from '#lib/types/tables.ts';

	let { clients }: ClientTableProps = $props();

	const TROUBLE = [
		'Unlicensed',
		'Notifications Mode',
		'Non-Genuine Grace Period',
		'Out-of-Tolerance Grace Period'
	];
</script>

<table>
	<thead>
		<tr>
			<th scope="col">Machine</th>
			<th scope="col">Product</th>
			<th scope="col">Reported status</th>
			<th scope="col">Last seen</th>
			<th scope="col" class="number">Requests</th>
			<th scope="col">Server ePID</th>
		</tr>
	</thead>

	<tbody>
		{#each clients as client (`${client.id} ${client.application}`)}
			<tr>
				<td class="machine">
					<strong>
						<bdi>{client.machine}</bdi>
					</strong>
					<code class="secondary">{client.id}</code>
				</td>

				<td data-label="Product" class="product">{client.product}</td>

				<td
					class={{
						status: true,
						activated: client.status === 'Activated',
						trouble: TROUBLE.includes(client.status)
					}}
				>
					{client.status}
				</td>

				<td data-label="Last seen">
					<div>
						{#if client.lastSeen === ''}
							Unknown
						{:else}
							<time datetime={client.lastSeen}>
								{new Date(client.lastSeen).toLocaleString()}
							</time>
						{/if}
						<code class="address secondary">{client.address}</code>
					</div>
				</td>

				<td data-label="Requests" class="number">{client.requests}</td>

				<td data-label="Server ePID" class="host">
					<code class="epid secondary">{client.epid}</code>
				</td>
			</tr>
		{/each}
	</tbody>
</table>

<style>
	strong {
		display: block;
		overflow-wrap: anywhere;
	}

	.machine code,
	.address {
		display: block;
	}

	.machine code {
		white-space: nowrap;
	}

	.activated,
	.trouble {
		color: var(--good);
		font-weight: 600;
	}

	.trouble {
		color: var(--warning);
	}

	@media (min-width: 1281px) {
		.machine {
			width: 290px;
		}

		.product {
			min-width: 236px;
		}

		.status,
		.epid,
		time {
			white-space: nowrap;
		}
	}

	@media (max-width: 1280px) {
		thead {
			display: none;
		}

		tr {
			display: grid;
			grid-template-columns: minmax(0, 1fr) auto;
			gap: 0 16px;
			padding: 12px 0;
			border-bottom: 1px solid var(--line);
		}

		td {
			display: grid;
			grid-column: 1 / -1;
			grid-template-columns: 96px 1fr;
			padding: 2px 0;
			border: 0;
			text-align: left;
		}

		td::before {
			color: var(--muted);
			content: attr(data-label);
			font-weight: 400;
		}

		.host,
		.machine,
		.status {
			display: block;
		}

		.host::before {
			display: block;
		}

		.machine,
		.status {
			grid-row: 1;
			padding-bottom: 6px;
		}

		.machine {
			grid-column: 1;
		}

		.status {
			grid-column: 2;
		}

		.machine::before,
		.status::before {
			content: none;
		}
	}
</style>
