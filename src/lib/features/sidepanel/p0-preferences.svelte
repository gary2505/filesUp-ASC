<script lang="ts">
	import { tFallback } from '$lib/features/languages/i18n';
	import EyeOff from '$lib/ui/icons/eye-off.svelte';
	import Button from '$lib/ui/tpl/button.svelte';
	import Popup from '$lib/ui/tpl/popup.svelte';
	import { p0Rail, updateP0Rail } from './p0-panels.svelte';

	let { open = $bindable(false), point, onHideSidebar }: {
		open: boolean;
		point: { x: number; y: number; align: 'left' | 'right' } | null;
		onHideSidebar: () => void;
	} = $props();
	const id = $props.id();
	const onRight = $derived(p0Rail.position === 'right');

	function changePosition(right: boolean): void {
		open = false;
		updateP0Rail({ position: right ? 'right' : 'left' });
	}
</script>

<Popup id={id} bind:open {point} title={$tFallback('p0.menu.title', 'Side Panel')}
	closeLabel={$tFallback('common.close', 'Close')} width="20rem" compact>
	<div class="preferences">
		<label class="setting">
			<span class="setting-label">
				<svg class="item-icon" viewBox="0 0 24 24" aria-hidden="true">
					<path d="M4 7V4h16v3M12 4v16m-4 0h8" />
				</svg>
				{$tFallback('p0.menu.show_text', 'Show text')}
			</span>
			<input type="checkbox" class="toggle toggle-primary toggle-sm" checked={p0Rail.showText}
				role="switch"
				onchange={(event) => updateP0Rail({ showText: event.currentTarget.checked })} />
		</label>
		<label class="setting">
			<span class="setting-label">
				<svg class="item-icon" viewBox="0 0 24 24" aria-hidden="true">
					<path d="M3 12h18M7 8l-4 4 4 4m10-8 4 4-4 4" />
				</svg>
				{$tFallback('p0.menu.position', 'Position')}
			</span>
			<span class="side" class:selected={!onRight} aria-hidden="true">
				{$tFallback('p0.menu.left', 'Left')}
			</span>
			<input type="checkbox" role="switch" class="toggle toggle-sm position-switch" checked={onRight}
				aria-label={$tFallback('p0.menu.position_right', 'Place side panel on the right')}
				onchange={(event) => changePosition(event.currentTarget.checked)} />
			<span class="side" class:selected={onRight} aria-hidden="true">
				{$tFallback('p0.menu.right', 'Right')}
			</span>
		</label>
		<div class="actions border-base-content/10">
			<Button id={`${id}-customize`} class="btn-ghost btn-sm justify-start gap-2 px-2 font-normal" disabled>
				<svg class="item-icon" viewBox="0 0 24 24" aria-hidden="true">
					<path d="M3 6h4m4 0h10M3 12h10m4 0h4M3 18h6m4 0h8" />
					<circle cx="9" cy="6" r="2" />
					<circle cx="15" cy="12" r="2" />
					<circle cx="11" cy="18" r="2" />
				</svg>
				{$tFallback('p0.menu.customize', 'Customize side panel')}
			</Button>
			<Button id={`${id}-hide`} class="btn-ghost btn-sm justify-start gap-2 px-2 font-normal" onclick={() => {
				open = false;
				onHideSidebar();
			}}>
				<EyeOff class="shrink-0" title="" />
				{$tFallback('p0.menu.hide', 'Hide side panel')}
			</Button>
		</div>
	</div>
</Popup>

<style>
	.preferences {
		display: grid;
		grid-template-columns: minmax(0, 1fr) auto auto auto;
		gap: 0.25rem 0.5rem;
		padding: 0.25rem 0.5rem;
		direction: ltr;
		font-size: 0.875rem;
	}

	.setting {
		grid-column: 1 / -1;
		display: grid;
		grid-template-columns: subgrid;
		align-items: center;
		min-height: 2rem;
		cursor: pointer;
	}

	.setting-label {
		display: flex;
		align-items: center;
		gap: 0.5rem;
	}

	.setting .toggle {
		grid-column: 3;
	}

	.side {
		opacity: 0.65;
	}

	.side.selected {
		opacity: 1;
	}

	.setting .toggle:checked,
	.position-switch.toggle {
		--tglbg: var(--fallback-p, oklch(var(--p) / 1));
		color: var(--fallback-pc, oklch(var(--pc) / 1));
		background-color: currentColor;
		border-color: var(--tglbg);
		outline-color: var(--tglbg);
	}

	.position-switch.toggle {
		--handleoffsetcalculator: calc(-1 * var(--handleoffset));
	}

	.position-switch.toggle:checked {
		--handleoffsetcalculator: var(--handleoffset);
	}

	.item-icon {
		width: 1rem;
		height: 1rem;
		flex-shrink: 0;
		fill: none;
		stroke: currentColor;
		stroke-width: 1.75;
		stroke-linecap: round;
		stroke-linejoin: round;
	}

	.actions {
		grid-column: 1 / -1;
		display: flex;
		flex-direction: column;
		margin: 0.25rem -0.5rem 0;
		border-top-width: 1px;
		padding-top: 0.25rem;
	}
</style>
