import { getCurrentWindow } from '@tauri-apps/api/window';
import { isTauri } from '@tauri-apps/api/core';
import { get } from 'svelte/store';
import { extOf } from '$lib/P3/Preview/filetypes';
import { basenameOf } from '$lib/global-search-v1/path-utils';
import { safeLocalStorageGet, safeLocalStorageSet } from '$lib/shared/safe-storage';
import { uiMessage } from '$lib/features/languages/i18n';
import { showErrorModal } from '$lib/features/ui/ErrorModal.svelte';
import { buildWhiteoutExportInputs, buildTextExportInputs, isExportableAnnotation, pdfFontWarning, pdfTextSaveError } from '$lib/features/pdf-js-v2/services/pdf-annotation-io';
import { showSnackbar } from '$lib/features/ui/snackbar.store';
import type { PdfAnnotationRect } from '$lib/features/pdf-js-v2/services/pdf-annotation-controller.svelte';
import { OfficeWorkspace } from '../office-workspace';
import type { Revision, Selection } from '../office-types';
import { DraftAutosave, type DraftStatus } from './draft-autosave';
import { draftCall as call, type DraftMetadata as BackupMetadata, type DraftRecovery } from './draft-service';

const formats = ['docx', 'odt', 'pdf', 'txt', 'md', 'js', 'ts', 'json', 'html', 'xml'] as const;
type DraftFormat = (typeof formats)[number];
type DraftKind = 'office' | 'pdf' | 'text';
type DraftFiles = { source: string; snapshot: string };

export interface PdfDraftState {
	order: number[];
	annotations: PdfAnnotationRect[];
	page: number;
	zoom: number;
}

export interface OfficeDraftView {
	selection?: Selection;
	page: number;
}

export interface TextDraftView {
	anchor: number;
	head: number;
	left: number;
	top: number;
}

type DraftMetadata = BackupMetadata<{ office?: OfficeDraftView; pdf?: PdfDraftState; text?: TextDraftView }>
	& { format: DraftFormat };

const sessionKey = 'filesup-document-draft-tabs';
type DraftPosition = { text?: TextDraftView; office?: OfficeDraftView; pdf?: Pick<PdfDraftState, 'page' | 'zoom'> };
type TabSession = { ids: string[]; active: string | null; blank?: DraftMetadata[]; positions?: Record<string, DraftPosition> };

export class DocumentDraft {
	readonly workId = crypto.randomUUID();
	readonly kind: DraftKind;
	readonly autosave: DraftAutosave;
	status = $state<DraftStatus>('clean');
	text = $state('');
	files = $state.raw<DraftFiles>();
	office = $state.raw<OfficeWorkspace>();
	locked = $state(false);
	error = $state('');
	pdfView?: PdfDraftState;
	officeView?: OfficeDraftView;
	textView?: TextDraftView;
	readTextView?: () => TextDraftView | undefined;
	readOfficePage?: () => number;
	private prepared?: Promise<void>;
	private stopOffice?: () => void;

	constructor(readonly metadata: DraftMetadata, private readonly recovered = false, text?: string,
		readonly templatePath?: string) {
		this.kind = metadata.format === 'docx' || metadata.format === 'odt' ? 'office'
			: metadata.format === 'pdf' ? 'pdf' : 'text';
		this.text = text ?? '';
		this.status = recovered ? 'saved' : 'clean';
		this.pdfView = metadata.editorState.pdf;
		this.officeView = metadata.editorState.office;
		this.textView = metadata.editorState.text;
		this.autosave = new DraftAutosave(metadata.revision, (revision) => this.backup(revision), (status) => {
			this.status = status;
		});
	}

	get id() { return this.metadata.id; }
	get format() { return this.metadata.format; }
	get name() { return this.metadata.displayName; }
	get modified() { return this.status !== 'clean' || !!this.office?.isDirty; }

