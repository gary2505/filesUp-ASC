// src/lib/global-search-v1/file-pattern.ts
// A query that is clearly a file-NAME glob ("*.ico", "?.txt", "report*") rather
// than a text search. Pure helpers: no component state.

/** True when the query carries a name-glob wildcard (`*` or `?` — the metachars the
 *  Rust name search glob-matches): the user is looking for an entry NAME, not text
 *  inside files. A bare dotted name ("notes.txt") is ambiguous and never counts, and
 *  neither does "[" alone (plain bracket text). */
export function looksLikeFilePattern(query: string): boolean {
  return /[*?]/.test(query.trim());
}

/** What the pattern means, ignoring its literals: every run of non-wildcard chars
 *  collapses to one placeholder, so "*.ico" and "*.docx" share a signature ("*.x")
 *  while a new wildcard ("*x*.doc" → "*x*.x") counts as a meaningful change. The
 *  auto-switch fires once per signature, so literal edits never re-trigger it.
 *  Null when the query is not a file pattern. */
export function filePatternSignature(query: string): string | null {
  const t = query.trim().toLowerCase();
  if (!looksLikeFilePattern(t)) return null;
  return t.replace(/[^*?.]+/g, 'x');
}
