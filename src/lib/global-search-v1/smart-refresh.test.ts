// src/lib/global-search-v1/smart-refresh.test.ts
// Pure decisions of the smart filter refresh: which filter-only changes narrow the kept
// base result on the client, and which must re-run the Tauri search.
import { describe, expect, it } from 'vitest';
import { defaultFilterSelection, type FilterSelection } from './search-filters';
import { narrowResults, planFilterRefresh, type BaseBranches, type FilterBase, type FilterRefreshPlan } from './smart-refresh';
import type { NameEntry, TextMatchView } from './types';

const sel = (over: Partial<FilterSelection> = {}): FilterSelection => ({ ...defaultFilterSelection(), ...over });

const base = (selOver: Partial<FilterSelection> = {}, branches: Partial<BaseBranches> = {}): FilterBase => ({
  sel: sel(selOver),
  branches: { text: false, names: true, quickRow: null, ...branches }
});

describe('planFilterRefresh: which filter-only changes stay client-side', () => {
  it('no filter change is a no-op while the base is kept', () => {
    expect(planFilterRefresh(base(), sel(), { text: false, names: true, quickRow: null })).toEqual({ kind: 'none' });
  });

  it('no kept base at all re-runs', () => {
    expect(planFilterRefresh(null, sel(), { text: false, names: true, quickRow: null })).toEqual({ kind: 'rerun' });
  });

  it('exclude globs added after the run narrow; removing them re-runs', () => {
    const plan = planFilterRefresh(base(), sel({ manualExclude: ['.*', '.*/', '*.log'] }), {
      text: false,
      names: true,
      quickRow: null
    });
    expect(plan).toEqual({ kind: 'client', include: [], excludeAdded: ['*.log'], subfoldersOff: false, recentHours: null });
    expect(planFilterRefresh(base(), sel({ manualExclude: ['.*'] }), { text: false, names: true, quickRow: null })).toEqual({
      kind: 'rerun'
    });
  });

  it('include globs narrow only from an empty Include row; widening re-runs', () => {
    expect(
      planFilterRefresh(base({ manualInclude: [] }), sel({ manualInclude: ['*.doc'] }), {
        text: false,
        names: true,
        quickRow: null
      })
    ).toEqual({ kind: 'client', include: ['*.doc'], excludeAdded: [], subfoldersOff: false, recentHours: null });
    expect(
      planFilterRefresh(base({ manualInclude: ['*.doc'] }), sel({ manualInclude: ['*.doc', '*.pdf'] }), {
        text: false,
        names: true,
        quickRow: null
      })
    ).toEqual({ kind: 'rerun' });
  });

  it('Subfolders off narrows, back on re-runs', () => {
    expect(planFilterRefresh(base(), sel({ subfolders: false }), { text: false, names: true, quickRow: null })).toEqual({
      kind: 'client',
      include: [],
      excludeAdded: [],
      subfoldersOff: true,
      recentHours: null
    });
    expect(planFilterRefresh(base({ subfolders: false }), sel({ subfolders: true }), { text: false, names: true, quickRow: null })).toEqual({
      kind: 'rerun'
    });
  });

  it('recently-modified narrows where mtime is known, never for the text walk', () => {
    expect(planFilterRefresh(base(), sel({ modifiedWithinHours: 24 }), { text: false, names: true, quickRow: null })).toEqual({
      kind: 'client',
      include: [],
      excludeAdded: [],
      subfoldersOff: false,
      recentHours: 24
    });
    expect(planFilterRefresh(base(), sel({ modifiedWithinHours: 24 }), { text: true, names: true, quickRow: null })).toEqual({
      kind: 'rerun'
    });
    expect(planFilterRefresh(base({ modifiedWithinHours: 24 }), sel({ modifiedWithinHours: 1 }), {
      text: false,
      names: true,
      quickRow: null
    })).toEqual({ kind: 'rerun' });
  });

  it('the size cap only shapes the text walk: no-op for names, re-run with text', () => {
    expect(planFilterRefresh(base({ maxFileSizeMb: null }), sel({ maxFileSizeMb: 10 }), { text: false, names: true, quickRow: null })).toEqual({
      kind: 'none'
    });
    expect(planFilterRefresh(base({ maxFileSizeMb: null }), sel({ maxFileSizeMb: 10 }), { text: true, names: false, quickRow: null })).toEqual({
      kind: 'rerun'
    });
  });

  it('ignore rules and hidden folders shape the walk: always re-run', () => {
    expect(planFilterRefresh(base(), sel({ useIgnoreFiles: false }), { text: false, names: true, quickRow: null })).toEqual({
      kind: 'rerun'
    });
    expect(planFilterRefresh(base(), sel({ skipHiddenFolders: false }), { text: false, names: true, quickRow: null })).toEqual({
      kind: 'rerun'
    });
  });

  it('Comments toggles matter only while the text branch searched', () => {
    expect(planFilterRefresh(base(), sel({ skipLineComments: true }), { text: true, names: false, quickRow: null })).toEqual({
      kind: 'rerun'
    });
    expect(planFilterRefresh(base(), sel({ skipLineComments: true }), { text: false, names: true, quickRow: null })).toEqual({
      kind: 'none'
    });
  });
});

