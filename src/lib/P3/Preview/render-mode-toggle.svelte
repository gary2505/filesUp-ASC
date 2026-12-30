<!--
  FILE: src/lib/P3/Preview/render-mode-toggle.svelte
  Source / Preview / Split segmented control shown after the file name in the preview
  navbar (and the full-mode header). Pure presentation — mode state lives in P3-preview.

  USED BY: preview-toolbar.svelte, P3-preview.svelte (full-mode header)
-->
<script lang="ts">
	import { _ } from 'svelte-i18n';

	export type PreviewLayoutMode = 'source' | 'preview' | 'split';

	// Search label: Source | Preview | Split (button captions)
	const LABEL_KEY: Record<PreviewLayoutMode, string> = {
		source: 'preview.layout.source',
		preview: 'preview.layout.preview',
		split: 'preview.layout.split'
	};

	let {
		mode,
		onSelect,
		items = [{ value: 'source' }, { value: 'preview' }, { value: 'split' }]
	}: {
		mode: PreviewLayoutMode;
		onSelect: (mode: PreviewLayoutMode) => void;
		/** Override for hosts with fewer modes (office docs: Source/Preview only). `titleKey`
		 *  replaces the default tooltip key `preview.layout.<value>Title`. */
		items?: { value: PreviewLayoutMode; titleKey?: string }[];
	} = $props();

	function tooltipKey(item: { value: PreviewLayoutMode; titleKey?: string }): string {
		return item.titleKey ?? `preview.layout.${item.value}Title`;
	}
</script>

<!-- Search label: Preview layout (group aria-label) -->
<div class="join shrink-0 ml-1" role="group" aria-label={$_('preview.layout.aria')}>
	{#each items as item (item.value)}
		<!-- Search label (tooltip): Source — editable text (default) | Preview — rendered document view | Split — source left, preview right (drag divider to resize) -->
		<button
			type="button"
			class="join-item btn btn-xs min-h-0 h-6 px-2 text-[11px] leading-none {mode === item.value
				? 'btn-primary'
				: 'btn-ghost border-base-300'}"
			onclick={() => onSelect(item.value)}
			aria-pressed={mode === item.value}
			title={$_(tooltipKey(item))}
		>
			{$_(LABEL_KEY[item.value])}
		</button>
	{/each}
</div>
