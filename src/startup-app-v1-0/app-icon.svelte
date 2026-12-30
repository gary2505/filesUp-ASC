<script lang="ts">
	import FileIcon from '$lib/ui/icons/file.svelte';
	import { appIcon } from './service';
	import type { Entry } from './model';

	let { entry, large = false }: { entry: Entry; large?: boolean } = $props();
</script>

{#snippet placeholder()}
	<span class="placeholder-icon" aria-hidden="true"
		><FileIcon title="" size={large ? 30 : 22} /></span
	>
{/snippet}

<span class="app-icon" class:large aria-hidden="true">
	{#if entry.path && entry.fileStatus === 'available'}
		{#await appIcon(entry.path)}
			{@render placeholder()}
		{:then icon}
			{#if icon}<img src={icon} alt="" />{:else}{@render placeholder()}{/if}
		{/await}
	{:else}
		{@render placeholder()}
	{/if}
</span>

<style>
	.app-icon {
		width: 2.75rem;
		height: 2.75rem;
		flex: none;
		display: grid;
		place-items: center;
	}
	.large {
		width: 4.25rem;
		height: 4.25rem;
	}
	img {
		width: 100%;
		height: 100%;
		object-fit: contain;
	}
	.placeholder-icon {
		display: grid;
		place-items: center;
		width: 92%;
		height: 92%;
		border-radius: 0.55rem;
		border: 1px solid var(--startup-border);
		background: var(--startup-tint);
		color: var(--startup-accent);
	}
</style>
