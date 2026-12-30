<script lang="ts">
	import Button from '$lib/ui/tpl/button.svelte';
	import Refresh from '$lib/ui/icons/refresh.svelte';
	import { _ } from 'svelte-i18n';
	import { converter } from './store.svelte';

	let { path = null, label = '' }: { path?: string | null; label?: string } = $props();
	const id = $props.id();
	// "Convert" when attached to a file, "Converter" when opening the dedicated panel.
	const text = $derived(label || $_(path ? 'converter.entry' : 'converter.entryPanel'));
</script>

{#if !path || converter.targets(path).length}
	<Button
		{id}
		class="btn-xs gap-1.5 px-2 whitespace-nowrap"
		aria-haspopup={path ? 'dialog' : undefined}
		aria-expanded={path ? converter.menu?.anchorEl?.id === id : undefined}
		aria-pressed={path ? undefined : converter.view === 'panel'}
		onclick={(event) => {
			if (path) {
				event.currentTarget.focus();
				converter.showMenu({ paths: [path], anchorEl: event.currentTarget, point: null, optionsInPreview: true });
			} else {
				converter.open();
			}
		}}
	>
		<span class="inline-flex h-3.5 w-3.5 shrink-0 text-primary" aria-hidden="true"><Refresh /></span>
		{text}{#if path}<span aria-hidden="true">▾</span>{/if}
	</Button>
{/if}
