<script lang="ts">
	import { acceptPreviewDrag, getDragPaths } from '$lib/folderTree/parts/drag-drop';
	import ArrowDown from '$lib/ui/icons/arrow-down.svelte';

	let { label, onfiles }: { label: string; onfiles: (paths: string[]) => void } = $props();
	let over = $state(false);

	function leave(event: DragEvent) {
		if (!(event.relatedTarget instanceof Node) || !(event.currentTarget instanceof Node) ||
			!event.currentTarget.contains(event.relatedTarget)) over = false;
	}
</script>

<svelte:window ondragend={() => over = false} />

<section aria-label={label} class="flex min-h-16 flex-col items-center justify-center gap-1 rounded-box border border-dashed px-4 py-3 text-sm {over ? 'border-primary bg-primary/10' : 'border-base-content/35'}"
	ondragover={(event) => { if (acceptPreviewDrag(event)) over = true; }} ondragleave={leave}
	ondrop={(event) => {
		over = false;
		const paths = getDragPaths(event);
		if (!paths?.length) return;
		event.preventDefault();
		onfiles(paths);
	}}>
	<ArrowDown title="" class="text-primary" />
	<span>{label}</span>
</section>
