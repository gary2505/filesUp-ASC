// src/lib/global-search-v1/replace-state.test.ts
import { describe, expect, it } from 'vitest';
import { canReplace, isFullLoad, normalizeLf, shouldClearDirty, shouldMarkDirty } from './replace-state';

const MB = 1024 * 1024;
const CAP = 2 * MB;

describe('isFullLoad byte boundary (advice #1)', () => {
	it('just below the cap loads fully', () => {
		expect(isFullLoad(CAP - 1, CAP)).toBe(true);
	});
	it('exactly at the cap loads fully', () => {
		expect(isFullLoad(CAP, CAP)).toBe(true);
	});
	it('just above the cap is a truncated load', () => {
		expect(isFullLoad(CAP + 1, CAP)).toBe(false);
	});
	it('unknown size (failed get_file_info) is treated as truncated', () => {
		expect(isFullLoad(Number.POSITIVE_INFINITY, CAP)).toBe(false);
	});
});

describe('shouldMarkDirty / shouldClearDirty', () => {
	it('LF-normalized comparison: CRLF revert counts as clean', () => {
		const original = 'a\r\nb\r\nc';
		expect(shouldMarkDirty('a\nb\nc', original)).toBe(false);
		expect(shouldClearDirty('a\nb\nc', original)).toBe(true);
	});

	it('any real edit marks dirty', () => {
		expect(shouldMarkDirty('a\nX\nc', 'a\nb\nc')).toBe(true);
		expect(shouldClearDirty('a\nX\nc', 'a\nb\nc')).toBe(false);
	});

	it('identical content stays clean', () => {
		expect(shouldMarkDirty('same', 'same')).toBe(false);
	});

	it('undoing replacements back to the original clears the mark', () => {
		const original = 'one two three';
		const replaced = 'ONE two THREE';
		expect(shouldMarkDirty(replaced, original)).toBe(true);
		expect(shouldClearDirty(original, original)).toBe(true);
	});
});

describe('canReplace guard', () => {
	const base = { hasSelection: true, hasQuery: true, previewable: true, fullLoaded: true };
	it('requires selection + query + previewable + fully loaded', () => {
		expect(canReplace(base)).toBe(true);
		expect(canReplace({ ...base, hasSelection: false })).toBe(false);
		expect(canReplace({ ...base, hasQuery: false })).toBe(false);
		expect(canReplace({ ...base, previewable: false })).toBe(false);
		// Truncated loads must never be editable (P3 parity).
		expect(canReplace({ ...base, fullLoaded: false })).toBe(false);
	});
});

describe('normalizeLf', () => {
	it('converts CRLF to LF', () => {
		expect(normalizeLf('x\r\ny')).toBe('x\ny');
		expect(normalizeLf('x\ny')).toBe('x\ny');
	});
});
