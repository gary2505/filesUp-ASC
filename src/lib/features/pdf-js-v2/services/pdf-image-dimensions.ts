export function pdfImageDimensions({ width, height }: { width: number; height: number }, dpi: number) {
	const scale = dpi / 72;
	const pixels = (points: number) => Math.max(1, Math.ceil(points * scale - 1e-8));
	return { width: pixels(width), height: pixels(height) };
}

export function pdfImageFitsExport({ width, height }: { width: number; height: number }): boolean {
	return Number.isFinite(width) && Number.isFinite(height)
		&& Math.max(width, height) <= 16_384 && width * height <= 40_000_000;
}
