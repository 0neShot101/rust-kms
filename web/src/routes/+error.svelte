<script lang="ts">
	import { resolve } from '$app/paths';
	import { page } from '$app/state';
</script>

<svelte:head>
	<title>Error {page.status} - rust-kms</title>
</svelte:head>

{#if page.status === 404}
	<h1>This page does not exist</h1>
	<a href={resolve('/')}>Go to the list of clients</a>
{:else}
	<h1>The server could not answer</h1>
	<p>{page.error?.message}</p>
{/if}

<style>
	a {
		justify-self: start;
		padding: 12px 0;
	}
</style>
