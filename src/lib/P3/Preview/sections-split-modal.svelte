<!--
FILE: src/lib/P3/Preview/sections-split-modal.svelte
PURPOSE: Draggable modal creating NEW text files from section boundaries —
         mode 'split': 2 files (before / from the chosen section, same content split
         as pdf-v2-split-modal does for pages); mode 'separate': one file per section.
         Model: cm-sections.ts. Writes via the existing write_text_file command
         (one invoke per file, verbatim); never modifies the original file.
USED BY: sections-panel.svelte
LAYOUT:  Header (drag) | info text | name input(s) (+ ext hint) | Save-to folder list |
         footer [error] [Cancel] [Create files]
-->
<script lang="ts">
	import { appNativeMessage } from "../../../system-v1-0/native-messages";
import { invoke } from '@tauri-apps/api/core';
import { _ } from 'svelte-i18n';
import { llog } from '$lib/system/logging/llog';
import { validatePortableName } from '$lib/shared/namePolicy';
import { showSnackbar } from '$lib/features/ui/snackbar.store';
import { pdf } from '$lib/settings/registry';
import { docLines, splitAtSection, separateSections, type Section } from './codemirror/cm-sections';

// 🔍 SEARCH: "sections split modal props"
interface Props {
	mode: 'split' | 'separate';
	/** Page index to split before (mode 'split' only). */
	splitIndex: number;
	filePath: string;
	content: string;
	pages: Section[];
	onclose?: () => void;
}

let { mode, splitIndex, filePath, content, pages, onclose }: Props = $props();

const isSplit = $derived(mode === 'split');
const outCount = $derived(isSplit ? 2 : pages.length);

// ── Drag (same pattern as pdf-v2-split-modal) ────────────────────────────────
let dialogX = $state(0);
let dialogY = $state(0);
let backdropEl = $state<HTMLDivElement | null>(null);
let _dragging = false;
let _offX = 0;
let _offY = 0;
function handleDragDown(e: PointerEvent) {
	_dragging = true;
	_offX = e.clientX - dialogX;
	_offY = e.clientY - dialogY;
	(e.currentTarget as HTMLElement).setPointerCapture(e.pointerId);
	e.preventDefault();
}
function handleDragMove(e: PointerEvent) {
	if (_dragging) { dialogX = e.clientX - _offX; dialogY = e.clientY - _offY; }
}
function handleDragUp() { _dragging = false; }

// ── Source info ───────────────────────────────────────────────────────────────
let origName = $derived(filePath.split(/[\\/]/).pop() ?? 'file');
let ext = $derived.by(() => { const d = origName.lastIndexOf('.'); return d > 0 ? origName.slice(d) : ''; });
let stem = $derived(ext ? origName.slice(0, -ext.length) : origName);
let sep = $derived(filePath.includes('\\') ? '\\' : '/');
let origFolder = $derived(filePath.substring(0, Math.max(filePath.lastIndexOf('/'), filePath.lastIndexOf('\\'))));
const lines = $derived(docLines(content));
const splitSec = $derived(isSplit ? (pages[splitIndex] ?? pages[pages.length - 1]) : null);

// ── Name inputs ───────────────────────────────────────────────────────────────
// 🔍 SEARCH: "sections split name inputs" - split: two editable stems; separate: one
// base stem, files auto-numbered _01.._NN; original extension appended when present.
let name1 = $state('');
let name2 = $state('');
let stemName = $state('');

const validation1 = $derived(validatePortableName(name1.trim() + ext, 'file'));
const error1 = $derived(
	!name1.trim()        ? $_('cmsec.split.nameEmpty') :
	!validation1.ok      ? (validation1.issues[0]?.message ?? $_('cmsec.split.nameEmpty')) :
	null
);
const validation2 = $derived(validatePortableName(name2.trim() + ext, 'file'));
const error2 = $derived(
	!name2.trim()        ? $_('cmsec.split.nameEmpty') :
	!validation2.ok      ? (validation2.issues[0]?.message ?? $_('cmsec.split.nameEmpty')) :
	null
);
function separateProbeName(): string { return `${stemName.trim()}_01${ext}`; }
const validationStem = $derived(validatePortableName(separateProbeName(), 'file'));
const errorStem = $derived(
	!stemName.trim()     ? $_('cmsec.split.nameEmpty') :
	!validationStem.ok   ? (validationStem.issues[0]?.message ?? $_('cmsec.split.nameEmpty')) :
	null
);

