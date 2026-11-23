<svelte:options runes={false} />

<script lang="ts">
	import { onDestroy } from 'svelte';
	import Button from '$lib/ui/tpl/button.svelte';
	import Input from '$lib/ui/tpl/input.svelte';
	import Select from '$lib/ui/tpl/select.svelte';
	import Popup from '$lib/ui/tpl/popup.svelte';
	import CheckboxGroup from '$lib/ui/tpl/checkbox-group.svelte';
	import OfficePage from './office-page.svelte';
	import OfficeSource from './office-source.svelte';
	import OfficeStatus from './office-status.svelte';
	import { OfficeClientError } from './office-client';
	import OfficeCompatButton from './office-compat-button.svelte';
	import SaveRiskDialog from './save-risk-dialog.svelte';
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
	let copyPath = workspace.path.replace(/\.[^.\\/]+$/, '-copy.docx');
	let copyFormat = 'docx';
	let copyOptions: Partial<Record<'semantic', boolean>> = {};
	const copyOptionItems = [
		{
			id: 'semantic' as const,
			label: 'Regenerate supported content',
			description: 'Allow a semantic copy after reviewing compatibility losses.'
		}
	];
	let showCopy = false;
	let showReview = false;
	let showDiscard = false;
	let showEditor = true;
	let editorRoot: HTMLDivElement;
	let pageView: OfficePage | undefined;
	let copyAssessment: SaveAssessment | null = null;
	let copyRequest: SaveRequest | null = null;
	const formats = [
		{ value: 'docx', label: 'DOCX' },
		{ value: 'odt', label: 'ODT' },
		{ value: 'doc', label: 'DOC (limited)' }
	];
	$: selected = snapshot.paragraphs.find((p) => p.id === snapshot.selected);
	$: pendingDraft = snapshot.draft !== (selected?.text ?? '');
	let publishedToolbarKey = '';
	let publishedStatusKey = '';
	$: publishToolbarActions(snapshot, showEditor, pendingDraft, layout, exposeToolbar);
	$: publishStatusBar(snapshot, layout, viewMode, zoom, fit, pageIndex, pageCount, exposeToolbar);

	function publishToolbarActions(snap: OfficeSnapshot, editorOpen: boolean, draft: boolean, currentLayout: OfficeLayoutMode, exposed: boolean): void {
		if (!exposed) { if (toolbarActions) toolbarActions = null; publishedToolbarKey = ''; return; }
		const key = JSON.stringify([snap.busy, !!snap.info?.modified, !!snap.info?.canUndo, !!snap.info?.canRedo, editorOpen, draft, currentLayout]);
		if (key === publishedToolbarKey) return;
		publishedToolbarKey = key;
		toolbarActions = buildToolbarActions(snap, editorOpen, draft, currentLayout);
	}
	function publishStatusBar(snap: OfficeSnapshot, currentLayout: OfficeLayoutMode, mode: OfficeDocViewMode, currentZoom: number, currentFit: boolean, index: number, count: number, exposed: boolean): void {
		if (!exposed) { if (statusBar) statusBar = null; publishedStatusKey = ''; return; }
		const key = JSON.stringify([snap.busy, snap.status, snap.error, snap.info?.findings, !!snap.info?.capabilities.renderPages, currentLayout, mode, currentZoom, currentFit, index, count]);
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
			busy: snap.busy,
			modified: !!(snap.info?.modified || draft),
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
	function offerCopy(): void {
		copyFormat = snapshot.info?.format === 'odt' ? 'odt' : 'docx';
		copyPath = workspace.path.replace(/\.[^.\\/]+$/, `-copy.${copyFormat}`);
		// CRITICAL for future agents: a refused DOCX save never opts the user
		// into reconstruction. Regeneration requires their explicit checkbox.
		copyOptions = snapshot.info?.format === 'docx' ? {} : { semantic: true };
		showCopy = true;
	}
	async function requestSave(): Promise<void> {
		if (snapshot.info?.format === 'doc' && snapshot.info.modified) { offerCopy(); return; }
		try { await workspace.saveOriginal(); }
		catch (error) {
			if (error instanceof OfficeClientError && error.code === 'preservation-risk') offerCopy();
			else throw error;
		}
	}
	async function reviewCopy(): Promise<void> {
		const result = await workspace.assessCopy(
			copyPath,
			copyFormat as OfficeFormat,
			!!copyOptions.semantic
		);
		copyRequest = result.request;
		copyAssessment = result.assessment;
		showCopy = false;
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
	aria-label="Office document editor"
>
	{#if !exposeToolbar}
	<div class="flex flex-wrap items-center gap-2 border-b border-base-300 p-2">
		<span class="min-w-0 flex-1 truncate text-sm font-medium" title={workspace.path}
			>{workspace.path.split(/[\\/]/).pop()}{snapshot.info?.modified || pendingDraft
				? ' •'
				: ''}</span
		>
		<Button
			id="office-toggle-editor"
			aria-pressed={showEditor}
			onclick={toggleEditor}>Edit text</Button
		>
		<Button
			id="office-undo"
			disabled={snapshot.busy || (!snapshot.info?.canUndo && !pendingDraft)}
			onclick={() => run(workspace.history('undo'))}>Undo</Button
		>
		<Button
			id="office-redo"
			disabled={snapshot.busy || !snapshot.info?.canRedo || pendingDraft}
			onclick={() => run(workspace.history('redo'))}>Redo</Button
		>
		<Button
			id="office-save"
			class="btn-primary"
			disabled={snapshot.busy}
			onclick={() => run(requestSave())}>Save</Button
		>
		<Button id="office-copy" disabled={snapshot.busy} onclick={() => (showCopy = true)}
			>Save copy…</Button
		>
		<Button
			id="office-discard"
			disabled={snapshot.busy || (!snapshot.info?.modified && !pendingDraft)}
			onclick={() => (showDiscard = true)}>Discard…</Button
		>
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
				title="Fit document to width"
				onclick={fitToWidth}>Fit</Button
			>
			<Button
				id="office-zoom-reset"
				title="Reset zoom to 100%"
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

<Popup
	id="office-copy-dialog"
	bind:open={showCopy}
	title="Save a document copy"
	description="Choose the new file path and format."
>
	<label class="mb-1 block text-sm" for="office-copy-path">New file path</label>
	<Input id="office-copy-path" bind:value={copyPath} initialFocus />
	<div class="mt-3">
		<Select
			id="office-copy-format"
			items={formats}
			bind:value={copyFormat}
			ariaLabel="Copy format"
			onchange={(format) => {
				copyPath = copyPath.replace(/\.[^.\\/]+$/, `.${format}`);
			}}
		/>
	</div>
	<div class="mt-3">
		<CheckboxGroup
			id="office-copy-options"
			legend="Compatibility"
			items={copyOptionItems}
			bind:value={copyOptions}
		/>
	</div>
	<p class="mt-2 text-xs text-base-content/60">
		The destination must be new. Conversion requires a compatibility review.
	</p>
	<div class="mt-4 flex justify-end">
		<Button
			id="office-review-copy"
			disabled={snapshot.busy || !copyPath.trim()}
			onclick={() => run(reviewCopy())}>Review copy</Button
		>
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
	title="Discard document edits?"
	description="Discard the in-memory edits and reopen the original file."
>
	<p class="text-sm">Unsaved document changes will be discarded.</p>
	<div class="mt-4 flex justify-end gap-2">
		<Button id="office-discard-cancel" onclick={() => (showDiscard = false)}>Keep editing</Button>
		<Button
			id="office-discard-confirm"
			class="btn-error"
			disabled={snapshot.busy}
			onclick={() => {
				showDiscard = false;
				run(workspace.discard());
			}}>Discard edits</Button
		>
	</div>
</Popup>
