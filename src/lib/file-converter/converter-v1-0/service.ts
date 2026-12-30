import { Channel } from '@tauri-apps/api/core';
import { pdfImageDimensions, pdfImageFitsExport } from '$lib/features/pdf-js-v2/services/pdf-image-dimensions';
import type { PDFDocumentProxy } from '$lib/features/pdf-js-v2/services/pdf-v2-loader';
import { globalIsWindows } from '$lib/stores/platform-store';
import { invokeOp } from '$lib/tauri/invoke-op';
import { DEFAULT_PDF_DPI, isPdfImageExport } from './formats';

export type Format = 'jpg' | 'png' | 'webp' | 'bmp' | 'ico' | 'tiff' | 'pdf' |
	'docx' | 'odt' | 'txt' | 'html' | 'xlsx' | 'ods' | 'csv' |
	'mp3' | 'wav' | 'flac' | 'aac' | 'mp4' | 'webm' | 'mkv' | 'gif';

export type Addon = 'libreOffice' | 'poppler' | 'tesseract' | 'ffmpeg';
export type Addons = Record<Addon, boolean>;

export interface Capabilities {
	targets: Record<string, Format[]>;
	installed: Addons;
	ocr: boolean;
}

export interface Settings {
	target: Format;
	quality: number;
	pdfDpi?: number;
	background: [number, number, number];
	outputFolder: string | null;
	pages: string;
	ocr: boolean;
}

export interface Job {
	paths: string[];
	settings: Settings;
	combine: boolean;
	addons: Addons;
}

export interface InputFile {
	path: string;
	size: number;
}

interface PdfPagePlan {
	page: number;
	nativeRenderBox?: { width: number; height: number; userUnit: number };
}

export interface PdfPageSize extends PdfPagePlan {
	width: number;
	height: number;
}

export type PdfPagePreview = { pages: string } & ({ sizes: PdfPageSize[] } | { error: string });

export function pdfPageDimensions(size: PdfPageSize, dpi: number) {
	const dimensions = pdfImageDimensions(size, dpi);
	const bounds = size.nativeRenderBox;
	let tooLarge = !pdfImageFitsExport(dimensions);
	if (bounds && !tooLarge) {
		// Poppler's native preflight also checks the original page box with UserUnit applied.
		const scale = dpi * bounds.userUnit / 72;
		tooLarge = !pdfImageFitsExport({ width: Math.ceil(bounds.width * scale), height: Math.ceil(bounds.height * scale) });
	}
	return { page: size.page, ...dimensions, tooLarge };
}

// CoreBridge entry for all three workflows. File writes have a no-retry request policy.
function call<T>(command: string, opName: string, args?: Record<string, unknown>, timeoutMs?: number, signal?: AbortSignal) {
	return invokeOp<T>(command, args, { opName: `converter.${opName}`, panel: 'GLOBAL', timeoutMs, signal }).promise;
}

async function run(job: Job): Promise<string[]> {
	const windows = globalIsWindows();
	if (windows && isPdfImageExport(job.paths[0] ?? '', job.settings.target)) {
		return runPdfImageExport(job);
	}
	if (!job.settings.ocr || !windows) {
		return call<string[]>('converter_run', 'run', { job }, 1800000);
	}

	const windowsOcr = await prepareWindowsOcr(job.paths[0], job.settings.pages, job.addons);
	return call<string[]>('converter_run', 'run', { job: { ...job, windowsOcr } }, 1800000);
}

async function prepareWindowsOcr(path: string, selection: string, addons: Addons, signal?: AbortSignal) {
	const plan = await call<{ stamp: string; pages: number[] }>(
		'converter_ocr_plan', 'ocrPlan', { path, pages: selection }, 180000, signal
	);
	const pages: Record<number, string> = {};
	if (plan.pages.length) {
		const { loadPdfV2, renderPageToPngBase64 } = await import('$lib/features/pdf-js-v2/services/pdf-v2-loader');
		const doc = await loadPdfV2(path, signal);
		try {
			for (const page of plan.pages) {
				signal?.throwIfAborted();
				const pngBase64 = await renderPageToPngBase64(doc, page, { maxDimension: 2600 });
				pages[page] = await call<string>('converter_ocr_page', 'ocrPage', { pngBase64, addons }, 180000, signal);
			}
		} finally {
			await doc.destroy();
		}
	}
	return { stamp: plan.stamp, pages };
}

