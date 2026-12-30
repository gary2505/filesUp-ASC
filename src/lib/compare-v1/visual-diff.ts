export interface PageSize {
	width: number;
	height: number;
}

export interface PagePixels extends PageSize {
	data: Uint8ClampedArray;
}

export function comparisonDpi(sizes: readonly PageSize[]): number {
	const longestEdge = Math.max(...sizes.map(({ width, height }) => Math.max(width, height)));
	const dpi = Math.min(120, Math.floor(1600 * 72 / longestEdge));
	if (!Number.isFinite(longestEdge) || longestEdge <= 0 || dpi < 48) {
		throw new Error('This page is too large to render for comparison.');
	}
	return dpi;
}

/** Both pages use the same DPI and origin, so a change of margins or paper size stays visible. */
export function comparePagePixels(left: PagePixels, right: PagePixels) {
	const width = Math.max(left.width, right.width);
	const height = Math.max(left.height, right.height);
	const data = new Uint8ClampedArray(width * height * 4);
	let changed = false;
	for (let y = 0; y < height; y++) {
		for (let x = 0; x < width; x++) {
			const inLeft = y < left.height && x < left.width;
			const inRight = y < right.height && x < right.width;
			if (!inLeft && !inRight) continue;
			const a = (y * left.width + x) * 4;
			const b = (y * right.width + x) * 4;
			if (inLeft && inRight && left.data[a] === right.data[b]
				&& left.data[a + 1] === right.data[b + 1] && left.data[a + 2] === right.data[b + 2]) continue;
			const offset = (y * width + x) * 4;
			data[offset] = 237;
			data[offset + 1] = 24;
			data[offset + 2] = 116;
			data[offset + 3] = 162;
			changed = true;
		}
	}
	return { width, height, mask: changed ? data : null };
}
