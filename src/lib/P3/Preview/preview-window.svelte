<!--
═══════════════════════════════════════════════════════════════════════════════
FILE: src/lib/P3/PreviewWindow.svelte
═══════════════════════════════════════════════════════════════════════════════

USED BY:
  - src/lib/layout/tabs/Tab1Layout.svelte (renders floating preview windows)

PURPOSE:
  Floating MDI-style preview window with min/max/close controls.
  Provides full-featured file preview in a draggable, resizable window.
  Used for "Preview in New Window" context menu action.

TRIGGER:
  - Context menu "Preview in New Window" action
  - Opens file in floating window instead of P3 panel

EVENT FLOW:
  1. User selects "Preview in New Window" from context menu
  2. previewWindowsStore.open(path) called
  3. Tab1Layout renders PreviewWindow component
  4. Window displays P3Preview with advanced toolbar
  5. User can minimize/maximize/close window

FUNCTIONS:
  - handleClose(): Removes window from store
  - handleMinimize(): Toggles minimized state
  - handleMaximize(): Toggles maximized state
  - startDrag(e): Initiates window drag
  - startResize(e, direction): Initiates window resize

REPORT: Floating MDI preview window with drag/resize/min/max/close controls.
═══════════════════════════════════════════════════════════════════════════════
-->
<script lang="ts">
	import { tFallback as uiText } from '$lib/features/languages/i18n';
	import { onMount } from 'svelte';
	import { currentTheme } from '$lib/features/settings/settings-store';
	import { createDebugLogger } from '$lib/system/logging/unified-logger';
	import P3Preview from './P3-preview.svelte';
	import FileDetails from '$lib/office-v1-2/documents/file-details.svelte';
	import { documentRoute } from '$lib/office-v1-2/documents/model';
	import { fileName } from '$lib/P3/NavigationHistory/pathUtils';
	import Button from '$lib/ui/tpl/button.svelte';
	import { panelPreviewMaxY, type PreviewWindowBounds } from './stores/previewWindows.store';

	const log = createDebugLogger('PreviewWindow');
	const SCOPE = 'ui' as const;
	const darkAppThemes = new Set(['aqua', 'coffee', 'dark', 'halloween', 'luxury', 'night', 'synthwave']);

	// ═══════════════════════════════════════════════════════════════════════════
	// PROPS
	// ═══════════════════════════════════════════════════════════════════════════

	let {
		id,
		path,
		title = '',
		x = $bindable(100),
		y = $bindable(100),
		width = $bindable(600),
		height = $bindable(500),
		minimized,
		maximized,
		zIndex = 100,
		fromDocuments = false,
		suspended = false,
		onclose = undefined as (() => void) | undefined,
		onback,
		onminimize = undefined as (() => void) | undefined,
		onmaximize = undefined as (() => void) | undefined,
		onfocus = undefined as (() => void) | undefined,
		onpathchange,
		onboundschange,
		onresetbounds
	}: {
		id: string;
		path: string;
		title: string;
		x: number;
		y: number;
		width: number;
		height: number;
		minimized: boolean;
		maximized: boolean;
		zIndex: number;
		fromDocuments?: boolean;
		suspended?: boolean;
		onclose?: () => void;
		onback?: () => void;
		onminimize?: () => void;
		onmaximize?: () => void;
		onfocus?: () => void;
		onpathchange?: (currentPath: string, nextPath: string) => void;
		onboundschange?: (bounds: PreviewWindowBounds) => void;
		onresetbounds?: () => void;
	} = $props();

	// ═══════════════════════════════════════════════════════════════════════════
	// STATE
	// ═══════════════════════════════════════════════════════════════════════════

	let windowEl: HTMLDivElement;
	let preview = $state<P3Preview>();
	let isDragging = false;
	let isResizing = false;
	let resizeDirection = '';
	let dragStartX = 0;
	let dragStartY = 0;
	let dragMaxY = 0;
	let startX = 0;
	let startY = 0;
	let resizeStart: PreviewWindowBounds = { x: 0, y: 0, width: 0, height: 0 };

	let displayName = $derived(title || fileName(path));
	let previewTheme = $derived(darkAppThemes.has($currentTheme) ? 'winter' : 'night');

	export function followTreeImage(nextPath: string) {
		if (onpathchange) void preview?.followTreeImage(nextPath, onpathchange);
	}

	// ═══════════════════════════════════════════════════════════════════════════
	// HANDLERS
	// ═══════════════════════════════════════════════════════════════════════════

	function handleClose() {
		log.debug(SCOPE, 'close', 'Closing preview window', { id, path });
		if (preview) preview.closeCurrentPreview();
		else onclose?.();
	}

	function handleMinimize() {
		log.debug(SCOPE, 'minimize', 'Toggle minimize', { id, minimized: !minimized });
		onminimize?.();
	}

	function handleMaximize() {
		log.debug(SCOPE, 'maximize', 'Toggle maximize', { id, maximized: !maximized });
		onmaximize?.();
	}

	function handleFocus() {
		onfocus?.();
	}

	function startDrag(e: MouseEvent) {
		if (maximized || e.button !== 0) return;
		if ((e.target as HTMLElement).closest('button')) return;
		e.preventDefault();

		isDragging = true;
		dragStartX = e.clientX - x;
		dragStartY = e.clientY - y;
		dragMaxY = fromDocuments ? window.innerHeight - 50 : panelPreviewMaxY();

		window.addEventListener('mousemove', onDrag);
		window.addEventListener('mouseup', stopDrag);
	}

	function onDrag(e: MouseEvent) {
		if (!isDragging) return;
		x = Math.max(0, Math.min(window.innerWidth - 100, e.clientX - dragStartX));
		y = Math.max(0, Math.min(dragMaxY, e.clientY - dragStartY));
	}

	function stopDrag() {
		isDragging = false;
		window.removeEventListener('mousemove', onDrag);
		window.removeEventListener('mouseup', stopDrag);
		onboundschange?.({ x, y, width, height });
	}

	function startResize(e: MouseEvent, direction: string) {
		if (maximized || e.button !== 0) return;
		e.preventDefault();
		e.stopPropagation();

		isResizing = true;
		resizeDirection = direction;
		startX = e.clientX;
		startY = e.clientY;
		resizeStart = { x, y, width, height };

		window.addEventListener('mousemove', onResize);
		window.addEventListener('mouseup', stopResize);
		handleFocus();
	}

	function onResize(e: MouseEvent) {
		if (!isResizing) return;

		const dx = e.clientX - startX;
		const dy = e.clientY - startY;
		const minWidth = Math.min(300, window.innerWidth / 2);
		const minHeight = Math.min(200, window.innerHeight);

		if (resizeDirection.includes('e')) {
			width = Math.max(minWidth, resizeStart.width + dx);
		}
		if (resizeDirection.includes('w')) {
			width = Math.max(minWidth, resizeStart.width - Math.max(dx, -resizeStart.x));
			x = resizeStart.x + resizeStart.width - width;
		}
		if (resizeDirection.includes('s')) {
			height = Math.max(minHeight, resizeStart.height + dy);
		}
		if (resizeDirection.includes('n')) {
			height = Math.max(minHeight, resizeStart.height - Math.max(dy, -resizeStart.y));
			y = resizeStart.y + resizeStart.height - height;
		}
	}

	function stopResize() {
		isResizing = false;
		window.removeEventListener('mousemove', onResize);
		window.removeEventListener('mouseup', stopResize);
		onboundschange?.({ x, y, width, height });
	}

	onMount(() => {
		log.debug(SCOPE, 'mount', 'Preview window mounted', { id, path });
		return () => {
			log.debug(SCOPE, 'unmount', 'Preview window unmounted', { id });
			window.removeEventListener('mousemove', onDrag);
			window.removeEventListener('mouseup', stopDrag);
			window.removeEventListener('mousemove', onResize);
			window.removeEventListener('mouseup', stopResize);
		};
	});
