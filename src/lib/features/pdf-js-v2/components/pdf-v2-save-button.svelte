<!--
FILE: src/lib/features/pdf-js-v2/components/pdf-v2-save-button.svelte
USED BY: pdf-v2-toolbar.svelte
PURPOSE: Save icon + chevron dropdown for PDF save actions.
         Only visible when hasChanges=true.
LAYOUT:
  [💾 ▾]  — split button; left = quick Save, right ▾ = opens menu
  Menu:
    Save           — overwrite current PDF (pdf_reorder_pages + bake whiteouts via pdf_export_highlights)
    Save Copy…     — opens Save Copy modal (in-app, no native picker); PDF format bakes whiteouts too
    Close PDF      — last item; delegates to workspace onClose (same path as toolbar ✕)
-->
<script lang="ts">
	import { appNativeMessage } from "../../../../system-v1-0/native-messages";
	import { uiMessage } from '$lib/features/languages/i18n';
	import { tFallback as uiText } from '$lib/features/languages/i18n';
import { invoke } from '@tauri-apps/api/core';
import { pdfAccess } from '$lib/shared/document-lock';
import { llog } from '$lib/system/logging/llog';
import { validatePortableName } from '$lib/shared/namePolicy';
import { showSnackbar } from '$lib/features/ui/snackbar.store';
import { renderPageToPngBase64, type PDFDocumentProxy } from '../services/pdf-v2-loader';
import { pdf as pdfModule } from '$lib/settings/registry';
	import { buildWhiteoutExportInputs, buildTextExportInputs, pdfFontWarning, pdfTextSaveError } from '../services/pdf-annotation-io';
	import type { PdfAnnotationRect } from '../services/pdf-annotation-controller.svelte';
	import SaveCopyDialog from '$lib/ui/tpl/save-copy.svelte';
	import { SVG_ICON_PATHS } from '$lib/services/IconService/svgIcons';

// 🔍 SEARCH: "pdf-v2 save button props" - filePath + pageOrder + pdf needed for all save paths
// CRITICAL for next agent:
// 1) pageOrder = originalPageNumber values in current display order — fed directly to pdf_reorder_pages.
// 2) pdf proxy needed for TXT/PNG export (text extraction / canvas rendering).
// 3) hasChanges gates visibility of the whole button group.
// 4) Do NOT call pdf_reorder_pages if isSaving is true (double-click guard).
// 5) Save and Save Copy export visible text and whiteouts. Only Save clears committed overlays.
interface Props {
	filePath: string;
	revision?: string | null;
	hasChanges?: boolean;
	pageOrder?: number[];
	pdf?: PDFDocumentProxy | null;
	numPages?: number;
	exportAnnotations?: PdfAnnotationRect[];
	onAnnotationsSaved?: (bakedIds: string[]) => void;
	// 🔍 SEARCH: "pdf-v2 save copy open" - bindable; workspace sets true to open copy modal from outside (e.g. thumb context menu)
	openCopyModal?: boolean;
	onSaved?: () => void;
	// 🔍 SEARCH: "pdf-v2 close pdf menu" - last item in PDF options menu; same close path as the toolbar ✕
	onClose?: () => void;
}

let { filePath, revision = null, hasChanges = false, pageOrder = [], pdf = null, numPages = 0, exportAnnotations = [], onAnnotationsSaved, openCopyModal = $bindable(false), onSaved, onClose }: Props = $props();

// 🔍 SEARCH: "pdf-v2 save copy open effect" - watch bindable; open modal when parent sets it true
$effect(() => {
	if (openCopyModal) {
		handleOpenCopyModal();
		openCopyModal = false;
	}
});

// 🔍 SEARCH: "pdf-v2 save dropdown" - chevron open/close state
let dropOpen = $state(false);
// 🔍 SEARCH: "pdf-v2 save copy modal" - dialog open state; layout/drag/close live in tpl/save-copy.svelte
let copyModalOpen = $state(false);
// 🔍 SEARCH: "pdf-v2 save busy guard" - prevents double-click on either save path
let isSaving = $state(false);
let saveError = $state<string | null>(null);

type Format = 'PDF' | 'DOCX' | 'ODT' | 'PNG' | 'TXT';
let copyFormat = $state<Format>('PDF');

// Original file name without extension
let origName = $derived(filePath.split(/[\\/]/).pop()?.replace(/\.pdf$/i, '') ?? 'document');
// 🔍 SEARCH: "pdf-v2 copy name field" - user-editable name (no extension); extension appended on save
let copyName = $state('');
// 🔍 SEARCH: "pdf-v2 copy name checking" - true while async existence check is running on modal open
let nameChecking = $state(false);
let copyModalSaveError = $state<string | null>(null);
// 🔍 SEARCH: "pdf-v2 scan warning" - shown when TXT/DOCX/ODT detects scanned PDF (no extractable text)
// CRITICAL for next agent: both reset on modal close and format change to avoid stale state.
let scanWarning = $state(false);
let ocrFallback = $state<'none' | 'ocr' | 'bypass'>('none');

// 🔍 SEARCH: "pdf-v2 save recent folders" - last 5 used folders persisted via pdf module session
async function getRecentFolders(): Promise<string[]> {
	try {
		const sf = await pdfModule.loadSession();
		return ((sf.recentSaveFolders as string[]) ?? []).slice(0, 5);
	} catch { return []; }
}
async function addRecentFolder(folderPath: string) {
	const prev = (await getRecentFolders()).filter(f => f !== folderPath);
	pdfModule.saveSession({ recentSaveFolders: [folderPath, ...prev].slice(0, 5) });
}

let recentFolders = $state<string[]>([]);
// 🔍 SEARCH: "pdf-v2 known folders" - Desktop/Documents/Downloads resolved via Tauri path API on modal open
let knownFolders = $state<{ label: string; path: string }[]>([]);
// 🔍 SEARCH: "pdf-v2 user home" - user profile dir; used to shorten Recent folder labels
let userHome = $state('');
let origFolder = $derived(filePath.substring(0, Math.max(filePath.lastIndexOf('/'), filePath.lastIndexOf('\\'))));
let copyFolder = $state('');

