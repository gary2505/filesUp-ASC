// src/lib/compare-v1/service.ts
// CoreBridge layer for the file comparison (compare-v1).
// UI → CoreBridge (this file, invokeOp) → Policy Engine (policies.ts) → Rust
// (src-tauri/src/compare_v1). Never invoke the compare commands directly from components.
//
// Entry points use the open helpers here so callers do not need to know how the workspace is shown.

import { invokeOp } from '$lib/tauri/invoke-op';
import { pickFileByExtension } from '$lib/tauri/file-picker';
import { get } from 'svelte/store';
import { activeTab } from '$lib/features/tabs/active-tab-store';
import { kindOf } from '$lib/P3/Preview/filetypes';
import { uiMessage } from '$lib/features/languages/i18n';
import { notifyHint } from '$lib/shared/ui/notify';
import type { FileItem } from '$lib/shared/core-types';
import { draftCall } from '$lib/office-v1-2/documents-v1-1/draft-service';
import { comparisonFor, FileCompareStore, fileCompare } from './store.svelte';
import { documentCompareExtensions, extensionOf, fileNameOf, isDocumentComparePath, samePath } from './utils';
import type { ComparisonHome } from './recovery';
import type { DiffRequest, DiffResult, SideState } from './types';

const TEXT_TIMEOUT_MS = 30000;

type CompareFileMetadata = Pick<FileItem, 'path' | 'mime'>;
type CompareFile = string | CompareFileMetadata;
const binaryMimeTypes = new Set([
	'application/octet-stream',
	'application/zip',
	'application/x-7z-compressed',
	'application/vnd.rar',
	'application/gzip',
	'application/x-tar',
	'application/x-msdownload',
	'application/vnd.microsoft.portable-executable'
]);

export interface CompareCall {
	promise: Promise<DiffResult>;
	opId: string;
	cancel: () => void;
}

export function compareText(request: DiffRequest): CompareCall {
	const { promise, opId, cancel } = invokeOp<DiffResult>(
		'compare_text',
		{ request },
		{ opName: 'compare.text', panel: 'GLOBAL', timeoutMs: TEXT_TIMEOUT_MS }
	);
	return { promise, opId, cancel };
}

/** mtime + size of a file now, to compare with the stamp the comparison returned; null when
 *  the file cannot be read. */
export async function fileStamp(path: string): Promise<string | null> {
	try {
		return await invokeOp<string>(
			'compare_stamp',
			{ path },
			{ opName: 'compare.stamp', panel: 'GLOBAL' }
		).promise;
	} catch {
		return null;
	}
}

export function pickCompareSave(path: string): Promise<string | null> {
	const format = extensionOf(path);
	const name = fileNameOf(path);
	return draftCall('pick_document_save', {
		suggestedPath: path,
		format,
		displayName: format ? name.slice(0, -format.length - 1) : name,
		compareText: !isDocumentComparePath(path)
	});
}

export async function saveCompareText(state: SideState, destination: string, otherPath?: string) {
	const destinationStamp = samePath(state.path, destination) ? null : await fileStamp(destination);
	return invokeOp<{ text: string; stamp: string }>('compare_save', {
		request: {
			source: state.path, destination, destinationStamp, otherPath,
			content: state.content, original: state.original, stamp: state.stamp,
			encoding: state.encoding, lineEnding: state.lineEnding
		}
	}, { opName: 'compare.save', panel: 'GLOBAL' }).promise;
}

/** Native picker for one file of a comparison: opens at `suggestedPath`, filtered to
 *  `extension`. Cancel and failure both answer null. */
export function pickCompareFile(
	suggestedPath: string | null,
	extension: string | null
): Promise<string | null> {
	const filter = extension && documentCompareExtensions.includes(extension)
		? { name: uiMessage('diff.picker.documents', 'ODT, Word and PDF documents'), extensions: documentCompareExtensions }
		: extension;
	return pickFileByExtension(filter, suggestedPath).catch(() => null);
}

/** Error code of the first rule a single file breaks, or null. */
export function singleProblem(path: string, mime = '') {
	if (isDocumentComparePath(path)) return null;
	const binary = /^(image|audio|video|font|model)\//.test(mime) || binaryMimeTypes.has(mime);
	return kindOf(path) === 'text' && !binary ? null : 'kind';
}

/** Error code of the first rule a pair breaks, or null. */
export function pairProblem(leftPath: string, rightPath: string, leftMime?: string, rightMime?: string) {
	if (extensionOf(leftPath) !== extensionOf(rightPath) &&
		!(isDocumentComparePath(leftPath) && isDocumentComparePath(rightPath))) return 'extension';
	return singleProblem(leftPath, leftMime) ?? singleProblem(rightPath, rightMime) ??
		(samePath(leftPath, rightPath) ? 'same_file' : null);
}

function fileMetadata(file: CompareFile | null | undefined): CompareFileMetadata | null {
	const metadata = typeof file === 'string' ? { path: file } : file;
	return metadata?.path ? metadata : null;
}

/** No path resumes the last comparison if available; one path leaves the other side
 *  to pick; two paths compare them at once. A pair that breaks a rule is reported and
 *  nothing opens. `tabId` is the explorer tab that shows the comparison (the sidebar names
 *  it when it switches to an explorer tab first); without it, the active one. */
export function openComparison(
	left?: CompareFile | null,
	right?: CompareFile | null,
	tabId?: string | null
): Promise<boolean> {
	const leftFile = fileMetadata(left);
	const rightFile = fileMetadata(right);
	const file = leftFile ?? rightFile;
	const problem = leftFile && rightFile
		? pairProblem(leftFile.path, rightFile.path, leftFile.mime, rightFile.mime)
		: file && singleProblem(file.path, file.mime);
	if (problem) {
		notifyHint({ messageKey: `diff.error.${problem}` });
		return Promise.resolve(false);
	}
	return startComparison(leftFile?.path ?? null, rightFile?.path ?? null, tabId);
}

export function openEmptyComparison(tabId: string, returnTo?: ComparisonHome): Promise<boolean> {
	return startComparison(null, null, tabId, { resume: false, returnTo });
}

export function openDocumentComparison(left: string, right: string, tabId: string): Promise<boolean> {
	return startComparison(left, right, tabId, { returnTo: 'documents' });
}

function startComparison(
	left: string | null, right: string | null, tabId?: string | null,
	options?: Parameters<FileCompareStore['open']>[3]
): Promise<boolean> {
	let target = tabId ?? get(activeTab)?.id;
	const existing = comparisonFor(target);
	if (existing && !left && !right && options?.resume !== false) return Promise.resolve(true);
	if (existing) {
		// The tab bar publishes the new explorer tab synchronously.
		window.dispatchEvent(new Event('filesup:new-tab'));
		target = get(activeTab)?.id;
		if (!target || get(activeTab)?.layoutType !== 'explorer' || comparisonFor(target)) return Promise.resolve(false);
	}
	const session = target ? new FileCompareStore() : fileCompare;
	return session.open(left, right, target, options);
}
