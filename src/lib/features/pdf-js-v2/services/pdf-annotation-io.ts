/**
 * FILE: src/lib/features/pdf-js-v2/services/pdf-annotation-io.ts
 * PURPOSE: Save/load annotation data to/from a sidecar JSON file alongside the PDF.
 *          Format: `{pdfBaseName}.annotations.json`
 *          Schema version: 2
 * CRITICAL:
 *   1) Only call from the PDF workspace component — not from the controller.
 *   2) loadAnnotations() migrates v1 data to v2 in memory; never modifies the file.
 *   3) saveAnnotations() is debounced by the caller — this is a raw async write.
 *   4) Migration: v1 annotations lack zIndex/locked/bookmarked/label/rotation/visible;
 *      defaults are injected on load.
 */

import { invoke } from '@tauri-apps/api/core';
import type { PdfAnnotationRect } from './pdf-annotation-controller.svelte';
import { defaultFontPx, fontDefaults } from '$lib/office-v1-2/font-defaults';
import { uiMessage } from '$lib/features/languages/i18n';

// 🕐 CHANGED: 2026-06-07 00:10 — preserve text annotation fields in sidecar IO compatibility path
// 🔍 SEARCH: "pdf annotation io schema" | "annotations file format v2"
// Intent: text annotations share the same sidecar channel as shapes, so load/save and legacy migration must carry text/font fields without dropping them.
export const ANNOTATION_SCHEMA_VERSION = 2;

export interface AnnotationFile {
	v: number;
	pdfPath: string;
	annotations: PdfAnnotationRect[];
	savedAt: string; // ISO 8601
}

// 🕐 CHANGED: 2026-11-14 — whiteout bake-out support for Save / Save Copy
// 🔍 SEARCH: "pdf whiteout export input" | "buildWhiteoutExportInputs"
// Intent: map controller whiteout overlays to pdf_export_highlights backend inputs so saves bake them into the PDF.
// CRITICAL for next agent:
// 1) pageOrder = originalPageNumber values in display order (workspace currentPageOrder).
//    - Pass the array when exporting against a file in ORIGINAL page order (Save Copy) → display→original mapping.
//    - Pass null for Save and draft Save As. The writer applies the order before placing annotations.
// 2) Hidden (visible=false) whiteouts are skipped; inputs sorted by zIndex so stacking order matches the overlay.
// 3) Coordinates stay normalized 0-1 — create_pdf_highlight_rect in Rust maps them onto the page CropBox.
export interface PdfWhiteoutExportInput {
	kind: 'whiteout';
	pageNumber: number;
	x: number;
	y: number;
	width: number;
	height: number;
	color: string;
}

export function buildWhiteoutExportInputs(
	annotations: PdfAnnotationRect[],
	pageOrder: number[] | null
): PdfWhiteoutExportInput[] {
	return annotations
		.filter((a) => a.isWhiteout && a.visible !== false)
		.slice()
		.sort((a, b) => a.zIndex - b.zIndex)
		.map((a) => ({
			kind: 'whiteout' as const,
			pageNumber: pageOrder ? (pageOrder[a.pageNumber - 1] ?? a.pageNumber) : a.pageNumber,
			x: a.x,
			y: a.y,
			width: a.w,
			height: a.h,
			color: '#ffffff',
		}));
}

export function isExportableAnnotation(a: PdfAnnotationRect): boolean {
	return a.visible !== false && (!!a.isWhiteout || (a.type === 'text' && !!a.text?.trim()));
}

export function buildTextExportInputs(annotations: PdfAnnotationRect[], pageOrder: number[] | null) {
	return annotations.filter(a => a.type === 'text' && isExportableAnnotation(a))
		.sort((a, b) => a.zIndex - b.zIndex)
		.map(a => ({
			id: a.id, pageNumber: pageOrder?.[a.pageNumber - 1] ?? a.pageNumber,
			x: a.x, y: a.y, width: a.w, height: a.h, text: a.text,
			fontFamily: a.fontFamily || fontDefaults.pdf[0], fontSize: a.fontSize ?? defaultFontPx,
			fontWeight: a.fontWeight ?? fontDefaults.weight, fontStyle: a.fontStyle ?? 'normal',
			color: a.color, fillColor: a.fillEnabled && a.fillColor !== '#00000000' ? a.fillColor : null,
			opacity: a.opacity ?? 1, underline: !!a.underline, strikethrough: !!a.strikethrough,
			textAlign: a.textAlign ?? 'left', lineHeight: a.lineHeight ?? 1.25,
			letterSpacing: a.letterSpacing ?? 0, rotation: a.rotation ?? 0,
			textStrokeColor: a.textStrokeColor === '#00000000' ? null : a.textStrokeColor,
			textStrokeWidth: a.textStrokeWidth ?? 0
		}));
}