// 🔍 SEARCH: "pdf-v2 same folder compare" - case-insensitive, trailing-separator-tolerant path equality
function sameFolder(a: string, b: string): boolean {
	const na = (a ?? '').replace(/[\\/]+$/, '').toLowerCase();
	const nb = (b ?? '').replace(/[\\/]+$/, '').toLowerCase();
	return !!na && na === nb;
}
// 🔍 SEARCH: "pdf-v2 recent folder short label" - strip user-home prefix; separators are KEPT
// CRITICAL for next agent: C:\Users\me\Documents → "Documents"; C:\Users\me\Documents\EB\Docs → "Documents\EB\Docs";
// folders outside the user home keep their full path. Full path always available via title tooltip.
function recentFolderLabel(folder: string): string {
	const home = userHome.replace(/[\\/]+$/, '');
	const f = folder.replace(/[\\/]+$/, '');
	if (home && f.length > home.length && f.toLowerCase().startsWith(home.toLowerCase())) {
		const rel = f.slice(home.length).replace(/^[\\/]/, '');
		return rel || (f.split(/[\\/]/).pop() || f);
	}
	return folder;
}
// 🔍 SEARCH: "pdf-v2 save-to path shortening" - home-relative; over 40 chars → ellipsis + last 40, single line
function saveToLabel(folder: string): string {
	let label = recentFolderLabel(folder);
	if (label.length > 40) label = `…${label.slice(-40)}`;
	return label;
}
// 🔍 SEARCH: "pdf-v2 known folders dedupe" - Original folder row + Recent rows win; never duplicate them
let knownFoldersVisible = $derived(
	knownFolders.filter(kf =>
		!sameFolder(kf.path, origFolder) &&
		!recentFolders.some(f => sameFolder(f, kf.path))
	)
);

// 🔍 SEARCH: "pdf-v2 copy name validation" - live OS name validation; blocks Save when not ok
// CRITICAL for next agent: validate the full filename including extension so reserved names like CON.pdf are caught
let nameValidation = $derived(validatePortableName(copyName.trim() + '.pdf', 'file'));
let nameError = $derived(
	!copyName.trim() ? 'Name cannot be empty.' :
	!nameValidation.ok ? (nameValidation.issues[0]?.message ?? 'Invalid name.') :
	null
);

// 🔍 SEARCH: "pdf-v2 copy name exists" - debounced live existence check of the destination file
// CRITICAL for next agent:
// 1) Runs while the user edits the name (or switches folder/format). initCopyName already guarantees
//    the auto-suggested "-Copy" slot is free, so opening never shows a false warning.
// 2) nameChecking guards the async auto-increment; the effect re-runs when it finishes.
// 3) The extension follows the selected format, matching handleSaveCopy's destPath.
// 4) Typing the original name back in the original folder correctly warns: that file IS the source.
// 5) Warning only (shown under the input via the template's nameWarning) — Save stays enabled.
let nameExists = $state(false);
let existsTimer: ReturnType<typeof setTimeout> | undefined;
$effect(() => {
	const name = copyName.trim();
	const folder = copyFolder;
	const ext = copyFormat.toLowerCase();
	const blocked = !name || !!nameError || nameChecking || !folder;
	clearTimeout(existsTimer);
	if (blocked) { nameExists = false; return; }
	existsTimer = setTimeout(() => {
		const sep = filePath.includes('\\') ? '\\' : '/';
		const destPath = `${folder}${sep}${name}.${ext}`;
		void invoke<boolean>('path_exists', { path: destPath })
			.then((exists) => { nameExists = exists; })
			.catch(() => { nameExists = false; });
	}, 400);
	return () => clearTimeout(existsTimer);
});

// 🔍 SEARCH: "pdf-v2 load known folders" - Desktop/Documents/Downloads via @tauri-apps/api/path
// CRITICAL for next agent: dynamic import so this only loads when modal opens (not at component init)
async function loadKnownFolders() {
	try {
		const { desktopDir, documentDir, downloadDir, homeDir } = await import('@tauri-apps/api/path');
		const results = await Promise.allSettled([desktopDir(), documentDir(), downloadDir(), homeDir()]);
		knownFolders = (
			[
				{ label: 'Desktop',   path: results[0].status === 'fulfilled' ? results[0].value : '' },
				{ label: 'Documents', path: results[1].status === 'fulfilled' ? results[1].value : '' },
				{ label: 'Downloads', path: results[2].status === 'fulfilled' ? results[2].value : '' },
			] as { label: string; path: string }[]
		).filter(f => !!f.path);
		userHome = results[3].status === 'fulfilled' ? results[3].value : '';
	} catch {
		knownFolders = [];
		userHome = '';
	}
}

// 🔍 SEARCH: "pdf-v2 copy name auto-increment" - finds first free [basename]-Copy[-N].pdf slot
// CRITICAL for next agent:
// 1) Start with "[basename]-Copy"; check path_exists; increment suffix until free.
// 2) nameChecking spinner shown during this check so user knows it's async.
// 3) All params are plain values, not reactive — no $effect needed, no loop risk.
async function initCopyName(folder: string, name: string, sep: string) {
	nameChecking = true;
	// Strip any existing "-Copy" or "-Copy-N" suffix so we always count from the base name.
	// e.g. "lease-Copy" → "lease", "lease-Copy-3" → "lease"
	const baseName = name.replace(/-Copy(-\d+)?$/i, '');
	let candidate = `${baseName}-Copy`;
	let n = 2;
	while (true) {
		const destPath = `${folder}${sep}${candidate}.pdf`;
		try {
			const exists = await invoke<boolean>('path_exists', { path: destPath });
			if (!exists) break;
		} catch {
			break; // if check fails, use the candidate as-is
		}
		candidate = `${baseName}-Copy-${n}`;
		n++;
		if (n > 99) break; // safety cap
	}
	copyName = candidate;
	nameChecking = false;
}

function toggleDrop(e: MouseEvent) {
	e.stopPropagation();
	dropOpen = !dropOpen;
}

function closeDrop() { dropOpen = false; }

// 🔍 SEARCH: "pdf-v2 save dropdown esc" - Esc closes only this dropdown, not the PDF preview
// CRITICAL for next agent:
// 1) Document CAPTURE listener (same pattern as pdf-preset-context-menu) — P3-preview's window
//    keydown listener is registered earlier, so a bubble-phase listener here would lose the race.
// 2) do-not-break rule: stopPropagation keeps P3-preview from closing the whole doc on this Esc.
$effect(() => {
	if (!dropOpen) return;
	function onDropEscape(e: KeyboardEvent): void {
		if (e.key !== 'Escape') return;
		e.stopPropagation();
		e.preventDefault();
		closeDrop();
	}
	document.addEventListener('keydown', onDropEscape, true);
	return () => document.removeEventListener('keydown', onDropEscape, true);
});

// 🔍 SEARCH: "pdf-v2 close pdf menu" - last menu item; keep closeDrop() first so menu state resets
function handleClosePdf() {
	closeDrop();
	onClose?.();
}

