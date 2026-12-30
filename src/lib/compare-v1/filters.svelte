<!-- src/lib/compare-v1/filters.svelte
     What the comparison is allowed to ignore. It opens as a popup under the toolbar button.
     A filter only changes what counts as a difference: the files are always shown as they are.
     SEARCH: "file compare filters" -->
<script lang="ts">
	import { _ } from '$lib/features/languages/i18n';
	import Button from '$lib/ui/tpl/button.svelte';
	import CheckboxGroup from '$lib/ui/tpl/checkbox-group.svelte';
	import Popup from '$lib/ui/tpl/popup.svelte';
	import Select from '$lib/ui/tpl/select.svelte';
	import { useComparison } from './store.svelte';
	import type { Whitespace } from './types';
	import { activeFilterCount } from './utils';

	const fileCompare = useComparison();

	type Toggle = 'lineEndings' | 'case' | 'emptyLines';

	interface Props {
		open: boolean;
		/** The toolbar button the popup opens under. */
		anchor: HTMLElement | null;
	}

	let { open = $bindable(false), anchor }: Props = $props();

	const toggleLabels: Record<Toggle, string> = {
		lineEndings: 'diff.filters.lineEndings',
		case: 'diff.filters.case',
		emptyLines: 'diff.filters.emptyLines'
	};

	let toggles = $derived.by(() =>
		(Object.keys(toggleLabels) as Toggle[]).map((id) => ({ id, label: $_(toggleLabels[id]) }))
	);
	let toggleValue = $derived.by(() => ({
		lineEndings: fileCompare.options.ignoreLineEndings,
		case: fileCompare.options.ignoreCase,
		emptyLines: fileCompare.options.ignoreEmptyLines
	}));
	let whitespaceItems = $derived.by(() => [
		{ value: 'none', label: $_('diff.filters.whitespace.none') },
		{ value: 'trim', label: $_('diff.filters.whitespace.trim') },
		{ value: 'all', label: $_('diff.filters.whitespace.all') }
	]);
	let active = $derived(activeFilterCount(fileCompare.options));

	function onToggle(id: string, checked: boolean): void {
		if (id === 'lineEndings') fileCompare.setOptions({ ignoreLineEndings: checked });
		else if (id === 'case') fileCompare.setOptions({ ignoreCase: checked });
		else fileCompare.setOptions({ ignoreEmptyLines: checked });
	}
</script>

<!-- Search label: Comparison filters -->
<Popup
	id="fc-filters"
	title={$_('diff.filters.title')}
	bind:open
	anchorEl={anchor}
	placement="below-end"
	hideHeader
	compact
	width="280px"
	bodyScrollY={false}
>
	<div class="flex flex-col gap-3">
		<!-- Search label: Whitespace -->
		<Select
			id="fc-filters-whitespace"
			ariaLabel={$_('diff.filters.whitespace')}
			items={whitespaceItems}
			value={fileCompare.options.ignoreWhitespace}
			onchange={(value) => fileCompare.setOptions({ ignoreWhitespace: value as Whitespace })}
		/>
		<!-- Search label: Ignore in the comparison -->
		<CheckboxGroup
			id="fc-filters-toggles"
			legend={$_('diff.filters.legend')}
			items={toggles}
			value={toggleValue}
			onchange={onToggle}
		/>
		<p class="fc-filters-state" aria-live="polite">
			<!-- Search label: {count} active filters -->
			{active ? $_('diff.filters.active', { values: { count: active } }) : $_('diff.filters.exact')}
		</p>
		<!-- Search label: Reset -->
		<Button
			id="fc-filters-reset"
			disabled={active === 0}
			onclick={() => fileCompare.resetOptions()}
		>
			{$_('diff.filters.reset')}
		</Button>
	</div>
</Popup>

<style>
	.fc-filters-state {
		margin: 0;
		color: oklch(var(--bc) / 0.6);
	}
</style>
