<!--
═══════════════════════════════════════════════════════════════════════════════
FILE: src/lib/features/pdf-workspace/components/pdf-toolbar.svelte
═══════════════════════════════════════════════════════════════════════════════

USED BY:
  - src/lib/features/pdf-workspace/pdf-workspace.svelte

PURPOSE:
  Compact top bar for the PDF workspace.
  Keeps visible PDF controls minimal: pages rail toggle, nav, filename, zoom, save-adjacent actions.

TRIGGER:
  - Mounted inside PdfWorkspace for PDF previews

FUNCTIONS:
  - pickPreset
  - onDocClick
  - onDocKeydown

CRITICAL:
  - Toolbar must stay compact and job-first
  - Zoom behavior reuses the existing PdfZoomController memory model
  - Visible controls should not grow into a ribbon-style toolbar
═══════════════════════════════════════════════════════════════════════════════
-->
<script lang="ts">
	import { tFallback as uiText } from '$lib/features/languages/i18n';
	import ConverterEntry from '$lib/file-converter/converter-v1-0/entry.svelte';
	import LockStatus from '$lib/office-v1-2/lock-status.svelte';
	import PanelCloseButton from '$lib/features/panels/panel-close-button.svelte';
	import { p3Actions } from '$lib/P3/Preview/stores/p3.store';
	import type { PdfZoomController } from '$lib/P3/Preview/use-pdf-zoom.svelte.ts';
	import type { Snippet } from 'svelte';
	import { PDF_ZOOM_DROPDOWN } from '$lib/P3/Preview/use-pdf-zoom.svelte.ts';
	import PdfColorMiniPalette from './pdf-color-mini-palette.svelte';
	import type { PdfAnnotationTool } from '../types/pdf-annotations';

	const ANNOTATION_STROKE_PRESETS = $derived([
		{ label: 'S', width: 0.003, title: $uiText("ui.copy.thin_annotation_stroke" /* Thin annotation stroke */, "Thin annotation stroke") },
		{ label: 'M', width: 0.006, title: $uiText("ui.copy.medium_annotation_stroke" /* Medium annotation stroke */, "Medium annotation stroke") },
		{ label: 'L', width: 0.01, title: $uiText("ui.copy.thick_annotation_stroke" /* Thick annotation stroke */, "Thick annotation stroke") }
	] as const);

	interface Props {
		path: string;
		pdfZoom: PdfZoomController;
		showThumbnails: boolean;
		isOrganizerActive: boolean;
		annotationTool: PdfAnnotationTool;
		annotationStyleTarget: PdfAnnotationTool;
		annotationColor: string;
		annotationStrokeWidth: number;
		annotationCount: number;
		canUndoAnnotations: boolean;
		canRedoAnnotations: boolean;
		onChangeAnnotationColor: (color: string) => void;
		onChangeAnnotationStrokeWidth: (strokeWidth: number) => void;
		onToggleThumbnails: () => void;
		onToggleOrganizer: () => void;
		onToggleAnnotate: () => void;
		onToggleBoxAnnotate: () => void;
		onToggleInkAnnotate: () => void;
		onToggleStrikeoutAnnotate: () => void;
		onToggleRedactionAnnotate: () => void;
		onToggleNoteAnnotate: () => void;
		onToggleStampAnnotate: () => void;
		onToggleSignatureAnnotate: () => void;
		onToggleUnderlineAnnotate: () => void;
		onUndoAnnotations: () => void;
		onRedoAnnotations: () => void;
		onClearAnnotations: () => void;
		onSaveCopy: () => void;
		onSaveProtectedCopy: () => void;
		onExportAnnotations: () => void;
		onReveal: () => void;
		onOpenExternally: () => void;
		onOpenNewWindow: () => void;
		onReload: () => void;
		onClose?: () => void;
		readOnly?: boolean;
		leading?: Snippet;
	}

	let {
		readOnly = false,
		path,
		pdfZoom,
		showThumbnails,
		isOrganizerActive,
		annotationTool,
		annotationStyleTarget,
		annotationColor,
		annotationStrokeWidth,
		annotationCount,
		canUndoAnnotations,
		canRedoAnnotations,
		onChangeAnnotationColor,
		onChangeAnnotationStrokeWidth,
		onToggleThumbnails,
		onToggleOrganizer,
		onToggleAnnotate,
		onToggleBoxAnnotate,
		onToggleInkAnnotate,
		onToggleStrikeoutAnnotate,
		onToggleRedactionAnnotate,
		onToggleNoteAnnotate,
		onToggleStampAnnotate,
		onToggleSignatureAnnotate,
		onToggleUnderlineAnnotate,
		onUndoAnnotations,
		onRedoAnnotations,
		onClearAnnotations,
		onSaveCopy,
		onSaveProtectedCopy,
		onExportAnnotations,
		onReveal,
		onOpenExternally,
		onOpenNewWindow,
		onReload,
		onClose,
		leading
	}: Props = $props();

	const filename = $derived(path.split(/[\/\\]/).pop() ?? '');
	let showZoomMenu = $state(false);
	let zoomBtnEl: HTMLButtonElement | null = $state(null);
	let zoomMenuEl: HTMLDivElement | null = $state(null);
	let showAnnotationPalette = $state(false);
	let annotationColorBtnEl: HTMLButtonElement | null = $state(null);
	let annotationPaletteAnchorRect = $state<{ left: number; bottom: number } | null>(null);

	function pickPreset(preset: typeof PDF_ZOOM_DROPDOWN[number]): void {
		pdfZoom.setPreset(preset, path);
		showZoomMenu = false;
	}

	// 🔍 SEARCH: "pdf toolbar appearance controls" - compact palette/stroke controls for whichever annotation tool is currently armed.
	// CRITICAL for next agent:
	// 1) Keep the color/stroke controls tied to the active annotation tool so the toolbar stays compact.
	// 2) The mini palette anchors to the swatch button and stores custom colors through its own storage key.
	// 3) No-op anchor rewrites must be ignored or Svelte can treat palette-open sync as a self-updating effect loop.
	// 4) Do-not-break rule: this must stay lightweight and avoid turning the PDF bar into a ribbon.
	function updateAnnotationPaletteAnchor(): void {
		const rect = annotationColorBtnEl?.getBoundingClientRect();
		if (!rect) {
			if (annotationPaletteAnchorRect !== null) {
				annotationPaletteAnchorRect = null;
			}
			return;
		}

		const nextAnchorRect = { left: rect.left, bottom: rect.bottom };
		if (
			annotationPaletteAnchorRect &&
			annotationPaletteAnchorRect.left === nextAnchorRect.left &&
			annotationPaletteAnchorRect.bottom === nextAnchorRect.bottom
		) {
			return;
		}

		annotationPaletteAnchorRect = nextAnchorRect;
	}

	function toggleAnnotationPalette(): void {
		if (showAnnotationPalette) {
			showAnnotationPalette = false;
			return;
		}
		updateAnnotationPaletteAnchor();
		showAnnotationPalette = true;
	}

	function onDocClick(event: MouseEvent): void {
		if (!showZoomMenu) return;
		if (zoomMenuEl?.contains(event.target as Node)) return;
		if (zoomBtnEl?.contains(event.target as Node)) return;
		showZoomMenu = false;
	}

	function onDocKeydown(event: KeyboardEvent): void {
		if (showZoomMenu && event.key === 'Escape') {
			showZoomMenu = false;
			event.stopPropagation();
		}
	}

	$effect(() => {
		if (!showAnnotationPalette) return;
		updateAnnotationPaletteAnchor();
	});
