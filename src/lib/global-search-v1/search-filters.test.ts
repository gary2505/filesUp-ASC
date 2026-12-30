// src/lib/global-search-v1/search-filters.test.ts
import { describe, expect, it } from 'vitest';
import {
	buildSearchFilters,
	DEFAULT_RECENT_HOURS,
	defaultFilterSelection,
	parseManualGlobs,
	parseRecentHours
} from './search-filters';

describe('parseManualGlobs', () => {
	it('splits on whitespace, commas and semicolons', () => {
		expect(parseManualGlobs('*.doc, *.pdf;node_modules  *.tmp')).toEqual([
			'*.doc',
			'*.pdf',
			'node_modules',
			'*.tmp'
		]);
	});

	it('returns empty for blank input', () => {
		expect(parseManualGlobs('   ')).toEqual([]);
	});
});

describe('buildSearchFilters (the rows\' input text IS the glob list)', () => {
	it('default selection: rules on, dot globs seeded, traversal flags permissive', () => {
		const sel = defaultFilterSelection();
		const f = buildSearchFilters(sel);
		// Hidden files and dot-named entries are no longer blanket-excluded by a flag;
		// the fresh Exclude input's dot globs keep them out instead (visible, clearable).
		expect(f.includeHidden).toBe(true);
		expect(f.includeDotFolders).toBe(true);
		expect(sel.manualExclude).toEqual(['.*', '.*/']);
		expect(f.excludeGlobs).toEqual(['.*', '.*/']);
		expect(f.useIgnoreFiles).toBe(true);
		expect(f.modifiedWithinHours).toBeNull();
		expect(DEFAULT_RECENT_HOURS).toBe(24);
	});

	it('forwards the rows\' globs verbatim', () => {
		const sel = defaultFilterSelection();
		sel.manualInclude = ['*.myext', '*.doc'];
		sel.manualExclude = ['*.tmp', 'node_modules/'];
		const f = buildSearchFilters(sel);
		expect(f.includeGlobs).toEqual(['*.myext', '*.doc']);
		expect(f.excludeGlobs).toEqual(['*.tmp', 'node_modules/']);
	});

	it('subfolders are searched by default and the toggle is forwarded', () => {
		const sel = defaultFilterSelection();
		expect(sel.subfolders).toBe(true);
		expect(buildSearchFilters(sel).includeSubfolders).toBe(true);
		sel.subfolders = false;
		expect(buildSearchFilters(sel).includeSubfolders).toBe(false);
	});

	it('forwards the recently-modified range and the ignore toggle as selected', () => {
		const sel = defaultFilterSelection();
		sel.modifiedWithinHours = 0.5;
		sel.useIgnoreFiles = false;
		const f = buildSearchFilters(sel);
		expect(f.modifiedWithinHours).toBe(0.5);
		expect(f.useIgnoreFiles).toBe(false);
		// Turning rules or filter off keeps the explicit include / exclude patterns.
		sel.modifiedWithinHours = null;
		sel.manualExclude = ['*.tmp'];
		const off = buildSearchFilters(sel);
		expect(off.modifiedWithinHours).toBeNull();
		expect(off.excludeGlobs).toContain('*.tmp');
	});

	it('forwards the maximum-file-size cap and the hidden-folder toggles', () => {
		const sel = defaultFilterSelection();
		expect(sel.maxFileSizeMb).toBe(1);
		expect(sel.skipHiddenFolders).toBe(true);
		expect(buildSearchFilters(sel).maxFileSizeMb).toBe(1);
		expect(buildSearchFilters(sel).skipHiddenFolders).toBe(true);
		sel.maxFileSizeMb = null;
		sel.skipHiddenFolders = false;
		const off = buildSearchFilters(sel);
		expect(off.maxFileSizeMb).toBeNull();
		expect(off.skipHiddenFolders).toBe(false);
	});
});

describe('parseRecentHours (custom range)', () => {
	it('accepts any number of hours above zero, decimals included', () => {
		expect(parseRecentHours('2')).toBe(2);
		expect(parseRecentHours(' 0.5 ')).toBe(0.5);
		expect(parseRecentHours('0,25')).toBe(0.25);
		expect(parseRecentHours('.5')).toBe(0.5);
	});

	it('rejects zero, negative, empty and non-numeric input', () => {
		expect(parseRecentHours('0')).toBeNull();
		expect(parseRecentHours('-1')).toBeNull();
		expect(parseRecentHours('')).toBeNull();
		expect(parseRecentHours('abc')).toBeNull();
		expect(parseRecentHours('Infinity')).toBeNull();
	});
});
