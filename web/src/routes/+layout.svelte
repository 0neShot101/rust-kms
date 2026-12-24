<script lang="ts">
	import '../app.css';

	import { resolve } from '$app/paths';
	import { page } from '$app/state';

	import type { LayoutProps } from './$types';

	let { children }: LayoutProps = $props();

	const links = [
		{ path: resolve('/'), name: 'Clients' },
		{ path: resolve('/products'), name: 'Products' },
		{ path: resolve('/license'), name: 'License' }
	];
</script>

<header>
	<strong class="brand">rust-kms</strong>

	<nav aria-label="Main">
		{#each links as { path, name } (path)}
			<a href={path} aria-current={page.url.pathname === path ? 'page' : undefined}>
				{name}
			</a>
		{/each}
	</nav>
</header>

<main>
	{@render children()}
</main>

<style>
	header {
		display: flex;
		gap: 32px;
		align-items: center;
		padding: 0 24px;
		border-bottom: 1px solid var(--line);
	}

	.brand {
		font-size: 14px;
	}

	nav {
		display: flex;
		gap: 20px;
	}

	a {
		min-width: 44px;
		padding: 12px 0;
		color: var(--muted);
		text-decoration: none;
	}

	a:hover,
	a[aria-current='page'] {
		color: var(--text);
	}

	a[aria-current='page'] {
		font-weight: 600;
	}

	main {
		display: grid;
		gap: 16px;
		max-width: 1600px;
		padding: 24px;
	}

	@media (max-width: 480px) {
		header {
			gap: 20px;
			padding: 0 16px;
		}

		main {
			padding: 16px;
		}
	}
</style>