// 🔍 SEARCH: "pdf-v2 file print" | "pdf options print backend" - print must target the PDF file, never the app window.
// CRITICAL for next agent:
// 1) Use pdf_print_file so only the PDF document is sent to the OS print flow.
// 2) Do NOT call window.print() here or P2/P3 UI chrome is printed too.
// 3) Keep dropdown close first so menu state resets even if backend print fails.
async function handlePrintPdf() {
	closeDrop();
	if (!filePath) return;
	try {
		await invoke('pdf_print_file', { path: filePath });
		llog('V2S', 'PRINT_OK', filePath, 'pdf_print_file dispatched');
	} catch (e: any) {
		// CRITICAL for next agent: Tauri invoke() errors are plain strings, not Error objects.
		// Use string check first so ShellExecuteW/lpr error codes are not swallowed.
		const message = typeof e === 'string' ? e : (e?.message ?? 'Print failed');
		llog('V2S', 'PRINT_ERR', filePath, message);
		showSnackbar({ message, kind: 'error', timeoutMs: 3500 });
	}
}

// 🔍 SEARCH: "pdf-v2 quick save handler"
// CRITICAL for next agent: validate the file revision and commit page order and annotations
// together so a failed font check cannot leave a partially reordered PDF.
async function handleQuickSave() {
	if (isSaving) return;
	closeDrop();
	const snapshot = $state.snapshot(exportAnnotations);
	const whiteoutInputs = buildWhiteoutExportInputs(snapshot, null);
	const textAnnotations = buildTextExportInputs(snapshot, null);
	if (!pageOrder.length && !snapshot.length) {
		llog('V2S', 'SAVE_SKIP', filePath, 'no pageOrder and no whiteouts — nothing to save');
		return;
	}
	isSaving = true;
	saveError = null;
	try {
		/* LLOG-T:PG8X:start */ llog('V2S', 'SAVE_SEND', filePath, `T:PG8X order=[${pageOrder.join(',')}] len=${pageOrder.length} whiteouts=${whiteoutInputs.length}`); /* LLOG-T:PG8X:end */
		const expected = await pdfAccess(filePath);
		if (!expected || (revision && revision !== expected)) {
			throw new Error(uiMessage('office.lock.possible', 'File may be in use'));
		}
		let warning: string | undefined;
		if (snapshot.length) {
			const result = await invoke<{ substitutions: string[] }>('pdf_export_highlights', {
				path: filePath, annotations: whiteoutInputs, textAnnotations, destPath: filePath,
				revision: expected, order: pageOrder.length ? pageOrder : null
			});
			warning = pdfFontWarning(result.substitutions);
			onAnnotationsSaved?.(snapshot.filter(a => exportAnnotations.some(current =>
				current.id === a.id && JSON.stringify(current) === JSON.stringify(a))).map(a => a.id));
		} else {
			await invoke('pdf_reorder_pages', { path: filePath, order: pageOrder, revision: expected });
		}
		llog('V2S', 'SAVED', filePath, `pages=${pageOrder.length} whiteouts=${whiteoutInputs.length}`);
		onSaved?.();
		showSnackbar({ message: warning ?? uiMessage("ui.copy.pdf_saved" /* PDF saved */, "PDF saved"), kind: warning ? 'warning' : 'success', timeoutMs: warning ? 8000 : 2500 });
	} catch (e: any) {
		const textError = pdfTextSaveError(e);
		saveError = textError ?? (appNativeMessage(e?.message) || uiMessage("ui.copy.save_failed" /* Save failed */, "Save failed"));
		if (textError) showSnackbar({ message: textError, kind: 'error', timeoutMs: 8000 });
		llog('V2S', 'SAVE_ERR', filePath, saveError ?? '');
	} finally {
		isSaving = false;
	}
}

// 🔍 SEARCH: "pdf-v2 open copy modal" - initialises all modal state synchronously before showing
// CRITICAL for next agent: NO $effect used; all init happens here so there is zero reactive tracking.
function handleOpenCopyModal() {
	dropOpen = false;
	const folder = filePath.substring(0, Math.max(filePath.lastIndexOf('/'), filePath.lastIndexOf('\\')));
	const name   = filePath.split(/[\\/]/).pop()?.replace(/\.pdf$/i, '') ?? 'document';
	const sep    = filePath.includes('\\') ? '\\' : '/';
	copyFolder = folder;
	void getRecentFolders().then((all) => { recentFolders = all.filter(f => !sameFolder(f, folder)); });
	copyModalSaveError = null;
	scanWarning = false;
	ocrFallback = 'none';
	nameExists = false;
	copyModalOpen = true;
	void initCopyName(folder, name, sep);
	void loadKnownFolders();
}

// 🔍 SEARCH: "pdf-v2 choose folder picker" - uses rfd native picker via Tauri command
// CRITICAL for next agent: arg is suggestedPath (camelCase) — Tauri 2 silently drops snake_case args.
async function handleChooseFolder() {
	try {
		const selected = await invoke<string | null>('pick_folder_dialog', {
			suggestedPath: copyFolder || null
		});
		if (selected) copyFolder = selected;
	} catch (e) {
		llog('V2S', 'FOLDER_ERR', String(e), 'folder picker failed');
	}
}

function selectFolder(folder: string) {
	copyFolder = folder;
}

// 🔍 SEARCH: "pdf-v2 save copy format items" - all formats enabled; DOCX/ODT use pdf_save_docx / pdf_save_odt Tauri commands
// CRITICAL for next agent: labels stay English-only (pre-existing behavior); icons are filled-outline IconService paths.
const FORMAT_ITEMS: { value: Format; label: string; icon: string }[] = [
	{ value: 'PDF',  label: 'PDF — keep original format', icon: SVG_ICON_PATHS.pdf },
	{ value: 'PNG',  label: 'PNG — image per page',       icon: SVG_ICON_PATHS.image },
	{ value: 'TXT',  label: 'TXT — plain text',            icon: SVG_ICON_PATHS.file },
	{ value: 'DOCX', label: 'DOCX — Word document',        icon: SVG_ICON_PATHS.file },
	{ value: 'ODT',  label: 'ODT — OpenDocument',          icon: SVG_ICON_PATHS.file },
];

// 🔍 SEARCH: "pdf-v2 scan detection" - checks first page for extractable text to detect scanned PDFs
async function isPageScanned(pageNum: number): Promise<boolean> {
	if (!pdf) return false;
	const page = await pdf.getPage(pageNum);
	const tc = await page.getTextContent();
	const text = (tc.items as any[]).map((item: any) => item.str ?? '').filter(Boolean).join('');
	page.cleanup();
	return text.trim().length < 20;
}

