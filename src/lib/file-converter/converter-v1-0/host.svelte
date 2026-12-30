<script lang="ts">
	import { onMount } from 'svelte';
	import ContextMenu from '$lib/ui/tpl/contex-menu.svelte';
	import Popup from '$lib/ui/tpl/popup.svelte';
	import { _ } from 'svelte-i18n';
	import { converter } from './store.svelte';
	import { formatLabel } from './formats';

	const id = $props.id();
	let open = $derived(!!converter.menu);
	let targets = $derived(converter.commonTargets(converter.menu?.paths ?? []));
	let items = $derived([
		...targets.map((format) => ({ id: format, label: formatLabel(format) })),
		{ id: 'more-options', label: $_('converter.moreOptions'), separatorBefore: targets.length > 0 }
	]);
	onMount(() => converter.start());
</script>

<!-- Search label: Convert to (menu title), Close format menu (close aria), Conversion actions (quick label) -->
<ContextMenu
	id={`${id}-targets`}
	{open}
	title={$_('converter.convertTo')}
	closeLabel={$_('converter.closeFormatMenu')}
	quickLabel={$_('converter.quickActions')}
	anchorEl={converter.menu?.anchorEl}
	point={converter.menu?.point}
	{items}
	layer={230}
	onAction={(action) => {
		const menu = converter.menu;
		const selected = targets.find((target) => target === action);
		converter.menu = null;
		if (!menu) return;
		menu.onSelect?.();
		if (action === 'more-options') {
			converter.open(menu.optionsInPreview ? 'popup' : 'panel', menu.paths);
		} else if (selected) {
			converter.quick(menu.paths, selected);
		}
	}}
	onClose={() => (converter.menu = null)}
/>

{#if converter.view === 'popup'}
	<!-- Search label: File Converter (popup title) -->
	<Popup
		id={`${id}-options`}
		title={$_('converter.panel')}
		width="640px"
		maxHeight={750}
		compact
		resizable
		fullscreenable
		bodyScrollY={false}
		trapFocus={false}
		layer={230}
		bodyClass="min-h-0 p-0"
		onClose={() => (converter.view = null)}
	>
		{#await import('./panel.svelte')}
			<p class="p-4 text-sm" role="status">{$_('converter.loading')}</p>
		{:then { default: ConverterPanel }}
			<ConverterPanel embedded />
		{:catch}
			<p class="p-4 text-sm text-error" role="alert">{$_('converter.loadError')}</p>
		{/await}
	</Popup>
{/if}
