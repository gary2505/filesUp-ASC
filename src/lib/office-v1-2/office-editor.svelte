<svelte:options runes={false} />

<script lang="ts">
	import { tFallback as uiText } from '$lib/features/languages/i18n';
	import { onDestroy } from 'svelte';
	import Button from '$lib/ui/tpl/button.svelte';
	import Popup from '$lib/ui/tpl/popup.svelte';
	import OfficePage from './office-page.svelte';
	import OfficeSource from './office-source.svelte';
	import OfficeStatus from './office-status.svelte';
	import { OfficeClientError } from './office-client';
	import OfficeCompatButton from './office-compat-button.svelte';
	import OfficeSaveCopy from './office-save-copy.svelte';
	import SaveRiskDialog from './save-risk-dialog.svelte';
	import LockStatus from './lock-status.svelte';
	import type { OfficeSnapshot, OfficeWorkspace } from './office-workspace';
	import type {
		OfficeDocViewMode,
		OfficeFormat,
		OfficeLayoutMode,
		OfficeStatusBarState,
		OfficeToolbarActions,
		SaveAssessment,
		SaveRequest
	} from './office-types';
	export let workspace: OfficeWorkspace;
	/** When true the editor drops its own chrome row and publishes the actions to the host navbar. */
	export let exposeToolbar = false;
	export let sectionsOpen = false;
	/** Bound upward: live office actions for the host navbar (P3 preview toolbar). */
	export let toolbarActions: OfficeToolbarActions | null = null;
	/** Bound upward: status/page/zoom state for the host bottom status bar (P3). */
	export let statusBar: OfficeStatusBarState | null = null;
	/** Rendered pages vs extracted plain text (navbar Source/Preview toggle). */
	let layout: OfficeLayoutMode = 'preview';
	/** Page layout inside the rendered preview (status-bar Normal/Single/Two control). */
	let viewMode: OfficeDocViewMode = 'normal';
	/** Page zoom state, bound into OfficePage; controls live in the host status bar. */
	let zoom = 1;
	let fit = true;
	/** Page navigation, bound into OfficePage; page control lives in the host status bar. */
	let pageIndex = 0;
	let pageCount = 0;
	let snapshot: OfficeSnapshot;
	const unsubscribe = workspace.state.subscribe((value) => (snapshot = value));
	onDestroy(unsubscribe);
	// Clear the host navbar/status-bar bindings before teardown so no stale state survives.
	onDestroy(() => {
		toolbarActions = null;
		statusBar = null;
	});
	let showCopy = false;
	let showReview = false;
	let showDiscard = false;
	let confirmCleanup = false;
	let cleanupError = false;

	async function removeLock() {
		const token = snapshot.cleanupToken;
		if (!token) return;
		confirmCleanup = false;
		cleanupError = false;
		try {
			await workspace.client.cleanup(token);
		} catch {
			cleanupError = true;
		}
	}
	let showEditor = true;
	let editorRoot: HTMLDivElement;
	let pageView: OfficePage | undefined;
	let copyAssessment: SaveAssessment | null = null;
	let copyRequest: SaveRequest | null = null;
	$: selected = snapshot.paragraphs.find((p) => p.id === snapshot.selected);
	$: pendingDraft = snapshot.draft !== (selected?.text ?? '');
	let publishedToolbarKey = '';
	let publishedStatusKey = '';
	$: publishToolbarActions(snapshot, showEditor, pendingDraft, layout, exposeToolbar);
	$: publishStatusBar(snapshot, layout, viewMode, zoom, fit, pageIndex, pageCount, exposeToolbar);

	function publishToolbarActions(snap: OfficeSnapshot, editorOpen: boolean, draft: boolean, currentLayout: OfficeLayoutMode, exposed: boolean): void {
		if (!exposed) { if (toolbarActions) toolbarActions = null; publishedToolbarKey = ''; return; }
		const key = JSON.stringify([snap.readOnly, snap.cleanupToken, snap.busy, workspace.isDirty, !!snap.info?.canUndo, !!snap.info?.canRedo, editorOpen, draft, currentLayout]);
		if (key === publishedToolbarKey) return;
		publishedToolbarKey = key;
		toolbarActions = buildToolbarActions(snap, editorOpen, draft, currentLayout);
	}
	function publishStatusBar(snap: OfficeSnapshot, currentLayout: OfficeLayoutMode, mode: OfficeDocViewMode, currentZoom: number, currentFit: boolean, index: number, count: number, exposed: boolean): void {
		if (!exposed) { if (statusBar) statusBar = null; publishedStatusKey = ''; return; }
		const key = JSON.stringify([snap.busy, snap.status, snap.error, snap.originalFindingCount, snap.info?.findings, !!snap.info?.capabilities.renderPages, currentLayout, mode, currentZoom, currentFit, index, count]);
		if (key === publishedStatusKey) return;
		publishedStatusKey = key;
		statusBar = buildStatusBar(snap, currentLayout, mode, currentZoom, currentFit, index, count);
	}

	function run(promise: Promise<unknown>): void {
		void promise.catch(() => {});
	}
	// Args double as the reactive dependencies of the $: publish below — legacy
	// Svelte only tracks identifiers referenced directly in the statement.
	function buildToolbarActions(
		snap: OfficeSnapshot,
		editorOpen: boolean,
		draft: boolean,
		currentLayout: OfficeLayoutMode
	): OfficeToolbarActions {
		return {
			readOnly: snap.readOnly,
			reviewLock: snap.cleanupToken ? () => (confirmCleanup = true) : undefined,
			busy: snap.busy,
			modified: workspace.isDirty,
			resolveClose: async (choice) => {
				if (choice === 'save') await workspace.saveOriginal();
				else await workspace.discard();
				return !workspace.isDirty;
			},
			canUndo: !snap.busy && !!(snap.info?.canUndo || draft),
			canRedo: !snap.busy && !!snap.info?.canRedo && !draft,
			canDiscard: !snap.busy && !!(snap.info?.modified || draft),
			editorOpen,
			toggleEditor,
			undo: () => run(workspace.history('undo')),
			redo: () => run(workspace.history('redo')),
			save: () => run(requestSave()),
			saveCopy: () => (showCopy = true),
			discard: () => (showDiscard = true),
			layout: currentLayout,
			setLayout: (next: OfficeLayoutMode) => (layout = next)
		};
	}
	function buildStatusBar(
		snap: OfficeSnapshot,
		currentLayout: OfficeLayoutMode,
		mode: OfficeDocViewMode,
		currentZoom: number,
		currentFit: boolean,
		index: number,
		count: number
	): OfficeStatusBarState {
		return {
			busy: snap.busy,
			status: snap.status || 'Ready',
			error: snap.error,
			clearError: () => workspace.clearError(),
			originalFindingCount: snap.originalFindingCount,
			findings: snap.info?.findings ?? [],
			renderPages: !!snap.info?.capabilities.renderPages,
			layout: currentLayout,
			viewMode: mode,
			zoom: currentZoom,
			fit: currentFit,
			pageIndex: index,
			pageCount: count,
			setPage: (next: number) => {
				pageIndex = Math.max(0, Math.min(Math.max(0, pageCount - 1), next));
			},
			setViewMode: (mode: OfficeDocViewMode) => (viewMode = mode),
			setZoom,
			fitToWidth,
			navigateKey: (event: KeyboardEvent) => pageView?.navigateKey(event) ?? false
		};
	}
	function setZoom(value: number): void {
		fit = false;
		zoom = Math.min(2, Math.max(0.5, value));
	}
	function fitToWidth(): void {
		fit = true;
	}
	function toggleEditor(): void {
		if (layout === 'source') { layout = 'preview'; showEditor = true; }
		else showEditor = !showEditor;
	}
	// The copy dialog (office-save-copy.svelte) owns the destination defaults; it mounts
	// fresh each time showCopy flips true, so every open starts from the current source.
	async function requestSave(): Promise<void> {
		if (snapshot.readOnly) return;
		if (snapshot.info?.format === 'doc' && snapshot.info.modified) {
			showCopy = true;
			return;
		}
		try {
			await workspace.saveOriginal();
		} catch (error) {
			if (error instanceof OfficeClientError && error.code === 'preservation-risk') showCopy = true;
			else throw error;
		}
	}
	async function reviewCopy(destination: string, format: OfficeFormat, semantic: boolean): Promise<void> {
		const result = await workspace.assessCopy(destination, format, semantic);
		copyRequest = result.request;
		copyAssessment = result.assessment;
		showReview = true;
	}
	async function commitCopy(accept: boolean): Promise<void> {
		if (!copyRequest || !copyAssessment) return;
		await workspace.saveCopy(copyRequest, copyAssessment, accept);
		showReview = false;
	}
	function keys(event: KeyboardEvent): void {
		if (!editorRoot?.contains(document.activeElement)) return;
		if (layout === 'preview' && pageView?.navigateKey(event)) return;
		if (!(event.ctrlKey || event.metaKey)) return;
		if (event.key.toLowerCase() === 's') {
			event.preventDefault();
			run(requestSave());
		}
	}
