<!-- src/lib/compare-v1/placeholder.svelte
     One side of the comparison before its file is chosen: a button that opens the native
     picker and a target for a file dragged from another FilesUP panel.
     SEARCH: "file compare placeholder" -->
<script lang="ts">
	import { _ } from '$lib/features/languages/i18n';
	import { acceptDragOver, getDragPaths, hasDragPaths } from '$lib/folderTree/parts/drag-drop';
	import FileIcon from '$lib/ui/icons/file.svelte';
	import Button from '$lib/ui/tpl/button.svelte';
	import { pickCompareFile } from './service';
	import { useComparison } from './store.svelte';
	import type { Side } from './types';
	import { extensionOf } from './utils';

	const fileCompare = useComparison();

	interface Props {
		side: Side;
	}

	let { side }: Props = $props();

	let dragOver = $state(false);

	async function pick(): Promise<void> {
		// The picker opens at the other file and offers its type: the one that can be compared.
		const other = fileCompare.side(side === 'left' ? 'right' : 'left');
		const picked = await pickCompareFile(
			other?.path ?? null,
			other ? extensionOf(other.path) : null
		);
		if (picked) await fileCompare.setFile(side, picked);
	}

	function onDrop(event: DragEvent): void {
		dragOver = false;
		const paths = getDragPaths(event);
		if (!paths?.length) return;
		// Two files dropped together take the two sides in their order.
		if (paths.length >= 2) void fileCompare.setSides(paths[0], paths[1]);
		else void fileCompare.setFile(side, paths[0]);
	}
</script>

<!-- svelte-ignore a11y_no_static_element_interactions -->
<div
	class="fc-empty"
	class:fc-drop={dragOver}
	ondragover={(event) => {
		if (!hasDragPaths(event)) return;
		acceptDragOver(event);
		dragOver = true;
	}}
	ondragleave={() => (dragOver = false)}
	ondrop={onDrop}
>
	<FileIcon size={40} title="" class="text-base-content/25" />
	<div class="flex flex-wrap items-center justify-center gap-2">
		<!-- Search label: Select a file -->
		<Button id="fc-pick-{side}" class="btn-primary" onclick={() => void pick()}>
			{$_('diff.file.select')}
		</Button>
		{#if fileCompare.canUndoClose(side)}
			<span>{$_('diff.file.or')}</span>
			<Button id="fc-undo-close-{side}" class="btn-outline" onclick={() => fileCompare.undoClose(side)}>
				{$_('common.undo')}
			</Button>
		{/if}
	</div>
	<span class="fc-empty-hint">{$_('diff.file.dropHint')}</span>
</div>

<style>
	.fc-empty {
		display: flex;
		flex-direction: column;
		align-items: center;
		justify-content: center;
		gap: 0.75rem;
		flex: 1 1 auto;
		min-height: 0;
		color: oklch(var(--bc) / 0.8);
	}
	.fc-empty.fc-drop {
		outline: 2px dashed oklch(var(--p) / 0.7);
		outline-offset: -8px;
		background: oklch(var(--p) / 0.06);
	}
	/* A grey hint keeps its own size. */
	.fc-empty-hint {
		font-size: 12px;
		color: oklch(var(--bc) / 0.5);
	}
</style>
