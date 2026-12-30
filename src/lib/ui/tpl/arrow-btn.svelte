<script lang="ts">
	import type { Snippet } from 'svelte';
	import type { HTMLButtonAttributes } from 'svelte/elements';

	type Props = Omit<HTMLButtonAttributes, 'children'> & {
		/** Unique instance ID; the progress label derives from it. */
		id: string;
		/** Accessible name; also the tooltip when `title` is not set. */
		label: string;
		/** The way the built-in arrow points. */
		direction?: 'right' | 'left';
		/** Use a thicker built-in arrow for a bulk action. */
		thick?: boolean;
		/** Progress from 0 to 100 while work runs; `null` (the default) shows the arrow. */
		percent?: number | null;
		class?: string;
		/** Parameterless icon snippet that replaces the built-in arrow. */
		children?: Snippet;
	};

	let {
		id,
		label,
		title = label,
		direction = 'right',
		thick = false,
		percent = null,
		disabled = false,
		class: className = '',
		children,
		...restProps
	}: Props = $props();

	const active = $derived(!disabled && percent === null);
</script>

<!-- CRITICAL for future agents: the arrow is active only when it is enabled and idle; a disabled arrow is dimmed and keeps `cursor: not-allowed`. While `percent` is a number the fill and the percentage replace the arrow, so a caller disables the button for that time. The percent label is a status glyph and keeps its own 9px size; the icon is 24px. -->
<button
	{...restProps}
	{id}
	type="button"
	class="arrow-btn {active ? 'arrow-active' : 'arrow-inactive'} {className}"
	aria-label={label}
	{title}
	{disabled}
	aria-busy={percent !== null}
>
	{#if percent !== null}
		<div class="arrow-progress-fill" style="width: {Math.max(0, Math.min(100, percent))}%"></div>
		<span id="{id}-progress" class="arrow-progress-text">{Math.round(percent)}%</span>
	{:else if children}
		{@render children()}
	{:else}
		<svg
			class="arrow-icon"
			class:arrow-icon-left={direction === 'left'}
			viewBox="0 0 24 24"
			fill="currentColor"
			stroke="currentColor"
			stroke-width={thick ? 2.75 : 0.5}
			stroke-linejoin={thick ? 'round' : undefined}
			aria-hidden="true"
		>
			<path d="M14 4l-1.41 1.41L17.17 10H2v2h15.17l-4.58 4.59L14 18l6-6-6-6z" />
		</svg>
	{/if}
</button>

<style>
	.arrow-btn {
		display: flex;
		align-items: center;
		justify-content: center;
		width: 40px;
		height: 36px;
		border-radius: 0.375rem;
		background: transparent;
		border: none;
		cursor: pointer;
		transition:
			color 0.15s ease,
			opacity 0.15s ease;
		position: relative;
		overflow: hidden;
	}

	.arrow-icon {
		width: 24px;
		height: 24px;
	}
	.arrow-icon-left {
		transform: scaleX(-1);
	}

	/* Progress fill inside the arrow button */
	.arrow-progress-fill {
		position: absolute;
		top: 0;
		left: 0;
		height: 100%;
		background: oklch(var(--p) / 0.25);
		transition: width 0.2s ease;
		border-radius: 0.375rem;
		pointer-events: none;
	}
	.arrow-progress-text {
		position: relative;
		z-index: 1;
		font-size: 9px;
		font-weight: 700;
		color: oklch(var(--p));
		pointer-events: none;
	}

	.arrow-active {
		color: oklch(var(--p));
		font-weight: 700;
	}
	.arrow-active:hover {
		color: oklch(var(--pf));
		background: oklch(var(--p) / 0.1);
	}

	.arrow-inactive {
		color: oklch(var(--bc) / 0.25);
		cursor: not-allowed;
		opacity: 0.6;
	}
</style>
