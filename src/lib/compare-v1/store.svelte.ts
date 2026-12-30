// src/lib/compare-v1/store.svelte.ts
// The one authoritative store of the file comparison (compare-v1): which files are shown,
// their diff, the current difference and the state of the running comparison.
// CRITICAL for next agent:
// 1) It never writes P2/P3, folder-compare or tab stores: the explorer panels stay as they
//    are and are only hidden while the comparison is shown (Tab1Layout.svelte). The
//    comparison belongs to one explorer tab (`tabId`); the others show their own panels.
// 2) `#runId` is the generation token: the result of a run that was replaced is dropped.
// 3) Compare owns its text and save checkpoints independently of the P3 preview editor.

import { get, writable } from 'svelte/store';
import type { DocZoomDock } from '$lib/P3/Preview/stores/doc-zoom-position.store';
import { getContext, setContext } from 'svelte';
import { SvelteMap } from 'svelte/reactivity';
import { Compartment, EditorState, StateEffect, type ChangeSet, type Transaction } from '@codemirror/state';
import { history, invertedEffects, isolateHistory, redo, redoDepth, undo, undoDepth } from '@codemirror/commands';
import type { EditorView } from '@codemirror/view';
import { activeTab } from '$lib/features/tabs/active-tab-store';
import { _, uiMessage } from '$lib/features/languages/i18n';
import { dirtyFiles, type DirtyFileEntry } from '$lib/shared/dirtyFiles.store';
import { showSnackbar } from '$lib/features/ui/snackbar.store';
import { notifyHint } from '$lib/shared/ui/notify';
import { toast } from '$lib/shared/toast';
import type { DraftStatus } from '$lib/office-v1-2/documents-v1-1/draft-autosave';
import { CompareDocument } from './compare-document';
import type { OfficeClient } from '$lib/office-v1-2/office-client';
import type { SaveAssessment, SaveRequest } from '$lib/office-v1-2/office-types';
import { CompareRecovery, type ComparisonHome, type RecoveredComparison } from './recovery';
import { copyTextSelection, type CompareSelection } from './selection';
import { compareText, fileStamp, pairProblem, pickCompareSave, saveCompareText, singleProblem, type CompareCall } from './service';
import type {
	ComparePosition,
	CopiedLines,
	CopyFeedback,
	DiffError,
	DiffHunk,
	DiffOptions,
	DiffRequest,
	DiffResult,
	DiffStats,
	DiffStatus,
	Side,
	SideState
} from './types';
import { extensionOf, fileNameOf, isDocumentComparePath, joinLines, loadPrefs, officeCompareFormat, samePath, savePrefs, splitLines, swapHunk, toDisk, toLf } from './utils';
import type { SideLayout } from './utils';

/** Message-catalog key of each error code the engine or the bridge can report. */
const CATALOG_KEY: Record<string, string> = {
	too_large: 'diff.error.too_large',
	document_too_large: 'diff.error.document_too_large',
	no_text: 'diff.error.no_text',
	binary: 'diff.error.binary',
	unsupported_encoding: 'diff.error.unsupported_encoding',
	missing: 'diff.error.missing',
	unreadable: 'diff.error.unreadable',
	same_file: 'diff.error.same_file',
	extension: 'diff.error.extension',
	kind: 'diff.error.kind',
	timeout: 'diff.error.timeout',
	changed_on_disk: 'diff.error.changed_on_disk',
	internal: 'diff.error.internal'
};

/** The error as the store keeps it, whatever the bridge threw. */
function normalizeError(err: unknown): DiffError {
	if (err && typeof err === 'object' && typeof (err as DiffError).code === 'string') {
		return err as DiffError;
	}
	const name = err instanceof Error ? err.name : '';
	if (name === 'CanceledError' || name === 'AbortError') {
		return { code: 'E_CANCELED', side: null, message: String(err) };
	}
	if (name === 'TimeoutError') {
		return { code: 'timeout', side: null, message: String(err) };
	}
	return { code: 'internal', side: null, message: String(err) };
}

function emptySide(path: string): SideState {
	return {
		path,
		content: '',
		original: '',
		encoding: 'utf-8',
		lineEnding: '\n',
		finalNewline: true,
		stamp: '',
		loaded: false
	};
}

const prefs = loadPrefs();

interface CopyWrite {
	feedback: CopyFeedback;
	preview?: DiffHunk[];
	restoreRanges: CopiedLines[];
}

export interface CopiedBlock {
	original: CopyFeedback;
	copiedAt: number;
	fading: boolean;
	feedback: CopyFeedback;
	undo?: ChangeSet;
}

const copyHistoryEffect = StateEffect.define<{
	feedback: CopyFeedback;
	restoreRanges: CopiedLines[];
	reversed: boolean;
}>();

function hunkCopyRanges(hunk: DiffHunk, target: Side): { source: CopiedLines; before: CopiedLines } {
	const left = { from: hunk.leftStart, to: hunk.leftEnd };
	const right = { from: hunk.rightStart, to: hunk.rightEnd };
	return target === 'left' ? { source: right, before: left } : { source: left, before: right };
}

const SIDES: readonly Side[] = ['left', 'right'];
const COPY_DWELL_MS = 600;
const COPY_HIGHLIGHT_MS = 3000;
export const COPY_FADE_MS = 300;
export const compareEditorConfig = new Compartment();

export class FileCompareStore {
	/** The workspace is shown in place of P2, P23 and P3. */
	active: boolean = $state(false);
	/** The explorer tab that shows the workspace: the one it was opened in. Another
	 *  explorer tab shows its own panels until the user comes back. */
	tabId: string | null = $state(null);
	returnTo: ComparisonHome | undefined = $state();
	mode: 'text' | 'preview' | 'visual' = $state('text');
	#documents = new SvelteMap<SideState, CompareDocument>();
	#copying = $state(false);
	previewZoom = $state(0);
	#zoomPosition = writable<DocZoomDock>('statusbar-right');
	readonly zoomDock = {
		subscribe: this.#zoomPosition.subscribe,
		pin: (dock: DocZoomDock) => this.#zoomPosition.set(dock),
		reset: () => this.#zoomPosition.set('statusbar-right')
	};
	#pageFits = new SvelteMap<SideState, { width: number; height: number }>();

	get zoom(): number {
		if (this.mode === 'text') return this.previewZoom || 1;
		return this.previewZoom || this.fitScale('width');
	}

	fitScale(axis: 'width' | 'height'): number {
		const scales = [this.left, this.right].flatMap((file) => {
			const fit = file && this.#pageFits.get(file);
			return fit ? [fit[axis]] : [];
		});
		return scales.length ? Math.min(...scales) : 1;
	}

	setPageFit(file: SideState, fit: { width: number; height: number } | null) {
		if (fit) this.#pageFits.set(file, fit);
		else this.#pageFits.delete(file);
	}

