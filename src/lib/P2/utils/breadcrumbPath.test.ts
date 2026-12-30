import { describe, it, expect } from 'vitest';
import {
	aliasCoversPath,
	splitSegments,
	splitSegmentsWithAlias,
	type PathAlias
} from './breadcrumbPath';

const downloads: PathAlias = { label: 'Downloads', root: 'C:\\Users\\va250\\Downloads' };
const documents: PathAlias = { label: 'Documents', root: 'C:\\Users\\va250\\Documents' };

describe('aliasCoversPath', () => {
	it('covers the alias root exactly', () => {
		expect(aliasCoversPath(downloads, 'C:\\Users\\va250\\Downloads')).toBe(true);
	});

	it('covers descendants', () => {
		expect(aliasCoversPath(downloads, 'C:\\Users\\va250\\Downloads\\Subfolder')).toBe(true);
	});

	it('is case-insensitive and slash-tolerant', () => {
		expect(aliasCoversPath(downloads, 'c:/users/va250/downloads')).toBe(true);
		expect(aliasCoversPath(downloads, 'C:\\Users\\va250\\Downloads\\')).toBe(true);
	});

	it('does not cover outside or sibling paths', () => {
		expect(aliasCoversPath(downloads, 'C:\\Users\\va250\\Documents')).toBe(false);
		expect(aliasCoversPath(downloads, 'C:\\Users\\va250\\Downloads Extra')).toBe(false);
		expect(aliasCoversPath(downloads, 'C:\\Users\\va250')).toBe(false);
	});

	it('rejects empty input', () => {
		expect(aliasCoversPath(downloads, '')).toBe(false);
		expect(aliasCoversPath(null, 'C:\\x')).toBe(false);
	});
});

describe('splitSegmentsWithAlias — pin opened from the pinned list', () => {
	it('Downloads pin shows the friendly label with the real path kept', () => {
		const segs = splitSegmentsWithAlias('C:\\Users\\va250\\Downloads', downloads);
		expect(segs).toEqual([{ name: 'Downloads', path: 'C:\\Users\\va250\\Downloads' }]);
	});

	it('Documents pin shows the pin label (no display-only parent in the tree)', () => {
		const segs = splitSegmentsWithAlias('C:\\Users\\va250\\Documents', documents);
		expect(segs).toEqual([{ name: 'Documents', path: 'C:\\Users\\va250\\Documents' }]);
	});

	it('copy address stays the resolved path (raw split untouched by alias)', () => {
		// Copy address uses the real path, never the alias label
		expect(splitSegments('C:\\Users\\va250\\Downloads').at(-1)?.path).toBe(
			'C:\\Users\\va250\\Downloads'
		);
	});
});

describe('splitSegmentsWithAlias — subfolder navigation keeps the pin context', () => {
	it('prefixes the alias and keeps real paths per segment', () => {
		const segs = splitSegmentsWithAlias('C:\\Users\\va250\\Downloads\\Subfolder', downloads);
		expect(segs).toEqual([
			{ name: 'Downloads', path: 'C:\\Users\\va250\\Downloads' },
			{ name: 'Subfolder', path: 'C:\\Users\\va250\\Downloads\\Subfolder' }
		]);
	});
});

describe('splitSegmentsWithAlias — same folder via another route has no stale pin label', () => {
	it('no alias → full real-path segments', () => {
		const segs = splitSegmentsWithAlias('C:\\Users\\va250\\Documents', null);
		expect(segs.map((s) => s.name)).toEqual(['C:', 'Users', 'va250', 'Documents']);
	});

	it('alias of a different pin does not leak onto an unrelated path', () => {
		const segs = splitSegmentsWithAlias('C:\\Users\\va250\\Documents', downloads);
		expect(segs.map((s) => s.name)).toEqual(['C:', 'Users', 'va250', 'Documents']);
	});
});
