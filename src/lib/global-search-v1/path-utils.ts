// src/lib/global-search-v1/path-utils.ts
// Small display helpers shared by the global-search-v1 components.

import { extOf } from '$lib/P3/Preview/filetypes';

export function basenameOf(path: string): string {
  const i = Math.max(path.lastIndexOf('\\'), path.lastIndexOf('/'));
  return i >= 0 ? path.slice(i + 1) : path;
}

export function dirOf(path: string): string {
  const i = Math.max(path.lastIndexOf('\\'), path.lastIndexOf('/'));
  return i > 0 ? path.slice(0, i) : path;
}

/** Path relative to `root` (slash-normalized) for disambiguating same-named files. */
export function relOf(path: string, root: string): string {
  const normalizedPath = path.replace(/\\/g, '/');
  const normalizedRoot = root.replace(/\\/g, '/').replace(/\/+$/, '');
  const prefix = `${normalizedRoot}/`;
  const windows = /^[a-z]:|^\/\//i.test(normalizedRoot);
  const comparePath = windows ? normalizedPath.toLowerCase() : normalizedPath;
  const comparePrefix = windows ? prefix.toLowerCase() : prefix;
  return root && comparePath.startsWith(comparePrefix)
    ? normalizedPath.slice(prefix.length) || normalizedPath
    : normalizedPath;
}

export function extLabel(path: string): string {
  const ext = extOf(path);
  return ext ? `.${ext}` : '';
}