export async function preparePdfImport(path: string, addons: Addons, signal: AbortSignal) {
	const windows = globalIsWindows();
	const ocr = windows || (await bridge.capabilities(addons)).ocr;
	signal.throwIfAborted();
	const windowsOcr = windows ? await prepareWindowsOcr(path, '', addons, signal) : undefined;
	return { addons, ocr, windowsOcr };
}

async function runPdfImageExport(job: Job): Promise<string[]> {
	let doc: Promise<PDFDocumentProxy> | undefined;
	let replyError: unknown;
	let active = true;
	const renderRequests = new Channel<{ token: string; page: number }>(({ token, page }) => {
		void reply(token, page).catch((error) => {
			replyError = error;
			conversion.cancel();
		});
	});
	const conversion = invokeOp<string[]>(
		'converter_run_rendered_pdf',
		{ job, renderRequests },
		{ opName: 'converter.run', panel: 'GLOBAL', timeoutMs: 1800000 }
	);

	async function reply(token: string, page: number) {
		let result: { Ok: string } | { Err: string };
		try {
			const { loadPdfV2, renderPageToPngBase64 } = await import('$lib/features/pdf-js-v2/services/pdf-v2-loader');
			doc ??= loadPdfV2(job.paths[0]);
			result = { Ok: await renderPageToPngBase64(await doc, page, { dpi: job.settings.pdfDpi ?? DEFAULT_PDF_DPI }) };
		} catch (error) {
			result = { Err: error instanceof Error ? error.message : String(error) };
		}
		if (active) await call<void>('converter_render_reply', 'renderReply', { token, result }, 30000);
	}

	try {
		return await conversion.promise;
	} catch (error) {
		throw replyError ?? error;
	} finally {
		active = false;
		renderRequests.onmessage = () => {};
		void doc?.then((pdf) => pdf.destroy()).catch(() => {});
	}
}

async function pdfPageSizes(path: string, pages: string, signal: AbortSignal): Promise<PdfPageSize[]> {
	const selected = await invokeOp<PdfPagePlan[]>('converter_pdf_page_selection', { path, pages }, {
		opName: 'converter.pdfPageSelection', panel: 'GLOBAL', signal
	}).promise;
	const { loadPdfV2 } = await import('$lib/features/pdf-js-v2/services/pdf-v2-loader');
	signal.throwIfAborted();
	const doc = await loadPdfV2(path, signal);
	try {
		const sizes: PdfPageSize[] = [];
		const windows = globalIsWindows();
		for (const plan of selected) {
			signal.throwIfAborted();
			const pdfPage = await doc.getPage(plan.page);
			// PDF.js applies UserUnit internally. Poppler's pdftoppm uses the crop box in points.
			const { width, height } = pdfPage.getViewport({ scale: windows ? 1 : 1 / pdfPage.userUnit });
			sizes.push({ ...plan, width, height });
		}
		return sizes;
	} finally {
		await doc.destroy();
	}
}

export const bridge = {
	capabilities: (addons: Addons) => call<Capabilities>('converter_capabilities', 'capabilities', { addons }, 65000),
	inputs: (paths: string[]) => call<InputFile[]>('converter_inputs', 'inputs', { paths }),
	pdfPageSizes,
	pickFiles: () => call<string[]>('converter_pick_files', 'pick', undefined, 600000),
	pickFolder: (suggestedPath: string | null) =>
		call<string | null>('pick_folder_dialog', 'pick', { suggestedPath }, 600000),
	run,
	open: (path: string) => call<void>('open_with_default_app', 'result', { path }),
	reveal: (path: string) => call<void>('reveal_in_folder', 'result', { path })
};
