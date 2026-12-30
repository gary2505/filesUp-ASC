// src/lib/global-search-v1/text-offsets.test.ts
import { describe, expect, it } from 'vitest';
import { byteLenToUtf16, byteOffsetToUtf16Col } from './text-offsets';

describe('byteOffsetToUtf16Col', () => {
	it('ASCII offsets map 1:1', () => {
		expect(byteOffsetToUtf16Col('hello world', 6)).toBe(6);
		expect(byteOffsetToUtf16Col('hello world', 0)).toBe(0);
	});

	it('multi-byte chars before the match shift the column correctly', () => {
		// "héllo" = 6 UTF-8 bytes, 5 UTF-16 units; match starts at byte 11 ("wörld" case below).
		const line = 'héllo wörld';
		// Byte offset of "wörld": 6 (héllo) + 1 (space) = 7 bytes → UTF-16 col 6.
		expect(byteOffsetToUtf16Col(line, 7)).toBe(6);
		// End of line: 7 + 6 bytes = 13 bytes → UTF-16 col 11.
		expect(byteOffsetToUtf16Col(line, 13)).toBe(11);
	});

	it('surrogate pairs count as 2 UTF-16 units', () => {
		// "𝕏" is a surrogate pair: 4 UTF-8 bytes, 2 UTF-16 units.
		const line = '𝕏ab';
		expect(byteOffsetToUtf16Col(line, 4)).toBe(2);
		expect(byteOffsetToUtf16Col(line, 5)).toBe(3);
	});

	it('clamps out-of-range offsets', () => {
		expect(byteOffsetToUtf16Col('abc', 99)).toBe(3);
		expect(byteOffsetToUtf16Col('', 5)).toBe(0);
	});
});

describe('byteLenToUtf16', () => {
	it('ASCII match lengths map 1:1', () => {
		expect(byteLenToUtf16('find the needle', 9, 6)).toBe(6);
	});

	it('multi-byte match content converts correctly', () => {
		const line = 'say héllo!';
		// "héllo" starts at byte 4 and is 6 bytes long → 5 UTF-16 units.
		expect(byteLenToUtf16(line, 4, 6)).toBe(5);
	});
});
