<!-- src/lib/compare-v1/main.svelte
     Root of the file comparison: the toolbar, the left file (in place of P2), the strip with
     the arrows (in place of P23) and the right file (in place of P3). Tab1Layout shows it in
     place of those panels and hides them meanwhile; it does not touch their state.
     SEARCH: "file compare workspace" -->
<script lang="ts">
	import { untrack } from 'svelte';
	import { _, tFallback as uiText } from '$lib/features/languages/i18n';
	import { activePanel, currentPanelFocus } from '$lib/features/tabs/active-panel-store';
	import DocViewControls from '$lib/P3/Preview/doc-view-controls.svelte';
	import DocZoomDock from '$lib/P3/Preview/doc-zoom-dock.svelte';
	import Actions from './actions.svelte';
	import Panel from './panel.svelte';
	import Placeholder from './placeholder.svelte';
	import Toolbar from './toolbar.svelte';
	import VisualCompare from './visual-compare.svelte';
	import { COPY_FADE_MS, provideComparison, type FileCompareStore } from './store.svelte';
	import type { SideLayout } from './utils';
	import { buildLayout, splitLines } from './utils';
	import type { Side } from './types';
	let { session: fileCompare, onback }: { session: FileCompareStore; onback: () => void } = $props();
	provideComparison(untrack(() => fileCompare));

	/** Both panes show the same rows, so each one tells the other where it scrolled to. */
	type ComparePane = {
		setScrollTop(top: number): void;
		setScrollLeft(left: number): void;
		selectBlock(index: number): boolean;
		textFit(axis: 'width' | 'height'): number | undefined;
	};
	let leftPane = $state<ComparePane | null>(null);
	let rightPane = $state<ComparePane | null>(null);
	let root = $state<HTMLDivElement | null>(null);
	let toolbarEl = $state<HTMLDivElement | null>(null);
	let statusbarEl = $state<HTMLDivElement | null>(null);
	function fit(axis: 'width' | 'height') {
		if (fileCompare.mode === 'preview') {
			fileCompare.previewZoom = axis === 'width' ? 0 : fileCompare.fitScale('height');
			return;
		}
		const scales = [leftPane?.textFit(axis), rightPane?.textFit(axis)]
			.filter((value): value is number => value !== undefined && Number.isFinite(value));
		if (scales.length) fileCompare.setZoom(Math.min(...scales));
	}
	const identical = $derived(fileCompare.status === 'ready' && !fileCompare.documentText && (
		fileCompare.identical || (fileCompare.options.ignoreLineEndings &&
			fileCompare.left?.content === fileCompare.right?.content)
	));

	const EMPTY_LAYOUT: SideLayout = {
		lines: [],
		origin: [],
		kinds: [],
		hunkOf: [],
		rowOf: [],
		hunkRow: [],
		collapsed: []
	};

	let pending = $derived(fileCompare.status === 'comparing' && fileCompare.displayHunks === fileCompare.hunks);
	let expanded = $derived(new Set(fileCompare.expanded));
	// Rows of equal length on both sides: this is what lets the two files scroll together.
	let leftLayout = $derived(
		fileCompare.mode === 'text' && fileCompare.left?.loaded
			? buildLayout(
					pending ? [] : fileCompare.displayHunks,
					splitLines(fileCompare.left.content),
					'left',
					!pending && fileCompare.changesOnly,
					expanded,
					fileCompare.copyVisibleRanges
				)
			: EMPTY_LAYOUT
	);
	let rightLayout = $derived(
		fileCompare.mode === 'text' && fileCompare.right?.loaded
			? buildLayout(
					pending ? [] : fileCompare.displayHunks,
					splitLines(fileCompare.right.content),
					'right',
					!pending && fileCompare.changesOnly,
					expanded,
					fileCompare.copyVisibleRanges
				)
			: EMPTY_LAYOUT
	);

	function onKeydown(event: KeyboardEvent): void {
		if (!root?.getClientRects().length || fileCompare.mode === 'visual' || fileCompare.closePrompt ||
			event.defaultPrevented || event.altKey || event.isComposing) return;
		const target = event.target;
		const inCompare = target instanceof Node && root.contains(target);
		const key = event.key.toLowerCase();
		if (inCompare && (event.ctrlKey || event.metaKey) && ['+', '=', '-', '0'].includes(key)) {
			event.preventDefault();
			const step = key === '-' ? -0.1 : 0.1;
			fileCompare.setZoom(key === '0' ? 1 : Math.round((fileCompare.zoom + step) * 10) / 10);
			return;
		}
		if (event.ctrlKey && !event.metaKey && key === 's' && (inCompare || target === document.body)) {
			if (fileCompare.readOnlyDocument || !fileCompare.side(fileCompare.focusedSide)?.loaded) return;
			event.preventDefault();
			if (!event.repeat) void fileCompare.save(fileCompare.focusedSide, event.shiftKey);
			return;
		}
		if (event.ctrlKey && !event.metaKey && !event.shiftKey && (key === 'z' || key === 'y')) {
			// A history button can lose focus when undoing or redoing disables it.
			const inStatus = target instanceof Element && target.closest('[data-compare-history]');
			if (!inCompare && !inStatus && target !== document.body) return;
			if (target instanceof HTMLElement && (target.closest('input, textarea') ||
				(target.isContentEditable && !target.closest('[data-compare-editor]')))) return;
			const redo = key === 'y';
			event.preventDefault();
			if (redo) fileCompare.redoCopy();
			else fileCompare.undoCopy();
			return;
		}
		// F7 / Shift+F7 moves between differences.
		if (!inCompare || event.ctrlKey || event.metaKey || event.key !== 'F7') return;
		event.preventDefault();
		if (event.shiftKey) fileCompare.prev();
		else fileCompare.next();
	}

	function focusSide(side: Side): void {
		fileCompare.activeSide = side;
		activePanel.setFocus(side === 'left' ? 'P2' : 'P3');
	}

