import { invokeOp } from '$lib/tauri/invoke-op';
import { getOSKey } from '$lib/stores/pinned.store';
import type { PinnedListV1 } from '$lib/shared/core-types';
import { basenameOf } from '$lib/global-search-v1/path-utils';
import { NAMES_LIMIT, searchNames, searchText } from '$lib/global-search-v1/services/search.service';
import type { SearchBranches } from '$lib/global-search-v1/search-schedule';
import { normalizePathId } from '$lib/shared/path-id';
import { isDocumentArtifact } from '$lib/shared/document-lock';
import { ALL_DRIVES, contentGlobs, documentGlobs, uniquePaths, type DocumentRow, type Filter, type Location } from './model';

const knownFolders = {
	'%DOCUMENTS%': 'Documents',
	'%DESKTOP%': 'Desktop',
	'%DOWNLOADS%': 'Downloads'
};
const isDriveRoot = (path: string) => /^(?:[a-z]:[/\\]?|[/\\]|[/\\]{2}[^/\\]+[/\\][^/\\]+[/\\]?)$/i.test(path);
const BATCH_SIZE = 3;

function call<T>(command: string, opName: string, args?: Record<string, unknown>, signal?: AbortSignal) {
	return invokeOp<T>(command, args, { opName, panel: 'GLOBAL', signal }).promise;
}

export async function loadLocations(signal: AbortSignal): Promise<Location[]> {
	const resolveFolder = (token: string) => call<string | null>('expand_known_folder', 'fs.checkPath', { token }, signal);
	const [documents, desktop, downloads] = Object.entries(knownFolders).map(async ([token, label]) => {
		const path = await resolveFolder(token);
		return path ? [{ label, path, tab: token === '%DOCUMENTS%' ? 'documents' as const : undefined }] : [];
	});
	const cloud = call<string[]>('get_onedrive_roots', 'fs.checkPath', undefined, signal)
		.then((paths) => paths.map((path) => ({ path, label: paths.length === 1 ? 'OneDrive' : basenameOf(path), tab: 'onedrive' as const })));
	const pins = call<PinnedListV1>('load_pinned_list', 'mypc.loadPinnedFolders', { osKey: getOSKey() }, signal)
		.then(({ items }) => Promise.all(items.filter((item) => item.checked !== false).map(async (item) => {
			const path = item.path.startsWith('%') ? await resolveFolder(item.path).catch(() => null) : item.path;
			return path && !isDriveRoot(path) && !path.startsWith('${')
				? { path, label: item.name, pinned: true } : null;
		})))
		.then((items) => items.filter((item) => item !== null));
	const groups = await Promise.allSettled([documents, cloud, downloads, desktop, pins]);
	if (groups.every((group) => group.status === 'rejected')) throw new Error('Could not load search locations');
	const locations = uniquePaths<Location>(groups.flatMap<Location>((group) => group.status === 'fulfilled' ? group.value : []));
	if (!locations.length) return locations;
	type PathCheck = { path: string; result: { status: 'ok'; kind: string } | { status: 'err' } };
	const checks = await call<PathCheck[]>('path_kinds', 'mypc.validatePinnedPath', {
		paths: locations.map(({ path }) => path), followSymlinks: true, maxConcurrency: 8
	}, signal);
	const directories = new Set(checks.filter(({ result }) => result.status === 'ok' &&
		(result.kind === 'dir' || result.kind === 'symlink_to_dir')).map(({ path }) => normalizePathId(path)));
	return locations.filter(({ path }) => directories.has(normalizePathId(path)));
}

export async function createDocument(format: string, suggestedPath: string | null, signal: AbortSignal): Promise<string | null> {
	const path = await call<string | null>('pick_document_save', 'file.pick', {
		suggestedPath, format
	}, signal);
	if (path && !signal.aborted) await call('create_blank_document', 'documents.create', { path, format });
	return path;
}

export function pickDocuments(suggestedPath: string | null, signal: AbortSignal) {
	return call<string[]>('pick_document_files', 'file.pick', { suggestedPath }, signal);
}

