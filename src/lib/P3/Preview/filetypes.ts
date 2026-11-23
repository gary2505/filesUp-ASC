/**
 * File Type Classification and Language Detection Utilities
 *
 * Used by:
 * - P3Preview.svelte (file type classification for preview rendering)
 * - P3Preview.svelte (comprehensive file handling and preview logic)
 * - code-editor.svelte (CodeMirror editor in P3 context, via isCodeExt routing)
 *
 * Purpose:
 * Provides file type classification and language detection utilities for the file manager.
 * Categorizes files into broad types (image, video, audio, pdf, filesup, text, unknown) for preview
 * rendering decisions. Syntax language mapping for the CodeMirror editor lives in
 * ./codemirror/cm-language.ts (languageForExtension).
 *
 * Trigger:
 * - File preview rendering: When user selects/opens a file for preview
 * - Code editor initialization: When opening files in the CodeMirror editor
 * - File type filtering: During file browsing and content detection
 *
 * Event Flow:
 * 1. User selects/opens a file → Preview component extracts file path
 * 2. kindOf() determines broad file category (image/video/audio/pdf/text/unknown)
 * 3. Preview component chooses appropriate renderer based on file kind
 * 4. For text files: isCodeExt() gates the CodeMirror editor;
 *    languageForExtension() maps extension to syntax highlighting
 * 5. CodeMirror editor applies appropriate syntax highlighting and language features
 *
 * Key Functions:
 * - kindOf(): File path → broad category classification
 * - isCodeExt(): Extension → boolean (is it a code file?)
 * - extOf(): File path → file extension
 */

// File category types for preview rendering decisions
export type Kind =
	| 'image'
	| 'video'
	| 'audio'
	| 'pdf'
	| 'flsup'
	| 'text'
	| 'docx'
	| 'officeDoc'
	| 'office'
	| 'unknown';

// Native Office API v2 handles original DOC/ODT formats with explicit save capabilities.
export const OFFICE_DOC_EXTS = ['doc', 'odt'];

// Office document extensions (binary formats — not previewable inline)
export const OFFICE_EXTS = [
	// Excel
	'xls', 'xlsx', 'xlsm', 'xlsb',
	// PowerPoint
	'ppt', 'pptx', 'pptm',
	// OpenDocument (word-processing handled by OFFICE_DOC_EXTS above)
	'ods', 'odp', 'odg', 'odf',
	// Other
	'rtf', 'wps', 'wpt', 'pub', 'vsd', 'vsdx'
];

// .docx extensions supported by docx-preview (inline rendering)
export const DOCX_EXTS = ['docx', 'docm'];

export function kindOf(path: string): Kind {
	const ext = path.toLowerCase().split('.').pop() ?? '';

	if (['png', 'jpg', 'jpeg', 'gif', 'webp', 'bmp', 'tiff', 'tif', 'svg'].includes(ext)) return 'image';
	if (['mp4', 'webm', 'mkv', 'mov', 'avi'].includes(ext)) return 'video';
	if (['mp3', 'wav', 'flac', 'ogg', 'm4a'].includes(ext)) return 'audio';
	if (ext === 'pdf') return 'pdf';
	if (ext === 'flsup') return  'flsup';
	if (DOCX_EXTS.includes(ext)) return 'docx';
	if (OFFICE_DOC_EXTS.includes(ext)) return 'officeDoc';
	if (OFFICE_EXTS.includes(ext)) return 'office';
	if (
		[
			'txt',
			'md',
			'json',
			'log',
			'csv',
			'ts',
			'tsx',
			'js',
			'jsx',
			'css',
			'scss',
			'html',
			'htm',
			'svelte',
			'rs',
			'py',
			'c',
			'cpp',
			'java',
			'kt',
			'go',
			'rb',
			'php',
			'sh',
			'ps1',
			'sql',
			'toml',
			'yaml',
			'yml',
			'ini'
		].includes(ext)
	)
		return 'text';

	return 'unknown';
}

export function isCodeExt(ext: string): boolean {
	return [
		'ts',
		'tsx',
		'js',
		'jsx',
		'json',
		'html',
		'htm',
		'css',
		'scss',
		'svelte',
		'md',
		'rs',
		'py',
		'c',
		'cpp',
		'h',
		'java',
		'kt',
		'go',
		'rb',
		'php',
		'sh',
		'ps1',
		'sql',
		'toml',
		'yaml',
		'yml',
		'ini'
	].includes(ext);
}

export function extOf(path: string): string {
	return path.toLowerCase().split('.').pop() ?? '';
}

// ── Save / Export format constants (shared by resize, save dialog, drawing export) ──

export type SaveFormat = 'JPG' | 'PNG' | 'WEBP' | 'TIFF' | 'GIF' | 'PDF';

/** Extensions the app can write as raster output (canvas.toDataURL + Tauri resize) */
export const SAVE_FORMAT_EXTS = new Set(['png', 'jpg', 'jpeg', 'webp', 'tiff', 'tif', 'gif', 'pdf']);

/** Extensions that support an alpha channel */
export const ALPHA_EXTS = new Set(['png', 'webp']);

/** Canvas-native formats the browser can encode via toDataURL / toBlob */
export const CANVAS_NATIVE_EXTS = new Set(['png', 'jpg', 'jpeg', 'webp']);

export function normalizeFormat(s: string): SaveFormat {
	const f = s.toUpperCase().replace('JPEG', 'JPG').replace('TIF', 'TIFF');
	if (['JPG', 'PNG', 'WEBP', 'TIFF', 'GIF', 'PDF'].includes(f)) return f as SaveFormat;
	return 'JPG';
}
