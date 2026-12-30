import { describe, expect, it } from 'vitest';
import { pdfPageFont, pdfSmartFont } from './pdf-smart-font';
import type { PDFDocumentProxy } from './pdf-v2-loader';
import type { PdfAnnotationRect } from './pdf-annotation-controller.svelte';

describe('PDF annotation Smart Font', () => {
	const item = {
		type: 'text', pageNumber: 1, x: 0.1, y: 0.1, w: 0.2, h: 0.1,
		text: 'Пример', fontFamily: 'Times New Roman', fontSize: 22, fontWeight: 700,
		fontStyle: 'italic', underline: true, strikethrough: true, color: '#336699'
	} as PdfAnnotationRect;

	it('inherits the nearest visible text on the same page and skips placeholders', () => {
		const items = [item, { ...item, x: 0.5, text: '____', fontSize: 10 },
			{ ...item, x: 0.5, visible: false, fontSize: 9 }, { ...item, x: 0.5, pageNumber: 2 }];
		expect(pdfSmartFont(items, 1, 0.5, 0.1, 600, 800)).toMatchObject({
			fontFamily: 'Times New Roman', fontSize: 22, fontWeight: 700,
			fontStyle: 'italic', underline: true, strikethrough: true, color: '#336699'
		});
	});

	it('uses the configured default on a blank page', () => {
		expect(pdfSmartFont([item], 2, 0, 0, 600, 800)).toMatchObject({
			fontFamily: 'Arial', fontSize: 16, fontWeight: 400
		});
	});

	it('reads the nearest text layer family and converts points to CSS pixels', async () => {
		const pdf = {
			getPage: async () => ({
				getViewport: () => ({
					width: 600, height: 800,
					convertToViewportPoint: (x: number, y: number) => [x, 800 - y]
				}),
				getTextContent: async () => ({
					items: [
						{ str: '___', fontName: 'a', transform: [12, 0, 0, 12, 60, 720], width: 24 },
						{ str: 'café', fontName: 'b', transform: [15, 0, 0, 15, 90, 720], width: 32 }
					],
					styles: { a: { fontFamily: 'Arial' }, b: { fontFamily: 'Times New Roman' } }
				})
			})
		} as unknown as PDFDocumentProxy;
		expect(await pdfPageFont(pdf, 1, 0.1, 0.1)).toMatchObject({
			fontFamily: 'Times New Roman', fontSize: 20
		});
	});
});
