<script lang="ts">
	import { getContext } from 'svelte';
	import { _ } from 'svelte-i18n';
	import WorkspaceIcon from '$lib/home-page/homepage-v1-0/workspace-icon.svelte';
	import ArrowBtn from '$lib/ui/tpl/arrow-btn.svelte';
	import IconButton from '$lib/ui/tpl/icon-btn.svelte';
	import type { SystemToolView } from './disk-usage-model';
	import { SYSTEM_NAVIGATION_HISTORY, type SystemNavigationHistory } from './navigation-history.svelte';
	import { systemTools } from './tool-catalog';

	let { disabled = false, onhomepageforward }: { disabled?: boolean; onhomepageforward?: () => void } = $props();
	const history = getContext<SystemNavigationHistory>(SYSTEM_NAVIGATION_HISTORY);
	const id = $props.id();
	let controls: HTMLDivElement;
	const backPage = $derived(history.backPage);
	const forwardPage = $derived(history.forwardPage);
	const homeLabel = $derived($_('system.go_to_system_tools' /* Go to System Tools */));
	const backLabel = $derived(backPage === undefined
		? $_('system.go_back' /* Go back */)
		: $_('system.go_back_to_page' /* Go back to {page} */, { values: { page: $_(pageTitleKey(backPage)) } }));
	const forwardLabel = $derived(forwardPage === undefined
		? $_('system.go_forward' /* Go forward */)
		: $_('system.go_forward_to_page' /* Go forward to {page} */, { values: { page: $_(pageTitleKey(forwardPage)) } }));
	const homeTitle = $derived(`${homeLabel} (Alt+Home)`);
	const backTitle = $derived(`${backLabel} (Alt+Left)`);
	const forwardTitle = $derived(`${forwardLabel} (Alt+Right)`);
	const homeDisabled = $derived(disabled || history.current === null);
	const backDisabled = $derived(disabled || backPage === undefined);

	function pageTitleKey(page: SystemToolView | 'homepage'): string {
		switch (page) {
			case 'homepage': return 'system.homepage';
			case 'quick-scan': return 'quick_scan';
			case 'recent-changes': return 'recent_changes';
			default: return systemTools.find((tool) => tool.id === page)?.titleKey ?? 'system_tools';
		}
	}

	function goHome(): void {
		if (!homeDisabled) history.open(null);
	}

	function goForward(): void {
		if (onhomepageforward) onhomepageforward();
		else history.move(1);
	}

	function handleKeydown(event: KeyboardEvent): void {
		if (!event.altKey || event.ctrlKey || event.metaKey || event.shiftKey || event.defaultPrevented) return;
		if (event.key !== 'ArrowLeft' && event.key !== 'ArrowRight' && event.key !== 'Home') return;
		if (onhomepageforward && event.key !== 'ArrowRight') return;
		if (!controls || controls.closest('[inert]')) return;
		if (event.target instanceof Element && event.target.closest('[role="dialog"], [role="alertdialog"], dialog[open]')) return;
		event.preventDefault();
		if (disabled) return;
		if (event.key === 'Home') goHome();
		else if (event.key === 'ArrowRight') goForward();
		else history.move(-1);
	}
</script>

<svelte:window onkeydown={handleKeydown} />

<div bind:this={controls} class="flex items-center gap-1">
	{#if !onhomepageforward}
		<span title={homeDisabled ? homeTitle : undefined}>
			<IconButton id={`${id}-home`} label={homeLabel} title={homeTitle} aria-keyshortcuts="Alt+Home"
				disabled={homeDisabled} class={homeDisabled ? 'pointer-events-none' : ''} onclick={goHome}>
				<span class="text-xl"><WorkspaceIcon name="home" /></span>
			</IconButton>
		</span>
		<span title={backDisabled ? backTitle : undefined}>
			<ArrowBtn id={`${id}-back`} label={backLabel} title={backTitle} direction="left"
				aria-keyshortcuts="Alt+ArrowLeft" disabled={backDisabled} class={backDisabled ? 'pointer-events-none' : ''}
				onclick={() => history.move(-1)} />
		</span>
	{/if}
	{#if forwardPage !== undefined}
		<span title={disabled ? forwardTitle : undefined}>
			<ArrowBtn id={`${id}-forward`} label={forwardLabel} title={forwardTitle} direction="right"
				aria-keyshortcuts="Alt+ArrowRight" {disabled} class={disabled ? 'pointer-events-none' : ''}
				onclick={goForward} />
		</span>
	{/if}
</div>