// ── Recent / known folders (shared recentSaveFolders key with PDF save/split) ─
async function getRecentFolders(): Promise<string[]> {
	try {
		const sf = await pdf.loadSession();
		return ((sf.recentSaveFolders as string[]) ?? []).slice(0, 5);
	} catch { return []; }
}
async function addRecentFolder(folder: string) {
	const prev = (await getRecentFolders()).filter(f => f !== folder);
	pdf.saveSession({ recentSaveFolders: [folder, ...prev].slice(0, 5) });
}

let recentFolders = $state<string[]>([]);
let knownFolders = $state<{ label: string; path: string }[]>([]);
let saveFolder = $state('');
let folderListOpen = $state(false);

async function loadKnownFolders() {
	try {
		const { desktopDir, documentDir, downloadDir } = await import('@tauri-apps/api/path');
		const results = await Promise.allSettled([desktopDir(), documentDir(), downloadDir()]);
		knownFolders = ([
			{ label: 'Desktop',   path: results[0].status === 'fulfilled' ? results[0].value : '' },
			{ label: 'Documents', path: results[1].status === 'fulfilled' ? results[1].value : '' },
			{ label: 'Downloads', path: results[2].status === 'fulfilled' ? results[2].value : '' },
		] as { label: string; path: string }[]).filter(f => !!f.path);
	} catch { knownFolders = []; }
}

function selectFolder(folder: string) { saveFolder = folder; folderListOpen = false; }

async function handleChooseFolder() {
	folderListOpen = false;
	try {
		// CRITICAL: camelCase `suggestedPath` — snake_case keys are silently dropped (Tauri 2).
		const selected = await invoke<string | null>('pick_folder_dialog', { suggestedPath: saveFolder || null });
		if (selected) saveFolder = selected;
	} catch (e) { llog('SEC', 'FOLDER_ERR', filePath, String(e)); }
}

// ── Busy / error ───────────────────────────────────────────────────────────────
let isSaving = $state(false);
let saveError = $state<string | null>(null);

// ── Init on mount (mode/sections don't change while the modal is open) ────────
$effect(() => {
	const base = stem;
	if (isSplit) {
		name1 = `${base}_part-1`;
		name2 = `${base}_part-2`;
	} else {
		stemName = base;
	}
	saveFolder = origFolder;
	void getRecentFolders().then((all) => { recentFolders = all.filter(f => f !== origFolder); });
	dialogX = Math.round(window.innerWidth  / 2 - 220);
	dialogY = Math.round(window.innerHeight / 2 - 230);
	setTimeout(() => backdropEl?.focus(), 0);
	void loadKnownFolders();
});

// ── Create action ──────────────────────────────────────────────────────────────
// 🔍 SEARCH: "sections split create" - whole-line slices (cm-sections.ts) keep blank
// gaps with the PRECEDING file; one write_text_file invoke per output file.
async function handleCreate() {
	if (isSaving) return;
	if (isSplit ? (error1 || error2) : errorStem) return;
	if (!saveFolder) return;

	const outputs: { path: string; contents: string }[] = [];
	if (isSplit && splitSec) {
		const [t1, t2] = splitAtSection(lines, splitSec);
		outputs.push({ path: `${saveFolder}${sep}${name1.trim()}${ext}`, contents: t1 });
		outputs.push({ path: `${saveFolder}${sep}${name2.trim()}${ext}`, contents: t2 });
	} else if (!isSplit) {
		separateSections(lines, pages).forEach((text, i) => {
			const pad = String(i + 1).padStart(2, '0');
			outputs.push({ path: `${saveFolder}${sep}${stemName.trim()}_${pad}${ext}`, contents: text });
		});
	}

	isSaving = true;
	saveError = null;
	try {
		for (const o of outputs) await invoke('write_text_file', { path: o.path, contents: o.contents });
		void addRecentFolder(saveFolder);
		llog('SEC', isSplit ? 'SPLIT_OK' : 'SEPARATE_OK', filePath, `n=${outCount} → ${saveFolder}`);
		window.dispatchEvent(new CustomEvent('filesup:refresh-folders', {
			detail: { folders: [saveFolder], reason: 'sections-split', source: 'P3' }
		}));
		showSnackbar({ message: $_('cmsec.split.done', { values: { n: outCount } }), kind: 'success', timeoutMs: 3500 });
		onclose?.();
	} catch (e: any) {
		saveError = appNativeMessage(e?.message) || $_('cmsec.split.failed');
		llog('SEC', 'WRITE_ERR', filePath, saveError ?? '');
	} finally {
		isSaving = false;
	}
}