	position(): DraftPosition {
		const page = this.readOfficePage?.() ?? this.officeView?.page;
		return {
			text: this.readTextView?.() ?? this.textView,
			office: page === undefined ? undefined : { ...this.officeView, page },
			pdf: this.pdfView && { page: this.pdfView.page, zoom: this.pdfView.zoom }
		};
	}

	restorePosition(position: DraftPosition): void {
		this.textView = position.text ?? this.textView;
		this.officeView = position.office ?? this.officeView;
		if (this.pdfView && position.pdf) this.pdfView = { ...this.pdfView, ...position.pdf };
	}

	private async initialize(): Promise<void> {
		if (this.kind === 'text') {
			if (this.templatePath) {
				this.text = await call<string>('read_text_file', { path: this.templatePath });
				if (this.text) this.autosave.change();
			}
			return;
		}
		this.files = await call<DraftFiles>('prepare_document_draft', {
			id: this.id, workId: this.workId, format: this.format, restore: this.recovered, templatePath: this.templatePath
		});
		if (this.kind !== 'office') {
			if (this.templatePath) this.autosave.change();
			return;
		}
		const office = new OfficeWorkspace(this.files.source, true);
		try {
			await office.ready;
			const paragraph = get(office.state).paragraphs[0];
			const start = paragraph && { paragraph: paragraph.id, utf8Offset: 0 };
			const selection = this.officeView?.selection ?? (start && { anchor: start, focus: start });
			if (selection) await office.interact({ type: 'selection', selection }).catch(() => {});
		} catch (error) {
			await office.close().catch(() => {});
			this.files = undefined;
			throw error;
		}
		this.office = office;
		let previousRevision: Revision | undefined;
		let previousDraft: string | undefined;
		this.stopOffice = office.state.subscribe(({ info, surface, draft, selected, paragraphs }) => {
			const revision = info?.revision;
			const pendingDraft = draft !== (paragraphs.find((paragraph) => paragraph.id === selected)?.text ?? '') ? draft : undefined;
			if (surface?.selection) this.officeView = { page: this.officeView?.page ?? 0, selection: surface.selection };
			if (previousRevision !== undefined && (revision !== previousRevision || pendingDraft !== previousDraft)) {
				this.autosave.change(office.draftBoundary);
			}
			previousRevision = revision;
			previousDraft = pendingDraft;
		});
		if (this.templatePath) this.autosave.change();
	}

	async flush(): Promise<boolean> {
		await this.office?.whenEditsSettled();
		return this.autosave.flush();
	}

	prepare(): Promise<void> {
		this.prepared ??= this.initialize().catch((error) => {
			this.prepared = undefined;
			throw error;
		});
		return this.prepared;
	}

	setText(text: string, boundary: boolean): void {
		if (this.text === text) return;
		this.text = text;
		this.autosave.change(boundary);
	}

	setPdf(view: PdfDraftState, changed: boolean): void {
		this.pdfView = view;
		if (changed) this.autosave.change();
	}

	private async backup(revision: number): Promise<void> {
		if (this.kind === 'office') await this.office!.saveDraftCopy(this.files!.snapshot, undefined, this.metadata.generated);
		const { text, office } = this.position();
		const metadata: DraftMetadata = {
			...this.metadata,
			modifiedAt: new Date().toISOString(),
			revision,
			editorState: { text, office, pdf: this.pdfView }
		};
		await call('backup_document_draft', {
			workId: this.workId, metadata, text: this.kind === 'text' ? this.text : null
		});
	}

