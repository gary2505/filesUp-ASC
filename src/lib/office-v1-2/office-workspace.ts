import { uiMessage } from '$lib/features/languages/i18n';
import { watchDocumentLock } from '$lib/shared/document-lock';
import { writable } from 'svelte/store';
import { dirtyFiles } from '$lib/shared/dirtyFiles.store';
import { showErrorModal } from '$lib/features/ui/ErrorModal.svelte';
import { OfficeClient, OfficeClientError, isStaleOfficeRevision } from './office-client';
import { paragraphChange } from './office-text';
import { officeTrace, officeTracePoint } from './office-typing-trace'; // T:TYP
import type {
	OfficeFormat,
	ParagraphView,
	SaveAssessment,
	SaveRequest,
	SessionInfo,
	EditKind,
	PasteFormat,
	EditResult,
	NavigationDirection,
	Selection,
	SurfaceRequest,
	SurfaceState,
	PageInfo,
	Revision
} from './office-types';

export type PageAction = 'copy' | 'cut' | 'delete' | 'split' | 'paste-before' | 'paste-after';

export interface OfficeSnapshot {
	readOnly?: 'libreOffice' | 'possible';
	cleanupToken?: string;
	info: SessionInfo | null;
	originalFindingCount: number;
	paragraphs: ParagraphView[];
	selected: string;
	draft: string;
	offset: number;
	busy: boolean;
	error: string;
	status: string;
	epoch: number;
	surface: SurfaceState | null;
}
const retained = new Map<string, OfficeWorkspace>();
let closeGuard: Promise<void> | null = null;

function installCloseGuard(): void {
	closeGuard ??= import('@tauri-apps/api/window')
		.then(async ({ getCurrentWindow }) => {
			await getCurrentWindow().onCloseRequested((event) => {
				const dirty = [...retained.values()].filter((workspace) => workspace.isDirty);
				if (!dirty.length) return;
				event.preventDefault();
				showErrorModal({
					title: uiMessage("ui.copy.unsaved_office_documents" /* Unsaved Office documents */, "Unsaved Office documents"),
					message: 'Save or explicitly discard Office edits before closing this window.',
					details: dirty.map((workspace) => workspace.path).join('\n')
				});
			});
		})
		.catch(() => {
			closeGuard = null;
		});
}

export class OfficeWorkspace {
	client = new OfficeClient();
	readonly state = writable<OfficeSnapshot>({
		info: null,
		originalFindingCount: 0,
		paragraphs: [],
		selected: '',
		draft: '',
		offset: 0,
		busy: true,
		error: '',
		status: 'Opening document…',
		epoch: 0,
		surface: null
	});
	private value: OfficeSnapshot;
	private findingsEpoch = -1;
	private managed = false;
	private queue: Promise<unknown> = Promise.resolve();
	private presentationQueue: Promise<unknown> = Promise.resolve();
	private typingBatch: { text: string; generation: number; promise: Promise<void> } | null = null;
	private lastSurfaceAt = -Infinity;
	private pending = 0;
	private foreground = 0;
	private editsPending = 0;
	private renderGeneration = 0;
	leases = 0;
	draftBoundary = false;
	readonly ready: Promise<void>;
	sourceStamp?: string;
	private readonly opening = new AbortController();

	constructor(readonly path: string, private readonly isUntitled = false, private readonly comparison = false, readonly docxAsOdt = false) {
		this.value = {
			info: null,
			originalFindingCount: 0,
			paragraphs: [],
			selected: '',
			draft: '',
			offset: 0,
			busy: true,
			error: '',
			status: 'Opening document…',
			epoch: 0,
			surface: null
		};
		this.ready = this.open();
	}
	get isDirty(): boolean {
		return !!this.value.info?.modified || this.hasDraft || this.editsPending > 0;
	}
	get isActive(): boolean {
		return this.pending > 0 || this.value.busy;
	}
	get hasDraft(): boolean {
		return this.value.draft !== (this.selectedParagraph?.text ?? '');
	}
	get selectedParagraph(): ParagraphView | undefined {
		return this.value.paragraphs.find((p) => p.id === this.value.selected);
	}

