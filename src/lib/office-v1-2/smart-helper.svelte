<script lang="ts">
	import { flushSync } from 'svelte';
	import Button from '$lib/ui/tpl/button.svelte';
	import { tFallback as uiText } from '$lib/features/languages/i18n';
	import type { OfficeWorkspace } from './office-workspace';
	import { actions, place, copySelection } from './smart-helper';

	let { workspace, input, focused, scrollId }: {
		workspace: Pick<OfficeWorkspace, 'state' | 'selectionAction'>; input: HTMLTextAreaElement; focused: boolean; scrollId: string;
	} = $props();
	let snapshot = $derived(workspace.state);
	let options = $derived(actions($snapshot));
	let tray: HTMLDivElement;
	let open = $state(false);
	let more = $state(false);
	let failed = $state(false);
	let automatic = $state(true);
	let dismissed = $state.raw<import("./office-types").SurfaceState | null>(null);
	let dragging = $state(false);
	let clipboard = $derived(!failed && !!navigator.clipboard?.writeText);
	let available = $derived(options && (clipboard || options.edit));
	let prefix = $derived(scrollId + '-smart-helper-');

	function dismiss() {
		dismissed = $snapshot.surface;
		open = more = false;
		if (tray.contains(document.activeElement)) input.focus({ preventScroll: true });
	}

	function position() {
		const boxes = Array.from(input.parentElement!.querySelectorAll('[data-office-highlight]'), el => el.getBoundingClientRect());
		const point = place(boxes, tray.offsetWidth, tray.offsetHeight, new DOMRect(0, 0, innerWidth, innerHeight));
		if (!point) return dismiss();
		tray.style.left = point.left + 'px';
		tray.style.top = point.top + 'px';
	}

	$effect(() => {
		if (!available || dragging || (!focused && !tray.contains(document.activeElement))) {
			open = more = false;
		} else if (automatic && dismissed !== $snapshot.surface && focused) {
			open = true;
		}
	});

	$effect(() => {
		if (!open) {
			tray.hidePopover();
			return;
		}
		void more;
		void $snapshot.surface;
		tray.showPopover();
		position();
		const observer = new ResizeObserver(position);
		observer.observe(tray);
		window.addEventListener('scroll', position, true);
		window.addEventListener('resize', position);
		return () => {
			observer.disconnect();
			window.removeEventListener('scroll', position, true);
			window.removeEventListener('resize', position);
		};
	});

	function pointer(event: PointerEvent) {
		if (tray.contains(event.target as Node)) return;
		dragging = input.parentElement!.contains(event.target as Node);
		dismiss();
	}

	function keys(event: KeyboardEvent) {
		if (event.target === input && event.shiftKey && event.key === 'F10' && available) {
			event.preventDefault();
			event.stopPropagation();
			open = true;
			flushSync();
			if (open) tray.querySelector('button')?.focus();
		} else if (open && event.key === 'Escape') {
			event.preventDefault();
			event.stopPropagation();
			dismiss();
		} else if (event.target === input && (event.key.length === 1 || ['Enter', 'Backspace', 'Delete'].includes(event.key))) {
			dismiss();
		}
	}

	async function run(action: 'copy' | 'cut' | 'delete' | 'bold' | 'italic') {
		const surface = $snapshot.surface;
		if (!surface || !options) return;
		const { range, states } = options;
		if (action === 'copy' || action === 'cut') {
			try { await copySelection(surface, navigator.clipboard); }
			catch { failed = true; return; }
			if (surface !== $snapshot.surface) return;
			if (action === 'copy') return dismiss();
		}
		dismiss();
		await workspace.selectionAction(surface, action === 'cut' ? 'delete' : action, range, states[action] !== true).catch(() => {});
	}
</script>

<svelte:window onpointerdowncapture={pointer} onpointerupcapture={() => dragging = false}
	onpointercancelcapture={() => dragging = false} onkeydowncapture={keys} />
<div bind:this={tray} popover="manual" role="toolbar" tabindex="-1" aria-label={$uiText('ui.office_v1_2.smart_helper', 'Smart helper')}
	class="fixed inset-auto m-0 rounded-lg border border-base-300 bg-base-100 p-1 text-base-content shadow-lg"
	onmousedown={event => event.preventDefault()}>
	<div class="flex items-center gap-1">
		{#each ['bold', 'italic'] as key}
			{#if options && key in options.states}
				{@const label = key === 'bold' ? $uiText('ui.p3.bold', 'Bold') : $uiText('ui.p3.italic', 'Italic')}
				<!-- Search label: Bold / Italic -->
				<Button id={prefix + key} class={'btn-sm ' + (options.states[key] === false ? 'btn-ghost' : 'btn-active')}
					title={label} aria-label={label} aria-pressed={options.states[key]} onclick={() => run(key === 'bold' ? 'bold' : 'italic')}>
					<span class:font-bold={key === 'bold'} class:italic={key === 'italic'}>{key === 'bold' ? 'B' : 'I'}{options.states[key] === 'mixed' ? '⁻' : ''}</span>
				</Button>
			{/if}
		{/each}
		{#if clipboard}
			<!-- Search label: Copy -->
			<Button id={prefix + 'copy'} class="btn-sm btn-ghost" onclick={() => run('copy')}>{$uiText('gs.menu.copy', 'Copy')}</Button>
		{/if}
		<!-- Search label: More Actions -->
		<Button id={prefix + 'more'} class="btn-sm btn-ghost" aria-expanded={more} title={$uiText('ui.documents.more_actions', 'More Actions')}
			aria-label={$uiText('ui.documents.more_actions', 'More Actions')} onclick={() => more = !more}>…</Button>
	</div>
	{#if failed}
		<p role="alert" class="text-sm">{$uiText('ui.office_v1_2.clipboard_unavailable', 'Clipboard unavailable')}</p>
	{/if}
	{#if more}
		<div class="flex flex-col border-t border-base-300">
			{#if options?.edit}
				{#if clipboard}
					<!-- Search label: Cut -->
					<Button id={prefix + 'cut'} class="btn-sm btn-ghost" onclick={() => run('cut')}>{$uiText('gs.menu.cut', 'Cut')}</Button>
				{/if}
				<!-- Search label: Delete -->
				<Button id={prefix + 'delete'} class="btn-sm btn-ghost text-error" onclick={() => run('delete')}>{$uiText('common.delete', 'Delete')}</Button>
			{/if}
			<!-- Search label: Show automatically -->
			<Button id={prefix + 'auto'} class="btn-sm btn-ghost border-t border-base-300" aria-pressed={automatic}
				onclick={() => { automatic = !automatic; dismiss(); }}>{automatic ? '✓ ' : ''}{$uiText('ui.office_v1_2.show_automatically', 'Show automatically')}</Button>
		</div>
	{/if}
</div>

<style>
	[popover] :global(button:focus-visible) { outline: 2px solid currentColor; outline-offset: -2px; }
</style>