	async save(suggestedPath: string | null, chooseFormat = false): Promise<string | null> {
		await this.prepare();
		if (this.kind === 'pdf' && this.pdfView?.annotations.some(annotation => !isExportableAnnotation(annotation))) {
			throw new Error(uiMessage('ui.documents.draft_pdf_export_limit',
				'Save As supports PDF page changes, visible text and whiteouts. Other PDF annotations can be kept in the local draft.'));
		}
		const alternativeFormats = chooseFormat
			? this.kind === 'office' && this.metadata.generated ? ['docx', 'odt'] : this.kind === 'text' ? formats.slice(3) : []
			: [];
		const destination = await call<string | null>('pick_document_save', {
			suggestedPath, format: this.format, displayName: this.name, alternativeFormats
		});
		if (!destination) return null;
		const targetFormat = extOf(basenameOf(destination));
		if (targetFormat !== this.format && !alternativeFormats.some((format) => format === targetFormat)) {
			throw new Error(uiMessage('ui.documents.draft_save_extension', 'Choose a supported file extension in Save As.'));
		}
		if (this.kind === 'office') {
			if (targetFormat !== 'docx' && targetFormat !== 'odt') throw new Error('Unsupported Office format');
			await this.office!.saveDraftCopy(destination, targetFormat, this.metadata.generated);
		}
		else {
			const substitutions = await call<string[]>('save_document_draft_file', {
				workId: this.workId,
				format: targetFormat,
				destination,
				text: this.kind === 'text' ? this.text : null,
				pageOrder: this.pdfView?.order,
				whiteouts: this.pdfView ? buildWhiteoutExportInputs(this.pdfView.annotations, null) : undefined,
				textAnnotations: this.pdfView ? buildTextExportInputs(this.pdfView.annotations, null) : undefined
			}).catch(error => {
				const message = pdfTextSaveError(error);
				throw message ? new Error(message) : error;
			});
			const warning = pdfFontWarning(substitutions);
			if (warning) showSnackbar({ message: warning, kind: 'warning', timeoutMs: 8000 });
		}
		return destination;
	}

	async remove(): Promise<void> {
		await this.autosave.pause();
		await this.office?.whenEditsSettled();
		try {
			await call('remove_document_draft', { id: this.id, workId: this.workId });
		} catch (error) {
			this.autosave.resume();
			throw error;
		}
		this.stopOffice?.();
		await this.office?.close().catch(() => {});
	}
}

export class DocumentDrafts {
	companion?: { pending: () => boolean; confirmClose: () => Promise<boolean>; flush: () => Promise<boolean> };
	tabs = $state.raw<DocumentDraft[]>([]);
	active = $state<string | null>(null);
	error = $state('');
	private initialized?: Promise<void>;
	private closing = false;

	initialize(): Promise<void> {
		if (!isTauri()) return Promise.resolve();
		this.initialized ??= this.restore().catch((error) => { this.error = String(error); });
		return this.initialized;
	}

