// src/lib/global-search-v1/replace-state.ts
// Pure decisions for the Replace (v2) flow, unit-tested in replace-state.test.ts.
// The dirty-marking rule mirrors P3/CodeMirror conventions: CodeMirror stores \n
// internally while disk content may carry \r\n, so equality is compared LF-normalized.

export type ReplaceGuard = {
	/** A file is selected in the results list. */
	hasSelection: boolean;
	/** A non-empty Find query exists (empty searches must not bulk-replace). */
	hasQuery: boolean;
	/** The selected file is previewable text (kindOf === 'text', load status 'ready'). */
	previewable: boolean;
	/** The FULL file was loaded — a truncated read must never be saved back. */
	fullLoaded: boolean;
};

/** LF-normalize for comparison (CodeMirror internal form). */
export function normalizeLf(s: string): string {
	return s.replace(/\r\n/g, '\n');
}

/**
 * Full-load boundary in BYTES (advice #1): the loaded content is complete only when
 * the file size at read time is within the read cap. Tested just below / at / above.
 */
export function isFullLoad(sizeBytes: number, capBytes: number): boolean {
	return Number.isFinite(sizeBytes) && sizeBytes <= capBytes;
}

/** True when the editor content differs from the disk original → mark dirty. */
export function shouldMarkDirty(latest: string, original: string): boolean {
	return normalizeLf(latest) !== normalizeLf(original);
}

/** True when a file is clean again (edits reverted) → clear the dirty mark. */
export function shouldClearDirty(latest: string, original: string): boolean {
	return !shouldMarkDirty(latest, original);
}

/** Replace-all may run only on a fully-loaded, previewable, selected file with a query. */
export function canReplace(g: ReplaceGuard): boolean {
	return g.hasSelection && g.hasQuery && g.previewable && g.fullLoaded;
}
