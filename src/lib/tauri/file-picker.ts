import { invokeOp } from './invoke-op';

export type FilePickerFilter = { name: string; extensions: readonly string[] };

export type PickerDirectory = {
	path: string;
	parent: string | null;
	entries: { name: string; path: string; is_directory: boolean }[];
};

export type PickerDirectoryFilter = {
	kind: 'documents' | 'images';
	extensions: readonly string[];
	documentLibrary?: boolean;
};

export function readPickerDirectory(
	path: string | null,
	{ kind, extensions, documentLibrary }: PickerDirectoryFilter,
	signal: AbortSignal
): Promise<PickerDirectory> {
	return invokeOp<PickerDirectory>(
		'read_picker_directory',
		{ path, kind, extensions, documentLibrary },
		{ opName: 'fs.listDir', panel: 'GLOBAL', signal }
	).promise;
}

export function pickFileByExtension(
	selection: string | FilePickerFilter | null,
	suggestedPath: string | null = null
): Promise<string | null> {
	const extension = typeof selection === 'string' ? selection : null;
	const filter = typeof selection === 'object' ? selection : null;
	return invokeOp<string | null>(
		'compare_pick_file',
		{ suggestedPath, extension, filter },
		{ opName: 'file.pick', panel: 'GLOBAL', timeoutMs: 600000 }
	).promise;
}

export function pickFolder(suggestedPath: string | null): Promise<string | null> {
	return invokeOp<string | null>(
		'pick_folder_dialog',
		{ suggestedPath },
		{ opName: 'file.pick', panel: 'GLOBAL', timeoutMs: 600000 }
	).promise;
}