</script>

<svelte:window onclick={onDocClick} onkeydown={onDocKeydown} />

<div class="flex items-center justify-between gap-2 border-b bg-base-200 px-3 py-2 shrink-0 min-w-0">
	<div class="flex min-w-0 items-center gap-1">
		{@render leading?.()}
		<!-- 🔍 SEARCH: "pdf toolbar x always visible" - annotation/save buttons clip at narrow widths
		     instead of pushing the trailing ✕ outside the panel/window (same pattern as pdf-v2 toolbar) -->
		<div class="flex min-w-0 items-center gap-1 overflow-hidden">
		<button
			class="btn btn-xs btn-ghost"
			class:btn-active={showThumbnails}
			onclick={onToggleThumbnails}
			title={$uiText("ui.pdf_workspace.toggle_page_thumbnails" /* Toggle page thumbnails */, "Toggle page thumbnails")}
			aria-label={$uiText("ui.pdf_workspace.toggle_page_thumbnails" /* Toggle page thumbnails */, "Toggle page thumbnails")}
		>
			☰
		</button>
		{#if readOnly}
			<LockStatus readOnly="possible" />
		{:else}
		<button
			class="btn btn-xs btn-ghost"
			class:btn-active={isOrganizerActive}
			onclick={onToggleOrganizer}
			title={$uiText("ui.pdf_workspace.toggle_organizer_mode" /* Toggle organizer mode */, "Toggle organizer mode")}
			aria-label={$uiText("ui.pdf_workspace.toggle_organizer_mode" /* Toggle organizer mode */, "Toggle organizer mode")}
		>
			⇄
		</button>
		<button
			class="btn btn-xs btn-ghost"
			class:btn-active={annotationTool === 'highlight'}
			onclick={onToggleAnnotate}
			title={$uiText("ui.pdf_workspace.toggle_highlight_mode" /* Toggle highlight mode */, "Toggle highlight mode")}
			aria-label={$uiText("ui.pdf_workspace.toggle_highlight_mode" /* Toggle highlight mode */, "Toggle highlight mode")}
		>
			🖍
		</button>
		<button
			class="btn btn-xs btn-ghost"
			class:btn-active={annotationTool === 'box'}
			onclick={onToggleBoxAnnotate}
			title={$uiText("ui.pdf_workspace.toggle_box_mode" /* Toggle box mode */, "Toggle box mode")}
			aria-label={$uiText("ui.pdf_workspace.toggle_box_mode" /* Toggle box mode */, "Toggle box mode")}
		>
			▭
		</button>
		<button
			class="btn btn-xs btn-ghost"
			class:btn-active={annotationTool === 'ink'}
			onclick={onToggleInkAnnotate}
			title={$uiText("ui.pdf_workspace.toggle_ink_mode" /* Toggle ink mode */, "Toggle ink mode")}
			aria-label={$uiText("ui.pdf_workspace.toggle_ink_mode" /* Toggle ink mode */, "Toggle ink mode")}
		>
			〰
		</button>
		<button
			class="btn btn-xs btn-ghost"
			class:btn-active={annotationTool === 'underline'}
			onclick={onToggleUnderlineAnnotate}
			title={$uiText("ui.pdf_workspace.toggle_underline_mode" /* Toggle underline mode */, "Toggle underline mode")}
			aria-label={$uiText("ui.pdf_workspace.toggle_underline_mode" /* Toggle underline mode */, "Toggle underline mode")}
		>
			U
		</button>
		<button
			class="btn btn-xs btn-ghost"
			class:btn-active={annotationTool === 'strikeout'}
			onclick={onToggleStrikeoutAnnotate}
			title={$uiText("ui.pdf_workspace.toggle_strikeout_mode" /* Toggle strikeout mode */, "Toggle strikeout mode")}
			aria-label={$uiText("ui.pdf_workspace.toggle_strikeout_mode" /* Toggle strikeout mode */, "Toggle strikeout mode")}
		>
			S
		</button>
		<button
			class="btn btn-xs btn-ghost"
			class:btn-active={annotationTool === 'redaction'}
			onclick={onToggleRedactionAnnotate}
			title={$uiText("ui.pdf_workspace.toggle_redaction_mode" /* Toggle redaction mode */, "Toggle redaction mode")}
			aria-label={$uiText("ui.pdf_workspace.toggle_redaction_mode" /* Toggle redaction mode */, "Toggle redaction mode")}
		>
			█
		</button>
		<button
			class="btn btn-xs btn-ghost"
			class:btn-active={annotationTool === 'note'}
			onclick={onToggleNoteAnnotate}
			title={$uiText("ui.pdf_workspace.toggle_note_mode" /* Toggle note mode */, "Toggle note mode")}
			aria-label={$uiText("ui.pdf_workspace.toggle_note_mode" /* Toggle note mode */, "Toggle note mode")}
		>
			📝
		</button>
		<button
			class="btn btn-xs btn-ghost"
			class:btn-active={annotationTool === 'stamp'}
			onclick={onToggleStampAnnotate}
			title={$uiText("ui.pdf_workspace.toggle_stamp_mode" /* Toggle stamp mode */, "Toggle stamp mode")}
			aria-label={$uiText("ui.pdf_workspace.toggle_stamp_mode" /* Toggle stamp mode */, "Toggle stamp mode")}
		>
			🏷
		</button>
		<button
			class="btn btn-xs btn-ghost"
			class:btn-active={annotationTool === 'signature'}
			onclick={onToggleSignatureAnnotate}
			title={$uiText("ui.pdf_workspace.toggle_signature_mode" /* Toggle signature mode */, "Toggle signature mode")}
			aria-label={$uiText("ui.pdf_workspace.toggle_signature_mode" /* Toggle signature mode */, "Toggle signature mode")}
		>
			✍
		</button>
		{#if annotationStyleTarget !== 'none'}
			<button
				bind:this={annotationColorBtnEl}
				class="btn btn-xs btn-ghost gap-1 px-2"
				onclick={toggleAnnotationPalette}
				title={$uiText("ui.pdf_workspace.annotation_color" /* Annotation color */, "Annotation color")}
				aria-label={$uiText("ui.pdf_workspace.annotation_color" /* Annotation color */, "Annotation color")}
			>
				<span
					class="h-3 w-3 rounded-full border border-base-300 shadow-sm"
					style={`background:${annotationColor};`}
				></span>
				<span class="text-[10px] uppercase opacity-70">{$uiText("ui.common.color", "Color")}</span>
			</button>
		{/if}
		{#if annotationStyleTarget !== 'none' && annotationStyleTarget !== 'note'}
			<div class="ml-0.5 flex items-center gap-0.5">
				{#each ANNOTATION_STROKE_PRESETS as preset (preset.width)}
					<button
						class="btn btn-xs h-6 min-h-6 px-1.5 font-mono"
						class:btn-primary={Math.abs(annotationStrokeWidth - preset.width) < 0.0001}
						class:btn-ghost={Math.abs(annotationStrokeWidth - preset.width) >= 0.0001}
						onclick={() => onChangeAnnotationStrokeWidth(preset.width)}
						title={preset.title}
						aria-label={preset.title}
					>
						{preset.label}
					</button>
				{/each}
			</div>
		{/if}
		<button
			class="btn btn-xs btn-ghost"
			onclick={onUndoAnnotations}
			disabled={!canUndoAnnotations}
			title={$uiText("ui.pdf_workspace.undo_annotation_change" /* Undo annotation change */, "Undo annotation change")}
			aria-label={$uiText("ui.pdf_workspace.undo_annotation_change" /* Undo annotation change */, "Undo annotation change")}
		>
			↶
		</button>
		<button
			class="btn btn-xs btn-ghost"
			onclick={onRedoAnnotations}
			disabled={!canRedoAnnotations}
			title={$uiText("ui.pdf_workspace.redo_annotation_change" /* Redo annotation change */, "Redo annotation change")}
			aria-label={$uiText("ui.pdf_workspace.redo_annotation_change" /* Redo annotation change */, "Redo annotation change")}
		>
			↷
		</button>
		<button
			class="btn btn-xs btn-ghost"
			onclick={onClearAnnotations}
			disabled={annotationCount <= 0}
			title={$uiText("ui.pdf_workspace.clear_annotations" /* Clear annotations */, "Clear annotations")}
			aria-label={$uiText("ui.pdf_workspace.clear_annotations" /* Clear annotations */, "Clear annotations")}
		>
			🧹
		</button>
		<button
			class="btn btn-xs"
			onclick={onSaveCopy}
			title={$uiText("ui.pdf_workspace.save_a_copy_of_this_pdf" /* Save a copy of this PDF */, "Save a copy of this PDF")}
			aria-label={$uiText("ui.pdf_workspace.save_a_copy_of_this_pdf" /* Save a copy of this PDF */, "Save a copy of this PDF")}
		>
			{$uiText("ui.pdf_workspace.save_copy" /* Save copy */, "Save copy")}
		</button>
		<button
			class="btn btn-xs btn-ghost"
			onclick={onSaveProtectedCopy}
			title={$uiText("ui.pdf_workspace.save_a_protected_pdf_copy" /* Save a protected PDF copy */, "Save a protected PDF copy")}
			aria-label={$uiText("ui.pdf_workspace.save_a_protected_pdf_copy" /* Save a protected PDF copy */, "Save a protected PDF copy")}
		>
			🔒
		</button>
		<button
			class="btn btn-xs btn-ghost"
			onclick={onExportAnnotations}
			disabled={annotationCount <= 0}
			title={$uiText("ui.pdf_workspace.save_annotations_to_pdf" /* Save annotations to PDF */, "Save annotations to PDF")}
			aria-label={$uiText("ui.pdf_workspace.save_annotations_to_pdf" /* Save annotations to PDF */, "Save annotations to PDF")}
		>
			💾
		</button>
		{/if}
		</div>

		<ConverterEntry {path} />
		<!-- filename stays outside the overflow-hidden zone so its hover tooltip keeps working -->
		<div class="relative min-w-0 flex-1 group">
			<span class="block w-full max-w-[20ch] truncate text-sm cursor-default">{filename}</span>
			<div class="absolute left-0 top-full z-50 mt-1 hidden max-w-xs min-w-max break-all rounded border border-base-300 bg-base-100 px-2.5 py-1.5 text-xs shadow-md pointer-events-none group-hover:block">
				{path}
			</div>
		</div>
	</div>

	<div class="flex min-w-0 items-center gap-1">
		<!-- zoom block: min-w-0 + shrinkable label (truncate) instead of rigid min-w-[96px] -->
		<div class="flex min-w-0 items-stretch rounded border border-transparent text-xs transition-colors hover:border-base-300">
			<button
				class="btn btn-xs btn-ghost rounded-sm border-r border-base-300 px-2 disabled:opacity-40"
				onclick={() => pdfZoom.stepZoom(-1, path)}
				disabled={pdfZoom.preset.pct !== undefined && pdfZoom.preset.pct <= 50}
				title={$uiText("ui.pdf_workspace.zoom_out" /* Zoom out */, "Zoom out")}
			>
				−
			</button>

			<div class="relative flex min-w-0 items-center" bind:this={zoomMenuEl}>
				<button
					bind:this={zoomBtnEl}
					class="btn btn-xs btn-ghost shrink min-w-0 w-[96px] justify-between gap-1 rounded-none border-r border-base-300 px-2"
					onclick={(event) => {
						event.stopPropagation();
						showZoomMenu = !showZoomMenu;
					}}
					title={$uiText("ui.common.zoom_presets", "Zoom presets")}
					aria-label={$uiText("ui.common.zoom_presets", "Zoom presets")}
				>
					<span class="tabular-nums truncate">{pdfZoom.label}</span>
					<svg class="h-3 w-3 shrink-0 opacity-60" viewBox="0 0 12 7" fill="none" stroke="currentColor" stroke-width="1.8" stroke-linecap="round">
						<polyline points="1,1 6,6 11,1" />
					</svg>
				</button>

				{#if showZoomMenu}
					<div class="absolute left-0 top-full z-[200] mt-1 min-w-[130px] rounded-md border border-base-300 bg-base-100 py-1 shadow-lg">
						{#each PDF_ZOOM_DROPDOWN as preset (preset.hash + preset.label)}
							<button
								class="w-full whitespace-nowrap px-3 py-1 text-left text-xs hover:bg-base-200 {preset.hash === pdfZoom.hash && preset.label === pdfZoom.label ? 'font-semibold text-primary' : ''}"
								onclick={() => pickPreset(preset)}
							>
								{preset.label}
							</button>
							{#if preset.label === 'Actual size'}
								<div class="mx-2 my-0.5 h-px bg-base-300"></div>
							{/if}
						{/each}
					</div>
				{/if}
			</div>

			<button
				class="btn btn-xs btn-ghost rounded-sm px-2 disabled:opacity-40"
				onclick={() => pdfZoom.stepZoom(1, path)}
				disabled={pdfZoom.preset.pct !== undefined && pdfZoom.preset.pct >= 400}
				title={$uiText("ui.pdf_workspace.zoom_in" /* Zoom in */, "Zoom in")}
			>
				+
			</button>
		</div>

		<!-- trailing actions; ✕ moved to its own root-level pinned group below -->
		<div class="flex shrink-0 items-center gap-1">
			<button class="btn btn-xs" onclick={onOpenNewWindow} title={$uiText("ui.pdf_workspace.open_in_new_mdi_window" /* Open in new MDI window */, "Open in new MDI window")}>📱</button>
			<button class="btn btn-xs" onclick={onOpenExternally} title={$uiText("preview.toolbar.openDefaultApp", "Open with default app")}>🔗</button>
			<button class="btn btn-xs" onclick={onReveal} title={$uiText("preview.toolbar.revealTitle", "Show in file manager")}>📁</button>
			<button class="btn btn-xs" onclick={onReload} title={$uiText("preview.toolbar.reload", "Reload")}>🔄</button>
		</div>
	</div>

	<!-- 🔍 SEARCH: "pdf toolbar pinned close button" - ✕ must be a root-level shrink-0 child.
	     DaisyUI .btn is flex-shrink:0, so buttons inside a shrinking group overflow the group box
	     and, flush-right, exit the window. Pinned after the shrinking groups it always fits. -->
	{#if onClose}
		<PanelCloseButton onclick={onClose} />
	{/if}
</div>

<PdfColorMiniPalette
	title={$uiText("ui.pdf_workspace.annotation_color" /* Annotation color */, "Annotation color")}
	storageKey="filesup:pdf-annotation-colors"
	currentColor={annotationColor}
	onchange={(color) => onChangeAnnotationColor(color)}
	open={showAnnotationPalette}
	anchorRect={annotationPaletteAnchorRect}
	onclose={() => {
		showAnnotationPalette = false;
	}}
	zIndex={240}
/>