export function fileProperties(path: string, signal: AbortSignal) {
	return call<{ size: number; modified: number | null }>('get_file_properties', 'fs.checkPath', { path }, signal);
}

export async function documentStats(paths: string[], signal?: AbortSignal): Promise<Map<string, { size?: number; date?: number }>> {
	type PathCheck = { path: string; result: { status: 'ok'; kind: string; size: number | null; modified: number | null } | { status: 'err' } };
	const checks = await call<PathCheck[]>('path_kinds', 'mypc.validatePinnedPath', { paths, maxConcurrency: 8 }, signal);
	return new Map(checks.flatMap(({ path, result }) =>
		result.status === 'ok' && (result.kind === 'file' || result.kind === 'symlink_to_file')
			? [[normalizePathId(path), { size: result.size ?? undefined, date: result.modified == null ? undefined : result.modified * 1000 }]]
			: []));
}

export function revealDocument(path: string, signal: AbortSignal) {
	return call<void>('reveal_in_folder', 'documents.openExternal', { path }, signal);
}

export function documentThumbnail(path: string, signal: AbortSignal) {
	return call<{ cached_path: string; base64_png: string }>('fs_get_thumbnail', 'thumb.batch', { path, maxSide: 300 }, signal);
}

export function readRtf(path: string, signal: AbortSignal) {
	return call<string>('read_rtf_document', 'documents.readRtf', { path }, signal);
}

export function openExternally(path: string, signal: AbortSignal) {
	return call<void>('open_with_default_app', 'documents.openExternal', { path }, signal);
}

export type SearchResults = {
	rows: DocumentRow[];
	incomplete: boolean;
	failed: number;
	scopes: number;
};

export async function findDocuments(
	query: string, filter: Filter, scope: string, locations: Location[], branches: SearchBranches, signal: AbortSignal
): Promise<SearchResults> {
	const roots = scope === ALL_DRIVES
		? await call<Location[]>('list_roots', 'fs.listDir', undefined, signal)
		: locations;
	const paths = uniquePaths(roots).map(({ path }) => path);
	const includeGlobs = documentGlobs(filter);
	const textGlobs = contentGlobs(filter);
	const rows = new Map<string, DocumentRow>();
	let incomplete = false;
	let failed = 0;
	let scopes = 0;

	function add(row: DocumentRow) {
		if (isDocumentArtifact(row.path)) return;
		const key = normalizePathId(row.path);
		const known = rows.get(key);
		rows.set(key, { ...known, ...row });
	}

	async function searchRoot(root: string) {
		const jobs: Promise<void>[] = [];
		if (branches.names) {
			jobs.push(searchNames({ root, pattern: query, matchKind: 'file', filters: { includeGlobs }, signal })
				.promise.then(({ entries, truncated }) => {
					incomplete ||= truncated;
					for (const { path, name, mtime, size } of entries) add({ path, name, date: mtime, size });
				}));
		}
		if (branches.text && textGlobs.length) {
			jobs.push(searchText({ root, pattern: query, filters: { includeGlobs: textGlobs, documentContents: true },
				maxFileBytes: 8 * 1024 * 1024, signal }).promise.then((result) => {
				incomplete ||= result.truncated || result.filesSkippedSize > 0 || result.filesSkippedBinary > 0;
				for (const { path, lineText } of result.matches) {
					add({ path, name: basenameOf(path), match: lineText.trim().slice(0, 180) });
				}
			}));
		}
		const outcomes = await Promise.allSettled(jobs);
		scopes += outcomes.length;
		failed += outcomes.filter((outcome) => outcome.status === 'rejected').length;
	}

	for (let start = 0; start < paths.length && !signal.aborted; start += BATCH_SIZE) {
		await Promise.all(paths.slice(start, start + BATCH_SIZE).map(searchRoot));
	}
	const sorted = [...rows.values()].sort((a, b) => a.name.localeCompare(b.name) || a.path.localeCompare(b.path));
	return { rows: sorted.slice(0, NAMES_LIMIT), incomplete: incomplete || sorted.length > NAMES_LIMIT, failed, scopes };
}
