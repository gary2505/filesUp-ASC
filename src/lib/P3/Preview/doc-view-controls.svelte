<!--
  FILE: src/lib/P3/Preview/doc-view-controls.svelte
  Status-bar cluster for the document view system: three icon-only view mode buttons
  (Normal / Single Page / Two Pages), a separator, then − slider 100%.
  Zoom is page scale (scale transform) in Single/Two views, text font size in Normal
  view and Source layout — pagination never re-runs while zooming.
  Percentage button: left-click −10%, right-click +10%, double-click reset to 100%
  (single-click is delayed so a double-click cancels it). Ctrl± hotkeys step ±10%
  in P3-preview.svelte. Pure presentation — state lives in P3-preview.
  Slider visuals: thin line (popup-slider pattern) — cyan before the dot, neutral after.

  USED BY: P3-preview.svelte (status bar)
-->
<script lang="ts">
	import { onDestroy } from 'svelte';
	import Button from '$lib/ui/tpl/button.svelte';
	import type { DocViewMode } from '$lib/features/settings/settings-preview';

	let {
		viewMode,
		zoom,
		showPages = true,
		twoPagesDisabled = false,
		fit = false,
		onFit,
		onSelectMode,
		onZoom
	}: {
		viewMode: DocViewMode;
		zoom: number;
		/** false for rendered html/svg (nothing to paginate) — mode buttons hidden, zoom stays. */
		showPages?: boolean;
		/** Two Pages needs (2 pages + gap) × zoom of width; parent computes from live panel width. */
		twoPagesDisabled?: boolean;
		fit?: boolean;
		onFit?: () => void;
		onSelectMode: (mode: DocViewMode) => void;
		onZoom: (zoom: number) => void;
	} = $props();

	// 50–200% in 5% steps; snap magnets + tick marks at these points.
	const SNAPS = [50, 75, 100, 125, 150, 175, 200];
	const MIN_PCT = 50;
	const MAX_PCT = 200;

	let sliderEl: HTMLInputElement | null = null;

	function stepZoom(direction: 1 | -1, step = 5) {
		const next = Math.round((zoom * 100 + direction * step) / step) * step;
		onZoom(Math.min(MAX_PCT, Math.max(MIN_PCT, next)) / 100);
	}

	function onSliderInput(e: Event) {
		const value = Number((e.currentTarget as HTMLInputElement).value);
		onZoom(value / 100);
	}

	// Magnet on release: land on the nearest snap point when within one step.
	function onSliderRelease(e: Event) {
		const el = e.currentTarget as HTMLInputElement;
		let value = Number(el.value);
		for (const snap of SNAPS) {
			if (Math.abs(value - snap) <= 5) {
				value = snap;
				break;
			}
		}
		el.value = String(value);
		onZoom(value / 100);
	}

	const modes: { value: DocViewMode; title: string; disabled?: boolean }[] = [
		{ value: 'normal', title: 'Normal — continuous scroll, no page boundaries' },
		{ value: 'single', title: 'Single Page — one A4 page at a time, vertical scrolling' },
		{ value: 'two', title: 'Two Pages — consecutive pages side by side' }
	];

	// Percentage button: single left-click zooms OUT −10%, right-click zooms IN
	// +10%, double-click resets to 100%. The single-click action waits a beat so
	// the second click of a double-click (or an interrupting right-click) cancels
	// it — a double-click must never fire two single-click zooms.
	const PCT_DBLCLICK_MS = 250;
	let pctClickTimer: ReturnType<typeof setTimeout> | null = null;

	function cancelPendingPctClick() {
		if (pctClickTimer !== null) {
			clearTimeout(pctClickTimer);
			pctClickTimer = null;
		}
	}

	function onPctClick() {
		cancelPendingPctClick();
		pctClickTimer = setTimeout(() => {
			pctClickTimer = null;
			stepZoom(-1, 10);
		}, PCT_DBLCLICK_MS);
	}

	function onPctDblClick() {
		cancelPendingPctClick();
		onZoom(1);
	}

	function onPctContextMenu(e: MouseEvent) {
		// No native context menu on the percentage button — right-click zooms in.
		e.preventDefault();
		cancelPendingPctClick();
		stepZoom(1, 10);
	}

	onDestroy(cancelPendingPctClick);

	const pctTitle = $derived(
		`Zoom: ${Math.round(zoom * 100)}%\nLeft-click: Zoom out −10%\nRight-click: Zoom in +10%\nDouble-click: Reset to 100%`
	);
</script>

