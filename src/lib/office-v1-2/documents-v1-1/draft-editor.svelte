<script lang="ts">
	import { onDestroy, onMount } from 'svelte';
	import { tFallback as uiText } from '$lib/features/languages/i18n';
	import Button from '$lib/ui/tpl/button.svelte';
	import ContextMenu from '$lib/ui/tpl/contex-menu.svelte';
	import ChevronDown from '$lib/ui/icons/chevron-down.svelte';
	import CodeEditor from '$lib/P3/Preview/code-editor.svelte';
	import OfficePage from '../office-page.svelte';
	import type { DocumentDraft } from './drafts.svelte';

	let { tab, onsave }: { tab: DocumentDraft; onsave: (chooseFormat: boolean) => void } = $props();
	const id = $props.id();
	let editor: CodeEditor | undefined = $state();
	let root: HTMLDivElement;
	let officePage = $state(0);
	let loadError = $state('');
	let menuOpen = $state(false);
	let menuAnchor = $state<HTMLButtonElement | null>(null);
	const workspace = $derived(tab.office);
	const office = $derived(workspace?.state);
	const loading = $derived(tab.kind !== 'text' && !tab.files);
	const status = $derived({
		clean: '',
		unsaved: $uiText('ui.documents.draft_unsaved', 'Unsaved'),
		saving: $uiText('ui.documents.draft_saving', 'Saving…'),
		saved: $uiText('ui.documents.draft_saved', 'Draft saved'),
		failed: $uiText('ui.documents.draft_save_failed', 'Save failed')
	}[tab.status]);

	onMount(() => {
		editor?.focusEditor();
		if (tab.textView) editor?.restorePosition(tab.textView);
		tab.readTextView = () => editor?.viewPosition();
		officePage = tab.officeView?.page ?? 0;
		tab.readOfficePage = () => officePage;
		void tab.prepare().catch((error) => { loadError = String(error); });
	});

	onDestroy(() => {
		tab.textView = tab.readTextView?.() ?? tab.textView;
		tab.readTextView = undefined;
		tab.officeView = { ...tab.officeView, page: officePage };
		tab.readOfficePage = undefined;
		void tab.flush();
	});

	function keys(event: KeyboardEvent) {
		if (event.defaultPrevented || !root?.contains(document.activeElement)
			|| !(event.ctrlKey || event.metaKey) || event.key.toLowerCase() !== 's') return;
		event.preventDefault();
		onsave(event.shiftKey);
	}
</script>

<svelte:window onkeydown={keys} />

<div bind:this={root} class="flex min-h-0 flex-1 flex-col bg-base-100 text-base-content" role="region"
	aria-label={tab.name}
	onfocusout={(event) => {
		if (!(event.relatedTarget instanceof Node) || !event.currentTarget.contains(event.relatedTarget)) {
			void tab.flush();
		}
	}}>
	<div class="flex flex-wrap items-center gap-2 border-b border-base-300 px-3 py-1">
		<span class="mr-auto text-sm font-medium">{tab.format.toUpperCase()}</span>
		{#if workspace}
			<Button id={id + '-undo'} disabled={tab.locked || !$office?.info?.canUndo}
				onclick={() => void workspace.history('undo').catch(() => {})}>{$uiText('recent.undo', 'Undo')}</Button>
			<Button id={id + '-redo'} disabled={tab.locked || !$office?.info?.canRedo}
				onclick={() => void workspace.history('redo').catch(() => {})}>{$uiText('common.redo', 'Redo')}</Button>
		{/if}
		<Button id={id + '-file'} disabled={loading || tab.locked || !!loadError}
			aria-haspopup="dialog" aria-expanded={menuOpen}
			onclick={(event) => {
				event.currentTarget.focus();
				menuAnchor = event.currentTarget;
				menuOpen = true;
			}}>
			{$uiText('ui.documents.draft_file', 'File')} <ChevronDown title="" />
		</Button>
	</div>

	<div class="relative min-h-0 flex-1 overflow-hidden" inert={tab.locked}>
		{#if loadError}
			<p class="p-3 text-error" role="alert">{loadError}</p>
		{:else if loading || (tab.kind === 'office' && !$office?.info)}
			<p class="p-3 text-sm" role="status">{$uiText('diff.status.loading', 'Loading…')}</p>
		{:else if workspace && $office?.info}
			{#if $office.info.capabilities.renderPages}
				<OfficePage {workspace} revision={$office.info.revision} epoch={$office.epoch}
					editable={$office.info.capabilities.editText} bind:pageIndex={officePage} focusOnMount />
			{:else}
				<p class="p-3 text-error" role="alert">{$uiText('ui.documents.draft_office_preview_unavailable', 'This document could not be rendered for editing.')}</p>
			{/if}
		{:else if tab.kind === 'pdf' && tab.files}
			{#await import('$lib/features/pdf-js-v2/components/pdf-v2-workspace.svelte')}
				<p class="p-3 text-sm" role="status">{$uiText('diff.status.loading', 'Loading…')}</p>
			{:then { default: PdfWorkspace }}
				<PdfWorkspace filePath={tab.files.source} showCloseButton={false}
					draft={{ initial: tab.pdfView, onchange: (view, changed) => tab.setPdf(view, changed) }} />
			{:catch error}
				<p class="p-3 text-error" role="alert">{String(error)}</p>
			{/await}
		{:else if tab.kind === 'text'}
			<CodeEditor bind:this={editor} content={tab.text} fileExtension={tab.format} readOnly={tab.locked}
				onChange={(value, boundary) => tab.setText(value, boundary)} onSave={() => onsave(false)} />
		{/if}
	</div>

	<div class="flex min-h-7 items-center gap-2 border-t border-base-300 px-3 text-xs">
		<span role="status" title={tab.status === 'saved' ? $uiText('ui.documents.draft_saved_tooltip',
			'Saved locally for recovery. Use Save As to choose a filename and location.') : undefined}>{status}</span>
		{#if tab.status === 'failed'}
			<Button id={id + '-retry'} class="btn-xs" onclick={() => void tab.autosave.flush()}>
				{$uiText('ui.documents.draft_retry', 'Retry')}
			</Button>
		{/if}
		{#if tab.error || $office?.error}<span class="text-error" role="alert">{tab.error || $office?.error}</span>{/if}
	</div>
</div>

<ContextMenu id={id + '-file-menu'} bind:open={menuOpen} anchorEl={menuAnchor}
	title={$uiText('ui.documents.draft_file', 'File')} closeLabel={$uiText('common.close', 'Close')}
	quickLabel={$uiText('ui.documents.draft_file_actions', 'File actions')} dropdown
	items={[
		{ id: 'save', label: $uiText('diff.toolbar.save', 'Save') },
		{ id: 'save-as', label: $uiText('ui.documents.draft_save_as', 'Save As…') }
	]}
	onAction={(action) => onsave(action === 'save-as')} />
