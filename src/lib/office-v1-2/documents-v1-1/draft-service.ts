import { invokeOp } from '$lib/tauri/invoke-op';

export interface DraftMetadata<EditorState> {
	id: string;
	displayName: string;
	format: string;
	mode: string;
	createdAt: string;
	modifiedAt: string;
	revision: number;
	generated: boolean;
	editorState: EditorState;
}

export interface DraftRecovery<Metadata> {
	drafts: { metadata: Metadata; text: string | null }[];
	damaged: string[];
}

export function draftCall<T>(command: string, args?: Record<string, unknown>): Promise<T> {
	const opName = command === 'pick_document_save' ? 'file.pick' : 'documents.draft';
	return invokeOp<T>(command, args, { opName, panel: 'GLOBAL' }).promise;
}