</script>

<!-- ═══════════════════════════════════════════════════════════════════════════ -->
<!-- TEMPLATE -->
<!-- ═══════════════════════════════════════════════════════════════════════════ -->

<!-- svelte-ignore a11y_no_noninteractive_element_interactions -->
<div
	bind:this={windowEl}
	class="preview-window"
	class:panel-preview={!fromDocuments}
	class:minimized
	class:maximized
	data-theme={fromDocuments ? undefined : previewTheme}
	style:left={maximized ? '0px' : `${x}px`}
	style:top={maximized ? '0px' : `${y}px`}
	style:width={maximized ? '100vw' : `${width}px`}
	style:height={maximized ? 'calc(100vh - 50px)' : `${height}px`}
	style:z-index={zIndex}
	onmousedown={handleFocus}
	role="dialog"
	tabindex="-1"
	aria-label={$uiText("ui.copy.preview_window_for" /* Preview window for {value1} */, "Preview window for {value1}", { value1: (displayName) })}
>
	<!-- Title bar -->
	<!-- svelte-ignore a11y_no_noninteractive_element_interactions -->
	<div
		class="title-bar"
		onmousedown={startDrag}
		ondblclick={(event) => {
			if (!(event.target as HTMLElement).closest('button')) handleMaximize();
		}}
		role="toolbar"
		tabindex="-1"
	>
		<div class="title-icon">👁️</div>
		<div class="title-text" title={path}>{displayName}</div>
		<div class="title-buttons">
			{#if !fromDocuments && onresetbounds}
				<Button id={`${id}-reset-bounds`} class="btn-ghost btn-xs h-6 min-h-0 whitespace-nowrap px-2 text-xs" onclick={onresetbounds}>
					{$uiText('preview.window.resetBounds', 'Reset Size and Position')}
				</Button>
			{/if}
			<button
				class="title-btn minimize"
				onclick={handleMinimize}
				title={minimized ? $uiText("ui.copy.restore" /* Restore */, "Restore") : $uiText("ui.common.minimize" /* Minimize */, "Minimize")}
			>
				{minimized ? '🗖' : '🗕'}
			</button>
			<button
				class="title-btn maximize"
				onclick={handleMaximize}
				title={maximized ? $uiText("ui.copy.restore" /* Restore */, "Restore") : $uiText("ui.components.maximize" /* Maximize */, "Maximize")}
			>
				{maximized ? '🗗' : '🗖'}
			</button>
			<button class="title-btn close" onclick={handleClose} title={$uiText("gs.close" /* Close */, "Close")}> ✕ </button>
		</div>
	</div>

	<!-- Content area -->
	{#if !minimized}
		<div class="window-content">
			{#if fromDocuments && documentRoute(path) !== 'preview'}
				<div class="h-full overflow-auto p-2"><FileDetails {path} opened /></div>
			{:else}
				<P3Preview bind:this={preview} {path} {fromDocuments} {suspended} showCloseButton={fromDocuments} {onclose} {onback} />
			{/if}
		</div>

		<!-- Resize handles -->
		{#if !maximized}
			<!-- svelte-ignore a11y_no_static_element_interactions -->
			<div
				class="resize-handle n"
				onmousedown={(e) => startResize(e, 'n')}
				role="presentation"
			></div>
			<!-- svelte-ignore a11y_no_static_element_interactions -->
			<div
				class="resize-handle s"
				onmousedown={(e) => startResize(e, 's')}
				role="presentation"
			></div>
			<!-- svelte-ignore a11y_no_static_element_interactions -->
			<div
				class="resize-handle e"
				onmousedown={(e) => startResize(e, 'e')}
				role="presentation"
			></div>
			<!-- svelte-ignore a11y_no_static_element_interactions -->
			<div
				class="resize-handle w"
				onmousedown={(e) => startResize(e, 'w')}
				role="presentation"
			></div>
			<!-- svelte-ignore a11y_no_static_element_interactions -->
			<div
				class="resize-handle ne"
				onmousedown={(e) => startResize(e, 'ne')}
				role="presentation"
			></div>
			<!-- svelte-ignore a11y_no_static_element_interactions -->
			<div
				class="resize-handle nw"
				onmousedown={(e) => startResize(e, 'nw')}
				role="presentation"
			></div>
			<!-- svelte-ignore a11y_no_static_element_interactions -->
			<div
				class="resize-handle se"
				onmousedown={(e) => startResize(e, 'se')}
				role="presentation"
			></div>
			<!-- svelte-ignore a11y_no_static_element_interactions -->
			<div
				class="resize-handle sw"
				onmousedown={(e) => startResize(e, 'sw')}
				role="presentation"
			></div>
		{/if}
	{/if}
</div>

<!-- ═══════════════════════════════════════════════════════════════════════════ -->
<!-- STYLES -->
<!-- ═══════════════════════════════════════════════════════════════════════════ -->

<style lang="postcss">
	.preview-window {
		position: fixed;
		display: flex;
		pointer-events: auto;
		flex-direction: column;
		background: hsl(var(--b1));
		border: 1px solid hsl(var(--bc) / 0.2);
		border-radius: 8px;
		box-shadow: 0 8px 32px rgba(0, 0, 0, 0.3);
		overflow: hidden;
		min-width: min(300px, 50vw);
		min-height: min(200px, 100vh);
	}

	.preview-window.maximized {
		border-radius: 0;
	}

	.preview-window.minimized {
		height: auto !important;
		min-height: auto;
	}

	.panel-preview {
		@apply gap-2 border-2 border-primary bg-base-200 p-3 text-base-content;
	}

	.panel-preview[data-theme='night'] {
		--b1: 37% 0.012 255;
		--b2: 31% 0.012 255;
		--b3: 42% 0.012 255;
		--bc: 94% 0.008 255;
	}

	.panel-preview[data-theme='winter'] {
		--b1: 82% 0.01 255;
		--b2: 76% 0.01 255;
		--b3: 87% 0.01 255;
		--bc: 24% 0.013 255;
	}

	.panel-preview .title-bar {
		@apply rounded-md bg-base-300 border-base-content/20;
	}

	.panel-preview .title-btn {
		@apply text-base-content hover:bg-base-content/15;
	}

	.panel-preview .title-btn.close:hover {
		@apply bg-error text-error-content;
	}

	.panel-preview .window-content {
		@apply min-h-0 rounded-md bg-base-100;
	}

	/* Title bar */
	.title-bar {
		display: flex;
		align-items: center;
		gap: 8px;
		padding: 6px 8px;
		background: hsl(var(--b2));
		border-bottom: 1px solid hsl(var(--bc) / 0.1);
		cursor: grab;
		user-select: none;
	}

	.title-bar:active {
		cursor: grabbing;
	}

	.title-icon {
		font-size: 14px;
	}

	.title-text {
		flex: 1;
		font-size: 13px;
		font-weight: 500;
		overflow: hidden;
		text-overflow: ellipsis;
		white-space: nowrap;
	}

	.title-buttons {
		display: flex;
		gap: 4px;
	}

	.title-btn {
		display: flex;
		align-items: center;
		justify-content: center;
		width: 24px;
		height: 24px;
		border: none;
		border-radius: 4px;
		background: transparent;
		color: hsl(var(--bc));
		font-size: 12px;
		cursor: pointer;
		transition: background-color 0.15s;
	}

	.title-btn:hover {
		background: hsl(var(--bc) / 0.1);
	}

	.title-btn.close:hover {
		background: hsl(var(--er));
		color: hsl(var(--erc));
	}

	/* Content area */
	.window-content {
		flex: 1;
		overflow: hidden;
		display: flex;
		flex-direction: column;
	}

	/* Resize handles */
	.resize-handle {
		position: absolute;
		background: transparent;
	}

	.resize-handle.n,
	.resize-handle.s {
		height: 6px;
		left: 8px;
		right: 8px;
		cursor: ns-resize;
	}

	.resize-handle.n {
		top: 0;
	}
	.resize-handle.s {
		bottom: 0;
	}

	.resize-handle.e,
	.resize-handle.w {
		width: 6px;
		top: 8px;
		bottom: 8px;
		cursor: ew-resize;
	}

	.resize-handle.e {
		right: 0;
	}
	.resize-handle.w {
		left: 0;
	}

	.resize-handle.ne,
	.resize-handle.nw,
	.resize-handle.se,
	.resize-handle.sw {
		width: 12px;
		height: 12px;
	}

	.resize-handle.ne {
		top: 0;
		right: 0;
		cursor: nesw-resize;
	}
	.resize-handle.nw {
		top: 0;
		left: 0;
		cursor: nwse-resize;
	}
	.resize-handle.se {
		bottom: 0;
		right: 0;
		cursor: nwse-resize;
	}
	.resize-handle.sw {
		bottom: 0;
		left: 0;
		cursor: nesw-resize;
	}
</style>