	private publish(): void {
		this.state.set({ ...this.value });
		if (this.isUntitled || this.comparison) return;
		if (this.isDirty && !this.managed) {
			this.managed = true;
			dirtyFiles.markManaged(this.path, async () => {
				try {
					await this.saveOriginal();
					return true;
				} catch (error) {
					this.fail(error);
					return false;
				}
			});
		} else if (!this.isDirty && this.managed) {
			this.managed = false;
			dirtyFiles.clear(this.path);
		}
		if (this.leases === 0 && !this.isActive) releaseOfficeWorkspace(this);
	}
	private fail(error: unknown): void {
		const message = error instanceof Error ? error.message : String(error);
		if (message === this.value.error) return;
		this.value.error = message;
		this.publish();
	}
	reportError(error: unknown): void {
		this.fail(error);
	}
	clearError(): void {
		if (!this.value.error) return;
		this.value.error = '';
		this.publish();
	}
	private async open(): Promise<void> {
		if (!this.isUntitled && !this.comparison) installCloseGuard();
		try {
			const signal = this.opening.signal;
			let pdfImport;
			if (this.comparison && /\.pdf$/i.test(this.path)) {
				const { preparePdfImport } = await import('$lib/file-converter/converter-v1-0/service');
				const { converter } = await import('$lib/file-converter/converter-v1-0/store.svelte');
				converter.start();
				pdfImport = await preparePdfImport(this.path, { ...converter.addons }, signal);
			}
			signal.throwIfAborted();
			const opened = await this.client.open(this.path, pdfImport, signal, this.comparison, this.docxAsOdt);
			this.sourceStamp = opened.sourceStamp;
			this.value.readOnly = opened.readOnly;
			this.value.cleanupToken = opened.cleanupToken;
			if (opened.readOnly && !this.comparison) this.watchLock();
			this.value.info = opened.info;
			this.value.epoch++;
			await this.refresh();
			this.value.status = '';
		} catch (error) {
			this.fail(error);
			throw error;
		} finally {
			this.value.busy = false;
			this.publish();
		}
	}
	private stopWatching?: () => void;

	private watchLock(): void {
		this.stopWatching?.();
		const client = this.client;
		const signal = this.opening.signal;
		let changed: boolean | null = null;
		this.stopWatching = watchDocumentLock(async () => {
			if (signal.aborted || client !== this.client) return true;
			if (this.isActive || this.isDirty) return false;
			changed ??= await client.recheck();
			if (changed === null) return false;
			if (signal.aborted || client !== this.client) return true;
			if (changed) {
				this.renderGeneration++;
				this.value.epoch++;
				this.value.offset = 0;
				this.value.surface = null;
				this.value.selected = '';
				this.value.draft = '';
				await this.refresh();
			} else {
				this.value.info = await client.info();
			}
			if (signal.aborted || client !== this.client) return true;
			this.value.readOnly = undefined;
			this.value.cleanupToken = undefined;
			this.publish();
			return true;
		});
	}

