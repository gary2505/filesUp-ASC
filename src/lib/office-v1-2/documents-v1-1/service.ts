import { invokeOp } from '$lib/tauri/invoke-op';
import { getOSKey } from '$lib/stores/pinned.store';
import type { PinnedListV1 } from '$lib/shared/core-types';
import { basenameOf } from '$lib/global-search-v1/path-utils';
import { NAMES_LIMIT, searchNames, searchText } from '$lib/global-search-v1/services/search.service';
import type { SearchBranches } from '$lib/global-search-v1/search-schedule';
import { isAbsolutePath, normalizePathId } from '$lib/shared/path-id';
import { OfficeClient } from '../office-client';
import { isDocumentArtifact } from '$lib/shared/document-lock';
import { ALL_DRIVES, contentGlobs, documentExtensions, documentGlobs, documentRoute, uniquePaths, type DocumentRow, type Filter, type Location } from './model';

const knownFolders = {
	'%DOCUMENTS%': 'Documents',
	'%DESKTOP%': 'Desktop',
	'%DOWNLOADS%': 'Downloads'
};
const isDriveRoot = (path: string) => /^(?:[a-z]:[/\\]?|[/\\]|[/\\]{2}[^/\\]+[/\\][^/\\]+[/\\]?)$/i.test(path);
const BATCH_SIZE = 3;
const PREVIEW_MAX_BYTES = 16 * 1024;
const PREVIEW_MAX_LINES = 12;

function call<T>(command: string, opName: string, args?: Record<string, unknown>, signal?: AbortSignal) {
	return invokeOp<T>(command, args, { opName, panel: 'GLOBAL', signal }).promise;
}

