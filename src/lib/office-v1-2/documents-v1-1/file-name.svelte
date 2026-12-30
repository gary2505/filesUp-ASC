<script lang="ts">
	import { fileLabel } from './grid-labels';

	let { name }: { name: string } = $props();
	const { stem, extension } = $derived(fileLabel(name));
</script>

<span class="flex min-w-0 font-semibold" title={name}>
	<span class="min-w-0 truncate" aria-hidden="true">{stem}</span><span class="shrink-0" aria-hidden="true">{extension}</span>
	<span class="sr-only">{name}</span>
</span>