	private async refresh(changedNodes?: string[], update?: EditResult): Promise<void> {
		const previousCount = this.value.info?.paragraphCount;
		this.value.info = update?.info ?? await this.client.info();
		if (this.findingsEpoch !== this.value.epoch) {
			this.findingsEpoch = this.value.epoch;
			this.value.originalFindingCount = this.value.info.findings?.length ?? 0;
		}
		if (changedNodes && previousCount === this.value.info.paragraphCount) {
			const visible = new Set(this.value.paragraphs.map((paragraph) => paragraph.id));
			const ids = changedNodes.filter((id) => visible.has(id));
			const updates = update?.paragraphs ?? (ids.length ? await this.client.paragraphs(ids) : []);
			const byId = new Map(updates.map((paragraph) => [paragraph.id, paragraph]));
			this.value.paragraphs = this.value.paragraphs.map(
				(paragraph) => byId.get(paragraph.id) ?? paragraph
			);
		} else {
			this.value.paragraphs = await this.client.blocks(this.value.offset);
		}
		const selected =
			this.value.paragraphs.find((p) => p.id === this.value.selected) ?? this.value.paragraphs[0];
		this.value.selected = selected?.id ?? '';
		this.value.draft = selected?.text ?? '';
	}
	private async job<T>(action: () => Promise<T>, label: string | null = 'Working…', notify = true, traceName = label ?? 'background'): Promise<T> {
		// Every non-typing operation is an ordering barrier (navigation/save/history).
		this.typingBatch = null;
		this.pending++;
		const trace = officeTrace(`queue:${traceName}`, this.path, `pending=${this.pending} edits=${this.editsPending} rev=${this.value.info?.revision ?? '-'} gen=${this.renderGeneration}`, 'TQUE'); // T:TYP
		if (label !== null) {
			this.foreground++;
			this.value.busy = true;
			this.value.status = label;
		}
		if (notify) this.publish();
		const result = this.queue.then(async () => {
			trace('TSTA', `pending=${this.pending} edits=${this.editsPending} rev=${this.value.info?.revision ?? '-'} gen=${this.renderGeneration}`); // T:TYP
			if (label !== null) this.value.error = '';
			try { return await action(); }
			catch (error) {
				trace('TFLR', `error=${error instanceof Error ? error.message : String(error)}`); // T:TYP
				this.fail(error); throw error;
			}
			finally {
				this.pending--;
				if (label !== null) this.foreground--;
				this.value.busy = this.foreground > 0;
				if (!this.value.busy && this.value.status === label) this.value.status = '';
				if (notify) this.publish();
				else if (this.leases === 0 && !this.isActive) releaseOfficeWorkspace(this);
				trace('TEND', `pending=${this.pending} edits=${this.editsPending} busy=${this.value.busy} rev=${this.value.info?.revision ?? '-'} gen=${this.renderGeneration}`); // T:TYP
			}
		});
		this.queue = result.catch(() => {});
		return result;
	}
	async interact(request: SurfaceRequest): Promise<SurfaceState> {
		const followsEdit = this.editsPending > 0;
		return this.job(async () => {
			if (!this.value.info) throw new Error('Document is not open');
			const next = followsEdit && request.type === 'move' ? { ...request, goalX: null } : request;
			const surface = await this.client.surface(this.value.info.revision, next);
			this.value.surface = surface;
			return surface;
		}, null, true, `surface:${request.type}`);
	}
	private readAtRevision<T>(epoch: number, revision: Revision, read: (client: OfficeClient) => Promise<T>, traceName: string): Promise<T | null> {
		const generation = this.renderGeneration;
		this.pending++;
		const current = () => generation === this.renderGeneration && this.isCurrentRevision(epoch, revision);
		const result = this.presentationQueue.then(async () => {
			if (!current()) {
				officeTracePoint('TGRD', traceName, this.path, `expectedRev=${revision} currentRev=${this.value.info?.revision ?? '-'} epoch=${epoch}/${this.value.epoch} gen=${generation}/${this.renderGeneration}`); // T:TYP
				return null;
			}
			try {
				const value = await read(this.client);
				// CRITICAL for future agents: an input can arrive DURING native rendering.
				// Validate again after completion, even before its new revision is published.
				return current() ? value : null;
			}
			catch (error) {
				if (isStaleOfficeRevision(error)) {
					officeTracePoint('TGRD', traceName, this.path, `expectedRev=${revision} reason=native-stale-revision`); // T:TYP
					return null;
				}
				throw error;
			}
		}).finally(() => {
			this.pending--;
			if (this.leases === 0 && !this.isActive) releaseOfficeWorkspace(this);
		});
		this.presentationQueue = result.catch(() => {});
		return result;
	}
	isCurrentRevision(epoch: number, revision: Revision): boolean {
		return !this.value.busy && this.editsPending === 0 && epoch === this.value.epoch && revision === this.value.info?.revision;
	}
	readDocument(epoch: number, revision: Revision): Promise<ParagraphView[] | null> {
		const { info, paragraphs, offset } = this.value;
		if (!info || !this.isCurrentRevision(epoch, revision)) return Promise.resolve(null);
		if (offset === 0 && paragraphs.length === info.paragraphCount) return Promise.resolve(paragraphs);
		return this.readAtRevision(epoch, revision, (client) =>
			client.readParagraphs(info.paragraphCount, () => this.isCurrentRevision(epoch, revision)), 'document');
	}
	layoutPages(epoch: number, revision: Revision): Promise<PageInfo[] | null> {
		return this.readAtRevision(epoch, revision, (client) => client.layout(revision), 'layout');
	}
	renderPage(epoch: number, revision: Revision, page: number): Promise<ArrayBuffer | null> {
		return this.readAtRevision(epoch, revision, (client) => client.page(revision, page, 144), `render:${page}`);
	}
	private async applySurfaceText(text: string, kind: EditKind, selection?: Selection, generation = this.renderGeneration, formats?: PasteFormat[]): Promise<void> {
		const info = this.value.info;
		const current = selection ?? this.value.surface?.selection;
		if (!info || !current) throw new Error('Click in the document to start editing');
		if (!text && current.anchor.paragraph === current.focus.paragraph && current.anchor.utf8Offset === current.focus.utf8Offset) return;
		const result = await this.client.apply(info.revision, formats?.length
			? { type: 'paste-formatted', selection: current, text, formats }
			: { type: 'edit-selection', selection: current, text, kind });
		await this.refresh(result.changedNodes, result);
		// CRITICAL for future agents: preserve native undo boundaries at spaces.
		// While input is queued, present at most once per frame, then always present
		// the last edit. Authoritative edits and their selections are never delayed.
		if (kind === 'typing' && this.editsPending > 1 && performance.now() - this.lastSurfaceAt < 16) {
			if (this.value.surface) this.value.surface = { ...this.value.surface, selection: result.selection, selectedText: '', highlights: [], preview: undefined, damage: undefined };
			return;
		}
		this.value.surface = await this.client.surface(result.revision, { type: 'selection', selection: result.selection });
		this.lastSurfaceAt = performance.now();
		officeTracePoint('TCOM', 'edit-frame', this.path, `rev=${result.revision} gen=${generation}`); // T:TYP
	}
	editText(text: string, kind: EditKind = 'typing', selection?: Selection, formats?: PasteFormat[]): Promise<void> {
		this.renderGeneration++;
		officeTracePoint('TINQ', 'input-queued', this.path, `gen=${this.renderGeneration}`); // T:TYP
		const mergeable = kind === 'typing' && !selection && !/[ \r\n\t]/.test(text);
		if (mergeable && this.typingBatch) {
			this.typingBatch.text += text;
			this.typingBatch.generation = this.renderGeneration;
			return this.typingBatch.promise;
		}
		this.editsPending++;
		if (!this.value.busy) this.value.status = '';
		const batch = { text, generation: this.renderGeneration, promise: Promise.resolve() };
		batch.promise = this.job(async () => {
			if (this.typingBatch === batch) this.typingBatch = null;
			try {
				this.draftBoundary = /[\s\p{P}]$/u.test(batch.text);
				await this.applySurfaceText(batch.text, kind, selection, batch.generation, formats);
			}
			finally { this.editsPending--; }
		}, null, true, `edit:${kind}`);
		if (mergeable) this.typingBatch = batch;
		return batch.promise;
	}
	async selectionAction(expected: SurfaceState, action: 'delete' | 'bold' | 'italic', range: import('./office-types').TextRange, enabled: boolean) {
		await this.job(async () => {
			const { info, surface, readOnly } = this.value;
			if (surface !== expected || !surface.selection || readOnly || !info?.capabilities.editText) return;
			if (action === 'delete') return this.applySurfaceText('', 'delete', surface.selection);
			if (!info.capabilities.inlineFormat) return;
			const result = await this.client.apply(info.revision, {
				type: 'set-inline-format', range,
				format: { bold: null, italic: null, [action]: enabled }
			});
			await this.refresh(result.changedNodes, result);
			this.value.surface = await this.client.surface(result.revision, { type: 'selection', selection: surface.selection });
		}, null, true, 'smart-helper');
	}

