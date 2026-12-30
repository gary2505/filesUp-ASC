<!--
  FILE: src/lib/P3/Preview/doc-zoom-dock.svelte
  Dockable txt doc-view controls bar (DocViewControls wrapper). Row-based docking
  only — never overlays the text. THREE instances are mounted (the store holds one
  shared dock, exactly one renders its bar): host="toolbar" inside the preview
  toolbar's center slot (over the File-name · Source/Preview/Split row),
  host="statusbar-center" and host="statusbar-right" (default) in the bottom
  preview status bar. Drag starts ONLY from the ⠿ grip: the bar hides in place
  (keeps layout), a ghost follows the cursor and the three row zones highlight —
  drop on one to dock there, anywhere else snaps back. Double-click grip resets
  to statusbar-right. Dock persists via doc-zoom-position.store.ts (preview session).

  USED BY: P3-preview.svelte (toolbar center slot + status bar), preview-toolbar.svelte (center slot host)
-->
<script lang="ts">
	import { tFallback as uiText } from '$lib/features/languages/i18n';
	import { onDestroy } from 'svelte';
	import type { Snippet } from 'svelte';
	import { docZoomDock } from './stores/doc-zoom-position.store';
	import type { DocZoomDock } from './stores/doc-zoom-position.store';

	let {
		host,
		dock = docZoomDock,
		toolbarEl,
		statusbarEl,
		children
	}: {
		host: 'toolbar' | 'statusbar-center' | 'statusbar-right';
		dock?: typeof docZoomDock;
		/** Preview toolbar row (toolbar-center drop zone). */
		toolbarEl: HTMLElement | null;
		/** Bottom preview status bar (statusbar-center / -right drop zones). */
		statusbarEl: HTMLElement | null;
		children: Snippet;
	} = $props();

	// host is static per instance (set once at each usage site) — capturing the
	// initial value is intentional.
	// svelte-ignore state_referenced_locally
	const myDock: DocZoomDock = host === 'toolbar' ? 'toolbar-center' : host;

	type Zone = { dock: DocZoomDock; x: number; y: number; w: number; h: number };

	let isDragging = $state(false);
	let ghostX = $state(0);
	let ghostY = $state(0);
	let zones = $state<Zone[]>([]);

	// Drop bands: middle of the toolbar row, middle + right half of the status bar.
	// Bands use the VISIBLE bar (clamped to the window — a side panel's row can be
	// clipped) and get vertical slack; the right band reaches the right edge and
	// extends past it, so a release anywhere toward the right docks statusbar-right.
	function computeZones(): Zone[] {
		const list: Zone[] = [];
		const t = toolbarEl?.getBoundingClientRect();
		if (t) {
			list.push({ dock: 'toolbar-center', x: t.left + t.width * 0.3, y: t.top, w: t.width * 0.4, h: t.height });
		}
		const b = statusbarEl?.getBoundingClientRect();
		if (b) {
			const PAD = 16;
			const right = Math.min(b.right, window.innerWidth);
			const visW = Math.max(0, right - b.left);
			list.push({ dock: 'statusbar-center', x: b.left + visW * 0.15, y: b.top - PAD, w: visW * 0.35, h: b.height + PAD * 2 });
			list.push({ dock: 'statusbar-right', x: b.left + visW * 0.5, y: b.top - PAD, w: visW * 0.5 + 160, h: b.height + PAD * 2 });
		}
		return list;
	}

	function inZone(z: Zone, x: number, y: number): boolean {
		return x >= z.x && x <= z.x + z.w && y >= z.y && y <= z.y + z.h;
	}

	function endDrag() {
		isDragging = false;
		zones = [];
		window.removeEventListener('pointermove', onWindowMove);
		window.removeEventListener('pointerup', onWindowUp);
		window.removeEventListener('pointercancel', onWindowCancel);
	}

	function onWindowMove(e: PointerEvent) {
		if (!isDragging) return;
		ghostX = e.clientX;
		ghostY = e.clientY;
	}

	function onWindowUp(e: PointerEvent) {
		if (!isDragging) return endDrag();
		const hit = zones.find((z) => inZone(z, e.clientX, e.clientY));
		if (hit) dock.pin(hit.dock); // miss = dock stays (snap back)
		endDrag();
	}

	function onWindowCancel() {
		endDrag();
	}

	function onGripPointerDown(e: PointerEvent) {
		if (e.button !== 0) return;
		e.preventDefault();
		isDragging = true;
		ghostX = e.clientX;
		ghostY = e.clientY;
		zones = computeZones();
		window.addEventListener('pointermove', onWindowMove);
		window.addEventListener('pointerup', onWindowUp);
		window.addEventListener('pointercancel', onWindowCancel);
	}

	function onGripDoubleClick() {
		dock.reset();
	}

	onDestroy(endDrag);
</script>

{#snippet gripIcon()}
	<svg class="w-3 h-3" viewBox="0 0 24 24" fill="currentColor">
		<circle cx="9" cy="5" r="1.6" /><circle cx="15" cy="5" r="1.6" />
		<circle cx="9" cy="12" r="1.6" /><circle cx="15" cy="12" r="1.6" />
		<circle cx="9" cy="19" r="1.6" /><circle cx="15" cy="19" r="1.6" />
	</svg>
{/snippet}

{#if $dock === myDock}
	<!-- Bar: inline in its row; `invisible` while dragging so layout keeps the space -->
	<div class="flex items-center pointer-events-auto {isDragging ? 'invisible' : ''}">
		<button
			type="button"
			class="btn btn-ghost btn-xs btn-square px-0.5 opacity-40 hover:opacity-100 cursor-grab touch-none select-none"
			onpointerdown={onGripPointerDown}
			ondblclick={onGripDoubleClick}
			title={$uiText("ui.p3.drag_to_move_double_click_to_reset" /* Drag to move · double-click to reset */, "Drag to move · double-click to reset")}
			aria-label={$uiText("ui.p3.move_zoom_controls" /* Move zoom controls */, "Move zoom controls")}
		>
			{@render gripIcon()}
		</button>
		{@render children()}
	</div>

	{#if isDragging}
		{#each zones as z (z.dock)}
			<div
				class="fixed z-[640] border-2 border-dashed rounded pointer-events-none flex items-center justify-center
					{z.dock === $dock ? 'border-success/60 bg-success/5' : 'border-info/50 bg-info/5'}"
				style="left:{z.x}px;top:{z.y}px;width:{z.w}px;height:{z.h}px"
			>
				<span class="text-[10px] text-info/80 select-none">
					{z.dock === 'toolbar-center' ? $uiText("ui.copy.toolbar" /* Toolbar */, "Toolbar") : z.dock === 'statusbar-center' ? $uiText("ui.copy.status_bar" /* Status bar */, "Status bar") : $uiText("ui.copy.status_bar_right" /* Status bar right */, "Status bar right")}
				</span>
			</div>
		{/each}
		<!-- Ghost pill follows the cursor while dragging -->
		<div
			class="fixed z-[680] pointer-events-none flex items-center bg-base-100 border border-base-300 rounded-lg shadow-lg px-1 py-0.5 text-xs -translate-x-1/2 -translate-y-1/2 opacity-90"
			style="left:{ghostX}px;top:{ghostY}px"
		>
			<span class="px-0.5 opacity-40">{@render gripIcon()}</span>
			{@render children()}
		</div>
	{/if}
{/if}
