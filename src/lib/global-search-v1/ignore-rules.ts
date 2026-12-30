// src/lib/global-search-v1/ignore-rules.ts
// Draft helpers of the Search ignore rules editor. The "Files and folders" tab and the
// "Edit patterns" tab work on ONE text: a check adds the item's exact rule line, an
// uncheck removes that line and nothing else, so hand-written patterns always survive.
// The texts belong to the app's rules store: the folder list holds the picker rules of
// the search folder, the global list applies everywhere. Matching itself is the
// backend's (search_ignore_explain).

import type { IgnoreExplain, IgnoreFileName } from './types';

/** What the picker shows for one item. */
export type PickerState = 'free' | 'direct' | 'inherited';

/** Escape one path segment the way a rules file reads it (gitignore-style). `!` and `#`
 *  need no escape: a picker rule starts with `/`, so they are never at the line start. */
export function escapeRuleSegment(segment: string): string {
  return segment.replace(/[*?[\]{}\\]/g, '\\$&').replace(/ +$/, (spaces) => [...spaces].map(() => '\\ ').join(''));
}

/** The picker rule of one item: a folder excludes its whole subtree (`/dist/`), a file
 *  is exact (`/logs/debug.log`). `relPath` is relative to the search folder, `/`-separated. */
export function pickerRule(relPath: string, isDir: boolean): string {
  const escaped = relPath.split('/').map(escapeRuleSegment).join('/');
  return `/${escaped}${isDir ? '/' : ''}`;
}

/** True when the draft contains the exact rule line (a direct picker selection). */
export function hasRule(draft: string, rule: string): boolean {
  return draft.split('\n').includes(rule);
}

/** Add the exact rule line on its own line at the end. Idempotent. */
export function addRule(draft: string, rule: string): string {
  if (hasRule(draft, rule)) return draft;
  const separator = draft === '' || draft.endsWith('\n') ? '' : '\n';
  return `${draft}${separator}${rule}\n`;
}

/** Remove the exact rule line; every other line — comments included — stays. */
export function removeRule(draft: string, rule: string): string {
  return draft.split('\n').filter((line) => line !== rule).join('\n');
}

/** Root-anchored path rules of a draft: what the picker writes. */
export function pickerRules(draft: string): string[] {
  return draft.split('\n').filter((line) => line.startsWith('/') && line !== '/');
}

/** Rules of a text: every line that is neither blank nor a comment. */
export function ruleCount(text: string): number {
  return text.split('\n').filter((line) => line.trim() !== '' && !line.startsWith('#')).length;
}

/** How the picker shows an item. `direct` = its own rule line is in the draft;
 *  `inherited` = a rule, or an excluded folder above it, already covers it — the picker
 *  shows that rule so the user can edit it in the patterns tab. */
export function pickerState(draft: string, relPath: string, isDir: boolean, explained: IgnoreExplain | null): PickerState {
  if (hasRule(draft, pickerRule(relPath, isDir))) return 'direct';
  return explained?.ignored ? 'inherited' : 'free';
}

/** Path relative to the search folder, `/`-separated — the form rules and the matcher use. */
export function relToRoot(path: string, root: string): string {
  const base = root.replace(/[\\/]+$/, '');
  const inside = base !== '' && path.toLowerCase().startsWith(base.toLowerCase());
  return (inside ? path.slice(base.length).replace(/^[\\/]/, '') : path).replace(/\\/g, '/');
}

/** Full path of the `.ignore` file inside the search folder. */
export function ignoreFilePath(root: string, file: IgnoreFileName): string {
  const separator = root.includes('\\') ? '\\' : '/';
  return `${root.replace(/[\\/]+$/, '')}${separator}${file}`;
}