const ROOT = 'D:\\Proj';
const NOW = Date.now();
const entry = (rel: string, kind: 'file' | 'folder' = 'file', mtime: number | null = NOW): NameEntry => ({
  path: `${ROOT}\\${rel.replace(/\//g, '\\')}`,
  name: rel.split('/').pop() as string,
  kind,
  size: 10,
  mtime
});
const match = (rel: string): TextMatchView => ({
  path: `${ROOT}\\${rel.replace(/\//g, '\\')}`,
  line: 1,
  col: 1,
  length: 3,
  lineText: 'abc'
});
const lists = () => ({
  nameEntries: [entry('a.txt'), entry('sub/b.txt'), entry('node_modules/c.js'), entry('old.txt', 'file', NOW - 48 * 3_600_000)],
  textMatches: [match('a.txt'), match('sub/b.txt')],
  statEntries: []
});
const client = (over: Partial<Extract<FilterRefreshPlan, { kind: 'client' }>>): Extract<FilterRefreshPlan, { kind: 'client' }> => ({
  kind: 'client',
  include: [],
  excludeAdded: [],
  subfoldersOff: false,
  recentHours: null,
  ...over
});

describe('narrowResults: the added filters applied to the kept base', () => {
  it('added exclude globs drop their entries, a pruned folder hides its subtree', () => {
    const out = narrowResults(lists(), ROOT, client({ excludeAdded: ['node_modules/'] }));
    expect(out.nameEntries.map((e) => e.name)).toEqual(['a.txt', 'b.txt', 'old.txt']);
    expect(out.textMatches.map((m) => m.path.split('\\').pop())).toEqual(['a.txt', 'b.txt']);
  });

  it('Subfolders off keeps only the root entries', () => {
    const out = narrowResults(lists(), ROOT, client({ subfoldersOff: true }));
    expect(out.nameEntries.map((e) => e.name)).toEqual(['a.txt', 'old.txt']);
    expect(out.textMatches).toHaveLength(1);
  });

  it('a recently-modified range added after the run drops older files', () => {
    const out = narrowResults(lists(), ROOT, client({ recentHours: 24 }));
    expect(out.nameEntries.map((e) => e.name)).toEqual(['a.txt', 'b.txt', 'c.js']);
  });

  it('include globs from an empty Include row act as a whitelist', () => {
    const out = narrowResults(lists(), ROOT, client({ include: ['*.txt'] }));
    expect(out.nameEntries.map((e) => e.name)).toEqual(['a.txt', 'b.txt', 'old.txt']);
    expect(out.textMatches).toHaveLength(2);
  });
});
