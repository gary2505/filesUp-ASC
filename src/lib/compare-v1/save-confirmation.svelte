<script lang="ts">
	import { _, tFallback as uiText } from '$lib/features/languages/i18n';
	import FileIcon from '$lib/ui/icons/file.svelte';
	import XIcon from '$lib/ui/icons/x.svelte';
	import Button from '$lib/ui/tpl/button.svelte';
	import CheckboxGroup from '$lib/ui/tpl/checkbox-group.svelte';
	import IconButton from '$lib/ui/tpl/icon-btn.svelte';
	import Popup from '$lib/ui/tpl/popup.svelte';
	import type { FileCompareStore } from './store.svelte';
	import type { Side } from './types';
	import { fileNameOf } from './utils';

	let value = $state<Partial<Record<Side, boolean>>>({ left: true, right: true });
	const title = $derived($uiText('diff.save.confirm', 'Save changes before closing?'));
	let { session: fileCompare }: { session: FileCompareStore } = $props();
	const description = $derived($uiText('diff.save.modified_files', 'The following files have unsaved changes.'));
	const items = $derived((fileCompare.closePrompt ?? []).flatMap((side) => {
		const file = fileCompare.side(side);
		return file && fileCompare.isDirty(side) ? [{ id: side, label: fileNameOf(file.path) }] : [];
	}));
	const selected = $derived(items.filter(({ id }) => value[id]).map(({ id }) => id));

	$effect(() => {
		if (fileCompare.closePrompt) value = { left: true, right: true };
	});
</script>

<Popup id="fc-save-confirm" {title} {description}
	bind:open={() => !!fileCompare.closePrompt, (open) => { if (!open) fileCompare.cancelLeave(); }}
	hideHeader closeOnOutside={false} closeOnInsideContextMenu={false} preventHorizontalScroll
	width="680px" layer={100} bodyBackground="#142135">
	<div class="fc-confirm-header" data-popup-drag-handle>
		<FileIcon size={44} title="" class="shrink-0 text-[#26a7ff]" />
		<h2 class="text-2xl font-semibold sm:text-3xl">{title}</h2>
		<IconButton id="fc-save-confirm-dismiss" label={$_('common.close')} class="ml-auto shrink-0"
			data-popup-no-drag="true" disabled={fileCompare.saving} onclick={() => fileCompare.cancelLeave()}>
			<XIcon title="" />
		</IconButton>
	</div>

	<div class="mb-4 mt-4 pl-1 sm:pl-14">
		{#if items.length}
			<CheckboxGroup id="fc-save-files" legend={description} {items} bind:value disabled={fileCompare.saving} />
			{#if fileCompare.mixedDocuments}
				<p class="mt-3 text-sm text-[#fecaca]">
					{$uiText('diff.mixed.close', 'Converted documents are saved in their original formats. The DOCX export may change formatting or omit Word-specific features.')}
				</p>
			{/if}
			{#if fileCompare.pdfComparison}
				<p class="mt-3 text-sm text-[#fecaca]">
					{$uiText('diff.pdf.close', 'Saving uses LibreOffice to rebuild the PDF from editable text. Choose a new PDF file to keep the original. Layout, images, forms, annotations and signatures may be lost.')}
				</p>
			{/if}
			<p class="mt-3 text-sm text-[#d0def2]">
				{$uiText('diff.save.unchecked', 'Unchecked changes will be discarded.')}
			</p>
		{/if}
		{#if fileCompare.saveError}
			<p class="mt-3 text-sm text-[#fecaca]" role="alert">{fileCompare.saveError}</p>
		{/if}
	</div>
	<div class="grid gap-2 border-t border-[#3d5476] pt-4 sm:grid-cols-3">
		<Button id="fc-save-selected" class="fc-confirm-primary" disabled={!selected.length || fileCompare.saving}
			onclick={() => void fileCompare.resolveLeave(selected)}>
			{$uiText('diff.save.selected', 'Save Selected')}
		</Button>
		<Button id="fc-discard-all" class="fc-confirm-secondary" disabled={fileCompare.saving}
			onclick={() => void fileCompare.resolveLeave([])}>
			{$uiText('diff.save.discard_all', 'Discard All')}
		</Button>
		<Button id="fc-save-cancel" class="fc-confirm-secondary" data-popup-initial-focus="true"
			disabled={fileCompare.saving} onclick={() => fileCompare.cancelLeave()}>
			{$_('common.cancel')}
		</Button>
	</div>
</Popup>

<style>
	:global(#fc-save-confirm.top-20) {
		top: 50%;
		translate: -50% -50%;
	}
	:global(#fc-save-confirm) {
		border: 1px solid #6d8bb6;
		background: #142135;
		color: #f7faff;
	}
	:global(#fc-save-confirm-overlay) {
		background: #081223a6;
		backdrop-filter: blur(3px);
	}
	:global(#fc-save-confirm-body) {
		padding: clamp(1rem, 4vw, 2rem);
	}
	.fc-confirm-header {
		display: flex;
		align-items: center;
		gap: 0.75rem;
	}
	:global(#fc-save-confirm .fc-confirm-primary) {
		background: #087bf0;
		border-color: #319bff;
		color: white;
	}
	:global(#fc-save-confirm .fc-confirm-secondary) {
		background: #1a2a41;
		border-color: #536f96;
		color: #f7faff;
	}
</style>
