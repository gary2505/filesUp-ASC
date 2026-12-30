import { get } from 'svelte/store';
import { OfficeWorkspace } from '$lib/office-v1-2/office-workspace';
import type { PasteFormat, ParagraphView, Position, Revision, Selection, TextRange } from '$lib/office-v1-2/office-types';
import type { CopiedLines, DiffHunk, Side, SideState } from './types';

const encoder = new TextEncoder();

function position(paragraph: ParagraphView, column: number): Position {
	return { paragraph: paragraph.id, utf8Offset: encoder.encode(paragraph.text.slice(0, column)).length };
}

// The comparison engine uses UTF-16 columns. The Office engine uses UTF-8 byte offsets.
function positionAt(paragraphs: ParagraphView[], offset: number): Position {
	for (const paragraph of paragraphs) {
		if (offset <= paragraph.text.length) return position(paragraph, offset);
		offset -= paragraph.text.length + 1;
	}
	const last = paragraphs[paragraphs.length - 1];
	return position(last, last.text.length);
}

function replacement(paragraphs: ParagraphView[], before: string, after: string) {
	// The extracted text has a terminal separator that is outside the editable document.
	const oldText = before.replace(/\n$/, '');
	const newText = after.replace(/\n$/, '');
	let from = 0;
	let to = oldText.length;
	let end = newText.length;
	while (from < to && from < end && oldText[from] === newText[from]) from++;
	while (to > from && end > from && oldText[to - 1] === newText[end - 1]) {
		to--;
		end--;
	}
	// Do not split a surrogate pair at either end of the replacement.
	if (/[\uDC00-\uDFFF]/.test(oldText[from] ?? '')) from--;
	if (/[\uDC00-\uDFFF]/.test(oldText[to] ?? '')) {
		to++;
		end++;
	}
	const selection: Selection = { anchor: positionAt(paragraphs, from), focus: positionAt(paragraphs, to) };
	return { selection, from, text: newText.slice(from, end) };
}

function lineStarts(paragraphs: ParagraphView[]) {
	const starts: number[] = [];
	let offset = 0;
	for (const paragraph of paragraphs) {
		for (const line of paragraph.text.split('\n')) {
			starts.push(offset);
			offset += line.length + 1;
		}
	}
	return starts;
}

export function documentRanges(
	paragraphs: ParagraphView[], hunks: DiffHunk[], side: Side, copies: CopiedLines[]
): TextRange[] {
	const starts = lineStarts(paragraphs);
	const offset = paragraphs.reduce((total, paragraph) => total + paragraph.text.length + 1, 0);
	const spans = hunks.map((hunk) => ({
		from: side === 'left' ? hunk.leftStart : hunk.rightStart,
		to: side === 'left' ? hunk.leftEnd : hunk.rightEnd
	}));
	return [...spans, ...copies].map(({ from, to }) => {
		const start = starts[from] ?? offset;
		const end = to === from ? start : (starts[to] ?? offset) - 1;
		return { start: positionAt(paragraphs, start), end: positionAt(paragraphs, end) };
	});
}

/** One native editing session per compared file, retained across tab and view switches. */
export class CompareDocument {
	readonly workspace: OfficeWorkspace;
	readonly ready: Promise<void>;
	paragraphs: ParagraphView[] = [];
	revision: Revision | undefined;
	private disposed = false;
	private unsubscribe?: () => void;
	private syncing?: Promise<void>;

	constructor(
		private readonly file: SideState,
		readonly docxAsOdt: boolean,
		private readonly changed: (text: string) => void,
		private readonly failed: (error: unknown) => void
	) {
		this.workspace = new OfficeWorkspace(file.path, false, true, docxAsOdt);
		this.ready = this.open();
	}

	private async open() {
		await this.workspace.ready;
		if (this.disposed) return;
		const snapshot = get(this.workspace.state);
		if (!snapshot.info?.capabilities.renderPages) throw new Error('Document preview is unavailable');
		const paragraphs = await this.workspace.readDocument(snapshot.epoch, snapshot.info.revision);
		if (this.disposed) return;
		if (!paragraphs?.length) throw new Error('No editable paragraphs');
		this.paragraphs = paragraphs;
		this.revision = snapshot.info.revision;
		const original = this.text();
		if (!this.file.loaded && this.workspace.sourceStamp) {
			this.file.stamp = this.workspace.sourceStamp;
			this.file.original = original;
			this.file.content = original;
			this.file.loaded = true;
			this.file.finalNewline = original.endsWith('\n');
		}
		if ((this.workspace.sourceStamp && this.workspace.sourceStamp !== this.file.stamp)
			|| original !== this.file.original) throw { code: 'changed_on_disk', message: this.file.path };
		if (this.file.content !== original) {
			await this.replace(original, this.file.content);
		}
		if (!this.disposed) {
			this.unsubscribe = this.workspace.state.subscribe(({ info }) => {
				if (info && info.revision !== this.revision) void this.sync().catch(this.failed);
			});
		}
	}

	private text() {
		return this.paragraphs.map((paragraph) => paragraph.text + '\n').join('');
	}

	private sync() {
		this.syncing ??= this.readChanges().finally(() => { this.syncing = undefined; });
		return this.syncing;
	}

	async settled() {
		if (!this.revision) return;
		await this.workspace.whenEditsSettled();
		await this.sync();
	}

	private async readChanges() {
		while (!this.disposed) {
			await this.workspace.whenEditsSettled();
			const { epoch, info } = get(this.workspace.state);
			if (!info || this.revision === info.revision) return;
			const paragraphs = await this.workspace.readDocument(epoch, info.revision);
			if (!paragraphs) continue;
			this.revision = info.revision;
			this.paragraphs = paragraphs;
			this.changed(this.text());
			return;
		}
	}

	async replace(before: string, after: string, source?: CompareDocument | null,
		sourceRanges: CopiedLines[] = [], targetRanges: CopiedLines[] = []) {
		const { selection, text, from } = replacement(this.paragraphs, before, after);
		const formats: PasteFormat[] = [];
		if (source && text) {
			const starts = lineStarts(source.paragraphs);
			const targets = [0];
			for (let i = 0; i < after.length; i++) {
				if (after[i] === '\n') targets.push(i + 1);
			}
			let offset = 0;
			for (const paragraph of source.paragraphs) {
				let cursor = 0;
				for (const run of paragraph.runs) {
					const index = paragraph.text.indexOf(run.text, cursor);
					if (index < 0) continue;
					cursor = index + run.text.length;
					for (const [i, range] of sourceRanges.entries()) {
						const target = targetRanges[i];
						if (!target || range.from === range.to) continue;
						const origin = starts[range.from];
						const shift = targets[target.from] - origin - from;
						const start = Math.max(0, Math.max(offset + index, origin) + shift);
						const end = Math.min(text.length, Math.min(offset + cursor, starts[range.to] ?? Infinity) + shift);
						if (start >= end) continue;
						formats.push({
							start: encoder.encode(text.slice(0, start)).length,
							end: encoder.encode(text.slice(0, end)).length,
							bold: run.effectiveBold,
							sizeHalfPoints: run.sizeHalfPoints
						});
					}
				}
				offset += paragraph.text.length + 1;
			}
		}
		await this.workspace.editText(text, 'paste', selection, formats);
		await this.sync();
	}

	get current() {
		const { epoch, info } = get(this.workspace.state);
		return !!info && this.revision === info.revision && this.workspace.isCurrentRevision(epoch, info.revision);
	}

	close() {
		this.disposed = true;
		this.unsubscribe?.();
		void this.workspace.whenEditsSettled().then(() => this.workspace.close()).catch(() => {});
	}
}
