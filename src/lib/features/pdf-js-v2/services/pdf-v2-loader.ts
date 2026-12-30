// FILE: src/lib/features/pdf-js-v2/services/pdf-v2-loader.ts
// USED BY: pdf-v2-workspace.svelte
// PURPOSE: Open PDF via convertFileSrc — no full Uint8Array load into RAM.
// CRITICAL: disableStream:false + disableAutoFetch:false = Firefox mode.
//   PDF.js fetches only xref table first (~few KB), resolves getDocument(), then fetches page data on demand.
//   rangeChunkSize:524288 = 512KB chunks — fewer HTTP round-trips on local Tauri asset server.

import { convertFileSrc } from '@tauri-apps/api/core';
import workerSrc from 'pdfjs-dist/build/pdf.worker.min.mjs?url';
import { llog } from '$lib/system/logging/llog';
import { pdfImageDimensions, pdfImageFitsExport } from './pdf-image-dimensions';

type PdfJsModule = typeof import('pdfjs-dist');
export type PDFDocumentProxy = import('pdfjs-dist').PDFDocumentProxy;

let pdfjsPromise: Promise<PdfJsModule> | null = null;

// 🔍 SEARCH: "pdf-v2 pdfjs singleton" - lazy-load pdfjs once, reuse worker across all opens
async function getPdfJs(): Promise<PdfJsModule> {
	if (!pdfjsPromise) {
		pdfjsPromise = import('pdfjs-dist').then((pdfjs) => {
			pdfjs.GlobalWorkerOptions.workerSrc = workerSrc;
			/* LLOG-T:V2LD:start */ llog('V2', 'WK', 'worker', `src=${workerSrc.slice(-30)}`); /* LLOG-T:V2LD:end */
			return pdfjs;
		});
	}
	return pdfjsPromise;
}

export function prewarmPdfV2Worker(): void {
	void getPdfJs();
}

export async function loadPdfV2(filePath: string, signal?: AbortSignal): Promise<PDFDocumentProxy> {
	const pdfjs = await getPdfJs();
	signal?.throwIfAborted();
	const url = convertFileSrc(filePath);
	/* LLOG-T:V2LD:start */ llog('V2', 'LD', filePath.split(/[\\/]/).pop() ?? '-', `url=${url.slice(0, 60)}`); /* LLOG-T:V2LD:end */
	// 🔍 SEARCH: "pdf-v2 getDocument options" - streaming mode matches Firefox for fast initial resolve
	// CRITICAL: disableStream:false → resolves after xref parse (~100-300ms), NOT after full download
	// rangeChunkSize:524288 → 512KB chunks reduce HTTP requests on local asset server vs default 64KB
	const loading = pdfjs.getDocument({
		url,
		disableRange: false,
		disableStream: false,
		disableAutoFetch: false,
		rangeChunkSize: 524288
	});
	const abort = () => { void loading.destroy().catch(() => {}); };
	signal?.addEventListener('abort', abort, { once: true });
	try {
		const doc = await loading.promise;
		/* LLOG-T:V2LD:start */ llog('V2', 'LK', filePath.split(/[\\/]/).pop() ?? '-', `pages=${doc.numPages}`); /* LLOG-T:V2LD:end */
		return doc;
	} catch (error) {
		if (!signal?.aborted) abort();
		throw error;
	} finally {
		signal?.removeEventListener('abort', abort);
	}
}

type PageRenderOptions = { maxDimension?: number; dpi?: never } | { dpi: number; maxDimension?: never };

export async function renderPageToCanvas(
	doc: PDFDocumentProxy,
	pageNum: number,
	options: PageRenderOptions = {},
	signal?: AbortSignal
): Promise<HTMLCanvasElement> {
	signal?.throwIfAborted();
	const page = await doc.getPage(pageNum);
	const canvas = document.createElement('canvas');
	let complete = false;
	try {
		signal?.throwIfAborted();
		const { dpi, maxDimension = Infinity } = options;
		const scaleAtDpi = (dpi ?? 144) / 72;
		const full = page.getViewport({ scale: scaleAtDpi });
		const scale = Math.min(1, maxDimension / Math.max(full.width, full.height));
		const viewport = scale === 1 ? full : page.getViewport({ scale: scaleAtDpi * scale });
		const { width, height } = dpi === undefined
			? { width: Math.max(1, Math.round(viewport.width)), height: Math.max(1, Math.round(viewport.height)) }
			: pdfImageDimensions(page.getViewport({ scale: 1 }), dpi);
		if (dpi !== undefined && !pdfImageFitsExport({ width, height })) {
			throw new Error(`PDF page ${pageNum} is too large at this DPI. Choose a lower DPI.`);
		}
		canvas.width = width;
		canvas.height = height;
		const context = canvas.getContext('2d', dpi === undefined ? undefined : { alpha: false });
		if (!context) throw new Error('Canvas 2D context unavailable');
		const task = page.render({ canvasContext: context, canvas, viewport });
		const cancel = () => task.cancel();
		signal?.addEventListener('abort', cancel, { once: true });
		try {
			await task.promise;
			signal?.throwIfAborted();
			complete = true;
			return canvas;
		} finally {
			signal?.removeEventListener('abort', cancel);
		}
	} finally {
		page.cleanup();
		if (!complete) canvas.width = canvas.height = 0;
	}
}

export async function renderPageToPngBase64(
	doc: PDFDocumentProxy,
	pageNum: number,
	options: PageRenderOptions = {}
): Promise<string> {
	const canvas = await renderPageToCanvas(doc, pageNum, options);
	try {
		return canvas.toDataURL('image/png').slice('data:image/png;base64,'.length);
	} finally {
		canvas.width = canvas.height = 0;
	}
}
