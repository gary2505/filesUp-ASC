/**
 * FILE: src/lib/P3/Preview/text-encoding.ts
 * Used by: text-save-copy.svelte (CM "Save As Copy" dialog).
 * Purpose: encode editor text to raw bytes for the chosen encoding so the copy
 *          can be written byte-exact via save_file_base64.
 * List of functions: encodeTextBytes, bytesToBase64.
 */

// 🔍 SEARCH: "text save encoding" | "save as copy encoding"
// CRITICAL for next agent:
// 1) write_text_file is UTF-8 only — every other encoding must go through these
//    encoders + save_file_base64 (byte-exact create; refuses to clobber).
// 2) UTF-16 encoders emit a BOM; UTF-8 BOM is opt-in.
// 3) Windows-1252 maps unmappable characters to '?' (classic cp1252 behavior).
export type TextEncoding = 'utf-8' | 'utf-8-bom' | 'utf-16le' | 'utf-16be' | 'windows-1252';

const CP1252_HIGH: Record<string, number> = {
	'\u20AC': 0x80, '\u201A': 0x82, '\u0192': 0x83, '\u201E': 0x84, '\u2026': 0x85,
	'\u2020': 0x86, '\u2021': 0x87, '\u02C6': 0x88, '\u2030': 0x89, '\u0160': 0x8A,
	'\u2039': 0x8B, '\u0152': 0x8C, '\u017D': 0x8E, '\u2018': 0x91, '\u2019': 0x92,
	'\u201C': 0x93, '\u201D': 0x94, '\u2022': 0x95, '\u2013': 0x96, '\u2014': 0x97,
	'\u02DC': 0x98, '\u2122': 0x99, '\u0161': 0x9A, '\u203A': 0x9B, '\u0153': 0x9C,
	'\u017E': 0x9E, '\u0178': 0x9F,
};

export function encodeTextBytes(content: string, encoding: TextEncoding): Uint8Array {
	switch (encoding) {
		case 'utf-8':
			return new TextEncoder().encode(content);
		case 'utf-8-bom': {
			const body = new TextEncoder().encode(content);
			const out = new Uint8Array(3 + body.length);
			out.set([0xEF, 0xBB, 0xBF], 0);
			out.set(body, 3);
			return out;
		}
		case 'utf-16le': {
			const out = new Uint8Array(2 + content.length * 2);
			out[0] = 0xFF; out[1] = 0xFE;
			for (let i = 0; i < content.length; i++) {
				const code = content.charCodeAt(i);
				out[2 + i * 2] = code & 0xFF;
				out[3 + i * 2] = code >>> 8;
			}
			return out;
		}
		case 'utf-16be': {
			const out = new Uint8Array(2 + content.length * 2);
			out[0] = 0xFE; out[1] = 0xFF;
			for (let i = 0; i < content.length; i++) {
				const code = content.charCodeAt(i);
				out[2 + i * 2] = code >>> 8;
				out[3 + i * 2] = code & 0xFF;
			}
			return out;
		}
		case 'windows-1252': {
			const out = new Uint8Array(content.length);
			for (let i = 0; i < content.length; i++) {
				const ch = content[i]!;
				const code = ch.charCodeAt(0);
				out[i] = code <= 0x7F || (code >= 0xA0 && code <= 0xFF)
					? code
					: (CP1252_HIGH[ch] ?? 0x3F);
			}
			return out;
		}
	}
}

// 🔍 SEARCH: "bytes to base64" - chunked btoa so large files never blow the call stack.
export function bytesToBase64(bytes: Uint8Array): string {
	let binary = '';
	const CHUNK = 0x8000;
	for (let i = 0; i < bytes.length; i += CHUNK) {
		binary += String.fromCharCode(...bytes.subarray(i, i + CHUNK));
	}
	return btoa(binary);
}