// 🔍 SEARCH: "pdf-v2 extract page text" - shared helper for TXT/DOCX/ODT; OCR path renders page to PNG then calls ocr_image_base64_detailed
// CRITICAL for next agent:
// 1) ocr_image_base64_detailed is Windows-only; throws "ocr_unsupported_platform" on other OS.
// 2) Paragraph detection uses median Δy gap: gap > 1.6× median → double newline (new paragraph).
// 3) Lines within a paragraph are joined with single \n; paragraphs separated by \n\n.
async function extractPageText(pageNum: number, useOcr: boolean): Promise<string> {
	if (!pdf) return '';
	if (useOcr) {
		const b64 = await renderPageToPngBase64(pdf, pageNum);
		const result = await invoke<{ text: string; lines: { text: string; y: number; height: number }[] }>(
			'ocr_image_base64_detailed', { base64Data: b64 }
		);
		return reconstructParagraphs(result.lines);
	}
	const page = await pdf.getPage(pageNum);
	const tc = await page.getTextContent();
	// 🔍 SEARCH: "pdf-v2 pdfjs paragraph reconstruction" - group pdf.js text items into lines then paragraphs by Δy
	const items = (tc.items as any[]).filter((item: any) => item.str?.trim());
	if (items.length === 0) { page.cleanup(); return ''; }
	// pdf.js transform[5] = y position (bottom-up); negate so top-down
	const lines: { text: string; y: number }[] = items.map((item: any) => ({
		text: item.str as string,
		y: -(item.transform?.[5] ?? 0),
	}));
	lines.sort((a, b) => a.y - b.y);
	page.cleanup();
	return reconstructParagraphs(lines);
}

// 🔍 SEARCH: "pdf-v2 reconstruct paragraphs" - median Δy gap algorithm for paragraph/newline detection
// CRITICAL for next agent: 1.6× median threshold; gap > threshold → \n\n else \n
function reconstructParagraphs(lines: { text: string; y: number }[]): string {
	if (lines.length === 0) return '';
	if (lines.length === 1) return lines[0].text.trim();

	// Sort by y (top to bottom)
	const sorted = [...lines].sort((a, b) => a.y - b.y);

	// Compute gaps between consecutive lines
	const gaps: number[] = [];
	for (let i = 1; i < sorted.length; i++) {
		const g = sorted[i].y - sorted[i - 1].y;
		if (g > 0) gaps.push(g);
	}

	// Median gap
	let medianGap = 14; // fallback if no gaps
	if (gaps.length > 0) {
		const sorted_gaps = [...gaps].sort((a, b) => a - b);
		const mid = Math.floor(sorted_gaps.length / 2);
		medianGap = sorted_gaps.length % 2 === 0
			? (sorted_gaps[mid - 1] + sorted_gaps[mid]) / 2
			: sorted_gaps[mid];
	}
	const paraThreshold = 1.6 * medianGap;

	let out = sorted[0].text.trim();
	for (let i = 1; i < sorted.length; i++) {
		const gap = sorted[i].y - sorted[i - 1].y;
		out += (gap > paraThreshold ? '\n\n' : '\n') + sorted[i].text.trim();
	}
	return out;
}

// 🔍 SEARCH: "pdf-v2 save copy handler" - builds destPath, validates, invokes appropriate backend command
// CRITICAL for next agent:
// 1) TXT/DOCX/ODT share extractPageText(); scan detection shows OCR banner and returns early.
// 2) sep is derived from filePath separator so the path is correct on Windows and macOS/Linux.
// 3) copyModalSaveError shown inline in modal footer — modal stays open on error.
async function handleSaveCopy() {
	if (isSaving || nameChecking) return;
	if (nameError) return;
	if (!copyFolder) return;

	const sep = filePath.includes('\\') ? '\\' : '/';
	const ext = copyFormat.toLowerCase();
	const destPath = `${copyFolder}${sep}${copyName.trim()}.${ext}`;

	isSaving = true;
	copyModalSaveError = null;
	try {
		let warning: string | undefined;
		if (copyFormat === 'PDF') {
			// 🕐 CHANGED: 2026-11-14 — bake whiteout overlays into the copy so it is no longer a raw file clone
			// CRITICAL for next agent:
			// 1) Copy keeps ORIGINAL page order → map annotation display page → original page via pageOrder.
			// 2) pdf_export_highlights rejects empty annotation lists — fall back to plain pdf_save_copy.
			// 3) Overlays stay on screen afterwards: the open file is still unsaved; only quick Save clears them.
			const order = pageOrder.length ? pageOrder : null;
			const whiteoutInputs = buildWhiteoutExportInputs(exportAnnotations, order);
			const textAnnotations = buildTextExportInputs(exportAnnotations, order);
			if (whiteoutInputs.length || textAnnotations.length) {
				const result = await invoke<{ substitutions: string[] }>('pdf_export_highlights', {
					path: filePath, annotations: whiteoutInputs, textAnnotations, destPath
				});
				warning = pdfFontWarning(result.substitutions);
				llog('V2S', 'COPY_OK', destPath, `format=PDF whiteouts=${whiteoutInputs.length}`);
			} else {
				await invoke('pdf_save_copy', { path: filePath, destPath });
				llog('V2S', 'COPY_OK', destPath, `format=PDF`);
			}
		} else if (copyFormat === 'TXT' || copyFormat === 'DOCX' || copyFormat === 'ODT') {
			// 🔍 SEARCH: "pdf-v2 text export" - TXT/DOCX/ODT share text extraction; OCR fallback for scanned PDFs
			// CRITICAL for next agent:
			// 1) scanWarning gate: page 1 has <20 chars → banner appears, early return (finally resets isSaving).
			// 2) ocrFallback='ocr' → renderPageToPngBase64 + ocr_image_base64 (Windows-only) per page.
			// 3) ocrFallback='bypass' → proceeds with whatever getTextContent returns (may be empty).
			if (!pdf) throw new Error('PDF not loaded');
			const pages = pageOrder.length ? pageOrder : Array.from({ length: pdf.numPages }, (_, i) => i + 1);
			if (ocrFallback === 'none') {
				const scanned = await isPageScanned(pages[0]);
				if (scanned) {
					scanWarning = true;
					return; // modal stays open; finally resets isSaving; banner appears
				}
			}
			scanWarning = false;
			const useOcr = ocrFallback === 'ocr';
			const parts: string[] = [];
			for (const origNum of pages) {
				parts.push(await extractPageText(origNum, useOcr));
			}
			if (copyFormat === 'TXT') {
				await invoke('write_text_file', { path: destPath, contents: parts.join('\f') });
			} else {
				const cmd = copyFormat === 'DOCX' ? 'pdf_save_docx' : 'pdf_save_odt';
				await invoke(cmd, { pages: parts, destPath });
			}
			llog('V2S', 'COPY_OK', destPath, `format=${copyFormat} pages=${pages.length} ocr=${useOcr}`);
		} else if (copyFormat === 'PNG') {
			// 🔍 SEARCH: "pdf-v2 png export" - render each page to canvas at 2x scale, save via save_file_base64
			// CRITICAL for next agent: multi-page creates [name]-pages/ folder with page-01.png etc.
			if (!pdf) throw new Error('PDF not loaded');
			const pages = pageOrder.length ? pageOrder : Array.from({ length: pdf.numPages }, (_, i) => i + 1);
			if (pages.length === 1) {
				const b64 = await renderPageToPngBase64(pdf, pages[0]);
				const pngPath = `${copyFolder}${sep}${copyName.trim()}.png`;
				await invoke('save_file_base64', { path: pngPath, base64Data: b64 });
				llog('V2S', 'COPY_OK', pngPath, `format=PNG single`);
			} else {
				const folderPath = `${copyFolder}${sep}${copyName.trim()}-pages`;
				await invoke('create_directory', { path: folderPath });
				const pad = String(pages.length).length;
				for (let i = 0; i < pages.length; i++) {
					const b64 = await renderPageToPngBase64(pdf, pages[i]);
					const fname = `page-${String(i + 1).padStart(pad, '0')}.png`;
					await invoke('save_file_base64', { path: `${folderPath}${sep}${fname}`, base64Data: b64 });
				}
				llog('V2S', 'COPY_OK', folderPath, `format=PNG multi pages=${pages.length}`);
			}
		} else {
			throw new Error(`${copyFormat} export is not yet supported`);
		}
		void addRecentFolder(copyFolder);
		copyModalOpen = false;
		showSnackbar({ message: warning ?? uiMessage("ui.copy.copy_saved" /* Copy saved: {value1}.{value2} */, "Copy saved: {value1}.{value2}", { value1: (copyName), value2: (copyFormat.toLowerCase()) }), kind: warning ? 'warning' : 'success', timeoutMs: warning ? 8000 : 3500 });
	} catch (e: any) {
		copyModalSaveError = pdfTextSaveError(e) ?? e?.message ?? 'Save failed';
		llog('V2S', 'COPY_ERR', destPath, copyModalSaveError ?? '');
	} finally {
		isSaving = false;
	}
}

