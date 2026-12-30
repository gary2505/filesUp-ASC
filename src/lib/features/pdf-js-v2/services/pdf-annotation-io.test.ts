import { describe, expect, it, vi } from 'vitest';
import type { PdfAnnotationRect } from './pdf-annotation-controller.svelte';
import { buildTextExportInputs, buildWhiteoutExportInputs, isExportableAnnotation, pdfFontWarning, pdfTextSaveError } from './pdf-annotation-io';

vi.mock('$lib/features/languages/i18n', () => ({
	uiMessage: (_: string, fallback: string, args?: { value1: string }) => fallback.replace('{value1}', args?.value1 ?? '')
}));

const text = {
	id: 'text', type: 'text', pageNumber: 1, x: 0.1, y: 0.2, w: 0.3, h: 0.1, zIndex: 1,
	text: 'Café Привет', fontFamily: 'Arial', fontSize: 16, fontWeight: 700, fontStyle: 'italic',
	color: '#336699', fillEnabled: false, opacity: 0.75, underline: true, rotation: 15
} as PdfAnnotationRect;

describe('PDF annotation export', () => {
	it('maps the visible text and whiteouts to the same original page in a copy', () => {
		const items: PdfAnnotationRect[] = [
			text, { ...text, id: 'hidden', visible: false }, { ...text, id: 'empty', text: '  ' },
			{ ...text, type: 'rect', id: 'cover', isWhiteout: true }
		];
		expect(items.filter(isExportableAnnotation).map(a => a.id)).toEqual(['text', 'cover']);
		expect(buildTextExportInputs(items, [2, 1])).toEqual([expect.objectContaining({
			pageNumber: 2, text: 'Café Привет', fontFamily: 'Arial', fontSize: 16, fontWeight: 700,
			fontStyle: 'italic', color: '#336699', underline: true, rotation: 15, opacity: 0.75
		})]);
		expect(buildWhiteoutExportInputs(items, [2, 1])[0].pageNumber).toBe(2);
		expect(buildTextExportInputs(items, null)[0].pageNumber).toBe(1);
	});

	it('surfaces substitutions and missing-glyph errors', () => {
		expect(pdfFontWarning([])).toBeUndefined();
		expect(pdfFontWarning(['Arial → Liberation Sans'])).toContain('Arial → Liberation Sans');
		expect(pdfTextSaveError('pdf_text_missing_glyph')).toContain('character');
		expect(pdfTextSaveError(new Error('pdf_text_overflow'))).toContain('fit');
	});
});