</script>

<svelte:window on:keydown={keys} />
<div
	bind:this={editorRoot}
	class="flex h-full min-h-0 flex-col bg-base-100 text-base-content"
	role="region"
	aria-label={$uiText("ui.office_v1_2.office_document_editor" /* Office document editor */, "Office document editor")}
>
	{#if !exposeToolbar}
	<div class="flex flex-wrap items-center gap-2 border-b border-base-300 p-2">
		<span class="min-w-0 flex-1 truncate text-sm font-medium" title={workspace.path}
			>{workspace.path.split(/[\\/]/).pop()}{snapshot.info?.modified || pendingDraft
				? ' •'
				: ''}</span
		>
		{#if snapshot.readOnly}
			<LockStatus readOnly={snapshot.readOnly} review={snapshot.cleanupToken ? () => (confirmCleanup = true) : undefined} />
		{:else}
		<Button
			id="office-toggle-editor"
			aria-pressed={showEditor}
			onclick={toggleEditor}>{$uiText("preview.toolbar.office.editText", "Edit text")}</Button
		>
		<Button
			id="office-undo"
			disabled={snapshot.busy || (!snapshot.info?.canUndo && !pendingDraft)}
			onclick={() => run(workspace.history('undo'))}>{$uiText("recent.undo", "Undo")}</Button
		>
		<Button
			id="office-redo"
			disabled={snapshot.busy || !snapshot.info?.canRedo || pendingDraft}
			onclick={() => run(workspace.history('redo'))}>{$uiText("common.redo", "Redo")}</Button
		>
		{/if}
		<Button
			id="office-save"
			class="btn-primary"
			disabled={snapshot.busy || !!snapshot.readOnly}
			onclick={() => run(requestSave())}>{$uiText("diff.toolbar.save", "Save")}</Button
		>
		{#if !snapshot.readOnly}
		<Button id="office-copy" disabled={snapshot.busy} onclick={() => (showCopy = true)}
			>{$uiText("preview.toolbar.office.saveCopy", "Save copy…")}</Button
		>
		<Button
			id="office-discard"
			disabled={snapshot.busy || (!snapshot.info?.modified && !pendingDraft)}
			onclick={() => (showDiscard = true)}>{$uiText("preview.toolbar.office.discard", "Discard…")}</Button
		>
		{/if}
	</div>
	{/if}
	{#if cleanupError}
		<div class="alert alert-warning text-sm" role="alert">
			<p>{$uiText('office.lock.cleanupFailed', 'Could not remove the lock or reopen the file. Please try reopening the file.')}</p>
		</div>
	{/if}
	<div class="flex min-h-0 flex-1 overflow-hidden">
		{#if layout === 'source'}
			{#if snapshot.info}
				<OfficeSource {workspace} revision={snapshot.info.revision} epoch={snapshot.epoch} count={snapshot.info.paragraphCount} {zoom} onSave={() => run(requestSave())} />
			{/if}
		{:else if snapshot.info?.capabilities.renderPages}
			<OfficePage
				bind:this={pageView}
				saveCopy={() => (showCopy = true)}
				odt={snapshot.info.format === 'odt' && !workspace.docxAsOdt}
				canEditPages={!snapshot.readOnly && snapshot.info.capabilities.editText}
				{workspace}
				editable={showEditor && !!snapshot.info?.capabilities.editText}
				revision={snapshot.info.revision}
				epoch={snapshot.epoch}
				bind:zoom
				bind:fit
				{viewMode}
				bind:pageIndex
				bind:pageCount
				navInStatusBar={exposeToolbar}
				{sectionsOpen}
			/>
		{/if}

	</div>
	<!-- Bottom row (standalone hosting only): the P3 status bar owns status + zoom there. -->
	{#if !exposeToolbar}
	<div class="flex min-h-6 items-center gap-2 border-t border-base-300 px-3 py-1 text-xs text-base-content/60">
		<div class="min-w-0 flex-1">
			<OfficeStatus id="office-status-standalone" status={snapshot.status || 'Ready'} error={snapshot.error} busy={snapshot.busy} onDismiss={() => workspace.clearError()} />
		</div>
		<div class="mr-1 flex shrink-0 items-center">
			<OfficeCompatButton
				id="office-compat-standalone"
				originalFindingCount={snapshot.originalFindingCount}
				findings={snapshot.info?.findings ?? []}
			/>
		</div>
		<div class="flex shrink-0 items-center gap-1">
			<Button
				id="office-zoom-out"
				disabled={zoom <= 0.5}
				onclick={() => setZoom(zoom - 0.1)}>−</Button
			>
			<Button
				id="office-page-fit"
				class={fit ? 'btn-primary' : ''}
				aria-pressed={fit}
				title={$uiText("preview.docView.fitTitle", "Fit document to width")}
				onclick={fitToWidth}>{$uiText("preview.docView.fit", "Fit")}</Button
			>
			<Button
				id="office-zoom-reset"
				title={$uiText("ui.office_v1_2.reset_zoom_to_100" /* Reset zoom to 100% */, "Reset zoom to 100%")}
				onclick={() => setZoom(1)}>{Math.round(zoom * 100)}%</Button
			>
			<Button
				id="office-zoom-in"
				disabled={zoom >= 2}
				onclick={() => setZoom(zoom + 0.1)}>+</Button
			>
		</div>
	</div>
	{/if}
</div>

<!-- 🔍 SEARCH: "office save copy dialog" - destination/warning logic lives in office-save-copy.svelte;
     mount fresh per open so defaults always reflect the current source document. -->
{#if showCopy}
<OfficeSaveCopy
	bind:open={showCopy}
	path={workspace.path}
	findings={snapshot.info?.findings ?? []}
	sourceFormat={snapshot.info?.format}
	onreview={(destination, format, semantic) => run(reviewCopy(destination, format, semantic))}
/>
{/if}
<Popup
	id="office-lock-dialog"
	bind:open={confirmCleanup}
	title={$uiText('office.lock.removeTitle', 'Remove the LibreOffice/OpenOffice lock?')}
	description={$uiText('office.lock.confirm', 'Confirm that the document is closed on all devices. Removing an active lock could cause lost edits.')}
>
	<div class="mt-4 flex justify-end gap-2">
		<Button id="office-keep-lock" onclick={() => (confirmCleanup = false)}>{$uiText('office.lock.keep', 'Keep lock')}</Button>
		<Button id="office-remove-lock" class="btn-error" onclick={removeLock}>{$uiText('office.lock.remove', 'Remove lock and reopen')}</Button>
	</div>
</Popup>

<SaveRiskDialog
	bind:open={showReview}
	assessment={copyAssessment}
	saving={snapshot.busy}
	onconfirm={(accept) => run(commitCopy(accept))}
/>
<Popup
	id="office-discard-dialog"
	bind:open={showDiscard}
	title={$uiText("ui.office_v1_2.discard_document_edits" /* Discard document edits? */, "Discard document edits?")}
	description={$uiText("ui.office_v1_2.discard_the_in_memory_edits_and_reopen_the_original_fi" /* Discard the in-memory edits and reopen the original file. */, "Discard the in-memory edits and reopen the original file.")}
>
	<p class="text-sm">{$uiText("ui.office_v1_2.unsaved_document_changes_will_be_discarded" /* Unsaved document changes will be discarded. */, "Unsaved document changes will be discarded.")}</p>
	<div class="mt-4 flex justify-end gap-2">
		<Button id="office-discard-cancel" onclick={() => (showDiscard = false)}>{$uiText("ui.office_v1_2.keep_editing" /* Keep editing */, "Keep editing")}</Button>
		<Button
			id="office-discard-confirm"
			class="btn-error"
			disabled={snapshot.busy}
			onclick={() => {
				showDiscard = false;
				run(workspace.discard());
			}}>{$uiText("ui.office_v1_2.discard_edits" /* Discard edits */, "Discard edits")}</Button
		>
	</div>
</Popup>