<!-- Wrapper mirrors the image zoom cluster look (borderless until hover). -->
<div class="flex items-stretch border border-transparent hover:border-base-300 rounded transition-colors text-xs">
	{#if showPages}
		{#each modes as mode (mode.value)}
			{#if mode.value === 'two' && twoPagesDisabled}
				<button
					type="button"
					class="btn btn-xs btn-ghost rounded-sm px-1.5 border-l border-base-300 first:border-l-0 disabled:bg-transparent"
					disabled
					aria-label="Two Pages view (panel too narrow)"
					title="Two Pages — panel too narrow. Zoom out or widen the panel."
				>
					<svg class="w-3.5 h-3.5" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.75">
						<rect x="3" y="4" width="7.5" height="14" rx="1" /><rect x="13.5" y="4" width="7.5" height="14" rx="1" />
					</svg>
				</button>
			{:else}
				<button
					type="button"
					class="btn btn-xs rounded-sm px-1.5 border-l border-base-300 first:border-l-0 {viewMode === mode.value
						? 'btn-primary'
						: 'btn-ghost'}"
					onclick={() => onSelectMode(mode.value)}
					aria-pressed={viewMode === mode.value}
					aria-label="{mode.title.split(' — ')[0]} view"
					title={mode.title}
				>
					{#if mode.value === 'normal'}
						<svg class="w-3.5 h-3.5" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round">
							<line x1="4" y1="6" x2="20" y2="6" /><line x1="4" y1="12" x2="20" y2="12" /><line x1="4" y1="18" x2="20" y2="18" />
						</svg>
					{:else if mode.value === 'single'}
						<svg class="w-3.5 h-3.5" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.75">
							<rect x="6" y="3.5" width="12" height="17" rx="1" />
						</svg>
					{:else}
						<svg class="w-3.5 h-3.5" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.75">
							<rect x="3" y="4" width="7.5" height="14" rx="1" /><rect x="13.5" y="4" width="7.5" height="14" rx="1" />
						</svg>
					{/if}
				</button>
			{/if}
		{/each}
		<!-- Separator between view modes and zoom -->
		<div class="self-center h-4 w-px bg-base-300 mx-1.5 shrink-0"></div>
	{/if}

	<!-- Decrease -->
	<button
		type="button"
		class="btn btn-xs btn-ghost rounded-sm px-2"
		onclick={() => stepZoom(-1)}
		disabled={zoom * 100 <= MIN_PCT}
		title="Zoom out (Ctrl + −)">−</button>

	<!-- Slider + snap tick marks -->
	<div class="relative flex items-center px-1 shrink-0">
		<input
			bind:this={sliderEl}
			type="range"
			class="doc-zoom-slider w-24 h-4"
			style="--pct:{((Math.min(MAX_PCT, Math.max(MIN_PCT, Math.round(zoom * 100))) - MIN_PCT) / (MAX_PCT - MIN_PCT)) * 100}%"
			min={MIN_PCT}
			max={MAX_PCT}
			step="5"
			value={Math.round(zoom * 100)}
			oninput={onSliderInput}
			onchange={onSliderRelease}
			aria-label="Document zoom"
			title="Zoom 50–200% — page scale in Page views, text size in Normal/Source. Release near a tick to snap."
		/>
		<div class="absolute inset-x-1 bottom-0 h-1.5 pointer-events-none flex items-end">
			{#each SNAPS as snap (snap)}
				<span
					class="absolute w-px bg-base-content/30"
					style="left: {((snap - MIN_PCT) / (MAX_PCT - MIN_PCT)) * 100}%; height: 100%;"
				></span>
			{/each}
		</div>
	</div>

	<!-- Increase -->
	<button
		type="button"
		class="btn btn-xs btn-ghost rounded-sm px-2"
		onclick={() => stepZoom(1)}
		disabled={zoom * 100 >= MAX_PCT}
		title="Zoom in (Ctrl + +)">+</button>

	{#if onFit}
		<Button
			id="doc-fit-width"
			class="btn-xs rounded-sm px-1.5 {fit ? 'btn-primary' : 'btn-ghost'}"
			aria-pressed={fit}
			aria-label="Fit document to width"
			title="Fit document to width"
			onclick={() => { cancelPendingPctClick(); onFit?.(); }}
		>Fit</Button>
	{/if}
	<!-- Percentage — left-click −10%, right-click +10%, double-click reset 100% -->
	<button
		type="button"
		class="btn btn-xs btn-ghost rounded-sm px-1.5 tabular-nums min-w-[2.6rem] select-none"
		onclick={onPctClick}
		ondblclick={onPctDblClick}
		oncontextmenu={onPctContextMenu}
		title={pctTitle}
		aria-label="Zoom {Math.round(zoom * 100)} percent — left-click zoom out, right-click zoom in, double-click reset"
	>
		{Math.round(zoom * 100)}%
	</button>
</div>

<style>
	/* Thin-line zoom slider (popup-slider pattern): cyan fill up to the dot,
	   themed neutral after it — replaces DaisyUI's thick dark filled range. */
	.doc-zoom-slider[type='range'] {
		appearance: none;
		-webkit-appearance: none;
		--thumb-size: 10px;
		--track-h: 2px;
		--clr: #06b6d4;
		--bg: oklch(var(--bc) / 0.25);
		background: linear-gradient(90deg,
				var(--clr) 0%, var(--clr) var(--pct),
				var(--bg) var(--pct), var(--bg) 100%)
			no-repeat center / calc(100% - var(--thumb-size)) var(--track-h);
		border-radius: 9999px;
	}
	.doc-zoom-slider[type='range']::-webkit-slider-runnable-track {
		height: var(--track-h);
		border-radius: 9999px;
		background: transparent;
	}
	.doc-zoom-slider[type='range']::-webkit-slider-thumb {
		appearance: none;
		-webkit-appearance: none;
		width: var(--thumb-size);
		height: var(--thumb-size);
		border-radius: 9999px;
		background: var(--clr);
		border: none;
		box-shadow: none;
		margin-top: -4px;
	}
	.doc-zoom-slider[type='range']::-moz-range-track {
		height: var(--track-h);
		border-radius: 9999px;
		background: var(--bg);
	}
	.doc-zoom-slider[type='range']::-moz-range-progress {
		height: var(--track-h);
		border-radius: 9999px;
		background: var(--clr);
	}
	.doc-zoom-slider[type='range']::-moz-range-thumb {
		width: var(--thumb-size);
		height: var(--thumb-size);
		border-radius: 9999px;
		background: var(--clr);
		border: none;
		box-shadow: none;
	}
</style>