	async deleteText(direction: NavigationDirection): Promise<void> {
		this.renderGeneration++;
		const generation = this.renderGeneration;
		officeTracePoint('TINQ', 'input-queued', this.path, `gen=${generation}`); // T:TYP
		this.editsPending++;
		if (!this.value.busy) this.value.status = '';
		await this.job(async () => {
			this.draftBoundary = false;
			try {
				const info = this.value.info;
				let selection = this.value.surface?.selection;
				if (!info || !selection) return;
				if (selection.anchor.paragraph === selection.focus.paragraph && selection.anchor.utf8Offset === selection.focus.utf8Offset) {
					const moved = await this.client.surface(info.revision, { type: 'move', direction, extend: true, goalX: null });
					selection = moved.selection;
					// A preceding typing batch may have deferred layout. Keep its damage
					// even though this temporary deletion selection is never displayed.
					if (moved.damage && this.value.surface) {
						this.value.surface = { ...this.value.surface, damage: moved.damage, preview: moved.preview };
						this.publish();
					}
				}
				if (selection) await this.applySurfaceText('', 'delete', selection, generation);
			} finally { this.editsPending--; }
		}, null, true, 'delete');
	}
	setDraft(text: string): void {
		this.value.draft = text;
		this.value.status = '';
		this.publish();
	}

