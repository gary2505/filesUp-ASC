// src/lib/global-search-v1/ignore-rules.test.ts
import { describe, expect, it } from 'vitest';
import {
	addRule,
	ignoreFilePath,
	pickerRule,
	pickerRules,
	pickerState,
	relToRoot,
	removeRule,
	ruleCount
} from './ignore-rules';

describe('picker rules', () => {
	it('writes a folder rule with a trailing slash and an exact file rule without one', () => {
		expect(pickerRule('dist', true)).toBe('/dist/');
		expect(pickerRule('logs/debug.log', false)).toBe('/logs/debug.log');
	});

	it('escapes the glob characters of a name', () => {
		// A mid-line space is literal (gitignore readers keep it); only glob metachars escape.
		expect(pickerRule('a*b/[x]/notes .md', false)).toBe('/a\\*b/\\[x\\]/notes .md');
		expect(pickerRule('my{dir}', true)).toBe('/my\\{dir\\}/');
		// Trailing spaces are stripped by gitignore readers unless escaped.
		expect(pickerRule('notes ', false)).toBe('/notes\\ ');
	});

	it('builds the file path inside the search folder', () => {
		expect(ignoreFilePath('D:\\filesUp', '.ignore')).toBe('D:\\filesUp\\.ignore');
		expect(ignoreFilePath('D:\\filesUp\\', '.ignore')).toBe('D:\\filesUp\\.ignore');
	});
});

describe('draft text (both tabs share it)', () => {
	const draft = '# build output\n/dist/\n*.log\n';

	it('adds one exact line and keeps the comments and the other patterns', () => {
		const next = addRule(draft, '/logs/debug.log');
		expect(next).toBe(`${draft}/logs/debug.log\n`);
		expect(addRule(next, '/logs/debug.log')).toBe(next);
	});

	it('closes an unterminated last line before appending', () => {
		expect(addRule('*.log', '/dist/')).toBe('*.log\n/dist/\n');
		expect(addRule('', '/dist/')).toBe('/dist/\n');
	});

	it('removes only the exact picker rule', () => {
		expect(removeRule(draft, '/dist/')).toBe('# build output\n*.log\n');
		// A hand-written variant of the same rule is another line and stays.
		expect(removeRule(draft, '/dist')).toBe(draft);
	});

	it('counts the picker rules and the rules of a text', () => {
		expect(pickerRules('# notes\n/dist/\n*.log\n/logs/debug.log\n')).toEqual(['/dist/', '/logs/debug.log']);
		expect(ruleCount('# notes\n\n/dist/\n*.log\n')).toBe(2);
	});
});

describe('picker state', () => {
	const draft = '/dist/\n';

	it('tells a direct selection, an inherited exclusion and a free item apart', () => {
		expect(
			pickerState(draft, 'dist', true, { ignored: true, rule: '/dist/', source: 'folder', via: null })
		).toBe('direct');
		expect(
			pickerState(draft, 'dist/a.txt', false, { ignored: true, rule: '/dist/', source: 'folder', via: 'dist' })
		).toBe('inherited');
		// Another rule that still excludes the item is shown, not a direct selection.
		expect(pickerState(draft, 'debug.log', false, { ignored: true, rule: '*.log', source: '.ignore', via: null })).toBe(
			'inherited'
		);
		expect(pickerState(draft, 'src', true, { ignored: false, rule: null, source: null, via: null })).toBe('free');
		expect(pickerState(draft, 'src', true, null)).toBe('free');
	});
});

describe('relToRoot', () => {
	it('gives slash-separated relative paths for Windows separators', () => {
		expect(relToRoot('D:\\filesUp\\logs\\debug.log', 'D:\\filesUp')).toBe('logs/debug.log');
		expect(relToRoot('D:\\filesUp\\dist', 'D:\\filesUp\\')).toBe('dist');
	});
});
