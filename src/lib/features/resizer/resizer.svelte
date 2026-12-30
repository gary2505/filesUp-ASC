<script module lang="ts">
	export type ResizedPanels = { previous: HTMLElement; next: HTMLElement };
</script>

<script lang="ts">
	import { tFallback as uiText } from '$lib/features/languages/i18n';
	import { onDestroy, untrack } from 'svelte';
	import { createDebugLogger } from '$lib/system/logging/unified-logger';
	import { onDocument, onWindow, DisposableBin } from '$lib/shared/eventRegistry';
	import { resizeActivity } from '$lib/features/resizer/resize-activity';

	let {
		direction = 'vertical',
		onresizestart,
		onresizeend
	}: {
		direction?: 'vertical' | 'horizontal';
		onresizestart?: () => void;
		onresizeend?: (panels: ResizedPanels | null) => void;
	} = $props();

	// Create logger for this component
	const log = createDebugLogger('Resizer');
	const SCOPE = 'ui' as const;

	untrack(() => log.debug(SCOPE, 'init', 'Resizer loading', { direction }));

	let isResizing = $state(false);
	let didResize = false;
	let resizer: HTMLElement;
	let startX = 0;
	let startY = 0;
	let bin: DisposableBin | null = null;
	let rafId: number | null = null; // ✅ For throttling with requestAnimationFrame
	let lastClientX = 0; // ✅ Store latest mouse position
	let lastClientY = 0;

	// ✅ Cache constraints AND widths at resize start (avoid ALL DOM reads)
	let cachedState: {
		panels: ResizedPanels;
		prevMin: number;
		prevMax: number;
		nextMin: number;
		nextMax: number;
		prevWidth: number;
		nextWidth: number;
	} | null = null;

	function getResizePanels(): ResizedPanels | null {
		let previous = resizer.previousElementSibling;
		let next = resizer.nextElementSibling;
		while (previous && !previous.getClientRects().length) previous = previous.previousElementSibling;
		while (next && !next.getClientRects().length) next = next.nextElementSibling;
		return previous instanceof HTMLElement && next instanceof HTMLElement ? { previous, next } : null;
	}

	// ✅ Cleanup on component unmount
	onDestroy(() => {
		if (bin) {
			log.debug(SCOPE, 'cleanup', 'Resizer cleanup on destroy');
			bin.dispose();
			bin = null;
		}
		if (rafId !== null) {
			cancelAnimationFrame(rafId);
			rafId = null;
		}
		document.body.style.cursor = '';
		document.body.style.userSelect = '';
		if (isResizing) onresizeend?.(null);
	});

	function startResize(e: MouseEvent) {
		if (e.button !== 0) return;
		const panels = getResizePanels();
		if (!panels) return;

		// ✅ Clean up any existing listeners first
		if (bin) {
			log.debug(SCOPE, 'resize', 'Disposing previous bin before starting new resize');
			bin.dispose();
		}

		isResizing = true;
		didResize = false;
		onresizestart?.();
		startX = e.clientX;
		startY = e.clientY;

		// ✅ Cache constraints AND initial widths ONCE at start (zero DOM reads during resize!)
		const { previous, next } = panels;
		const prevStyle = getComputedStyle(previous);
		const nextStyle = getComputedStyle(next);
		cachedState = {
			panels,
			prevMin: parseInt(prevStyle.minWidth) || 200,
			prevMax: parseInt(prevStyle.maxWidth) || 9999,
			nextMin: parseInt(nextStyle.minWidth) || 200,
			nextMax: parseInt(nextStyle.maxWidth) || 9999,
			prevWidth: previous.offsetWidth,
			nextWidth: next.offsetWidth
		};

		// ✅ Use event registry to prevent leaks + throttle with RAF
		bin = new DisposableBin();
		bin.add(onDocument('mousemove', scheduleResize, { ns: 'Resizer:mousemove' }));
		bin.add(onDocument('mouseup', stopResize, { ns: 'Resizer:mouseup' }));
		bin.add(onWindow('blur', stopResize, { ns: 'Resizer:blur' }));

		document.body.style.cursor = direction === 'vertical' ? 'col-resize' : 'row-resize';
		document.body.style.userSelect = 'none';

		e.preventDefault();
	}

	// ✅ Throttled resize handler (schedules work for next frame)
	function scheduleResize(e: MouseEvent) {
		if (!isResizing || !resizer) return;

		// ✅ Notify resize activity tracker (pauses thumbnails)
		resizeActivity.tick();

		// ✅ Store latest mouse position
		lastClientX = e.clientX;
		lastClientY = e.clientY;

		// ✅ Only schedule one resize per frame
		if (rafId !== null) return;

		rafId = requestAnimationFrame(() => {
			rafId = null;
			performResize();
		});
	}

	// ✅ Pure delta-based resize (ZERO DOM reads = no layout thrashing!)
	function performResize() {
		if (!isResizing || !resizer || !cachedState) return;

		if (direction === 'vertical') {
			const deltaX = lastClientX - startX;
			const { previous: prevSibling, next: nextSibling } = cachedState.panels;

			if (deltaX !== 0 || didResize) {
				// ✅ Calculate new widths from cached state + total delta (no DOM reads!)
				const newPrevWidth = cachedState.prevWidth + deltaX;
				const newNextWidth = cachedState.nextWidth - deltaX;

				// ✅ Check constraints (cached, no getComputedStyle!)
				if (
					newPrevWidth >= cachedState.prevMin &&
					newPrevWidth <= cachedState.prevMax &&
					newNextWidth >= cachedState.nextMin &&
					newNextWidth <= cachedState.nextMax
				) {
					// ✅ Apply styles (write-only, no reads = fast!)
					prevSibling.style.flex = `0 0 ${newPrevWidth}px`;
					nextSibling.style.flex = `0 0 ${newNextWidth}px`;
					didResize = true;
				}
			}
		} else {
			// Horizontal resizing logic can be added here if needed
			const deltaY = lastClientY - startY;
			// Implementation for horizontal panels
		}
	}

	function stopResize() {
		// Apply a queued move before reporting the final widths.
		if (rafId !== null) {
			cancelAnimationFrame(rafId);
			rafId = null;
			performResize();
		}
		const panels = didResize ? cachedState?.panels ?? null : null;
		isResizing = false;
		cachedState = null;

		// ✅ Dispose event listeners using registry
		if (bin) {
			bin.dispose();
			bin = null;
		}

		document.body.style.cursor = '';
		document.body.style.userSelect = '';
		onresizeend?.(panels);
	}

	function handleKeyDown(e: KeyboardEvent) {
		if (isResizing) return;
		if (e.key === 'ArrowLeft' || e.key === 'ArrowRight') {
			e.preventDefault();
			const delta = e.key === 'ArrowLeft' ? -10 : 10;
			simulateResize(delta, 0);
		}
	}

	function simulateResize(deltaX: number, deltaY: number) {
		if (!resizer) return;

		const container = resizer.parentElement;
		if (!container) return;

		if (direction === 'vertical') {
			const panels = getResizePanels();
			if (!panels) return;
			const { previous: prevSibling, next: nextSibling } = panels;

			log.debug(SCOPE, 'keyboard', 'Keyboard resize', { deltaX, deltaY });

			if (prevSibling && nextSibling) {
				const prevWidth = prevSibling.offsetWidth;
				const nextWidth = nextSibling.offsetWidth;

				const newPrevWidth = prevWidth + deltaX;
				const newNextWidth = nextWidth - deltaX;

				// Respect min and max widths
				const prevMinWidth = parseInt(getComputedStyle(prevSibling).minWidth) || 50;
				const prevMaxWidth = parseInt(getComputedStyle(prevSibling).maxWidth) || 9999;
				const nextMinWidth = parseInt(getComputedStyle(nextSibling).minWidth) || 50;
				const nextMaxWidth = parseInt(getComputedStyle(nextSibling).maxWidth) || 9999;

				if (
					newPrevWidth >= prevMinWidth &&
					newPrevWidth <= prevMaxWidth &&
					newNextWidth >= nextMinWidth &&
					newNextWidth <= nextMaxWidth
				) {
					// Fix: Update flex-basis for flexbox compatibility
					prevSibling.style.flex = `0 0 ${newPrevWidth}px`;
					nextSibling.style.flex = `0 0 ${newNextWidth}px`;

					// Also set width as fallback
					prevSibling.style.width = newPrevWidth + 'px';
					nextSibling.style.width = newNextWidth + 'px';

					log.debug(SCOPE, 'keyboard', 'Keyboard resize applied', {
						prevWidth: newPrevWidth,
						nextWidth: newNextWidth
					});
					onresizeend?.(panels);
				} else {
					log.debug(SCOPE, 'keyboard', 'Keyboard resize blocked by constraints');
				}
			}
		}
	}