	private async flushDraft(): Promise<void> {
		const paragraph = this.selectedParagraph;
		const info = this.value.info;
		if (!paragraph || !info) return;
		const command = paragraphChange(paragraph.id, paragraph.text, this.value.draft);
		if (command) {
			const result = await this.client.apply(info.revision, command);
			await this.refresh(result.changedNodes, result);
		}
	}
	async applyDraft(): Promise<void> {
		this.renderGeneration++;
		await this.job(async () => {
			await this.flushDraft();
			this.value.status = 'Paragraph applied';
		});
	}
	async select(id: string): Promise<void> {
		await this.job(async () => {
			await this.flushDraft();
			this.value.selected = id;
			this.value.draft = this.selectedParagraph?.text ?? '';
		});
	}
	async blockWindow(offset: number): Promise<void> {
		await this.job(async () => {
			await this.flushDraft();
			this.value.offset = offset;
			await this.refresh();
		});
	}
	readonly pageClipboard = writable<{ kind: 'copy' | 'cut'; pages: number[]; revision: Revision; epoch: number } | null>(null);

	async pageAction(action: PageAction, pages: number[], revision: Revision, epoch: number) {
		return this.job(async () => {
			if (epoch !== this.value.epoch || revision !== this.value.info?.revision || this.hasDraft) {
				throw new Error(uiMessage('office.pages.changed', 'The document changed. Select the pages again.'));
			}
			if (action === 'split') {
				const paths = await this.client.splitOdt(revision, pages[0]);
				this.value.status = paths.join(' · ');
				return;
			}
			if (action !== 'copy' && (this.value.readOnly || !this.value.info.capabilities.editText)) {
				throw new Error(uiMessage('office.pages.readOnly', 'Read-only document'));
			}
			if (action === 'copy' || action === 'cut') {
				await this.client.surface(revision, { type: 'copy-pages', pages, cut: action === 'cut' });
				this.pageClipboard.set({ kind: action, pages, revision, epoch });
				return;
			}
			this.renderGeneration++;
			const result = await this.client.apply(revision, action === 'delete'
				? { type: 'delete-pages', pages }
				: { type: 'paste-pages', page: pages[0], after: action === 'paste-after' });
			this.pageClipboard.update(clip => clip?.kind === 'copy' ? clip : null);
			this.value.offset = 0;
			await this.refresh(undefined, result);
			this.value.surface = await this.client.surface(result.revision, { type: 'selection', selection: result.selection });
		});
	}

