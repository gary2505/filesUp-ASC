import { CODE_EXTS, DOCX_EXTS, IMAGE_EXTS, OFFICE_DOC_EXTS, OFFICE_EXTS, extOf } from '$lib/P3/Preview/filetypes';
import { isDocumentArtifact } from '$lib/shared/document-lock';
import { basenameOf } from '$lib/global-search-v1/path-utils';
import { normalizePathId } from '$lib/shared/path-id';
import { safeLocalStorageGet, safeLocalStorageSet } from '$lib/shared/safe-storage';

export const CONFIGURED = 'configured';
export const ALL_DRIVES = 'all-drives';

const textExtensions = [...new Set([
	...CODE_EXTS, 'txt', 'log', 'text', 'markdown', 'rst', 'csv', 'tsv', 'rdf', 'xml', 'xhtml',
	'mts', 'cts', 'mjs', 'cjs', 'vue', 'astro', 'less', 'sass', 'cc', 'cxx', 'hh', 'hpp', 'cs',
	'swift', 'kts', 'scala', 'dart', 'lua', 'bash', 'zsh', 'fish', 'bat', 'cmd', 'psm1', 'conf',
	'env', 'properties', 'tex'
])];

const extensions = {
	pdf: ['pdf'],
	word: [...DOCX_EXTS, ...OFFICE_DOC_EXTS.filter((ext) => ext !== 'odt'), 'rtf'],
	odt: ['odt'],
	text: textExtensions,
	other: [...IMAGE_EXTS, ...OFFICE_EXTS.filter((ext) => ext !== 'rtf'),
		'odm', 'pages', 'epub', 'xps', 'oxps', 'djvu', 'abw', 'chm', 'msg', 'eml']
};

export const filters = ['all', 'pdf', 'word', 'odt', 'text', 'other'] as const;
export type Filter = (typeof filters)[number];
type Format = Exclude<Filter, 'all'>;
const formats = Object.keys(extensions) as Format[];
const searchExtensions = formats.flatMap((format) => extensions[format]);

function extensionOf(path: string): string {
	if (isDocumentArtifact(path)) return '';
	const name = basenameOf(path);
	return name.includes('.') ? extOf(name) : '';
}

export function documentFormat(path: string): Format | undefined {
	const ext = extensionOf(path);
	return formats.find((format) => extensions[format].includes(ext));
}

export function documentRoute(path: string): 'preview' | 'rtf' | 'info' {
	const ext = extensionOf(path);
	if (ext === 'rtf') return 'rtf';
	const format = documentFormat(path);
	return format === 'pdf' || format === 'word' || format === 'odt' || format === 'text'
		|| IMAGE_EXTS.includes(ext) ? 'preview' : 'info';
}

export function documentGlobs(filter: Filter): string[] {
	return documentExtensions(filter).map((ext) => `*.${ext}`);
}

export function documentExtensions(filter: Filter): string[] {
	return filter === 'all' ? searchExtensions : extensions[filter];
}

export function contentGlobs(filter: Filter): string[] {
	const readable = [...extensions.pdf, ...extensions.word, ...extensions.odt, ...extensions.text, 'svg'];
	return (filter === 'all' ? readable : extensions[filter].filter((ext) => readable.includes(ext)))
		.map((ext) => `*.${ext}`);
}

export type DocumentRow = {
	path: string;
	name: string;
	date?: number | null;
	size?: number | null;
	match?: string;
};

export type LocationTab = 'documents' | 'onedrive' | 'added';
export type Location = { path: string; label: string; tab?: LocationTab; pinned?: boolean };

export function uniquePaths<T extends { path: string }>(items: Iterable<T>): T[] {
	const unique = new Map<string, T>();
	for (const item of items) {
		if (isDocumentArtifact(item.path)) continue;
		const key = normalizePathId(item.path);
		if (key && !unique.has(key)) unique.set(key, item);
	}
	return [...unique.values()];
}

type Preferences = { filter: Filter; scope: string; folders: string[]; favorites: string[]; locationTab: LocationTab };
const storageKey = 'filesup-documents-home';

export function loadPreferences(): Preferences {
	const saved = safeLocalStorageGet<Partial<Preferences> | null>(storageKey, null);
	const paths = (value: unknown) => Array.isArray(value)
		? value.filter((path): path is string => typeof path === 'string' && Boolean(path))
		: [];
	return {
		filter: saved?.filter && filters.includes(saved.filter) ? saved.filter : 'all',
		scope: typeof saved?.scope === 'string' && saved.scope ? saved.scope : CONFIGURED,
		folders: paths(saved?.folders),
		favorites: paths(saved?.favorites),
		locationTab: saved?.locationTab === 'onedrive' || saved?.locationTab === 'added' ? saved.locationTab : 'documents'
	};
}

export function savePreferences(value: Preferences): void {
	safeLocalStorageSet(storageKey, value);
}
