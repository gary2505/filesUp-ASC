import { defaultFontPx, fontDefaults } from '$lib/office-v1-2/font-defaults';
import type { PdfAnnotationRect } from './pdf-annotation-controller.svelte';
import type { PDFDocumentProxy } from './pdf-v2-loader';

export async function pdfPageFont(
	document: PDFDocumentProxy, pageNumber: number, x: number, y: number
) {
	const page = await document.getPage(pageNumber);
	const viewport = page.getViewport({ scale: 1 });
	const content = await page.getTextContent();
	let nearest: { fontFamily: string; fontSize: number; distance: number } | undefined;
	for (const item of content.items) {
		if (!('str' in item) || !/[\p{L}\p{N}\p{Extended_Pictographic}]/u.test(item.str)) continue;
		const [left, baseline] = viewport.convertToViewportPoint(item.transform[4], item.transform[5]);
		const size = Math.hypot(item.transform[2], item.transform[3]) || item.height;
		const dx = Math.max(left - x * viewport.width, x * viewport.width - left - item.width, 0);
		const dy = Math.max(baseline - size - y * viewport.height, y * viewport.height - baseline, 0);
		const distance = Math.hypot(dx, dy) / viewport.width;
		if (!nearest || distance < nearest.distance) {
			const family = content.styles[item.fontName]?.fontFamily;
			nearest = {
				fontFamily: family && family !== 'sans-serif' ? family : fontDefaults.pdf[0],
				fontSize: size * 96 / 72, distance
			};
		}
	}
	return nearest;
}

export function pdfSmartFont(
	annotations: readonly PdfAnnotationRect[],
	page: number,
	x: number,
	y: number,
	width: number,
	height: number
) {
	let nearest: PdfAnnotationRect | undefined;
	let distance = Infinity;
	for (const item of annotations) {
		if (item.pageNumber !== page || item.type !== 'text' || item.visible === false ||
			!item.text || !/[\p{L}\p{N}\p{Extended_Pictographic}]/u.test(item.text)) continue;
		const dx = Math.max(item.x - x, x - item.x - item.w, 0) * width;
		const dy = Math.max(item.y - y, y - item.y - item.h, 0) * height;
		const candidate = Math.hypot(dx, dy);
		if (candidate < distance) {
			nearest = item;
			distance = candidate;
		}
	}
	return {
		distance: distance / Math.max(1, width),
		fontFamily: nearest?.fontFamily || fontDefaults.pdf[0],
		fontSize: nearest?.fontSize ?? defaultFontPx,
		fontWeight: nearest?.fontWeight ?? fontDefaults.weight,
		fontStyle: nearest?.fontStyle ?? 'normal',
		underline: nearest?.underline ?? false,
		strikethrough: nearest?.strikethrough ?? false,
		color: nearest?.color
	};
}
