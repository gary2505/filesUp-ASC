import { extensionOf } from './utils';
import { comparisonDpi, comparePagePixels, type PageSize } from './visual-diff';

export interface VisualDocument {
	pageCount: number;
	size(page: number): Promise<PageSize>;
	render(page: number, dpi: number, signal: AbortSignal): Promise<ImageData>;
}

function pixelsFromCanvas(canvas: HTMLCanvasElement): ImageData {
	try {
		const context = canvas.getContext('2d');
		if (!context) throw new Error('Canvas 2D context unavailable');
		return context.getImageData(0, 0, canvas.width, canvas.height);
	} finally {
		canvas.width = canvas.height = 0;
	}
}

async function openPdf(path: string, signal: AbortSignal): Promise<VisualDocument> {
	const { loadPdfV2, renderPageToCanvas } = await import('$lib/features/pdf-js-v2/services/pdf-v2-loader');
	const pdf = await loadPdfV2(path, signal);
	const close = () => { void pdf.destroy().catch(() => {}); };
	if (signal.aborted) {
		close();
		signal.throwIfAborted();
	}
	signal.addEventListener('abort', close, { once: true });
	return {
		pageCount: pdf.numPages,
		async size(number) {
			const page = await pdf.getPage(number);
			const { width, height } = page.getViewport({ scale: 1 });
			return { width, height };
		},
		async render(page, dpi, request) {
			return pixelsFromCanvas(await renderPageToCanvas(pdf, page, { dpi }, request));
		}
	};
}

async function openOffice(path: string, signal: AbortSignal): Promise<VisualDocument> {
	const { OfficeClient } = await import('$lib/office-v1-2/office-client');
	signal.throwIfAborted();
	const client = new OfficeClient();
	const close = () => { void client.close().catch(() => {}); };
	signal.addEventListener('abort', close, { once: true });
	try {
		const { info: { revision } } = await client.open(path);
		signal.throwIfAborted();
		const pages = await client.layout(revision);
		signal.throwIfAborted();
		return {
			pageCount: pages.length,
			async size(page) {
				const { widthPoints: width, heightPoints: height } = pages[page - 1];
				return { width, height };
			},
			async render(page, dpi, request) {
				request.throwIfAborted();
				const png = await client.page(revision, pages[page - 1].index, dpi);
				request.throwIfAborted();
				const bitmap = await createImageBitmap(new Blob([png], { type: 'image/png' }));
				try {
					request.throwIfAborted();
					const canvas = document.createElement('canvas');
					canvas.width = bitmap.width;
					canvas.height = bitmap.height;
					const context = canvas.getContext('2d', { alpha: false });
					if (!context) throw new Error('Canvas 2D context unavailable');
					context.drawImage(bitmap, 0, 0);
					return pixelsFromCanvas(canvas);
				} finally {
					bitmap.close();
				}
			}
		};
	} catch (error) {
		if (!signal.aborted) close();
		signal.removeEventListener('abort', close);
		throw error;
	}
}

export function openVisualDocument(path: string, signal: AbortSignal): Promise<VisualDocument> {
	return extensionOf(path) === 'pdf' ? openPdf(path, signal) : openOffice(path, signal);
}

export async function renderVisualPair(
	documents: readonly [VisualDocument, VisualDocument],
	page: number,
	signal: AbortSignal
) {
	const [first, second] = documents;
	const [firstSize, secondSize] = await Promise.all([
		page <= first.pageCount ? first.size(page) : null,
		page <= second.pageCount ? second.size(page) : null
	]);
	signal.throwIfAborted();
	const dpi = comparisonDpi([firstSize, secondSize].filter((size) => size !== null));
	const [firstPage, secondPage] = await Promise.all([
		firstSize && first.render(page, dpi, signal),
		secondSize && second.render(page, dpi, signal)
	]);
	signal.throwIfAborted();
	const diff = firstPage && secondPage && comparePagePixels(firstPage, secondPage);
	const width = diff ? diff.width : (firstPage ?? secondPage)!.width;
	const height = diff ? diff.height : (firstPage ?? secondPage)!.height;
	const sizeChanged = !!firstSize && !!secondSize &&
		(firstSize.width !== secondSize.width || firstSize.height !== secondSize.height);
	return {
		pages: [firstPage, secondPage] as const,
		width, height, dpi, sizeChanged,
		mask: diff && diff.mask ? new ImageData(diff.mask, width, height) : null
	};
}