	setZoom(value: number) {
		this.previewZoom = Math.min(2, Math.max(0.5, value));
	}
	copyReview = $state.raw<{
		original: string;
		preview: string;
		assessment: SaveAssessment;
		respond: (approved: boolean) => void;
	} | null>(null);
	status: DiffStatus = $state('idle');
	left: SideState | null = $state(null);
	right: SideState | null = $state(null);
	hunks: DiffHunk[] = $state([]);
	stats: DiffStats | null = $state(null);
	identical: boolean = $state(false);
	equal: boolean = $state(false);
	filtersActive: boolean = $state(false);
	options: DiffOptions = $state({ ...prefs.options });
	changesOnly: boolean = $state(prefs.changesOnly);
	keepChangesVisible = $state(prefs.keepChangesVisible);
	copiedBlocks = $state.raw<CopiedBlock[]>([]);
	legendExpanded: boolean = $state(prefs.legendExpanded);
	/** Index of the current difference, -1 when there is none. */
	current: number = $state(-1);
	navigation = $state.raw({ smooth: false });
	selection = $state.raw<CompareSelection | null>(null);
	copyFeedback = $state.raw<CopyFeedback | null>(null);
	copyVisibleRanges = $state.raw<CopyFeedback['ranges'] | undefined>();

	copyHolding = $state(false);
	saving = $state(false);
	activeSide = $state<Side>('left');
	closePrompt = $state.raw<Side[] | null>(null);
	saveError = $state('');
	recoveryStatus = $state<DraftStatus>('clean');
	error: DiffError | null = $state(null);
	/** First file of "Select for Compare"; the next file pairs with it. */
	remembered: string | null = $state(null);
	/** Ids of the collapsed unchanged blocks the user opened. */
	expanded: number[] = $state([]);

	#call: CompareCall | null = null;
	#runId = 0;
	#resumeText = false;
	#editorStates = new WeakMap<SideState, EditorState>();
	#editorViews = new WeakMap<SideState, EditorView>();
	#previewDrafts = new WeakMap<SideState, DirtyFileEntry>();
	#savedText = new WeakMap<SideState, { original: string; content: string }>();
	#historyVersion = $state(0);
	#recovery?: CompareRecovery;
	#backupExcluded: Side[] = [];
	#resolveClose?: (proceed: boolean) => void;
	#copyLayoutHunks = $state.raw<DiffHunk[] | null>(null);
	#copyNavigation: { target: Side; after: number; waited: boolean; advance: boolean } | null = null;
	#copyJumpTimer: ReturnType<typeof setTimeout> | undefined;
	#copyFadeTimer: ReturnType<typeof setTimeout> | undefined;
	#closedPaths = $state<Partial<Record<Side, string>>>({});

	get hunkCount(): number {
		return this.hunks.length;
	}

	get displayHunks(): DiffHunk[] {
		return this.#copyLayoutHunks ?? this.hunks;
	}

	/** True while a comparison is on its way and can still be cancelled. */
	get busy(): boolean {
		return this.status === 'loading' || this.status === 'comparing';
	}

	/** True when both files are in memory, so the diff can be recalculated without the disk. */
	get loaded(): boolean {
		return !!this.left?.loaded && !!this.right?.loaded;
	}

	get documentText(): boolean {
		return isDocumentComparePath(this.left?.path ?? '') || isDocumentComparePath(this.right?.path ?? '');
	}

	get readOnlyDocument(): boolean {
		if (!this.documentText) return false;
		const loaded = [this.left, this.right].filter((file): file is SideState => !!file?.loaded);
		return loaded.some((file) => !this.document(file)) || (loaded.length > 0 && loaded.every((file) => {
			const document = this.document(file);
			return document && get(document.workspace.state).info?.capabilities.editText === false;
		}));
	}

	get previewAvailable(): boolean {
		return this.documentText;
	}

	get mixedDocuments(): boolean {
		return this.documentText && !!this.left && !!this.right &&
			extensionOf(this.left.path) !== extensionOf(this.right.path);
	}

	get pdfComparison(): boolean {
		return [this.left, this.right].some((file) => file && extensionOf(file.path) === 'pdf');
	}

	document(file: SideState): CompareDocument | undefined {
		return this.#documents.get(file);
	}

