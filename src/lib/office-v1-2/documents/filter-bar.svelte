<script lang="ts">
	import Button from '$lib/ui/tpl/button.svelte';
	import ContextMenu from '$lib/ui/tpl/contex-menu.svelte';
	import FileIcon from '$lib/ui/icons/file.svelte';
	import type { Filter } from './model';

	let { value, onchange }: { value: Filter; onchange: (value: Filter) => void } = $props();
	const id = $props.id();
	const primary = [{ id: 'all', label: 'All' }, { id: 'pdf', label: 'PDF' }, { id: 'word', label: 'Word' }] as const;
	const items = [{ id: 'odt', label: 'ODT' }, { id: 'text', label: 'Text & Code' }, { id: 'other', label: 'Other formats' }] as const;
	const selected = $derived(items.find((item) => item.id === value));
	let open = $state(false);
	let anchorEl = $state<HTMLButtonElement | null>(null);
</script>

<div class="flex flex-wrap gap-1.5" role="group" aria-label="Document type">
	{#each primary as filter (filter.id)}
		<Button id={`${id}-${filter.id}`} class={`btn-sm ${value === filter.id ? 'btn-primary' : 'btn-outline'}`}
			aria-pressed={value === filter.id} onclick={() => onchange(filter.id)}>
			{#if filter.id !== 'all'}<FileIcon title="" />{/if}
			{filter.label}
		</Button>
	{/each}
	<Button id={`${id}-other`} class={`btn-sm ${selected ? 'btn-primary' : 'btn-outline'}`}
		aria-haspopup="dialog" aria-expanded={open} onclick={(event) => {
			event.currentTarget.focus();
			anchorEl = event.currentTarget;
			open = true;
		}}>
		{selected?.label ?? 'Other'} <span aria-hidden="true">⌄</span>
	</Button>
</div>
<ContextMenu id={`${id}-menu`} bind:open {anchorEl} items={[...items]} title="Other document types"
	closeLabel="Close document types" quickLabel="Quick actions"
	onAction={(action) => { const item = items.find(({ id }) => id === action); if (item) onchange(item.id); }} />