</script>

<button
	bind:this={resizer}
	class="resizer {direction === 'vertical' ? 'resizer-vertical' : 'resizer-horizontal'} {isResizing
		? 'resizing'
		: ''}"
	onmousedown={startResize}
	onkeydown={handleKeyDown}
	aria-label={direction === 'vertical' ? $uiText("ui.copy.resize_panels_horizontally" /* Resize panels horizontally */, "Resize panels horizontally") : $uiText("ui.copy.resize_panels_vertically" /* Resize panels vertically */, "Resize panels vertically")}
>
	{#if direction === 'vertical'}
		<div class="resize-handle-vertical"></div>
	{:else}
		<div class="resize-handle-horizontal"></div>
	{/if}
</button>

<style>
	.resizer {
		user-select: none;
		position: relative;
		z-index: 10;
		flex-shrink: 0;
		border: none;
		background: transparent;
		padding: 0;
		outline: none;
	}

	.resizer:focus {
		outline: 2px solid hsl(var(--p) / 0.6);
		outline-offset: -1px;
	}

	.resizer-vertical {
		width: 6px;
		cursor: col-resize;
		background: transparent;
		border-left: 1px solid hsl(var(--bc) / 0.1);
		border-right: 1px solid hsl(var(--bc) / 0.1);
		transition: background 0.2s ease;
	}

	.resizer-horizontal {
		height: 6px;
		cursor: row-resize;
		background: transparent;
		border-top: 1px solid hsl(var(--bc) / 0.1);
		border-bottom: 1px solid hsl(var(--bc) / 0.1);
		transition: background 0.2s ease;
	}

	.resizer:hover {
		background: hsl(var(--p) / 0.2);
	}

	.resizer.resizing {
		background: hsl(var(--p) / 0.4);
	}

	.resize-handle-vertical {
		position: absolute;
		top: 0;
		bottom: 0;
		left: 50%;
		width: 2px;
		transform: translateX(-50%);
		background: transparent;
	}

	.resize-handle-horizontal {
		position: absolute;
		left: 0;
		right: 0;
		top: 50%;
		height: 2px;
		transform: translateY(-50%);
		background: transparent;
	}
</style>