	async history(type: 'undo' | 'redo'): Promise<void> {
		this.renderGeneration++;
		if (!this.value.busy) this.value.status = '';
		await this.job(async () => {
			this.draftBoundary = false;
			if (this.hasDraft && type === 'undo') {
				this.value.draft = this.selectedParagraph?.text ?? '';
				return;
			}
			await this.flushDraft();
			if (!this.value.info) return;
			const result = await this.client.apply(this.value.info.revision, { type });
			this.pageClipboard.set(null);
			await this.refresh(result.changedNodes, result);
			if (this.value.surface) this.value.surface = await this.client.surface(result.revision, { type: 'selection', selection: result.selection });
		}, null, true, type);
	}
	async saveOriginal(): Promise<void> {
		await this.job(async () => {
			await this.flushDraft();
			const info = this.value.info;
			if (!info) throw new Error('Document is not open');
			const request: SaveRequest = {
				expectedRevision: info.revision,
				format: info.format,
				policy: info.exactSourceEligible ? 'exact-if-unchanged' : 'preserve-when-safe',
				destination: this.path
			};
			const assessment = await this.client.assess(request);
			if (!assessment.canSave)
				throw new OfficeClientError({ code: 'preservation-risk', message: assessment.findings.map((f) => f.message).join('\n'), assessment });
			await this.client.save(request);
			await this.refresh();
			if (assessment.currentFindings && this.value.info) {
				this.value.info = { ...this.value.info, findings: assessment.currentFindings };
			}
			this.value.status = 'Saved';
		}, 'Saving…');
	}
	async saveDraftCopy(destination: string, format?: OfficeFormat, generated = false): Promise<void> {
		await this.job(async () => {
			await this.flushDraft();
			const info = this.value.info;
			if (!info) throw new Error('Document is not open');
			const request: SaveRequest = {
				expectedRevision: info.revision,
				format: format ?? info.format,
				policy: info.exactSourceEligible && (!format || format === info.format) ? 'exact-if-unchanged'
					: generated ? 'semantic' : 'preserve-when-safe',
				destination
			};
			const assessment = await this.client.assess(request);
			// Blank drafts use this editor's text operations on generated packages.
			// The same authorization does not apply to a user-supplied template.
			const knownLosses = assessment.findings.filter(({ kind }) => kind === 'known-loss');
			const acceptKnownLosses = generated && knownLosses.every(({ code }) => code === 'semantic-regeneration');
			if (!assessment.canSave || (knownLosses.length > 0 && !acceptKnownLosses)) {
				throw new OfficeClientError({
					code: 'preservation-risk', assessment,
					message: assessment.findings.map(({ message }) => message).join('\n')
				});
			}
			await this.client.save(request, { assessmentId: assessment.assessmentId, acceptKnownLosses });
		}, null, false, 'draft-save');
	}
	async assessCopy(
		destination: string,
		format: OfficeFormat,
		semantic = false
	): Promise<{ request: SaveRequest; assessment: SaveAssessment }> {
		return this.job(async () => {
			await this.flushDraft();
			const info = this.value.info;
			if (!info) throw new Error('Document is not open');
			const request: SaveRequest = {
				expectedRevision: info.revision,
				format,
				policy:
					!semantic && format === info.format && format !== 'doc'
						? (format === 'docx' && info.exactSourceEligible ? 'exact-if-unchanged' : 'preserve-when-safe')
						: 'semantic',
				destination
			};
			return { request, assessment: await this.client.assess(request) };
		}, 'Preparing copy…');
	}
	async saveCopy(
		request: SaveRequest,
		assessment: SaveAssessment,
		acceptKnownLosses: boolean
	): Promise<void> {
		await this.job(async () => {
			await this.client.save(request, { assessmentId: assessment.assessmentId, acceptKnownLosses });
			await this.refresh();
			this.value.status = `Copy saved: ${request.destination}`;
		}, 'Saving copy…');
	}
	async discard(): Promise<void> {
		this.stopWatching?.();
		this.renderGeneration++;
		await this.job(async () => {
			await this.client.close();
			this.client = new OfficeClient();
			this.value.info = null;
			this.value.draft = '';
			this.value.paragraphs = [];
			this.value.surface = null;
			this.publish();
			const opened = await this.client.open(this.path);
			this.value.readOnly = opened.readOnly;
			this.value.cleanupToken = opened.cleanupToken;
			if (opened.readOnly) this.watchLock();
			this.value.info = opened.info;
			this.value.epoch++;
			this.value.offset = 0;
			await this.refresh();
			this.value.status = 'Edits discarded';
		}, 'Discarding edits…');
	}
	async close(): Promise<void> {
		this.stopWatching?.();
		this.opening.abort();
		await this.client.close();
	}
	whenEditsSettled(): Promise<unknown> {
		return this.queue;
	}
}

export async function acquireOfficeWorkspace(path: string): Promise<OfficeWorkspace> {
	let workspace = retained.get(path);
	if (!workspace) {
		workspace = new OfficeWorkspace(path);
		retained.set(path, workspace);
	}
	workspace.leases++;
	try {
		await workspace.ready;
		return workspace;
	} catch (error) {
		retained.delete(path);
		await workspace.close().catch(() => {});
		throw error;
	}
}
export function releaseOfficeWorkspace(workspace: OfficeWorkspace): void {
	workspace.leases = Math.max(0, workspace.leases - 1);
	// Dirty sessions and local drafts survive preview navigation. Never evict them silently.
	if (workspace.leases === 0 && !workspace.isDirty && !workspace.isActive && retained.get(workspace.path) === workspace) {
		retained.delete(workspace.path);
		void workspace.close().catch(() => {});
	}
}
