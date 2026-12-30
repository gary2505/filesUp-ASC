<script lang="ts">
	import { onMount } from 'svelte';
	import { tFallback as uiText } from '$lib/features/languages/i18n';
	import type { FileRef } from '$lib/shared/core-types';
	import { isAbsolutePath, pathEq } from '$lib/shared/path-id';
	import ArrowBtn from '$lib/ui/tpl/arrow-btn.svelte';
	import { panelVisibilityActions } from '$lib/stores/panelVisibility.store';
	import { fileUrl } from '../../url';
	import { p2PreviewImages, p3Actions } from '../../stores/p3.store';
	import ImageTrashButton from '../../image-trash-button.svelte';
	import ImagePreviewError from '../../image-preview-error.svelte';
	import ImageTrashHistoryButtons from '../../image-trash-history-buttons.svelte';
	import { imageTrashBusy, imageTrashHistory, redoImageTrash, trashImage, undoImageTrash } from '../../image-trash';

	type ImageTrashAction = 'delete' | 'undo' | 'redo';

	const id = $props.id();
	let {
		file,
		onclose,
		onchange,
	}: {
		file: FileRef;
		onclose?: () => void;
		onchange?: (file: FileRef) => void;
	} = $props();
	let root = $state<HTMLDivElement>();
	let imageStatus = $state<{ src: string; loaded: boolean }>();
	let navigating = $state(false);
	let handlingTrash = $state(false);
	const canDelete = $derived(!!onclose && !!onchange && isAbsolutePath(file.path));
	let imageSrc = $derived(fileUrl(file.path));
	let imageLoaded = $derived(imageStatus?.src === imageSrc && imageStatus.loaded);
	let imageError = $derived(imageStatus?.src === imageSrc && !imageStatus.loaded);
	const imageNeighbors = $derived(onchange
		? p3Actions.getPreviewNeighbors(file.path, $p2PreviewImages).catch((error) => {
			console.error('[QuickImage] Failed to list images', error);
			return null;
		})
		: null);
	onMount(() => {
		if (onchange) root?.focus({ preventScroll: true });
	});

	async function navigate(direction: 1 | -1) {
		if (!onchange || navigating || handlingTrash) return;
		const currentPath = file.path;
		navigating = true;
		try {
			const neighbors = await imageNeighbors;
			const next = direction === -1 ? neighbors?.previous : neighbors?.next;
			if (next && file.path === currentPath && root?.isConnected) onchange(next);
		} finally {
			navigating = false;
		}
	}

	async function runImageTrashAction(action: ImageTrashAction) {
		if (!canDelete || !onclose || !onchange || handlingTrash || navigating || $imageTrashBusy) return;
		if (action === 'undo' && !$imageTrashHistory.canUndo) return;
		if (action === 'redo' && !$imageTrashHistory.canRedo) return;
		const currentPath = file.path;
		const neighbors = imageNeighbors;
		root?.focus({ preventScroll: true });
		handlingTrash = true;
		try {
			if (action === 'undo') {
				await undoImageTrash();
				return;
			}
			const deletedPath = action === 'redo'
				? await redoImageTrash()
				: (await trashImage(currentPath)) ? currentPath : undefined;
			if (!deletedPath || !pathEq(deletedPath, currentPath) || file.path !== currentPath || !root?.isConnected) return;
			const next = await p3Actions.findImageAfterDelete(currentPath, await neighbors);
			if (file.path !== currentPath || !root?.isConnected) return;
			if (next) {
				onchange(next);
				root.focus({ preventScroll: true });
			} else {
				onclose();
				panelVisibilityActions.focusP2Files();
			}
		} catch (error) {
			console.error('[QuickImage] Failed to list remaining images', error);
		} finally {
			handlingTrash = false;
		}
	}

	function handleKeydown(event: KeyboardEvent) {
		if (!onchange || event.defaultPrevented || event.altKey) return;
		const target = event.target;
		if (!(target instanceof Element) || !root?.closest('[data-quick-view]')?.contains(target)) return;
		const modifier = event.ctrlKey || event.metaKey;
		const key = event.key.toLowerCase();
		let action: ImageTrashAction | undefined;
		if (modifier && key === 'z') action = event.shiftKey ? 'redo' : 'undo';
		else if (modifier && !event.shiftKey && key === 'y') action = 'redo';
		else if (!modifier && !event.shiftKey && key === 'delete') action = 'delete';
		if (action) {
			event.preventDefault();
			event.stopImmediatePropagation();
			if (!event.repeat) void runImageTrashAction(action);
			return;
		}
		if (modifier || event.shiftKey) return;
		if (event.key !== 'ArrowLeft' && event.key !== 'ArrowRight') return;
		event.preventDefault();
		event.stopPropagation();
		void navigate(event.key === 'ArrowLeft' ? -1 : 1);
	}
</script>

<svelte:window onkeydowncapture={handleKeydown} />

<div bind:this={root} tabindex="-1" class="relative flex items-center justify-center h-full p-4 outline-none">
	{#if canDelete}
		<div class="absolute right-3 top-3 z-10 flex gap-1">
			<ImageTrashHistoryButtons {id} disabled={handlingTrash || navigating}
				onundo={() => void runImageTrashAction('undo')} onredo={() => void runImageTrashAction('redo')} />
			<ImageTrashButton id={`${id}-trash-image`} disabled={handlingTrash || navigating || $imageTrashBusy}
				onclick={() => void runImageTrashAction('delete')} />
		</div>
	{/if}
	{#if onchange}
		{#await imageNeighbors then neighbors}
			{#if neighbors?.previous}
				<ArrowBtn id={`${id}-previous`} class="absolute left-3 z-10" direction="left"
					label={$uiText('system.previous', 'Previous')} disabled={navigating || handlingTrash}
					onclick={() => void navigate(-1)} />
			{/if}
			{#if neighbors?.next}
				<ArrowBtn id={`${id}-next`} class="absolute right-3 z-10" direction="right"
					label={$uiText('system.next', 'Next')} disabled={navigating || handlingTrash}
					onclick={() => void navigate(1)} />
			{/if}
		{/await}
	{/if}
	{#if imageError}
		<div class="text-center">
			<div class="text-6xl mb-4">🖼️</div>
			<ImagePreviewError />
			<p class="text-sm text-base-content/70 mt-2">
				{$uiText("ui.copy.file_2" /* File: {value1} */, "File: {value1}", { value1: (file.name) })}
			</p>
			{#if onclose}
				<button class="btn btn-primary mt-4" onclick={onclose}> {$uiText("gs.close" /* Close */, "Close")} </button>
			{/if}
		</div>
	{:else}
		<div class="relative max-w-full max-h-full">
			{#if !imageLoaded}
				<div class="flex items-center justify-center min-h-96">
					<span class="loading loading-spinner loading-lg"></span>
				</div>
			{/if}

			{#key imageSrc}
				<img
					src={imageSrc}
					alt={file.name}
					class="max-w-full max-h-[60vh] object-contain rounded"
					class:hidden={!imageLoaded}
					onload={() => (imageStatus = { src: imageSrc, loaded: true })}
					onerror={() => (imageStatus = { src: imageSrc, loaded: false })}
				/>
			{/key}
		</div>
	{/if}
</div>