</script>

{#snippet zoomControls(host: 'toolbar' | 'statusbar-center' | 'statusbar-right')}
	<DocZoomDock {host} {toolbarEl} {statusbarEl} dock={fileCompare.zoomDock}>
		<DocViewControls
			viewMode="normal"
			showPages={false}
			zoom={fileCompare.zoom}
			onZoom={(value) => fileCompare.setZoom(value)}
			onFitWidth={() => fit('width')}
			onFitHeight={() => fit('height')}
		/>
	</DocZoomDock>
{/snippet}

<svelte:window
	onkeydown={onKeydown}
	onkeydowncapture={() => fileCompare.cancelCopyNavigation()}
	onpointerdowncapture={() => fileCompare.cancelCopyNavigation()}
	onwheelcapture={() => fileCompare.cancelCopyNavigation()}
/>

<div class="fc-root text-sm [&_.btn]:[font-size:inherit]" style:--fc-copy-fade={`${COPY_FADE_MS}ms`} bind:this={root}>
	<div bind:this={toolbarEl}>
		<Toolbar {onback}>
			{#if fileCompare.mode !== 'visual'}{@render zoomControls('toolbar')}{/if}
		</Toolbar>
	</div>
	{#if fileCompare.mixedDocuments && fileCompare.mode !== 'visual'}
		<p class="border-b border-base-300 px-3 py-1 text-xs text-base-content/75">
			{$uiText('diff.mixed.preview', 'Both documents are compared as ODT. Each side saves in its original format. Conversion may change formatting.')}
		</p>
	{/if}
	{#if fileCompare.pdfComparison && fileCompare.mode !== 'visual'}
		<p class="border-b border-base-300 px-3 py-1 text-xs text-base-content/75">
			{$uiText('diff.pdf.preview', 'PDF text is converted to ODT for editing. Saving rebuilds the PDF and may change layout or omit images, forms and annotations.')}
		</p>
	{/if}
	{#if identical}
		<div class="border-b border-success/35 bg-success/15 px-3 py-2 font-medium text-success" role="status">
			{fileCompare.dirtySides.length
				? $uiText('diff.save.identical_dirty', 'Files are identical. You have unsaved changes.')
				: $uiText('diff.save.identical_saved', 'Files are identical. All changes saved.')}
		</div>
	{/if}
	{#if fileCompare.recoveryStatus === 'failed'}
		<div class="border-b border-warning/35 bg-warning/15 px-3 py-2 text-warning" role="status">
			{$uiText('diff.recovery.failed', 'Could not update the local Compare recovery draft.')}
		</div>
	{/if}
	{#if fileCompare.mode === 'visual' && fileCompare.left && fileCompare.right}
		<VisualCompare left={fileCompare.left.path} right={fileCompare.right.path} />
	{:else}
	<div class="fc-body">
		<!-- svelte-ignore a11y_no_noninteractive_element_interactions -->
		<div
			class="fc-side"
			class:panel-active={$currentPanelFocus === 'P2'}
			role="region"
			aria-label={$_('diff.file.left')}
			onmousedown={() => focusSide('left')}
			onfocusin={() => focusSide('left')}
		>
			{#if fileCompare.left}
				{#key fileCompare.left}
					<Panel
						side="left"
						file={fileCompare.left}
						layout={leftLayout}
						hunks={pending ? [] : fileCompare.displayHunks}
						current={fileCompare.copyHolding ? -1 : fileCompare.current}
						onscrolltop={(top) => rightPane?.setScrollTop(top)}
						onscrollleft={(left) => rightPane?.setScrollLeft(left)}
						onselectgap={(index) => rightPane?.selectBlock(index)}
						bind:this={leftPane}
					/>
				{/key}
			{:else}
				<Placeholder side="left" />
			{/if}
		</div>

		<Actions {leftLayout} {rightLayout} />

		<!-- svelte-ignore a11y_no_noninteractive_element_interactions -->
		<div
			class="fc-side"
			class:panel-active={$currentPanelFocus === 'P3'}
			role="region"
			aria-label={$_('diff.file.right')}
			onmousedown={() => focusSide('right')}
			onfocusin={() => focusSide('right')}
		>
			{#if fileCompare.right}
				{#key fileCompare.right}
					<Panel
						side="right"
						file={fileCompare.right}
						layout={rightLayout}
						hunks={pending ? [] : fileCompare.displayHunks}
						current={fileCompare.copyHolding ? -1 : fileCompare.current}
						onscrolltop={(top) => leftPane?.setScrollTop(top)}
						onscrollleft={(left) => leftPane?.setScrollLeft(left)}
						onselectgap={(index) => leftPane?.selectBlock(index)}
						bind:this={rightPane}
					/>
				{/key}
			{:else}
				<Placeholder side="right" />
			{/if}
		</div>
	</div>
	<div bind:this={statusbarEl} class="fc-zoom-row">
		<div class="fc-zoom-center">{@render zoomControls('statusbar-center')}</div>
		{@render zoomControls('statusbar-right')}
	</div>
	{/if}
</div>


<style>
	.fc-root {
		--fc-copy-source-bg: #303947;
		--fc-copy-source-fg: #d1d5db;
		--fc-copy-source-accent: #94a3b8;
		--fc-copy-target-bg: #4b586c;
		--fc-copy-target-fg: #fff;
		--fc-copy-target-accent: #cbd5e1;
		--fc-next-outline: #b69cff;
		display: flex;
		flex-direction: column;
		height: 100%;
		min-width: 0;
	}
	.fc-zoom-row {
		position: relative;
		display: flex;
		align-items: center;
		justify-content: flex-end;
		min-height: 32px;
		padding: 0 0.5rem;
		border-top: 1px solid oklch(var(--b3));
		background: oklch(var(--b2));
	}
	.fc-zoom-center {
		position: absolute;
		inset: 0;
		display: flex;
		align-items: center;
		justify-content: center;
		pointer-events: none;
	}
	.fc-body {
		display: flex;
		flex: 1 1 auto;
		min-height: 0;
		min-width: 0;
	}
	.fc-side {
		display: flex;
		flex: 1 1 0%;
		flex-direction: column;
		min-width: 300px;
		min-height: 0;
		position: relative;
		overflow: hidden;
	}
	/* Same focus ring as the explorer panels (Tab1Layout .panel-active). */
	.fc-side.panel-active::after {
		content: '';
		position: absolute;
		inset: 0;
		border: 2px solid rgba(59, 130, 246, 0.7);
		pointer-events: none;
		z-index: 45;
	}
</style>