function handleCancelCopy() {
	copyModalOpen = false;
	scanWarning = false;
	ocrFallback = 'none';
	nameExists = false;
}

// 🔍 SEARCH: "pdf-v2 split all modal" | "split into single pages modal"
// CRITICAL for next agent:
// 1) splitAllModalOpen is separate from copyModalOpen — never mix state between the two modals.
// 2) saveFolder defaults to a subfolder inside origFolder: [origFolder]/[origName]/
// 3) pdf_extract_pages is called numPages times with a single page each — reuses existing command.
// 4) Padding: pad = String(numPages).length so naming is consistent (01…09, 001…099, etc.)
// 5) Do-not-break rule: isSplitting guard prevents double-click.
let splitAllModalOpen = $state(false);
let splitAllFolder = $state('');
let splitAllFolderListOpen = $state(false);
let splitAllRecentFolders = $state<string[]>([]);
let splitAllKnownFolders = $state<{ label: string; path: string }[]>([]);
let isSplitting = $state(false);
let splitAllError = $state<string | null>(null);
let splitAllDialogX = $state(0);
let splitAllDialogY = $state(0);
let splitAllBackdropEl = $state<HTMLDivElement | null>(null);
let _splitDragging = false;
let _splitOffX = 0;
let _splitOffY = 0;
function handleSplitDragDown(e: PointerEvent) {
	_splitDragging = true;
	_splitOffX = e.clientX - splitAllDialogX;
	_splitOffY = e.clientY - splitAllDialogY;
	(e.currentTarget as HTMLElement).setPointerCapture(e.pointerId);
	e.preventDefault();
}
function handleSplitDragMove(e: PointerEvent) {
	if (!_splitDragging) return;
	splitAllDialogX = e.clientX - _splitOffX;
	splitAllDialogY = e.clientY - _splitOffY;
}
function handleSplitDragUp() { _splitDragging = false; }

function handleOpenSplitAllModal() {
	closeDrop();
	const sep = filePath.includes('\\') ? '\\' : '/';
	const folder = filePath.substring(0, Math.max(filePath.lastIndexOf('/'), filePath.lastIndexOf('\\')));
	const name   = filePath.split(/[\\/]/).pop()?.replace(/\.pdf$/i, '') ?? 'document';
	splitAllFolder = `${folder}${sep}${name}`;
	void getRecentFolders().then((all) => { splitAllRecentFolders = all.filter(f => f !== splitAllFolder); });
	splitAllError = null;
	splitAllDialogX = Math.round(window.innerWidth  / 2 - 210);
	splitAllDialogY = Math.round(window.innerHeight / 2 - 160);
	splitAllModalOpen = true;
	setTimeout(() => splitAllBackdropEl?.focus(), 0);
	void loadSplitAllKnownFolders();
}

async function handleSplitAll() {
	if (isSplitting || !splitAllFolder) return;
	isSplitting = true;
	splitAllError = null;
	const sep = filePath.includes('\\') ? '\\' : '/';
	const name = filePath.split(/[\\/]/).pop()?.replace(/\.pdf$/i, '') ?? 'document';
	const total = numPages || pageOrder.length;
	const pad = String(total).length;
	try {
		await invoke('create_directory', { path: splitAllFolder });
		for (let i = 1; i <= total; i++) {
			const pageNum = pageOrder.length ? pageOrder[i - 1] : i;
			const fname = `${name}-${String(i).padStart(pad, '0')}.pdf`;
			const destPath = `${splitAllFolder}${sep}${fname}`;
			await invoke('pdf_extract_pages', { path: filePath, pageNumbers: [pageNum], destPath });
		}
		void addRecentFolder(splitAllFolder);
		llog('V2S', 'SPLIT_ALL_OK', filePath, `pages=${total} folder=${splitAllFolder}`);
		showSnackbar({ message: uiMessage("ui.copy.split_into_pdf_files" /* Split into {value1} PDF files */, "Split into {value1} PDF files", { value1: (total) }), kind: 'success', timeoutMs: 3500 });
		splitAllModalOpen = false;
	} catch (e: any) {
		splitAllError = typeof e === 'string' ? e : (e?.message ?? 'Split failed');
		llog('V2S', 'SPLIT_ALL_ERR', filePath, splitAllError ?? '');
	} finally {
		isSplitting = false;
	}
}

function handleCancelSplitAll() { splitAllModalOpen = false; }

// 🔍 SEARCH: "pdf-v2 split all load known folders" - loads Desktop/Documents/Downloads for the split-all folder picker
async function loadSplitAllKnownFolders() {
	try {
		const { desktopDir, documentDir, downloadDir } = await import('@tauri-apps/api/path');
		const results = await Promise.allSettled([desktopDir(), documentDir(), downloadDir()]);
		splitAllKnownFolders = ([
			{ label: 'Desktop',   path: results[0].status === 'fulfilled' ? results[0].value : '' },
			{ label: 'Documents', path: results[1].status === 'fulfilled' ? results[1].value : '' },
			{ label: 'Downloads', path: results[2].status === 'fulfilled' ? results[2].value : '' },
		] as { label: string; path: string }[]).filter(f => !!f.path);
	} catch { splitAllKnownFolders = []; }
}