function handleCancel() { onclose?.(); }
</script>

<svelte:window
	onpointermove={handleDragMove}
	onpointerup={handleDragUp}
	onkeydown={(e) => { if (e.key === 'Escape') { e.stopPropagation(); e.preventDefault(); handleCancel(); } }}
/>

<!-- 🔍 SEARCH: "sections split modal backdrop" -->
<div
	bind:this={backdropEl}
	class="fixed inset-0 z-[800] bg-black/40 outline-none"
	role="dialog"
	aria-modal="true"
	tabindex="-1"
>
	<div
		class="bg-base-100 border border-base-300 rounded-xl shadow-2xl w-[440px] max-w-[95vw] flex flex-col absolute"
		style="left:{dialogX}px; top:{dialogY}px;"
	>
		<!-- Header (drag handle) -->
		<div
			role="heading"
			aria-level={2}
			class="px-4 pt-3 pb-2 font-semibold text-base border-b border-base-300 flex items-center justify-between cursor-move select-none"
			onpointerdown={handleDragDown}
		>
			<span>{$_(isSplit ? 'cmsec.split.titleSplit' : 'cmsec.split.titleSeparate')}</span>
			<button
				class="btn btn-ghost btn-xs btn-circle -mr-1"
				onclick={handleCancel}
				onpointerdown={(e) => e.stopPropagation()}
				aria-label={$_('common.close')}
			>
				<svg class="w-4 h-4" fill="none" viewBox="0 0 24 24" stroke="currentColor">
					<path stroke-linecap="round" stroke-linejoin="round" stroke-width="2" d="M6 18L18 6M6 6l12 12"/>
				</svg>
			</button>
		</div>

		<div class="px-4 py-3 flex flex-col gap-3">
			<!-- Info text -->
			{#if isSplit && splitSec}
				<p class="text-sm text-base-content/70 leading-relaxed">
					{$_('cmsec.split.infoSplit', { values: { before: splitSec.index, after: splitSec.index + 1, total: pages.length } })}
				</p>
			{:else if !isSplit}
				<p class="text-sm text-base-content/70 leading-relaxed">
					{$_('cmsec.split.infoSeparate', { values: { n: pages.length } })}
				</p>
			{/if}

			{#if isSplit}
				<!-- Name input: part 1 -->
				<div class="flex flex-col gap-1">
					<label class="text-xs text-base-content/60 font-medium" for="sec-name1">{$_('cmsec.split.name1')}</label>
					<div class="relative flex items-center gap-1">
						<input id="sec-name1" type="text" class="input input-sm input-bordered flex-1 {error1 ? 'input-error' : ''}" bind:value={name1} />
						{#if ext}<span class="text-xs text-base-content/40 shrink-0">{ext}</span>{/if}
					</div>
					{#if error1}<p class="text-xs text-error mt-0.5">{error1}</p>{/if}
				</div>
				<!-- Name input: part 2 -->
				<div class="flex flex-col gap-1">
					<label class="text-xs text-base-content/60 font-medium" for="sec-name2">{$_('cmsec.split.name2')}</label>
					<div class="relative flex items-center gap-1">
						<input id="sec-name2" type="text" class="input input-sm input-bordered flex-1 {error2 ? 'input-error' : ''}" bind:value={name2} />
						{#if ext}<span class="text-xs text-base-content/40 shrink-0">{ext}</span>{/if}
					</div>
					{#if error2}<p class="text-xs text-error mt-0.5">{error2}</p>{/if}
				</div>
			{:else}
				<!-- Base stem; outputs get _01.._NN -->
				<div class="flex flex-col gap-1">
					<label class="text-xs text-base-content/60 font-medium" for="sec-stem">{$_('cmsec.split.nameStem')}</label>
					<div class="relative flex items-center gap-1">
						<input id="sec-stem" type="text" class="input input-sm input-bordered flex-1 {errorStem ? 'input-error' : ''}" bind:value={stemName} />
						{#if ext}<span class="text-xs text-base-content/40 shrink-0">{ext}</span>{/if}
					</div>
					{#if errorStem}<p class="text-xs text-error mt-0.5">{errorStem}</p>{/if}
				</div>
			{/if}

			<!-- Save to folder (same list as PDF save/split) -->
			<div class="flex flex-col gap-1 relative">
				<span class="text-xs text-base-content/60 font-medium">{$_('cmsec.split.saveTo')}</span>
				<button
					class="btn btn-sm btn-outline w-full justify-between"
					onclick={(e) => { e.stopPropagation(); folderListOpen = !folderListOpen; }}
				>
					<span class="truncate max-w-[320px] text-left">{saveFolder || origFolder}</span>
					<svg class="w-3 h-3 shrink-0" viewBox="0 0 12 12" fill="currentColor">
						<path d="M2 4l4 4 4-4"/>
					</svg>
				</button>

				{#if folderListOpen}
				<div class="absolute top-full left-0 right-0 mt-1 z-10 bg-base-100 border border-base-300 rounded-lg shadow-xl py-1 max-h-60 overflow-y-auto">
					{#if recentFolders.length}
						<div class="px-3 py-1 text-[10px] text-base-content/40 uppercase tracking-wider">{$_('cmsec.split.recent')}</div>
						{#each recentFolders as f}
							<button class="w-full px-3 py-1.5 text-left text-xs hover:bg-base-200 truncate" onclick={() => selectFolder(f)}>{f}</button>
						{/each}
						<div class="my-1 border-t border-base-300"></div>
					{/if}
					<button class="w-full px-3 py-1.5 text-left text-xs hover:bg-base-200" onclick={() => selectFolder(origFolder)}>
						{$_('cmsec.split.originalFolder')}
					</button>
					{#if knownFolders.length}
						<div class="my-1 border-t border-base-300"></div>
						{#each knownFolders as kf}
							<button class="w-full px-3 py-1.5 text-left text-xs hover:bg-base-200" onclick={() => selectFolder(kf.path)}>{kf.label}</button>
						{/each}
					{/if}
					<div class="my-1 border-t border-base-300"></div>
					<button class="w-full px-3 py-1.5 text-left text-xs text-primary hover:bg-base-200 flex items-center gap-1" onclick={handleChooseFolder}>
						<svg class="w-3 h-3" fill="none" viewBox="0 0 16 16" stroke="currentColor">
							<path stroke-linecap="round" stroke-linejoin="round" stroke-width="2" d="M8 3v10m-5-5h10"/>
						</svg>
						{$_('cmsec.split.chooseFolder')}
					</button>
				</div>
				{/if}
			</div>
		</div>

		<!-- Footer -->
		<div class="flex flex-col gap-2 px-4 pb-4 pt-2 border-t border-base-300">
			{#if saveError}
				<p class="text-xs text-error">{saveError}</p>
			{/if}
			<div class="flex justify-end gap-2">
				<button class="btn btn-sm btn-ghost" onclick={handleCancel}>{$_('cmsec.split.cancel')}</button>
				<button
					class="btn btn-sm btn-primary"
					disabled={isSplit ? (!!error1 || !!error2) : !!errorStem}
					onclick={handleCreate}
				>
					{#if isSaving}
						<span class="loading loading-spinner loading-xs"></span>
					{/if}
					{$_('cmsec.split.create')}
				</button>
			</div>
		</div>
	</div>
</div>
