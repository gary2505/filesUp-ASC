<!--
  FILE: src/lib/P3/Preview/render-mode-toggle.svelte
  Source / Preview / Split segmented control shown after the file name in the preview
  navbar (and the full-mode header). Pure presentation — mode state lives in P3-preview.

  USED BY: preview-toolbar.svelte, P3-preview.svelte (full-mode header)
-->
<script lang="ts">
	export type PreviewLayoutMode = 'source' | 'preview' | 'split';

	let {
		mode,
		onSelect,
		items = [
			{ value: 'source', label: 'Source', title: 'Source — editable text (default)' },
			{ value: 'preview', label: 'Preview', title: 'Preview — rendered document view' },
			{ value: 'split', label: 'Split', title: 'Split — source left, preview right (drag divider to resize)' }
		]
	}: {
		mode: PreviewLayoutMode;
		onSelect: (mode: PreviewLayoutMode) => void;
		/** Override for hosts with fewer modes (office docs: Source/Preview only). */
		items?: { value: PreviewLayoutMode; label: string; title: string }[];
	} = $props();
</script>

<div class="join shrink-0 ml-1" role="group" aria-label="Preview layout">
	{#each items as item (item.value)}
		<button
			type="button"
			class="join-item btn btn-xs min-h-0 h-6 px-2 text-[11px] leading-none {mode === item.value
				? 'btn-primary'
				: 'btn-ghost border-base-300'}"
			onclick={() => onSelect(item.value)}
			aria-pressed={mode === item.value}
			title={item.title}
		>
			{item.label}
		</button>
	{/each}
</div>