	private async restore(): Promise<void> {
		const session = safeLocalStorageGet<TabSession>(sessionKey, { ids: [], active: null });
		const handle = getCurrentWindow();
		let closeAgain = false;
		await handle.onCloseRequested((event) => {
			if (closeAgain) {
				closeAgain = false;
				if (!this.companion?.pending()) return;
			}
			if (!this.tabs.some((tab) => tab.modified) && !this.companion?.pending()) return;
			event.preventDefault();
			if (this.closing) return;
			this.closing = true;
			void (async () => {
				if (this.companion && !await this.companion.confirmClose()) return;
				if (await this.flush()) {
					closeAgain = true;
					await handle.close();
				} else {
					showErrorModal({
						title: uiMessage('ui.documents.draft_backup_failed', 'Could not back up documents'),
						message: uiMessage('ui.documents.draft_close_failed', 'Keep FilesUp open and retry the draft backups before closing.')
					});
				}
			})().catch((error) => {
				closeAgain = false;
				this.error = String(error);
			}).finally(() => { this.closing = false; });
		});
		const flushRecovery = async () => {
			const results = await Promise.all([this.flush(), this.companion?.flush() ?? true]);
			return results.every(Boolean);
		};
		window.addEventListener('beforeunload', () => { void flushRecovery(); });
		window.addEventListener('pagehide', () => { void flushRecovery(); });
		window.addEventListener('blur', () => { void flushRecovery(); });
		window.addEventListener('keydown', (event) => {
			if ((!this.tabs.length && !this.companion?.pending()) || !(event.key === 'F5' || ((event.ctrlKey || event.metaKey) && event.key.toLowerCase() === 'r'))) return;
			event.preventDefault();
			void flushRecovery().then((saved) => { if (saved) window.location.reload(); });
		});
		const recovered = await call<DraftRecovery<DraftMetadata>>('list_document_drafts', { includeCompare: false });
		const byId = new Map(recovered.drafts.map(({ metadata, text }) => [metadata.id, new DocumentDraft(metadata, true, text ?? undefined)]));
		for (const metadata of Array.isArray(session.blank) ? session.blank : []) {
			if (!byId.has(metadata.id) && !recovered.damaged.includes(metadata.id) && formats.includes(metadata.format)) {
				byId.set(metadata.id, new DocumentDraft(metadata));
			}
		}
		const ids = Array.isArray(session.ids) ? session.ids : [];
		this.tabs = [...new Set([...ids, ...byId.keys()])].flatMap((id) => byId.get(id) ?? []);
		for (const tab of this.tabs) {
			const position = session.positions?.[tab.id];
			if (position) tab.restorePosition(position);
		}
		this.active = session.active === null && ids.length ? null
			: this.tabs.some(({ id }) => id === session.active) ? session.active : this.tabs.at(-1)?.id ?? null;
		if (recovered.damaged.length) {
			this.error = uiMessage('ui.documents.draft_recovery_failed',
				'Some local drafts could not be read. Their recovery files are still available.');
		}
	}

	async create(format: string, templatePath?: string): Promise<void> {
		await this.initialize();
		const extension = formats.find((entry) => entry === format);
		if (!extension) throw new Error('Unsupported document format');
		let number = 1;
		while (this.tabs.some(({ name }) => name === this.untitled(number))) number++;
		const time = new Date().toISOString();
		const tab = new DocumentDraft({
			id: crypto.randomUUID(), displayName: this.untitled(number),
			format: extension, mode: extension, createdAt: time, modifiedAt: time, revision: 0, generated: !templatePath, editorState: {}
		}, false, undefined, templatePath);
		await tab.prepare();
		this.tabs = [...this.tabs, tab];
		this.select(tab.id);
	}

	private untitled(number: number): string {
		return uiMessage('ui.documents.untitled_number', 'Untitled {number}', { number });
	}

	select(id: string | null): void {
		if (this.active === id) return;
		void this.tabs.find((tab) => tab.id === this.active)?.flush();
		this.active = id;
		this.persistTabs();
	}

	reorder(ids: string[]): void {
		const tabs = new Map(this.tabs.map((tab) => [tab.id, tab]));
		this.tabs = [...new Set([...ids, ...tabs.keys()])].flatMap((id) => tabs.get(id) ?? []);
		this.persistTabs();
	}

	async close(tab: DocumentDraft): Promise<void> {
		await tab.remove();
		const index = this.tabs.indexOf(tab);
		this.tabs = this.tabs.filter((item) => item !== tab);
		if (this.active === tab.id) this.active = this.tabs[Math.min(index, this.tabs.length - 1)]?.id ?? null;
		this.persistTabs();
	}

	async flush(): Promise<boolean> {
		this.persistTabs();
		const outcomes = await Promise.all(this.tabs.map((tab) => tab.flush()));
		return outcomes.every(Boolean);
	}

	private persistTabs(): void {
		safeLocalStorageSet(sessionKey, {
			ids: this.tabs.map(({ id }) => id),
			active: this.active,
			blank: this.tabs.filter((tab) => !tab.modified).map(({ metadata }) => metadata),
			positions: Object.fromEntries(this.tabs.map((tab) => [tab.id, tab.position()]))
		});
	}
}

export const documentDrafts = new DocumentDrafts();
