import { officeTracePoint } from './office-typing-trace';

interface PageFrame {
	url?: string;
	key: string;
	page: number;
	width: number;
	height: number;
	context: string;
	isCurrent(): boolean;
	onError(error: unknown): void;
}

// One staging surface is shared by the visible pages. It never enters the DOM.
let staging: HTMLCanvasElement | null = null;
let mountedPages = 0;

/** Keep the page surface mounted; only changed pixel strips reach the screen. */
export function officePageCanvas(node: HTMLCanvasElement, initial: PageFrame) {
	mountedPages++;
	let options = initial;
	let generation = 0;
	let disposed = false;
	const context = node.getContext('2d', { willReadFrequently: true });

	async function paint(frame: PageFrame) {
		const current = ++generation;
		if (!frame.url) return;
		if (!context) { frame.onError(new Error('Document drawing surface is unavailable')); return; }
		try {
			const image = new Image();
			image.src = frame.url;
			await image.decode();
			if (disposed || current !== generation || !frame.isCurrent()) return;
			staging ??= document.createElement('canvas');
			if (staging.width !== frame.width) staging.width = frame.width;
			if (staging.height !== frame.height) staging.height = frame.height;
			const buffer = staging.getContext('2d', { willReadFrequently: true });
			if (!buffer) throw new Error('Document drawing surface is unavailable');
			buffer.clearRect(0, 0, frame.width, frame.height);
			buffer.drawImage(image, 0, 0, frame.width, frame.height);
			const next = buffer.getImageData(0, 0, frame.width, frame.height);
			if (node.width !== frame.width || node.height !== frame.height) {
				// Only a new page or changed paper geometry clears the whole surface.
				node.width = frame.width;
				node.height = frame.height;
				context.putImageData(next, 0, 0);
				return;
			}
			const previous = context.getImageData(0, 0, frame.width, frame.height);
			const before = new Uint32Array(previous.data.buffer, previous.data.byteOffset, previous.data.byteLength / 4);
			const after = new Uint32Array(next.data.buffer, next.data.byteOffset, next.data.byteLength / 4);
			let top = -1;
			let left = frame.width;
			let right = 0;
			let changedPixels = 0;
			const flush = (bottom: number) => {
				if (top < 0) return;
				// CRITICAL for future agents: resizing a canvas or replacing its image
				// on each revision repaints the page. Commit only these dirty strips.
				context.putImageData(next, 0, 0, left, top, right - left, bottom - top);
				changedPixels += (right - left) * (bottom - top);
				top = -1; left = frame.width; right = 0;
			};
			for (let y = 0; y < frame.height; y++) {
				const offset = y * frame.width;
				let start = 0;
				while (start < frame.width && before[offset + start] === after[offset + start]) start++;
				if (start === frame.width) { flush(y); continue; }
				let end = frame.width;
				while (end > start && before[offset + end - 1] === after[offset + end - 1]) end--;
				if (top < 0) top = y;
				left = Math.min(left, start);
				right = Math.max(right, end);
			}
			flush(frame.height);
			officeTracePoint('TPNT', 'local-page-paint', frame.context, `key=${frame.key} page=${frame.page} pixels=${changedPixels}`);
		} catch (error) {
			if (!disposed && current === generation && frame.isCurrent()) frame.onError(error);
		}
	}
	void paint(initial);
	return {
		update(next: PageFrame) {
			if (next.url === options.url && next.key === options.key && next.width === options.width && next.height === options.height) { options = next; return; }
			options = next;
			void paint(next);
		},
		destroy() {
			disposed = true;
			generation++;
			if (--mountedPages === 0) {
				if (staging) { staging.width = 0; staging.height = 0; }
				staging = null;
			}
		}
	};
}
