<script lang="ts">
	import Button from '$lib/ui/tpl/button.svelte';
	import Glyph from './glyph.svelte';
	import { filters, type Filter } from './model';

	let { value, onchange }: { value: Filter; onchange: (value: Filter) => void } = $props();
	const id = $props.id();
	const labels: Record<Filter, string> = {
		all: 'All', pdf: 'PDF', word: 'Word', odt: 'ODT', text: 'Text & Code', other: 'Others'
	};
</script>

<div class="flex flex-wrap gap-2.5" role="group" aria-label="Document type">
	{#each filters as filter (filter)}
		<Button id={id + '-' + filter} class={'docs-button docs-filter h-12 min-h-12 min-w-[5rem] px-4 ' + (value === filter ? 'docs-primary' : '')}
			aria-label={labels[filter]} aria-pressed={value === filter} onclick={() => onchange(filter)}>
			{#if filter !== 'all'}<span class="text-2xl"><Glyph name={filter} /></span>{/if}
			{labels[filter]}
		</Button>
	{/each}
</div>