export async function loadLocations(signal: AbortSignal): Promise<Location[]> {
	const resolveFolder = (token: string) => call<string | null>('expand_known_folder', 'fs.checkPath', { token }, signal);
	const [documents, desktop, downloads] = Object.entries(knownFolders).map(async ([token, label]) => {
		const path = await resolveFolder(token);
		const tab = token === '%DOCUMENTS%' ? 'documents' : token === '%DOWNLOADS%' ? 'downloads' : undefined;
		return path ? [{ label, path, tab } satisfies Location] : [];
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
	const locations = groups.flatMap<Location>((group) => group.status === 'fulfilled' ? group.value : []);
	if (!locations.length) return locations;
	type PathCheck = { path: string; result: { status: 'ok'; kind: string } | { status: 'err' } };
	const checks = await call<PathCheck[]>('path_kinds', 'mypc.validatePinnedPath', {
		paths: uniquePaths(locations).map(({ path }) => path), followSymlinks: true, maxConcurrency: 8
	}, signal);
	const directories = new Set(checks.filter(({ result }) => result.status === 'ok' &&
		(result.kind === 'dir' || result.kind === 'symlink_to_dir')).map(({ path }) => normalizePathId(path)));
	return locations.filter(({ path }) => directories.has(normalizePathId(path)));
}

export function loadDrives(signal: AbortSignal) {
	return call<Location[]>('list_roots', 'fs.listDir', undefined, signal);
}

export function pickDocuments(suggestedPath: string | null, filter: Filter | 'template', signal: AbortSignal) {
	const options = filter === 'template' ? { multiple: false } : { extensions: documentExtensions(filter) };
	return call<string[]>('pick_document_files', 'file.pick', { suggestedPath, ...options }, signal);
}

export function fileProperties(path: string, signal: AbortSignal) {
	return call<{ size: number; modified: number | null }>('get_file_properties', 'fs.checkPath', { path }, signal);
}

export type DocumentStats = { size?: number; date?: number };

export async function documentStats(paths: string[], signal?: AbortSignal): Promise<Map<string, DocumentStats | null>> {
	type PathCheck = { path: string; result: { status: 'ok'; kind: string; size: number | null; modified: number | null } |
		{ status: 'err'; error: { code: string } } };
	const checks = await call<PathCheck[]>('path_kinds', 'mypc.validatePinnedPath', { paths, maxConcurrency: 8 }, signal);
	const stats = new Map<string, DocumentStats | null>();
	for (const { path, result } of checks) {
		if (result.status === 'err') {
			if (result.error.code === 'not_found') stats.set(normalizePathId(path), null);
		} else if (result.kind === 'file' || result.kind === 'symlink_to_file') {
			stats.set(normalizePathId(path), {
				size: result.size ?? undefined, date: result.modified == null ? undefined : result.modified * 1000
			});
		}
	}
	return stats;
}

export function revealDocument(path: string, signal: AbortSignal) {
	return call<void>('reveal_in_folder', 'documents.openExternal', { path }, signal);
}

export function documentThumbnail(path: string, signal: AbortSignal) {
	return call<{ cached_path: string; base64_png: string }>('fs_get_thumbnail', 'thumb.batch', { path, maxSide: 300 }, signal);
}

export async function readDocumentImage(path: string, mime: string, signal: AbortSignal): Promise<string> {
	const bytes = await call<string>('read_file_bytes_base64', 'documents.readBytes', { path }, signal);
	return bytes ? `data:${mime};base64,${bytes}` : '';
}

// Rapid selection changes must leave an import worker available for the full viewer.
let officePreviewJob = Promise.resolve();

export function renderOfficePreview(path: string, signal: AbortSignal): Promise<ArrayBuffer> {
	const result = officePreviewJob.then(async () => {
		signal.throwIfAborted();
		const client = new OfficeClient();
		try {
			const { info } = await client.open(path);
			signal.throwIfAborted();
			return await client.page(info.revision, 0);
		} finally {
			await client.close().catch(() => {});
		}
	});
	officePreviewJob = result.then(() => {}, () => {});
	return result;
}

export function readRtf(path: string, signal: AbortSignal) {
	return call<string>('read_rtf_document', 'documents.readRtf', { path }, signal);
}

export async function readDocumentTextPreview(path: string, signal: AbortSignal): Promise<string | null> {
	let text: string;
	if (documentRoute(path) === 'rtf') {
		text = (await readRtf(path, signal)).slice(0, PREVIEW_MAX_BYTES);
	} else {
		const bytes = new Uint8Array(await call<number[]>('read_file_head', 'fs.checkPath', {
			path, maxBytes: PREVIEW_MAX_BYTES
		}, signal));
		let encoding = 'utf-8';
		if (bytes[0] === 0xff && bytes[1] === 0xfe) encoding = 'utf-16le';
		if (bytes[0] === 0xfe && bytes[1] === 0xff) encoding = 'utf-16be';
		try {
			text = new TextDecoder(encoding, { fatal: true }).decode(bytes, { stream: bytes.length === PREVIEW_MAX_BYTES });
		} catch {
			return null;
		}
		// Unknown extensions can point to binary files even when their headers decode as UTF-8.
		if (/[\u0000-\u0008\u000e-\u001f]/.test(text)) return null;
	}
	return text.split(/\r\n|\n|\r/, PREVIEW_MAX_LINES).join('\n');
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

export function documentSearchPath(query: string): string | undefined {
	const input = query.trim();
	const path = input.replace(/^(["'])(.+)\1$/, '$2');
	return isAbsolutePath(path) ? path : undefined;
}

export async function findDocuments(
	query: string, filter: Filter, scope: string, locations: Location[], branches: SearchBranches, signal: AbortSignal,
	recentRows?: DocumentRow[]
): Promise<SearchResults> {
	const path = documentSearchPath(query);
	if (path) {
		const stats = await documentStats([path], signal);
		const metadata = stats.get(normalizePathId(path));
		return {
			rows: metadata ? [{ path, name: basenameOf(path), ...metadata }] : [],
			incomplete: false,
			failed: 0,
			scopes: 1
		};
	}

	const roots = recentRows ? [] : scope === ALL_DRIVES
		? await loadDrives(signal)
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

	async function searchScope(target: { root: string; files?: never } | { root?: never; files: DocumentRow[] }) {
		const jobs: Promise<void>[] = [];
		if (branches.names) {
			if (target.files) {
				scopes++;
				const needle = query.toLowerCase();
				for (const row of target.files) {
					if (row.name.toLowerCase().includes(needle)) add(row);
				}
			} else {
				jobs.push(searchNames({ root: target.root, pattern: query, matchKind: 'file', filters: { includeGlobs }, signal })
					.promise.then(({ entries, truncated }) => {
						incomplete ||= truncated;
						for (const { path, name, mtime, size } of entries) add({ path, name, date: mtime, size });
					}));
			}
		}
		if (branches.text && textGlobs.length && target.files?.length !== 0) {
			const location = target.files ? { filePaths: target.files.map(({ path }) => path) } : { root: target.root };
			const includeHidden = Boolean(target.files);
			jobs.push(searchText({ ...location, pattern: query,
				filters: { includeGlobs: textGlobs, documentContents: true, includeHidden, includeDotFolders: includeHidden },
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

	if (recentRows && !signal.aborted) {
		const stats = await documentStats(recentRows.map(({ path }) => path), signal).catch(() => undefined);
		if (!signal.aborted) await searchScope({ files: recentRows.flatMap((row) => {
			const metadata = stats?.get(normalizePathId(row.path));
			return metadata === null ? [] : [{ ...row, ...metadata }];
		}) });
	}
	for (let start = 0; start < paths.length && !signal.aborted; start += BATCH_SIZE) {
		await Promise.all(paths.slice(start, start + BATCH_SIZE).map((root) => searchScope({ root })));
	}
	const sorted = [...rows.values()].sort((a, b) => a.name.localeCompare(b.name) || a.path.localeCompare(b.path));
	return { rows: sorted.slice(0, NAMES_LIMIT), incomplete: incomplete || sorted.length > NAMES_LIMIT, failed, scopes };
}