	#releaseDocuments() {
		for (const [file, document] of this.#documents) {
			if (this.active && (file === this.left || file === this.right)) continue;
			document.close();
			this.#documents.delete(file);
		}
	}

	async #prepareDocument(file: SideState) {
		const docxAsOdt = this.mixedDocuments && extensionOf(file.path) === 'docx';
		const existing = this.document(file);
		if (existing?.docxAsOdt === docxAsOdt) return existing.ready;
		// Keep a converted draft when its partner is replaced by another DOCX.
		if (existing?.docxAsOdt && file.content !== this.#savedContent(file)) return existing.ready;
		if (existing) {
			if (file.content === this.#savedContent(file)) file.loaded = false;
			existing.close();
			this.#documents.delete(file);
			this.#editorStates.delete(file);
		}
		const document = new CompareDocument(file, docxAsOdt, (text) => {
			if (this.document(file) !== document) return;
			this.#historyVersion++;
			if (text === file.content) return;
			file.content = text;
			file.finalNewline = text.endsWith('\n');
			this.#editorStates.delete(file);
			if (this.#copying) this.#resetHighlights();
			else this.#clearCopyFeedback();
			this.clearSelection();
			this.#updateRecovery(false);
			void this.refresh(true);
		}, (error) => {
			if (this.document(file) === document) this.#fail(normalizeError(error));
		});
		this.#documents.set(file, document);
		try {
			await document.ready;
		} catch (error) {
			document.close();
			if (this.document(file) === document) this.#documents.delete(file);
			throw error;
		}
	}

	get canCopy(): boolean {
		return this.status === 'ready' && this.loaded && !this.readOnlyDocument && !this.saving && !this.closePrompt && !this.#copying && !this.copyReview;
	}

	canCopyTo(side: Side): boolean {
		if (!this.canCopy) return false;
		const file = this.side(side);
		if (!file || !isDocumentComparePath(file.path)) return !!file;
		const document = this.document(file);
		return !!document && !!get(document.workspace.state).info?.capabilities.editText;
	}

	get canUndoCopy(): boolean {
		return this.canHistory(this.focusedSide, false);
	}

	get canRedoCopy(): boolean {
		return this.canHistory(this.focusedSide, true);
	}

	get focusedSide(): Side {
		return this.side(this.activeSide)?.loaded ? this.activeSide : this.activeSide === 'left' ? 'right' : 'left';
	}

	get dirtySides(): Side[] {
		return SIDES.filter((side) => this.isDirty(side));
	}

	get visualAvailable(): boolean {
		const left = this.left?.path;
		const right = this.right?.path;
		return !!left && !!right && isDocumentComparePath(left) && extensionOf(left) === extensionOf(right);
	}

	setMode(mode: 'text' | 'preview' | 'visual'): void {
		if (mode === 'preview' && !this.previewAvailable) return;
		if (this.mode === mode || (mode === 'visual' && (!this.visualAvailable || this.dirtySides.length))) return;
		this.mode = mode;
		this.clearSelection();
		if (mode === 'visual' && this.busy) {
			this.#resumeText = true;
			this.cancel();
		} else if (mode !== 'visual' && this.#resumeText) {
			this.#resumeText = false;
			void this.refresh();
		}
	}

	side(side: Side): SideState | null {
		return side === 'left' ? this.left : this.right;
	}

	isDirty(side: Side): boolean {
		const state = this.side(side);
		return !!state?.loaded && !this.readOnlyDocument && state.content !== this.#savedContent(state);
	}

	#savedContent(file: SideState): string {
		const cached = this.#savedText.get(file);
		if (cached?.original === file.original) return cached.content;
		const content = toLf(file.original);
		this.#savedText.set(file, { original: file.original, content });
		return content;
	}

	// ─── Opening and closing ────────────────────────────────────────────────

	/** Show the workspace. No path keeps the files already in it; otherwise each path takes
	 *  its side and a missing one is left for the user to pick. `tabId` is the explorer tab
	 *  that shows it; without it, the active one. */
	async open(leftPath: string | null, rightPath: string | null, tabId?: string | null,
		{ resume = true, returnTo }: { resume?: boolean; returnTo?: ComparisonHome } = {}): Promise<boolean> {
		if (this.active && resume && !leftPath && !rightPath) return true;
		if ((this.saving || this.closePrompt || this.dirtySides.length ||
			this.recoveryStatus === 'failed' || this.recoveryStatus === 'saving' || this.recoveryStatus === 'unsaved') &&
			!await this.confirmLeave()) return false;
		this.#claim(tabId);
		this.#closedPaths = {};
		this.returnTo = returnTo;
		this.mode = 'text';
		this.#resumeText = false;
		this.#clearCopyFeedback();
		this.clearSelection();
		if (resume && !leftPath && !rightPath && this.left?.path && this.right?.path) {
			leftPath = this.left.path;
			rightPath = this.right.path;
		}
		this.#stop();
		this.#runId += 1;
		this.active = true;
		this.#startRecovery();
		this.left = leftPath ? emptySide(leftPath) : null;
		this.right = rightPath ? emptySide(rightPath) : null;
		this.activeSide = leftPath ? 'left' : 'right';
		if (this.previewAvailable) this.mode = 'preview';
		this.#clearDiff();
		void this.refresh();
		return true;
	}

	async close(): Promise<boolean> {
		if (!await this.confirmLeave()) return false;
		this.cancel();
		this.#clearCopyFeedback();
		this.clearSelection();
		this.#closedPaths = {};
		this.active = false;
		this.#releaseDocuments();
		if (this.tabId && sessions.get(this.tabId) === this) sessions.delete(this.tabId);
		this.returnTo = undefined;
		this.#editorStates = new WeakMap();
		this.#editorViews = new WeakMap();
		this.#recovery = undefined;
		return true;
	}

	/** The workspace moves to `tabId`, or to the explorer tab that is active. */
	#claim(tabId?: string | null): void {
		this.tabId = tabId ?? get(activeTab)?.id ?? null;
		if (this.tabId) sessions.set(this.tabId, this);
	}

	async setFile(side: Side, path: string): Promise<void> {
		if (this.side(side)?.path === path) return;
		const other = this.side(side === 'left' ? 'right' : 'left');
		const problem = other?.path
			? pairProblem(side === 'left' ? path : other.path, side === 'left' ? other.path : path)
			: singleProblem(path);
		if (problem) {
			notifyHint({ messageKey: `diff.error.${problem}` });
			return;
		}
		if (!await this.confirmLeave([side])) return;
		this.#stop();
		this.#runId += 1;
		delete this.#closedPaths[side];
		if (side === 'left') this.left = emptySide(path);
		else this.right = emptySide(path);
		this.mode = this.previewAvailable ? 'preview' : 'text';
		this.#clearCopyFeedback();
		if (!this.active) this.#claim();
		this.active = true;
		this.#updateRecovery();
		this.#clearDiff();
		void this.refresh();
	}

	/** Both files at once, in the order they were given (dropped together). */
	async setSides(leftPath: string, rightPath: string): Promise<void> {
		const problem = pairProblem(leftPath, rightPath);
		if (problem) {
			notifyHint({ messageKey: `diff.error.${problem}` });
			return;
		}
		if (!await this.confirmLeave()) return;
		this.#stop();
		this.#runId += 1;
		this.#closedPaths = {};
		this.left = emptySide(leftPath);
		this.right = emptySide(rightPath);
		this.mode = this.previewAvailable ? 'preview' : 'text';
		this.#clearCopyFeedback();
		if (!this.active) this.#claim();
		this.active = true;
		this.#startRecovery();
		this.#clearDiff();
		void this.refresh();
	}

	async closeFile(side: Side): Promise<void> {
		const path = this.side(side)?.path;
		if (!path) return;
		if (!await this.confirmLeave([side])) return;
		this.#closedPaths[side] = this.side(side)?.path ?? path;
		this.#stop();
		this.#runId += 1;
		if (side === 'left') this.left = null;
		else this.right = null;
		this.#releaseDocuments();
		this.#clearCopyFeedback();
		this.#updateRecovery();
		this.#clearDiff();
		this.status = 'idle';
	}

	canUndoClose(side: Side): boolean {
		return this.active && !!this.#closedPaths[side];
	}

	undoClose(side: Side): void {
		const path = this.#closedPaths[side];
		if (this.active && path) void this.setFile(side, path);
	}

	swap(): void {
		if (!this.left || !this.right || this.saving || this.closePrompt) return;
		this.#clearCopyFeedback();
		this.#copyLayoutHunks = null;
		const { left, right } = this;
		this.left = right;
		this.right = left;
		this.activeSide = this.activeSide === 'left' ? 'right' : 'left';
		this.clearSelection();
		if (this.error?.side) {
			this.error = { ...this.error, side: this.error.side === 'left' ? 'right' : 'left' };
		}
		// The same texts seen from the other side: no new run is needed.
		this.hunks = this.hunks.map(swapHunk);
		if (this.stats)
			this.stats = { ...this.stats, added: this.stats.removed, removed: this.stats.added };
		this.#updateRecovery();
		if (this.busy) void this.refresh(true);
	}

	// ─── Running ────────────────────────────────────────────────────────────

	/** Compare the current files. A file that is already in memory is sent as text, so an
	 *  unsaved draft is compared as it stands; any other file is read from disk. */
	async refresh(preserveViewport = false): Promise<void> {
		this.#stop();
		const runId = ++this.#runId;
		const { left, right } = this;
		this.#releaseDocuments();
		if (!this.previewAvailable && this.mode === 'preview') this.mode = 'text';
		if (!left?.path || !right?.path) {
			this.status = 'idle';
			this.#clearDiff();
			return;
		}
		const problem = pairProblem(left.path, right.path);
		if (problem) {
			this.#fail({ code: problem, side: null, message: problem });
			return;
		}
		this.status = left.loaded && right.loaded ? 'comparing' : 'loading';
		this.error = null;
		if (this.previewAvailable) {
			try {
				await Promise.all([this.#prepareDocument(left), this.#prepareDocument(right)]);
			} catch (error) {
				if (runId === this.#runId) {
					const failure = normalizeError(error);
					const message = error instanceof Error ? error.message : failure.message;
					this.#fail({ code: failure.code === 'changed_on_disk' ? failure.code : 'unreadable', side: null, message });
					this.#reportSave(message);
				}
				return;
			}
			if (runId !== this.#runId || !left.loaded || !right.loaded) return;
		}

		const request: DiffRequest = {
			left: { path: left.path, text: this.#textForDiff(left) },
			right: { path: right.path, text: this.#textForDiff(right) },
			options: { ...this.options }
		};
		const call = compareText(request);
		this.#call = call;
		let result: DiffResult;
		try {
			result = await call.promise;
		} catch (err) {
			if (runId === this.#runId) this.#fail(normalizeError(err));
			return;
		} finally {
			if (this.#call === call) this.#call = null;
		}
		if (runId !== this.#runId) return;
		this.#accept(result, preserveViewport);
	}

	cancel(): void {
		this.cancelCopyNavigation();
		this.#stop();
		this.#runId += 1;
		if (this.busy) this.status = 'cancelled';
		for (const [file, document] of this.#documents) {
			if (file.loaded) continue;
			document.close();
			this.#documents.delete(file);
		}
	}

	#stop(): void {
		this.#call?.cancel();
		this.#call = null;
	}

	#textForDiff(state: SideState): string | null {
		if (!state.loaded) return null;
		return state.content === this.#savedContent(state) ? state.original : toDisk(state.content, state.lineEnding);
	}

	#accept(result: DiffResult, preserveViewport: boolean): void {
		const adoptedLeft = this.#fill(this.left, result.left);
		const adoptedRight = this.#fill(this.right, result.right);
		if (adoptedLeft || adoptedRight) {
			this.#updateRecovery();
			void this.refresh(preserveViewport);
			return;
		}
		this.hunks = result.hunks;
		this.#copyLayoutHunks = null;
		this.stats = result.stats;
		this.identical = result.identical;
		this.equal = result.equal;
		this.filtersActive = result.filtersActive;
		this.status = 'ready';
		this.error = null;
		// Stay on the same difference when the list changes (a filter, an applied arrow);
		// only a first result starts at the first one.
		this.current = result.hunks.length
			? Math.min(Math.max(this.current, 0), result.hunks.length - 1)
			: -1;
		if (!preserveViewport && !this.copyFeedback) this.navigation = { smooth: false };
		this.#navigateAfterCopy();
	}

	/** Show the hidden lines of a collapsed block on both files. */
	expand(id: number): void {
		if (!this.expanded.includes(id)) this.expanded = [...this.expanded, id];
	}

	#fill(state: SideState | null, text: DiffResult['left']): boolean {
		if (!state || state.loaded) return false;
		state.content = toLf(text.text);
		state.original = text.text;
		state.encoding = text.encoding;
		state.lineEnding = text.lineEnding;
		state.finalNewline = text.finalNewline;
		state.stamp = text.stamp;
		state.loaded = true;
		const draft = isDocumentComparePath(state.path) ? null : dirtyFiles.peek(state.path);
		if (!draft || draft.managed) return false;
		this.#previewDrafts.set(state, draft);
		const fromPreview = (value: string) => state.encoding === 'utf-8-bom' ? value.replace(/^\uFEFF/, '') : value;
		state.original = fromPreview(draft.original);
		state.content = toLf(fromPreview(draft.content));
		state.finalNewline = state.content.endsWith('\n');
		return this.#textForDiff(state) !== text.text;
	}

	#fail(error: DiffError): void {
		this.cancelCopyNavigation();
		this.status = error.code === 'E_CANCELED' ? 'cancelled' : 'error';
		this.error = error;
		this.#clearDiff();
		const key = CATALOG_KEY[error.code];
		if (key) notifyHint({ messageKey: key });
	}

	#clearDiff(): void {
		this.clearSelection();
		this.hunks = [];
		this.#copyLayoutHunks = null;
		this.stats = null;
		this.current = -1;
		this.identical = false;
		this.equal = false;
		this.expanded = [];
	}

	// ─── Options and view ───────────────────────────────────────────────────

	setOptions(patch: Partial<DiffOptions>): void {
		this.options = { ...this.options, ...patch };
		this.#savePrefs();
		void this.refresh();
	}

	resetOptions(): void {
		this.options = {
			...this.options,
			ignoreWhitespace: 'none',
			ignoreLineEndings: true,
			ignoreCase: false,
			ignoreEmptyLines: false
		};
		this.#savePrefs();
		void this.refresh();
	}

	setChangesOnly(value: boolean): void {
		this.changesOnly = value;
		this.#savePrefs();
	}

	toggleLegend(): void {
		this.legendExpanded = !this.legendExpanded;
		this.#savePrefs();
	}

	#savePrefs(): void {
		savePrefs({
			options: { ...this.options },
			changesOnly: this.changesOnly,
			legendExpanded: this.legendExpanded,
			keepChangesVisible: this.keepChangesVisible
		});
	}

	// ─── Moving between differences ─────────────────────────────────────────

	goTo(index: number): void {
		this.cancelCopyNavigation();
		const count = this.hunks.length;
		if (!count) return;
		this.clearSelection();
		this.current = ((index % count) + count) % count;
		this.navigation = { smooth: false };
	}

	next(): void {
		this.goTo(this.current + 1);
	}

	prev(): void {
		this.goTo(this.current - 1);
	}

	first(): void {
		this.goTo(0);
	}

	last(): void {
		this.goTo(this.hunks.length - 1);
	}

	// ─── Arrows: copy a difference to the other file ────────────────────────

	cancelCopyNavigation(): void {
		if (!this.#copyNavigation) return;
		clearTimeout(this.#copyJumpTimer);
		this.#copyNavigation = null;
		this.copyHolding = false;
	}

	setKeepChangesVisible(checked: boolean): void {
		this.keepChangesVisible = checked;
		this.#savePrefs();
		clearTimeout(this.#copyFadeTimer);
		this.copiedBlocks = this.copiedBlocks.map((block) => ({ ...block, copiedAt: Date.now(), fading: false }));
		if (this.copiedBlocks.length) this.#showHighlights();
	}

	undoBlock(block: CopiedBlock): void {
		const file = this.side(block.feedback.target);
		if (!file || !block.undo || !this.copiedBlocks.includes(block) || this.saving || this.closePrompt) return;
		this.copiedBlocks = this.copiedBlocks.filter((item) => item !== block);
		this.#dispatchEditor(file, this.editorState(file).update({
			changes: block.undo,
			annotations: isolateHistory.of('full'),
			userEvent: 'input.compare.undoBlock'
		}));
	}

	#clearCopyFeedback(): void {
		this.copiedBlocks = [];
		this.#resetHighlights();
	}

	#resetHighlights(): void {
		this.cancelCopyNavigation();
		clearTimeout(this.#copyFadeTimer);
		this.copyFeedback = null;
		this.copyVisibleRanges = undefined;

	}

	#showCopyFeedback(feedback: CopyFeedback): void {
		this.copyFeedback = feedback;
		this.#showHighlights();
		this.copyHolding = true;
		const pending = {
			target: feedback.target,
			after: feedback.ranges[feedback.target].at(-1)?.to ?? 0,
			waited: false,
			advance: feedback.kind !== 'undo'
		};
		this.#copyNavigation = pending;
		this.#copyJumpTimer = setTimeout(() => {
			pending.waited = true;
			this.#navigateAfterCopy();
		}, COPY_DWELL_MS);
		}

	#showHighlights(): void {
		if (!this.copiedBlocks.length) return;
		this.copyVisibleRanges = {
			left: this.copiedBlocks.flatMap(({ feedback }) => feedback.ranges.left),
			right: this.copiedBlocks.flatMap(({ feedback }) => feedback.ranges.right)
		};
		if (this.keepChangesVisible) return;
		const now = Date.now();
		const next = Math.min(...this.copiedBlocks.map((block) =>
			block.copiedAt + COPY_HIGHLIGHT_MS + (block.fading ? COPY_FADE_MS : 0)));
		if (!Number.isFinite(next)) return;
		this.#copyFadeTimer = setTimeout(() => {
			const time = Date.now();
			this.copiedBlocks = this.copiedBlocks
				.filter((block) => time < block.copiedAt + COPY_HIGHLIGHT_MS + COPY_FADE_MS)
				.map((block) => time >= block.copiedAt + COPY_HIGHLIGHT_MS
					? { ...block, fading: true } : block);
			if (this.copiedBlocks.length) this.#showHighlights();
			else {
				this.copyFeedback = null;
				if (!this.selection) this.copyVisibleRanges = undefined;
			}
		}, Math.max(0, next - now));
	}

	#navigateAfterCopy(): void {
		const pending = this.#copyNavigation;
		if (!pending?.waited || this.status !== 'ready') return;
		this.cancelCopyNavigation();
		if (!pending.advance || !this.hunks.length) return;
		const next = this.hunks.findIndex((hunk) => pending.target === 'left'
			? hunk.leftStart >= pending.after || hunk.leftEnd > pending.after
			: hunk.rightStart >= pending.after || hunk.rightEnd > pending.after);
		this.current = Math.max(next, 0);
		this.navigation = { smooth: true };
	}

	#feedback(target: Side, source: CopiedLines[], destination: CopiedLines[], kind: CopyFeedback['kind'], count: number): CopyFeedback {
		return {
			target, kind, count,
			ranges: target === 'left' ? { left: destination, right: source } : { left: source, right: destination }
		};
	}

	clearSelection(side?: Side): void {
		if (side && this.selection?.side !== side) return;
		this.selection = null;
		if (!this.copiedBlocks.length) this.copyVisibleRanges = undefined;
	}

	applySelection(target: Side, leftLayout: SideLayout, rightLayout: SideLayout): void {
		const selection = this.selection;
		const sourceLayout = target === 'right' ? leftLayout : rightLayout;
		const destination = this.side(target);
		if (
			!this.canCopy || !selection || selection.side === target ||
			selection.layout !== sourceLayout || !destination
		) return;
		if ('hunk' in selection) {
			this.apply(selection.hunk, target);
			return;
		}
		const source = this.side(selection.side);
		if (!source) return;
		const { content, sourceRanges, targetRanges, restoreRanges } = copyTextSelection(
			selection, source.content, destination.content, this.hunks
		);
		const count = sourceRanges.reduce((total, span) => total + span.to - span.from, 0);
		this.#write(target, content, {
			feedback: this.#feedback(target, sourceRanges, targetRanges, 'lines', count),
			restoreRanges
		});
	}

	editorState(file: SideState): EditorState {
		let state = this.#editorStates.get(file);
		if (!state) {
			const position = file.position;
			const clamp = (offset: number) => Math.max(0, Math.min(offset, file.content.length));
			state = EditorState.create({
				doc: file.content,
				selection: { anchor: clamp(position?.anchor ?? 0), head: clamp(position?.head ?? 0) },
				extensions: [
					history(),
					invertedEffects.of((transaction) => transaction.effects.flatMap((effect) =>
						effect.is(copyHistoryEffect) ? [copyHistoryEffect.of({ ...effect.value, reversed: !effect.value.reversed })] : [])),
					EditorState.lineSeparator.of('\n'),
					compareEditorConfig.of([])
				]
			});
			this.#editorStates.set(file, state);
		}
		return state;
	}

	attachEditor(file: SideState, view: EditorView): () => void {
		this.#editorViews.set(file, view);
		return () => {
			if (this.#editorViews.get(file) === view) this.#editorViews.delete(file);
		};
	}

	recordPosition(file: SideState, position: ComparePosition): void {
		const previous = file.position;
		if (previous && Object.entries(position).every(([key, value]) => previous[key as keyof ComparePosition] === value)) return;
		file.position = position;
		if (this.dirtySides.length && !this.saving && !this.closePrompt) this.#updateRecovery(false);
	}

	acceptEditor(file: SideState, transaction: Transaction, copy?: CopyWrite): void {
		this.#editorStates.set(file, transaction.state);
		if (!transaction.docChanged) return;
		const document = this.document(file);
		if (document) {
			this.#editorStates.delete(file);
			return;
		}
		const side = this.left === file ? 'left' : this.right === file ? 'right' : null;
		if (!side) return;
		this.#historyVersion += 1;
		this.activeSide = side;
		this.#resetHighlights();
		this.clearSelection();
		this.#copyLayoutHunks = copy?.preview ?? null;
		file.content = transaction.newDoc.toString();
		file.finalNewline = file.content.endsWith('\n');
		const { anchor, head } = transaction.newSelection.main;
		file.position = { top: 0, left: 0, ...file.position, anchor, head };
		const copyEvent = transaction.effects.find((effect) => effect.is(copyHistoryEffect));
		// Keep earlier copies aligned with edits on either side.
		this.copiedBlocks = this.copiedBlocks.flatMap((block) => {
			if (copyEvent?.value.reversed && block.original === copyEvent.value.feedback) return [];
			const ranges = block.feedback.ranges;
			const spans = ranges[side].map((span) => {
				const boundary = (line: number) => line >= transaction.startState.doc.lines
					? transaction.startState.doc.length
					: transaction.startState.doc.line(line + 1).from;
				const from = transaction.changes.mapPos(boundary(span.from), 1);
				const to = transaction.changes.mapPos(boundary(span.to), -1);
				const start = transaction.newDoc.lineAt(from).number - 1;
				const end = transaction.newDoc.lineAt(to);
				return { ...span, from: start, to: from >= to ? start : end.number - Number(to === end.from) };
			});
			if (!block.undo) return [];
			const undo = side === block.feedback.target ? block.undo.map(transaction.changes) : block.undo;
			if (undo.empty) return [];
			return [{ ...block, undo, feedback: { ...block.feedback, ranges: { ...ranges, [side]: spans } } }];
		});
		if (copyEvent?.is(copyHistoryEffect)) {
			const { feedback, restoreRanges, reversed } = copyEvent.value;
			const current: CopyFeedback = reversed
				? this.#feedback(side, [], restoreRanges, 'undo', feedback.count)
				: side === feedback.target ? feedback : {
					...feedback, target: side, ranges: { left: feedback.ranges.right, right: feedback.ranges.left }
				};
			if (!reversed) {
				this.copiedBlocks = [...this.copiedBlocks, {
					original: feedback,
					copiedAt: Date.now(),
					fading: false,
					feedback: current,
					undo: transaction.changes.invert(transaction.startState.doc)
				}];
			}
			this.#showCopyFeedback(current);
		} else if (this.copiedBlocks.length) {
			this.#showHighlights();
		}
		this.#updateRecovery(!!copyEvent || transaction.isUserEvent('undo') || transaction.isUserEvent('redo'));
		void this.refresh(true);
	}

	canHistory(side: Side, forward: boolean): boolean {
		// EditorState is immutable and stored outside the rune proxies.
		void this.#historyVersion;
		const file = this.side(side);
		const document = file && this.document(file);
		if (document) {
			const info = get(document.workspace.state).info;
			return !this.saving && !this.closePrompt && !this.#copying && !!(forward ? info?.canRedo : info?.canUndo);
		}
		const state = file && this.#editorStates.get(file);
		return this.active && !this.saving && !this.closePrompt && !!state && (forward ? redoDepth(state) : undoDepth(state)) > 0;
	}

	undoCopy(side = this.focusedSide): void {
		this.#history(side, false);
	}

	redoCopy(side = this.focusedSide): void {
		this.#history(side, true);
	}

	#history(side: Side, forward: boolean): void {
		const file = this.side(side);
		if (!file || !this.canHistory(side, forward)) return;
		const document = this.document(file);
		if (document) {
			void document.workspace.history(forward ? 'redo' : 'undo').catch(() => {});
			return;
		}
		const command = forward ? redo : undo;
		command({
			state: this.editorState(file),
			dispatch: (transaction) => this.#dispatchEditor(file, transaction)
		});
	}

	#dispatchEditor(file: SideState, transaction: Transaction, copy?: CopyWrite): void {
		// CodeMirror views accept the same transaction as the stored state. Updating the view
		// directly avoids re-entering its dispatch callback for programmatic edits.
		this.#editorViews.get(file)?.update([transaction]);
		this.acceptEditor(file, transaction, copy);
	}

	#recordDocumentCopy(copy: CopyWrite) {
		const { target } = copy.feedback;
		const [before] = copy.restoreRanges;
		const [after] = copy.feedback.ranges[target];
		const earlier = copy.feedback.kind === 'all' || !before || !after ? [] : this.copiedBlocks.flatMap((block) => {
			const spans = block.feedback.ranges[target];
			if (spans.some((span) => span.from < before.to && span.to > before.from)) return [];
			const delta = after.to - before.to;
			const moved = spans.map((span) => span.from < before.to
				? span : { ...span, from: span.from + delta, to: span.to + delta });
			return [{ ...block, feedback: {
				...block.feedback, ranges: { ...block.feedback.ranges, [target]: moved }
			} }];
		});
		this.copiedBlocks = [...earlier, {
			original: copy.feedback, feedback: copy.feedback, copiedAt: Date.now(), fading: false
		}];
	}

	#write(side: Side, content: string, copy: CopyWrite): void {
		const file = this.side(side);
		if (!file || content === file.content || !this.canCopyTo(side)) return;
		const document = this.document(file);
		if (document) {
			if (!document.current || [...this.#documents.values()].some((item) => !item.current)) return;
			this.#copying = true;
			this.activeSide = side;
			const sourceSide = side === 'left' ? 'right' : 'left';
			const source = this.side(sourceSide);
			void document.replace(file.content, content, source && this.document(source),
				copy.feedback.ranges[sourceSide], copy.feedback.ranges[side]).then(() => {
				if (this.document(file) !== document) return;
				if (file.content === content) {
					this.#recordDocumentCopy(copy);
					this.#showCopyFeedback(copy.feedback);
				} else this.#reportSave(uiMessage('diff.copy.incomplete', 'The document structure prevented a complete copy. Review the remaining differences.'));
			}).catch(() => {}).finally(() => { this.#copying = false; });
			return;
		}
		const state = this.editorState(file);
		let from = 0;
		while (from < file.content.length && from < content.length && file.content[from] === content[from]) from++;
		let to = file.content.length;
		let end = content.length;
		while (to > from && end > from && file.content[to - 1] === content[end - 1]) {
			to--;
			end--;
		}
		this.#dispatchEditor(file, state.update({
			changes: { from, to, insert: content.slice(from, end) },
			effects: copyHistoryEffect.of({ feedback: copy.feedback, restoreRanges: copy.restoreRanges, reversed: false }),
			annotations: isolateHistory.of('full'),
			userEvent: 'input.compare.copy'
		}), copy);
	}

	/** Replace the hunk's lines on the target in one editor transaction. */
	apply(index: number, target: Side): void {
		const hunk = this.hunks[index];
		const source = this.side(target === 'left' ? 'right' : 'left');
		const destination = this.side(target);
		if (!this.canCopyTo(target) || !hunk || !source || !destination) return;
		const sourceLines = splitLines(source.content);
		const targetLines = splitLines(destination.content);
		const { source: { from, to }, before: { from: targetFrom, to: targetTo } } = hunkCopyRanges(hunk, target);
		// The hunk no longer describes the text (the file changed underneath): compare again.
		if (
			to > sourceLines.length ||
			targetTo > targetLines.length ||
			from > to ||
			targetFrom > targetTo
		) {
			void this.refresh();
			return;
		}
		const next = [
			...targetLines.slice(0, targetFrom),
			...sourceLines.slice(from, to),
			...targetLines.slice(targetTo)
		];
		const copied = to - from;
		const delta = copied - (targetTo - targetFrom);
		const preview = this.hunks.map((block, i) => {
			if (i < index) return block;
			const adjusted = i === index ? { ...block, kind: 'change' as const, changes: [] } : { ...block };
			if (target === 'left') {
				if (i > index) adjusted.leftStart += delta;
				adjusted.leftEnd += delta;
			} else {
				if (i > index) adjusted.rightStart += delta;
				adjusted.rightEnd += delta;
			}
			return adjusted;
		});
		this.#write(target, joinLines(next, destination.finalNewline), {
			feedback: this.#feedback(
				target, [{ from, to }], [{ from: targetFrom, to: targetFrom + copied, removedAfter: delta < 0 }],
				copied ? 'lines' : 'removed', copied || targetTo - targetFrom
			),
			preview,
			restoreRanges: [{ from: targetFrom, to: targetTo, removedAfter: delta > 0 }]
		});
	}

	/** Make the target file the same as the other one. Like apply(), this only changes the draft. */
	applyAll(target: Side): void {
		const source = this.side(target === 'left' ? 'right' : 'left');
		const destination = this.side(target);
		if (!this.canCopyTo(target) || !source || !destination) return;
		const restoreRanges: CopiedLines[] = [];
		const ranges = this.hunks.map((hunk) => {
			const { source, before } = hunkCopyRanges(hunk, target);
			const delta = (source.to - source.from) - (before.to - before.from);
			restoreRanges.push({ ...before, removedAfter: delta > 0 });
			return { ...source, removedAfter: delta < 0 };
		});
		this.#write(target, source.content, {
			feedback: this.#feedback(target, ranges, ranges, 'all', this.hunks.length),
			preview: [],
			restoreRanges
		});
	}

	save(side: Side, saveAs = false): Promise<boolean> {
		return this.saveSides([side], saveAs);
	}

	async saveSides(sides: Side[] = this.dirtySides, saveAs = false): Promise<boolean> {
		if (this.saving || this.closePrompt || this.readOnlyDocument || this.#copying || this.copyReview) return false;
		this.saveError = '';
		this.saving = true;
		try {
			await Promise.all([...this.#documents.values()].map((document) => document.settled()));
			return await this.#saveFiles(sides, saveAs);
		} finally {
			this.saving = false;
		}
	}

	async #saveFiles(sides: Side[], saveAs = false): Promise<boolean> {
		for (const side of sides) {
			const file = this.side(side);
			if (!file?.loaded || (!saveAs && !this.isDirty(side))) continue;
			try {
				const pdf = extensionOf(file.path) === 'pdf';
				const converted = pdf || this.document(file)?.docxAsOdt;
				const picked = converted
					? await pickCompareSave(file.path.replace(/\.(pdf|docx)$/i, '-edited.$1'))
					: saveAs ? await pickCompareSave(file.path) : file.path;
				if (!picked) return false;
				const destination = samePath(file.path, picked) ? file.path : picked;
				const other = this.side(side === 'left' ? 'right' : 'left');
				if (other && samePath(other.path, destination)) {
					this.#reportSave(uiMessage('diff.save.other_file', 'Choose a different destination from the other compared file.'));
					return false;
				}
				if (extensionOf(file.path) !== extensionOf(destination)) {
					this.#reportSave(uiMessage('diff.save.extension', 'Keep the original file extension in Save As.'));
					return false;
				}
				const previewDraft = dirtyFiles.peek(destination);
				if (previewDraft && previewDraft !== this.#previewDrafts.get(file)) {
					this.#reportSave(uiMessage('warnings.diff.draft', 'This file has changes in the preview editor.'));
					return false;
				}
				if (converted) {
					const document = this.document(file);
					if (!document?.revision || !document.current) return false;
					const { converter } = await import('$lib/file-converter/converter-v1-0/store.svelte');
					const { bridge } = await import('$lib/file-converter/converter-v1-0/service');
					const addons = { ...converter.addons };
					if (pdf && !(await bridge.capabilities(addons)).installed.libreOffice) {
						this.#reportSave(uiMessage('diff.pdf.libreoffice', 'Install LibreOffice to export the edited PDF. Your edits are still open.'));
						return false;
					}
					const request: SaveRequest = {
						expectedRevision: document.revision, format: 'odt', policy: 'semantic', destination: null
					};
					const assessment = await document.workspace.client.assess(request);
					const warning = pdf
						? uiMessage('diff.pdf.loss', 'LibreOffice will create a PDF from the edited ODT text. Original layout, images, forms, annotations and signatures may be lost.')
						: uiMessage('diff.docx.loss', 'The edited ODT will be converted back to DOCX. Formatting, embedded objects and Word-specific features may change or be lost.');
					const approved = await this.#reviewExport(file, document, request, {
						...assessment, destination,
						findings: [{ code: 'document-conversion', kind: 'known-loss', part: null, message: warning }, ...assessment.findings]
					}, other?.path, { ...addons, libreOffice: pdf });
					if (!approved) return false;
					await this.#useExport(side, destination);
					continue;
				}
				const format = officeCompareFormat(file.path);
				if (format) {
					const document = this.document(file);
					if (!document) throw new Error('Document session is unavailable');
					await document.settled();
					if (!document.current) return false;
					try {
						if (destination === file.path) {
							await document.workspace.saveOriginal();
						} else {
							const { request, assessment } = await document.workspace.assessCopy(destination, format);
							await document.workspace.saveCopy(request, assessment, false);
						}
					} catch (error) {
						if (normalizeError(error).code !== 'preservation-risk') throw error;
						const copy = destination === file.path
							? await pickCompareSave(file.path.slice(0, -format.length - 1) + '-copy.' + format) : destination;
						if (!copy) return false;
						if (extensionOf(copy) !== format || samePath(file.path, copy) ||
							(other && samePath(other.path, copy)) || dirtyFiles.peek(copy)) {
							this.#reportSave(uiMessage('diff.save.other_file', 'Choose a different destination from the other compared file.'));
							return false;
						}
						const review = await document.workspace.assessCopy(copy, format, true);
						if (!await this.#reviewExport(file, document, review.request, review.assessment, other?.path)) return false;
						await this.#useExport(side, copy);
						continue;
					}
					file.original = file.content;
					file.stamp = await fileStamp(destination) ?? '';
					if (destination !== file.path) {
						const saved = { ...file, path: destination };
						if (side === 'left') this.left = saved;
						else this.right = saved;
					}
					this.#clearCopyFeedback();
					this.#updateRecovery();
					void this.refresh(true);
					await this.flushRecovery();
					continue;
				}
				const saved = await saveCompareText(file, destination, other?.path);
				if (previewDraft && dirtyFiles.peek(destination) === previewDraft) dirtyFiles.clear(destination);
				this.#previewDrafts.delete(file);
				file.path = destination;
				file.original = saved.text;
				this.copiedBlocks = this.copiedBlocks.filter(({ feedback }) => feedback.target !== side);
				this.#resetHighlights();
				if (this.copiedBlocks.length) this.#showHighlights();
				file.stamp = saved.stamp;
				const editor = this.#editorStates.get(file);
				if (editor) this.#dispatchEditor(file, editor.update({ annotations: isolateHistory.of('full') }));
				this.#updateRecovery();
				void this.refresh(true);
				await this.flushRecovery();
			} catch (error) {
				const { code } = normalizeError(error);
				const message = (code === 'io' || this.document(file)) && error instanceof Error ? error.message
					: code === 'changed_on_disk'
					? uiMessage('diff.save.changed_on_disk', 'The file changed on disk. Use Save As to keep your changes.')
					: code === 'same_file'
						? uiMessage('diff.save.other_file', 'Choose a different destination from the other compared file.')
						: uiMessage('diff.save.failed', 'Could not save {name}. Your changes are still open.', { name: fileNameOf(file.path) });
				this.#reportSave(code === 'odt_preservation' || code === 'preservation-risk'
					? uiMessage('diff.save.document_preservation', 'These edits cannot be saved without changing the document structure or formatting. Your edits are still open.')
					: message);
				return false;
			}
		}
		return true;
	}

	async #reviewExport(
		file: SideState, document: CompareDocument, request: SaveRequest, assessment: SaveAssessment,
		otherPath = '', addons: Parameters<OfficeClient['stageExport']>[2]['addons'] = {
			libreOffice: false, poppler: false, tesseract: false, ffmpeg: false
		}
	): Promise<boolean> {
		const destination = assessment.destination;
		if (!destination || !assessment.canSave) {
			throw new Error(assessment.findings.map((item) => item.message).join('\n'));
		}
		const client = document.workspace.client;
		const stage = await client.stageExport(request, assessment.assessmentId, {
			destination, stamp: file.stamp, otherPath, addons,
			destinationStamp: samePath(file.path, destination) ? file.stamp : await fileStamp(destination)
		});
		const approved = await new Promise<boolean>((resolve) => {
			this.copyReview = {
				original: file.path, preview: stage.path, assessment,
				respond: (accept) => {
					this.copyReview = null;
					resolve(accept);
				}
			};
		});
		await client.finishExport(stage.id, approved);
		return approved;
	}

	async #useExport(side: Side, destination: string) {
		const saved = emptySide(destination);
		if (side === 'left') this.left = saved;
		else this.right = saved;
		this.#releaseDocuments();
		this.#clearCopyFeedback();
		this.#updateRecovery();
		await this.flushRecovery();
		await this.refresh(true);
	}

	#reportSave(message: string): void {
		this.saveError = message;
		if (!this.closePrompt) showSnackbar({ message, kind: 'error' });
	}

	async confirmLeave(sides: readonly Side[] = SIDES): Promise<boolean> {
		if (this.#copying || this.copyReview) return false;
		await Promise.all([...this.#documents.values()].map((document) => document.settled()));
		if (this.saving || this.closePrompt) return false;
		if (!this.dirtySides.length && !await this.flushRecovery()) return false;
		if (this.saving || this.closePrompt) return false;
		const modified = sides.filter((side) => this.isDirty(side));
		if (!modified.length) return true;
		this.saveError = '';
		return new Promise((resolve) => {
			this.#resolveClose = resolve;
			this.closePrompt = modified;
		});
	}

	cancelLeave(): void {
		if (!this.saving) this.#finishLeave(false);
	}

	async resolveLeave(selected: Side[]): Promise<void> {
		const prompt = this.closePrompt;
		if (!prompt || this.saving) return;
		this.saving = true;
		this.saveError = '';
		try {
			if (!await this.#saveFiles(selected.filter((side) => prompt.includes(side)))) return;
			const discard = prompt.filter((side) => this.isDirty(side));
			this.#backupExcluded = discard;
			this.#updateRecovery();
			if (!await this.flushRecovery()) {
				this.#backupExcluded = [];
				this.#updateRecovery();
				this.#reportSave(uiMessage('diff.recovery.cleanup_failed', 'Could not update the recovery draft. Your changes are still open.'));
				return;
			}
			this.#backupExcluded = [];
			for (const side of discard) {
				const file = this.side(side);
				if (!file) continue;
				const content = this.#savedContent(file);
				const restored = { ...file, content, finalNewline: content.endsWith('\n') };
				if (side === 'left') this.left = restored;
				else this.right = restored;
			}
			if (discard.length) {
				this.#clearCopyFeedback();
				void this.refresh(true);
			}
			this.#finishLeave(true);
		} finally {
			this.saving = false;
		}
	}

	#finishLeave(proceed: boolean): void {
		this.closePrompt = null;
		const resolve = this.#resolveClose;
		this.#resolveClose = undefined;
		resolve?.(proceed);
	}

	#startRecovery(recovered?: RecoveredComparison): void {
		this.recoveryStatus = recovered ? 'saved' : 'clean';
		this.#recovery = new CompareRecovery(() => {
			if (!this.dirtySides.some((side) => !this.#backupExcluded.includes(side))) return null;
			const snapshot = (side: Side): SideState | null => {
				const file = this.side(side);
				if (!file) return null;
				return this.isDirty(side) && !this.#backupExcluded.includes(side)
					? file
					: { ...emptySide(file.path), position: file.position };
			};
			return { left: snapshot('left'), right: snapshot('right') };
		}, () => ({ tabId: this.tabId, returnTo: this.returnTo }),
		(status) => { this.recoveryStatus = status; }, recovered?.metadata);
	}

	#updateRecovery(boundary = true): void {
		this.#recovery?.change(boundary);
	}

	flushRecovery(): Promise<boolean> {
		return this.#recovery?.flush() ?? Promise.resolve(true);
	}

	restore(recovered: RecoveredComparison, tabId: string): boolean {
		if (this.active || this.closePrompt) return false;
		this.#claim(tabId);
		this.mode = 'text';
		this.#resumeText = false;
		this.returnTo = recovered.metadata.editorState.returnTo;
		this.left = recovered.files.left;
		this.right = recovered.files.right;
		this.active = true;
		this.activeSide = this.left ? 'left' : 'right';
		if (this.previewAvailable) this.mode = 'preview';
		this.#startRecovery(recovered);
		this.#clearDiff();
		void this.refresh();
		return true;
	}

	async reload(side: Side): Promise<void> {
		const file = this.side(side);
		if (!file || !await this.confirmLeave([side])) return;
		if (side === 'left') this.left = emptySide(file.path);
		else this.right = emptySide(file.path);
		this.#clearCopyFeedback();
		this.clearSelection();
		void this.refresh();
	}


	// ─── "Select for Compare" ───────────────────────────────────────────────

	remember(path: string): void {
		this.remembered = path;
		// A toast, not a snackbar: the menu closes and nothing else on screen names the file.
		toast.info(
			get(_)('diff.menu.remembered', {
				values: { name: path.split(/[\\/]/).pop() || path }
			})
		);
	}

	/** The remembered file, unless it is the one the user clicked. */
	rememberedOtherThan(path: string): string | null {
		return this.remembered && this.remembered.toLowerCase() !== path.toLowerCase()
			? this.remembered
			: null;
	}
}

// The selection made by "Select for Compare" can span explorer tabs.
export const fileCompare = new FileCompareStore();
const sessions = new SvelteMap<string, FileCompareStore>();

export function comparisonFor(tabId: string | null | undefined): FileCompareStore | undefined {
	return tabId ? sessions.get(tabId) : undefined;
}

export function comparisons(): FileCompareStore[] {
	return [...sessions.values()];
}

export async function flushComparisons(): Promise<boolean> {
	return (await Promise.all(comparisons().map((session) => session.flushRecovery()))).every(Boolean);
}

export async function confirmComparisons(): Promise<boolean> {
	for (const session of comparisons()) {
		if (!await session.confirmLeave()) return false;
	}
	return true;
}

const comparisonContext = Symbol('fileCompare');

export function provideComparison(session: FileCompareStore): void {
	setContext(comparisonContext, session);
}

export function useComparison(): FileCompareStore {
	return getContext<FileCompareStore>(comparisonContext) ?? fileCompare;
}
