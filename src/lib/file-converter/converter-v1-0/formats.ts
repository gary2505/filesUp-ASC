import { basename } from '$lib/shared/paths';
import { get } from 'svelte/store';
import { _ } from 'svelte-i18n';
import type { Format, Settings } from './service';

export const imageFormats: readonly Format[] = ['jpg', 'png', 'webp', 'bmp', 'ico', 'tiff'];
export const DEFAULT_PDF_DPI = 144;
export const MIN_PDF_DPI = 36;
export const MAX_PDF_DPI = 600;

export const formatName: Record<Format, string> = {
	jpg: 'JPG',
	png: 'PNG',
	webp: 'WebP',
	bmp: 'BMP',
	ico: 'ICO',
	tiff: 'TIFF',
	pdf: 'PDF',
	docx: 'Word',
	odt: 'OpenDocument',
	txt: 'Text',
	html: 'HTML',
	xlsx: 'Excel',
	ods: 'OpenDocument Spreadsheet',
	csv: 'CSV',
	mp3: 'MP3',
	wav: 'WAV',
	flac: 'FLAC',
	aac: 'AAC',
	mp4: 'MP4',
	webm: 'WebM',
	mkv: 'MKV',
	gif: 'GIF'
};

// Document names are localized; the remaining format names are technical and stay fixed.
const localizedFormats = new Set<Format>(['docx', 'odt', 'txt', 'xlsx', 'ods']);

export function extension(path: string): string {
	const name = basename(path);
	const dot = name.lastIndexOf('.');
	if (dot <= 0) return '';
	const ext = name.slice(dot + 1).toLowerCase();
	if (ext === 'jpeg') return 'jpg';
	if (ext === 'tif') return 'tiff';
	return ext;
}

export function isImage(path: string): boolean {
	return imageFormats.some((format) => format === extension(path));
}

export function isPdfImageExport(path: string, target: Format): boolean {
	return extension(path) === 'pdf' && (target === 'png' || target === 'jpg');
}

export function formatLabel(format: Format): string {
	const name = localizedFormats.has(format)
		? get(_)(`converter.format.${format}`)
		: formatName[format];
	return `${name} (.${format})`;
}

export function defaultSettings(target: Format): Settings {
	return { target, quality: 90, pdfDpi: DEFAULT_PDF_DPI, background: [255, 255, 255], outputFolder: null, pages: '', ocr: false };
}
export interface ConversionPreset {
	label: string;
	targets: Record<string, Format[]>;
}

export const conversionPresets = {
	'jpg-png': { label: 'JPG ↔ PNG', targets: { jpg: ['png'], jpeg: ['png'], png: ['jpg'] } },
	'jpg-pdf': { label: 'JPG ↔ PDF', targets: { jpg: ['pdf'], jpeg: ['pdf'], pdf: ['jpg'] } },
	'pdf-formats': { label: 'PDF → DOCX / JPG / PNG', targets: { pdf: ['docx', 'png', 'jpg'] } },
	'docx-pdf': { label: 'DOCX ↔ PDF', targets: { docx: ['pdf'], pdf: ['docx'] } }
} satisfies Record<string, ConversionPreset>;

