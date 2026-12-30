// FilesUP-owned API v2. Keep these wire contracts independent of native backends.
export type Revision = string;
export type NodeId = string;
export type OfficeFormat = 'docx' | 'odt' | 'doc';
export type SavePolicy = 'exact-if-unchanged' | 'preserve-when-safe' | 'semantic';
export interface Position {
	paragraph: NodeId;
	utf8Offset: number;
}
export interface Selection {
	anchor: Position;
	focus: Position;
}
export interface TextRange {
	start: Position;
	end: Position;
}
export interface InlineFormat {
	bold: boolean | null;
	italic: boolean | null;
}
export interface ParagraphView {
	id: NodeId;
	text: string;
	runs: { text: string; format: InlineFormat; effectiveBold: boolean; sizeHalfPoints: number | null }[];
	styleId: string | null;
	canPreserveTextEdit: boolean;
}
export interface Finding {
	code: string;
	kind: 'preserved' | 'regenerated' | 'known-loss' | 'risk' | 'unsupported' | 'warning';
	part: string | null;
	message: string;
}
export interface SessionInfo {
	apiVersion: number;
	format: OfficeFormat;
	revision: Revision;
	modified: boolean;
	exactSourceEligible: boolean;
	canUndo: boolean;
	canRedo: boolean;
	paragraphCount: number;
	capabilities: {
		editText: boolean;
		editStructure: boolean;
		inlineFormat: boolean;
		preservingSave: boolean;
		semanticExport: boolean;
		renderPages: boolean;
	};
	findings: Finding[];
}
export interface PasteFormat {
	start: number;
	end: number;
	bold: boolean;
	sizeHalfPoints: number | null;
}

export type EditCommand =
	| { type: 'paste-pages'; page: number; after: boolean }
	| { type: 'delete-pages'; pages: number[] }
	| { type: 'paste-formatted'; selection: Selection; text: string; formats: PasteFormat[] }
	| { type: 'edit-selection'; selection: Selection; text: string; kind: EditKind }
	| { type: 'insert-text'; at: Position; text: string }
	| { type: 'delete-range'; range: TextRange }
	| { type: 'replace-range'; range: TextRange; text: string }
	| { type: 'split-paragraph'; at: Position }
	| { type: 'merge-paragraphs'; first: NodeId; second: NodeId }
	| { type: 'set-inline-format'; range: TextRange; format: InlineFormat }
	| { type: 'undo' }
	| { type: 'redo' };
export type EditKind = 'typing' | 'paste' | 'delete' | 'paragraph' | 'line-break' | 'composition';
export type NavigationDirection =
	| 'left' | 'right' | 'up' | 'down' | 'wordLeft' | 'wordRight'
	| 'lineStart' | 'lineEnd' | 'paragraphUp' | 'paragraphDown'
	| 'docStart' | 'docEnd' | 'pageUp' | 'pageDown';
export interface PageRect {
	page: number;
	x: number;
	y: number;
	width: number;
	height: number;
}
export type SurfaceRequest =
	| { type: 'copy-pages'; pages: number[]; cut: boolean }
	| { type: 'page-text'; pages: number[] }
	| { type: 'range-rects'; ranges: TextRange[] }
	| { type: 'selection'; selection: Selection | null }
	| { type: 'hit-test'; page: number; x: number; y: number; extend: boolean; clicks: number }
	| { type: 'move'; direction: NavigationDirection; extend: boolean; goalX: number | null }
	| { type: 'select-all' };
export interface SurfaceState {
	rangeRects?: PageRect[][];
	selection: Selection | null;
	caret: PageRect | null;
	highlights: PageRect[];
	selectedText: string;
	goalX: number | null;
	preview?: { revision: Revision; page: number; svg: string; pages: PageInfo[] };
	damage?: { revision: Revision; changedPages: number[]; pages: PageInfo[] };
}
export interface EditRequest {
	expectedRevision: Revision;
	operationId: string;
	command: EditCommand;
}
export interface EditResult {
	revision: Revision;
	changedNodes: NodeId[];
	selection: Selection | null;
	canUndo: boolean;
	canRedo: boolean;
	info?: SessionInfo;
	paragraphs?: ParagraphView[];
}
export interface SaveRequest {
	expectedRevision: Revision;
	format: OfficeFormat;
	policy: SavePolicy;
	destination: string | null;
}
export interface SaveAssessment {
	currentFindings?: Finding[];
	revision: Revision;
	format: OfficeFormat;
	policy: SavePolicy;
	canSave: boolean;
	findings: Finding[];
	assessmentId: string;
	destination: string | null;
}
export interface SaveAuthorization {
	assessmentId: string;
	acceptKnownLosses: boolean;
}
export interface SaveResult {
	path: string;
	revision: Revision;
	assessment: SaveAssessment;
}
export interface PageInfo {
	index: number;
	widthPoints: number;
	heightPoints: number;
}
export interface OpenedDocument {
	readOnly?: 'libreOffice' | 'possible';
	cleanupToken?: string;
	sourceStamp?: string;
	sessionId: string;
	info: SessionInfo;
}
/** Rendered-pages layout (mirrors DocViewMode of the txt doc-view system). */
export type OfficeDocViewMode = 'normal' | 'single' | 'two';
/** Navbar layout switch: rendered pages vs extracted plain text. */
export type OfficeLayoutMode = 'source' | 'preview';
/**
 * Live state + callbacks an embedded editor publishes to its host navbar
 * (P3 preview toolbar) when the editor's own chrome row is suppressed.
 */
export interface OfficeToolbarActions {
	resolveClose(choice: 'save' | 'discard'): Promise<boolean>;
	readOnly?: OpenedDocument['readOnly'];
	reviewLock?: () => void;
	busy: boolean;
	modified: boolean;
	canUndo: boolean;
	canRedo: boolean;
	canDiscard: boolean;
	editorOpen: boolean;
	toggleEditor(): void;
	undo(): void;
	redo(): void;
	save(): void;
	saveCopy(): void;
	discard(): void;
	layout: OfficeLayoutMode;
	setLayout(layout: OfficeLayoutMode): void;
}
/**
 * Live state + callbacks the embedded editor publishes to the host's bottom
 * status bar (P3): status text, page navigation, view mode + zoom and the
 * document compatibility findings.
 */
export interface OfficeStatusBarState {
	originalFindingCount: number;
	busy: boolean;
	status: string;
	error: string;
	clearError(): void;
	findings: Finding[];
	renderPages: boolean;
	layout: OfficeLayoutMode;
	viewMode: OfficeDocViewMode;
	zoom: number;
	fit: boolean;
	pageIndex: number;
	pageCount: number;
	setPage(index: number): void;
	setViewMode(mode: OfficeDocViewMode): void;
	setZoom(zoom: number): void;
	fitToWidth(): void;
	navigateKey(event: KeyboardEvent): boolean;
}
