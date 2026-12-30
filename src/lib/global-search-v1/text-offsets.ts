// src/lib/global-search-v1/text-offsets.ts
// Pure UTF-8 byte ↔ UTF-16 conversion (fix #9). Rust reports UTF-8 byte offsets
// inside a line; CodeMirror positions are UTF-16 code units. Kept free of any
// Tauri imports so vitest can exercise it directly.

const utf8 = new TextEncoder();
const utf16 = new TextDecoder();

/** UTF-8 byte offset inside `lineText` → UTF-16 code-unit column. */
export function byteOffsetToUtf16Col(lineText: string, byteOffset: number): number {
	if (!lineText || byteOffset <= 0) return 0;
	const bytes = utf8.encode(lineText);
	const end = Math.min(byteOffset, bytes.length);
	// Decode round-trip keeps surrogate pairs counted as 2 units.
	return utf16.decode(bytes.subarray(0, end)).length;
}

/** UTF-8 byte range inside `lineText` → UTF-16 length of that substring. */
export function byteLenToUtf16(lineText: string, byteOffset: number, byteLen: number): number {
	const bytes = utf8.encode(lineText);
	const start = Math.min(byteOffset, bytes.length);
	const end = Math.min(byteOffset + byteLen, bytes.length);
	return utf16.decode(bytes.subarray(start, end)).length;
}
