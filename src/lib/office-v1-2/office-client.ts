import type { Addons, preparePdfImport } from '$lib/file-converter/converter-v1-0/service';
import { invokeOp } from '$lib/tauri/invoke-op';
import { isDocumentArtifact } from '$lib/shared/document-lock';
import { uiMessage } from '$lib/features/languages/i18n';
import { officeTrace } from './office-typing-trace'; // T:TYP
import type {
	EditCommand,
	EditResult,
	OpenedDocument,
	PageInfo,
	ParagraphView,
	Revision,
	SaveAssessment,
	SaveAuthorization,
	SaveRequest,
	SaveResult,
	SessionInfo,
	SurfaceRequest,
	SurfaceState
} from './office-types';

export class OfficeClientError extends Error {
	readonly code?: string;
	readonly assessment?: SaveAssessment;
	constructor(value: unknown) {
		const failure = value as { code?: string; message?: string; assessment?: SaveAssessment };
		super(failure?.message ?? String(value));
		this.name = 'OfficeClientError';
		this.code = failure?.code;
		this.assessment = failure?.assessment;
	}
}

export function isStaleOfficeRevision(error: unknown): boolean {
	const failure = error as { code?: string; message?: string } | null;
	return failure?.code === 'stale-revision'
		|| /^Expected revision \d+, current revision \d+$/.test(failure?.message ?? String(error));
}

// UI -> existing application bridge -> request policies -> native adapter.
async function call<T>(command: string, args: Record<string, unknown> = {}, signal?: AbortSignal): Promise<T> {
	const request = args.request as { expectedRevision?: Revision; operationId?: string } | undefined; // T:TYP
	const trace = officeTrace(`rpc:${command}`, String(args.sessionId ?? args.path ?? ''), `rev=${args.revision ?? request?.expectedRevision ?? '-'} op=${request?.operationId ?? '-'} page=${args.page ?? '-'}`); // T:TYP
	try {
		const result = await invokeOp<T>(`office_v2_${command}`, args, {
			opName: args.pdfImport ? 'converter.run' : `office.${command}`,
			panel: 'P3',
			processType: 'other',
			signal
		}).promise;
		trace('TEND', `rev=${(result as { revision?: Revision } | null)?.revision ?? '-'} bytes=${result instanceof ArrayBuffer ? result.byteLength : '-'} count=${Array.isArray(result) ? result.length : '-'}`); // T:TYP
		return result;
	} catch (error) {
		trace('TFLR', `code=${(error as { code?: string } | null)?.code ?? '-'} error=${(error as { message?: string } | null)?.message ?? String(error)}`); // T:TYP
		if (error instanceof Error) throw error;
		throw new OfficeClientError(error);
	}
}

export class OfficeClient {
	private readonly viewId = crypto.randomUUID();
	private requestId: string | null = null;
	private sessionId: string | null = null;

	async open(path: string, pdfImport?: Awaited<ReturnType<typeof preparePdfImport>>, signal?: AbortSignal, comparison = false, docxAsOdt = false): Promise<OpenedDocument> {
		if (isDocumentArtifact(path)) throw new Error(uiMessage('office.lock.artifact', 'Temporary and lock files cannot be previewed as documents.'));
		const requestId = crypto.randomUUID();
		this.requestId = requestId;
		try {
			const result = await call<OpenedDocument>('open', { path, viewId: this.viewId, requestId, pdfImport, comparison, docxAsOdt }, signal);
			if (this.requestId !== requestId) {
				await call('close', { sessionId: result.sessionId });
				throw new Error('Office open was superseded');
			}
			this.sessionId = result.sessionId;
			return result;
		} catch (error) {
			await call('cancel_open', { viewId: this.viewId, requestId }).catch(() => {});
			throw error;
		}
	}
	private args(extra: Record<string, unknown> = {}): Record<string, unknown> {
		if (!this.sessionId) throw new Error('Office document is not open');
		return { sessionId: this.sessionId, ...extra };
	}
	info(): Promise<SessionInfo> {
		return call('info', this.args());
	}
	blocks(offset = 0, limit = 200): Promise<ParagraphView[]> {
		return call('read_blocks', this.args({ offset, limit }));
	}
	paragraphs(nodeIds: string[]): Promise<ParagraphView[]> {
		return call('read_nodes', this.args({ nodeIds }));
	}
	async readParagraphs(count: number, isCurrent: () => boolean): Promise<ParagraphView[]> {
		const paragraphs: ParagraphView[] = [];
		for (let offset = 0; offset < count && isCurrent(); offset += 200) {
			const batch = await this.blocks(offset, Math.min(200, count - offset));
			if (!isCurrent()) return [];
			paragraphs.push(...batch);
			if (batch.length < Math.min(200, count - offset)) break;
		}
		return paragraphs;
	}
	surface(revision: Revision, request: SurfaceRequest): Promise<SurfaceState> {
		return call('surface', this.args({ revision, request }));
	}
	apply(revision: Revision, command: EditCommand): Promise<EditResult> {
		return call(
			'apply',
			this.args({
				request: { expectedRevision: revision, operationId: crypto.randomUUID(), command }
			})
		);
	}
	assess(request: SaveRequest): Promise<SaveAssessment> {
		return call('assess_save', this.args({ request }));
	}
	save(request: SaveRequest, authorization: SaveAuthorization | null = null): Promise<SaveResult> {
		if (request.destination && isDocumentArtifact(request.destination)) {
			return Promise.reject(new Error(uiMessage('office.lock.invalidDestination', 'Choose a different filename for this document.')));
		}
		return call('save', this.args({ request, authorization }));
	}
	cleanup(token: string): Promise<void> {
		return call('cleanup', this.args({ token }));
	}
	recheck(): Promise<boolean | null> {
		return call('recheck', this.args());
	}
	stageExport(request: SaveRequest, assessmentId: string, target: {
		destination: string;
		stamp: string;
		destinationStamp: string | null;
		otherPath: string;
		addons: Addons;
	}): Promise<{ id: string; path: string }> {
		return call('stage_export', this.args({ request, assessmentId, target }));
	}
	finishExport(token: string, approve: boolean): Promise<void> {
		return call('finish_export', this.args({ token, approve }));
	}
	splitOdt(revision: Revision, page: number): Promise<[string, string]> {
		return call('split_odt', this.args({ revision, page }));
	}
	layout(revision: Revision): Promise<PageInfo[]> {
		return call('layout', this.args({ revision }));
	}
	async page(revision: Revision, page: number, dpi = 96): Promise<ArrayBuffer> {
		const result = await call<ArrayBuffer | number[]>(
			'render_page',
			this.args({ revision, page, dpi })
		);
		return result instanceof ArrayBuffer ? result : Uint8Array.from(result).buffer;
	}
	async close(): Promise<void> {
		const id = this.sessionId;
		const requestId = this.requestId;
		this.sessionId = null;
		this.requestId = null;
		if (requestId) await call('cancel_open', { viewId: this.viewId, requestId }).catch(() => {});
		if (id) await call('close', { sessionId: id });
	}
}