</script>

<!-- svelte:window must be top-level, not inside {#if} -->
<svelte:window
	onclick={(e) => {
		if (dropOpen && !(e.target as HTMLElement)?.closest('.pdf-save-btn-root')) closeDrop();
	}}
	onpointermove={(e) => { handleSplitDragMove(e); }}
	onpointerup={() => { handleSplitDragUp(); }}
/>

<!-- 🔍 SEARCH: "pdf-v2 save button root" -->
<div class="pdf-save-btn-root relative flex items-center shrink-0">
	<!-- Main save icon — only visible when there are unsaved changes -->
	{#if hasChanges}
	<button
		class="btn btn-xs btn-ghost rounded-l px-2 text-warning"
		onclick={handleQuickSave}
		title={$uiText("ui.pdf_js_v2.save_overwrite_current_pdf" /* Save — overwrite current PDF */, "Save — overwrite current PDF")}
		aria-label={$uiText("diff.toolbar.save", "Save")}
	>
		<!-- Floppy disk icon -->
		<svg class="w-4 h-4" viewBox="0 0 20 20" fill="currentColor">
			<path d="M15.5 2H5a3 3 0 0 0-3 3v10a3 3 0 0 0 3 3h10a3 3 0 0 0 3-3V5.5L15.5 2zM10 15a3 3 0 1 1 0-6 3 3 0 0 1 0 6zm4-10H6V3h8v2z"/>
		</svg>
	</button>
	{/if}
	<!-- Menu (3-line hamburger) — always visible -->
	<button
		class="btn btn-xs btn-ghost {hasChanges ? 'rounded-r border-l border-base-content/10' : 'rounded'} px-1 text-base-content/60"
		onclick={toggleDrop}
		title={$uiText("ui.pdf_js_v2.pdf_options" /* PDF options */, "PDF options")}
		aria-label={$uiText("ui.pdf_js_v2.pdf_options" /* PDF options */, "PDF options")}
	>
		<svg class="w-3.5 h-3.5" viewBox="0 0 16 16" fill="currentColor">
			<rect x="2" y="3" width="12" height="1.5" rx="0.75"/>
			<rect x="2" y="7.25" width="12" height="1.5" rx="0.75"/>
			<rect x="2" y="11.5" width="12" height="1.5" rx="0.75"/>
		</svg>
	</button>

	<!-- Dropdown -->
	{#if dropOpen}
	<div class="absolute top-full left-0 mt-1 z-[700] bg-base-100 border border-base-300 rounded-lg shadow-xl min-w-40 py-1">
		<button
			class="w-full px-3 py-2 text-left text-sm hover:bg-base-200 flex items-center gap-2 {!hasChanges ? 'opacity-40 pointer-events-none' : ''}"
			title={$uiText("ui.pdf_js_v2.overwrite_current_pdf" /* Overwrite current PDF */, "Overwrite current PDF")}
			onclick={handleQuickSave}
		>
			<svg class="w-4 h-4 shrink-0" viewBox="0 0 20 20" fill="currentColor">
				<path d="M15.5 2H5a3 3 0 0 0-3 3v10a3 3 0 0 0 3 3h10a3 3 0 0 0 3-3V5.5L15.5 2zM10 15a3 3 0 1 1 0-6 3 3 0 0 1 0 6zm4-10H6V3h8v2z"/>
			</svg>
			{$uiText("diff.toolbar.save", "Save")}
		</button>
		<button
			class="w-full px-3 py-2 text-left text-sm hover:bg-base-200 flex items-center gap-2"
			title={$uiText("ui.pdf_js_v2.create_a_copy_without_replacing_the_original" /* Create a copy without replacing the original */, "Create a copy without replacing the original")}
			onclick={handleOpenCopyModal}
		>
			<svg class="w-4 h-4 shrink-0" fill="none" viewBox="0 0 24 24" stroke="currentColor">
				<path stroke-linecap="round" stroke-linejoin="round" stroke-width="2"
					d="M8 16H6a2 2 0 01-2-2V6a2 2 0 012-2h8a2 2 0 012 2v2m-6 12h8a2 2 0 002-2v-8a2 2 0 00-2-2h-8a2 2 0 00-2 2v8a2 2 0 002 2z"/>
			</svg>
			{$uiText("ui.pdf_js_v2.save_copy" /* Save Copy… */, "Save Copy…")}
		</button>
		{#if numPages > 1}
		<button
			class="w-full px-3 py-2 text-left text-sm hover:bg-base-200 flex items-center gap-2"
			title={$uiText("ui.pdf_js_v2.generates_a_separate_pdf_file_for_every_page" /* Generates a separate PDF file for every page. */, "Generates a separate PDF file for every page.")}
			onclick={handleOpenSplitAllModal}
		>
			<svg class="w-4 h-4 shrink-0" fill="none" viewBox="0 0 24 24" stroke="currentColor" stroke-width="2">
				<rect x="3" y="3" width="8" height="10" rx="1"/>
				<rect x="13" y="3" width="8" height="10" rx="1"/>
				<path stroke-linecap="round" d="M7 16v2M12 13v5M17 16v2"/>
			</svg>
			{$uiText("ui.pdf_js_v2.split_into_single_pages_2" /* Split into Single Pages… */, "Split into Single Pages…")}
		</button>
		{/if}
		<div class="my-1 border-t border-base-300"></div>
		<button
			class="w-full px-3 py-2 text-left text-sm hover:bg-base-200 flex items-center gap-2"
			title={$uiText("ui.pdf_js_v2.print_pdf" /* Print PDF */, "Print PDF")}
			onclick={handlePrintPdf}
		>
			<svg class="w-4 h-4 shrink-0" fill="none" viewBox="0 0 24 24" stroke="currentColor">
				<path stroke-linecap="round" stroke-linejoin="round" stroke-width="2"
					d="M17 17h2a2 2 0 002-2v-4a2 2 0 00-2-2H5a2 2 0 00-2 2v4a2 2 0 002 2h2m2 4h6a2 2 0 002-2v-4a2 2 0 00-2-2H9a2 2 0 00-2 2v4a2 2 0 002 2zm8-12V5a2 2 0 00-2-2H9a2 2 0 00-2 2v4h10z"/>
			</svg>
			{$uiText("ui.pdf_js_v2.print" /* Print */, "Print")}
		</button>
		<!-- 🔍 SEARCH: "pdf-v2 close pdf menu" - always last item; hidden only when host provides no onClose -->
		{#if onClose}
		<div class="my-1 border-t border-base-300"></div>
		<button
			class="w-full px-3 py-2 text-left text-sm hover:bg-base-200 flex items-center gap-2"
			title={$uiText("ui.pdf_js_v2.close_the_pdf_preview" /* Close the PDF preview */, "Close the PDF preview")}
			onclick={handleClosePdf}
		>
			<svg class="w-4 h-4 shrink-0" fill="none" viewBox="0 0 24 24" stroke="currentColor">
				<path stroke-linecap="round" stroke-linejoin="round" stroke-width="2" d="M6 18L18 6M6 6l12 12"/>
			</svg>
			{$uiText("ui.pdf_js_v2.close_pdf" /* Close PDF */, "Close PDF")}
		</button>
		{/if}
	</div>
	{/if}
</div>

<!-- 🔍 SEARCH: "pdf-v2 save copy modal" - layout chrome lives in $lib/ui/tpl/save-copy.svelte; this file owns the logic only -->
<!-- Search label: Save a copy / The original file will stay unchanged. / File name / File format / Browse... / Save Copy -->
{#if copyModalOpen}
<SaveCopyDialog
	id="pdf-v2-save-copy"
	bind:open={copyModalOpen}
	title={$uiText("ui.pdf_js_v2.save_a_copy" /* Save a copy */, "Save a copy")}
	subtitle={$uiText("ui.pdf_js_v2.save_copy_subtitle" /* The original file will stay unchanged. */, "The original file will stay unchanged.")}
	closeLabel={$uiText("gs.close" /* Close */, "Close")}
	nameLabel={$uiText("ui.pdf_js_v2.file_name" /* File name */, "File name")}
	bind:name={copyName}
	extension=".pdf"
	nameError={nameError ?? ''}
	nameWarning={nameExists ? $uiText("ui.pdf_js_v2.file_exists" /* File exists. Select a different name. */, "File exists. Select a different name.") : ''}
	nameChecking={nameChecking}
	formatLabel={$uiText("ui.pdf_js_v2.file_format" /* File format */, "File format")}
	formatAriaLabel={$uiText("ui.pdf_js_v2.file_format" /* File format */, "File format")}
	formats={FORMAT_ITEMS}
	format={copyFormat}
	onformat={(value) => { copyFormat = value as Format; scanWarning = false; ocrFallback = 'none'; }}
	saveToLabel={$uiText("cmsec.split.saveTo" /* Save to */, "Save to")}
	folderLabel={sameFolder(copyFolder, origFolder)
		? $uiText("cmsec.split.originalFolder" /* Original folder */, "Original folder")
		: saveToLabel(copyFolder)}
	folderTitle={copyFolder}
	browseLabel={$uiText("ui.pdf_js_v2.browse" /* Browse... */, "Browse...")}
	onbrowse={() => { void handleChooseFolder(); }}
	cancelLabel={$uiText("recent.cancel" /* Cancel */, "Cancel")}
	saveLabel={$uiText("preview.toolbar.saveCopy" /* Save Copy */, "Save Copy")}
	saving={isSaving}
	saveDisabled={!!nameError || !copyFolder || nameChecking}
	error={copyModalSaveError ?? ''}
	onclose={handleCancelCopy}
	onsave={handleSaveCopy}
	layer={800}
>
	{#snippet banner()}
		<!-- 🔍 SEARCH: "pdf-v2 ocr banner" - shown when scanned PDF detected; lets user choose OCR or skip -->
		{#if scanWarning && (copyFormat === 'TXT' || copyFormat === 'DOCX' || copyFormat === 'ODT')}
		<div class="rounded-lg border border-warning/50 bg-warning/10 px-3 py-2 text-xs flex flex-col gap-2">
			<!-- Search label: ⚠ No extractable text found — this PDF appears to be scanned. -->
			<p class="font-medium text-warning-content">{$uiText("ui.pdf_js_v2.no_extractable_text_found_this_pdf_appears_to_be_scann" /* ⚠ No extractable text found — this PDF appears to be scanned. */, "⚠ No extractable text found — this PDF appears to be scanned.")}</p>
			<div class="flex gap-2">
				<!-- Search label: Use OCR -->
				<button
					class="btn btn-xs btn-warning"
					onclick={() => { ocrFallback = 'ocr'; void handleSaveCopy(); }}
				>{$uiText("ui.pdf_js_v2.use_ocr" /* Use OCR */, "Use OCR")}</button>
				<!-- Search label: Save anyway (empty) -->
				<button
					class="btn btn-xs btn-ghost"
					onclick={() => { ocrFallback = 'bypass'; void handleSaveCopy(); }}
				>{$uiText("ui.pdf_js_v2.save_anyway_empty" /* Save anyway (empty) */, "Save anyway (empty)")}</button>
			</div>
		</div>
		{/if}
	{/snippet}

	{#snippet folderMenu(close)}
		<!-- Original folder — always the first row; hover shows the full path -->
		<!-- Search label: Original folder -->
		<button class="w-full px-3 py-1.5 text-left hover:bg-base-200 cursor-pointer" title={origFolder}
			onclick={() => { selectFolder(origFolder); close(); }}>
			{$uiText("cmsec.split.originalFolder" /* Original folder */, "Original folder")}
		</button>
		<!-- Recent folders — short labels (Documents\EB\Docs); hover shows the full path -->
		{#if recentFolders.length}
			<div class="my-1 border-t border-base-300"></div>
			<!-- Search label: Recent -->
			<div class="px-3 py-1 text-[10px] text-base-content/40 uppercase tracking-wider">{$uiText("recent.title" /* Recent */, "Recent")}</div>
			{#each recentFolders as f}
				<button
					class="w-full px-3 py-1.5 text-left hover:bg-base-200 truncate cursor-pointer"
					title={f}
					onclick={() => { selectFolder(f); close(); }}
				>{recentFolderLabel(f)}</button>
			{/each}
		{/if}
		<!-- Desktop / Documents / Downloads — no duplicates of the rows above -->
		{#if knownFoldersVisible.length}
			<div class="my-1 border-t border-base-300"></div>
			{#each knownFoldersVisible as kf}
				<button
					class="w-full px-3 py-1.5 text-left hover:bg-base-200 cursor-pointer"
					onclick={() => { selectFolder(kf.path); close(); }}
				>{kf.label}</button>
			{/each}
		{/if}
	{/snippet}
</SaveCopyDialog>
{/if}

<!-- 🔍 SEARCH: "pdf-v2 split all modal" | "split into single pages modal" -->
<!-- CRITICAL for next agent: Escape handled on backdrop (not svelte:window) to block P3 close -->
{#if splitAllModalOpen}
<div
	bind:this={splitAllBackdropEl}
	class="fixed inset-0 z-[800] bg-black/40 outline-none"
	role="dialog"
	aria-modal="true"
	tabindex="-1"
	onkeydown={(e) => { if (e.key === 'Escape') { e.stopPropagation(); e.preventDefault(); handleCancelSplitAll(); } }}
>
	<div class="bg-base-100 border border-base-300 rounded-xl shadow-2xl w-[420px] max-w-[95vw] flex flex-col absolute"
		style="left:{splitAllDialogX}px; top:{splitAllDialogY}px;">
		<!-- Header -->
		<div role="heading" aria-level={2}
			class="px-4 pt-3 pb-2 font-semibold text-base border-b border-base-300 flex items-center justify-between cursor-move select-none"
			onpointerdown={handleSplitDragDown}>
			<span>{$uiText("ui.pdf_js_v2.split_into_single_pages" /* Split into Single Pages */, "Split into Single Pages")}</span>
			<button class="btn btn-ghost btn-xs btn-circle -mr-1" onclick={handleCancelSplitAll}
				onpointerdown={(e) => e.stopPropagation()} aria-label={$uiText("gs.close" /* Close */, "Close")}>
				<svg class="w-4 h-4" fill="none" viewBox="0 0 24 24" stroke="currentColor">
					<path stroke-linecap="round" stroke-linejoin="round" stroke-width="2" d="M6 18L18 6M6 6l12 12"/>
				</svg>
			</button>
		</div>

		<div class="px-4 py-3 flex flex-col gap-3">
			<!-- Sub-text -->
			<p class="text-xs text-base-content/60">{$uiText("ui.pdf_js_v2.each_page_will_be_saved_as_a_separate_pdf_file" /* Each page will be saved as a separate PDF file. */, "Each page will be saved as a separate PDF file.")}</p>

			<!-- Format (PDF only for now) -->
			<div class="flex flex-col gap-1">
				<span class="text-xs text-base-content/60 font-medium">{$uiText("ui.pdf_js_v2.format" /* Format: */, "Format:")}</span>
				<div class="input input-sm input-bordered flex items-center px-3 text-sm text-base-content/70 select-none">PDF</div>
			</div>

			<!-- Naming preview -->
			{#if numPages > 0}
			{@const baseName = (filePath.split(/[\\/]/).pop()?.replace(/\.pdf$/i, '') ?? 'document')}
			{@const pad = String(numPages).length}
			<div class="flex flex-col gap-1">
				<span class="text-xs text-base-content/60 font-medium">{$uiText("ui.pdf_js_v2.naming" /* Naming: */, "Naming:")}</span>
				<div class="text-xs text-base-content/50 leading-relaxed">
					{baseName}-{'1'.padStart(pad, '0')}.pdf<br/>
					{baseName}-{'2'.padStart(pad, '0')}.pdf<br/>
					{#if numPages > 3}<span class="opacity-50">…</span><br/>{/if}
					{baseName}-{String(numPages).padStart(pad, '0')}.pdf
				</div>
			</div>
			{/if}

			<!-- Save to folder -->
			<div class="flex flex-col gap-1 relative">
				<span class="text-xs text-base-content/60 font-medium">{$uiText("cmsec.split.saveTo", "Save to")}</span>
				<button
					class="btn btn-sm btn-outline w-full justify-between"
					onclick={(e) => { e.stopPropagation(); splitAllFolderListOpen = !splitAllFolderListOpen; }}
				>
					<span class="truncate max-w-[300px] text-left">{splitAllFolder || $uiText("ui.copy.select_folder" /* Select folder */, "Select folder")}</span>
					<svg class="w-3 h-3 shrink-0" viewBox="0 0 12 12" fill="currentColor"><path d="M2 4l4 4 4-4"/></svg>
				</button>

				{#if splitAllFolderListOpen}
				<div class="absolute top-full left-0 right-0 mt-1 z-10 bg-base-100 border border-base-300 rounded-lg shadow-xl py-1 max-h-60 overflow-y-auto">
					{#if splitAllRecentFolders.length}
						<div class="px-3 py-1 text-[10px] text-base-content/40 uppercase tracking-wider">{$uiText("recent.title", "Recent")}</div>
						{#each splitAllRecentFolders as f}
							<button class="w-full px-3 py-1.5 text-left text-xs hover:bg-base-200 truncate cursor-pointer"
								onclick={() => { splitAllFolder = f; splitAllFolderListOpen = false; }}>{f}</button>
						{/each}
						<div class="my-1 border-t border-base-300"></div>
					{/if}
					{#if splitAllKnownFolders.length}
						{#each splitAllKnownFolders as kf}
							<button class="w-full px-3 py-1.5 text-left text-xs hover:bg-base-200 cursor-pointer"
								onclick={() => { splitAllFolder = kf.path; splitAllFolderListOpen = false; }}>{kf.label}</button>
						{/each}
						<div class="my-1 border-t border-base-300"></div>
					{/if}
					<button
						class="w-full px-3 py-1.5 text-left text-xs text-primary hover:bg-base-200 flex items-center gap-1 cursor-pointer"
						onclick={async () => {
							splitAllFolderListOpen = false;
							const sel = await invoke<string | null>('pick_folder_dialog', { suggested_path: splitAllFolder || null });
							if (sel) splitAllFolder = sel;
						}}
					>
						<svg class="w-3 h-3" fill="none" viewBox="0 0 16 16" stroke="currentColor"><path stroke-linecap="round" stroke-linejoin="round" stroke-width="2" d="M8 3v10m-5-5h10"/></svg>
						{$uiText("cmsec.split.chooseFolder", "Choose folder…")}
					</button>
				</div>
				{/if}
			</div>
		</div>

		<!-- Footer -->
		<div class="flex flex-col gap-2 px-4 pb-4 pt-2 border-t border-base-300">
			{#if splitAllError}
				<p class="text-xs text-error">{splitAllError}</p>
			{/if}
			<div class="flex justify-end gap-2">
				<button class="btn btn-sm btn-ghost" onclick={handleCancelSplitAll}>{$uiText("recent.cancel", "Cancel")}</button>
				<button
					class="btn btn-sm btn-primary"
					disabled={!splitAllFolder || isSplitting}
					onclick={handleSplitAll}
				>
					{#if isSplitting}
						<span class="loading loading-spinner loading-xs"></span>
					{/if}
					{$uiText("preview.layout.split", "Split")}
				</button>
			</div>
		</div>
	</div>
</div>
{/if}

<style>
	/* 🔍 SEARCH: "pdf-v2 save btn chevron path" */
	svg path[d="M2 4l4 4 4-4"] {
		fill: none;
		stroke: currentColor;
		stroke-width: 2;
		stroke-linecap: round;
		stroke-linejoin: round;
	}
</style>