export function pdfFontWarning(substitutions?: string[]): string | undefined {
	if (!substitutions?.length) return;
	return uiMessage('ui.copy.pdf_font_substitution', 'PDF saved with substitute fonts: {value1}', {
		value1: substitutions.join(', ')
	});
}

export function pdfTextSaveError(error: unknown): string | undefined {
	const code = error instanceof Error ? error.message : String(error);
	if (code === 'pdf_text_missing_glyph') {
		return uiMessage('ui.copy.pdf_missing_glyph', 'No available font can display every character in this annotation.');
	}
	if (code === 'pdf_text_overflow') {
		return uiMessage('ui.copy.pdf_text_overflow', 'The text does not fit. Resize the annotation or reduce the font size.');
	}
}

// 🔍 SEARCH: "pdf annotation io sidecar path" | "annotations json path"
function sidecarPath(pdfPath: string): string {
	// Replace extension with .annotations.json
	return pdfPath.replace(/\.[^/.]+$/, '') + '.annotations.json';
}

// CRITICAL: uses Tauri fs_write_text_file command — must exist in Rust backend.
// If backend uses a different command name, update the string literal here.
// 🔍 SEARCH: "pdf annotation save tauri invoke" | "fs_write_text_file"
export async function saveAnnotations(pdfPath: string, annotations: PdfAnnotationRect[]): Promise<void> {
	const payload: AnnotationFile = {
		v: ANNOTATION_SCHEMA_VERSION,
		pdfPath,
		annotations,
		savedAt: new Date().toISOString(),
	};
	const json = JSON.stringify(payload, null, 2);
	const path = sidecarPath(pdfPath);
	await invoke<void>('fs_write_text_file', { path, content: json });
}

// CRITICAL: uses Tauri fs_read_text_file command.
// Returns empty array if file does not exist.
// 🔍 SEARCH: "pdf annotation load tauri invoke" | "fs_read_text_file"
export async function loadAnnotations(pdfPath: string): Promise<PdfAnnotationRect[]> {
	const path = sidecarPath(pdfPath);
	let json: string;
	try {
		json = await invoke<string>('fs_read_text_file', { path });
	} catch {
		// File not found or unreadable — return empty
		return [];
	}

	let data: Partial<AnnotationFile>;
	try {
		data = JSON.parse(json) as Partial<AnnotationFile>;
	} catch {
		return [];
	}

	const raw = Array.isArray(data.annotations) ? data.annotations : [];
	const schemaVersion = typeof data.v === 'number' ? data.v : 1;

	if (schemaVersion < 2) {
		return migrateV1(raw);
	}

	return raw;
}

// 🔍 SEARCH: "pdf annotation migration v1 to v2" | "migrateV1"
function migrateV1(anns: Partial<PdfAnnotationRect>[]): PdfAnnotationRect[] {
	return anns.map((a, i) => ({
		id:           a.id           ?? crypto.randomUUID(),
		pageNumber:   a.pageNumber   ?? 1,
		type:         a.type         ?? 'rect',
		x:            a.x            ?? 0,
		y:            a.y            ?? 0,
		w:            a.w            ?? 0.1,
		h:            a.h            ?? 0.1,
		color:        (a as PdfAnnotationRect & { strokeColor?: string }).color ?? (a as PdfAnnotationRect & { strokeColor?: string }).strokeColor ?? '#3b82f6',
		fillColor:    a.fillColor    ?? '#00000000',
		fillEnabled:  a.fillEnabled  ?? false,
		strokeWidth:  a.strokeWidth  ?? 2,
		strokeAlign:  a.strokeAlign  ?? 'center',
		lineStyle:    a.lineStyle    ?? 'solid',
		cornerRadius: a.cornerRadius ?? 0,
		polygonSides: a.polygonSides ?? 6,
		opacity:      typeof a.opacity === 'number' ? (a.opacity > 1 ? a.opacity / 100 : a.opacity) : 1,
		shadowEnabled: a.shadowEnabled ?? false,
		text:         a.text         ?? '',
		fontSize:     a.fontSize     ?? 24,
		fontFamily:   a.fontFamily   ?? 'sans-serif',
		fontWeight:   a.fontWeight   ?? 400,
		fontStyle:    a.fontStyle    ?? 'normal',
		underline:    a.underline    ?? false,
		strikethrough: a.strikethrough ?? false,
		textAlign:    a.textAlign    ?? 'left',
		lineHeight:   a.lineHeight   ?? 1.25,
		letterSpacing: a.letterSpacing ?? 0,
		textStrokeColor: a.textStrokeColor ?? '#00000000',
		textStrokeWidth: a.textStrokeWidth ?? 0,
		// v2 fields
		zIndex:       a.zIndex       ?? i,
		locked:       a.locked       ?? false,
		bookmarked:   a.bookmarked   ?? false,
		label:        a.label        ?? '',
		rotation:     a.rotation     ?? 0,
		visible:      a.visible      ?? true,
	} as PdfAnnotationRect));
}
