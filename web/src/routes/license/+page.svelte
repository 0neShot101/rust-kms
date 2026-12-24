<script lang="ts">
	import license from '../../../../LICENSE?raw';
</script>

<svelte:head>
	<title>License - rust-kms</title>
</svelte:head>

<h1>License</h1>
<pre>{license}</pre>

<style>
	pre {
		max-width: 80ch;
		margin: 0;
		font-family: var(--mono);
		font-size: 12px;
		white-space: pre-wrap;
	}
</style>
