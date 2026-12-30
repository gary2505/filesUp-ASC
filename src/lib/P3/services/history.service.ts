/**
 * ═══════════════════════════════════════════════════════════════════════════════
 * FILE: src/P2/services/history.service.ts
 * ═══════════════════════════════════════════════════════════════════════════════
 *
 * USED BY:
 *   - src/lib/P2/services/historyBuilders.ts
 *   - src/lib/P2/parts/deleteWorkflow.ts
 *   - src/lib/P2/FolderTreePanel.svelte
 *   - src/lib/P2/contextMenu/ContextMenu.svelte
 *   - src/lib/folderTree/parts/NameCell.svelte
 *   - src/lib/folderTree/cells/NameCellWithThumb.svelte
 *
 * PURPOSE:
 *   Centralized Undo/Redo history management service for file operations.
 *   Maintains two stacks (undo/redo) of reversible actions and exposes
 *   reactive Svelte stores for UI state (canUndo, canRedo, labels).
 *
 * TRIGGER:
 *   - pushHistory() called after successful file operations (copy, move, delete, rename)
 *   - undoLatest() triggered via Ctrl+Z, context menu, or snackbar Undo button
 *   - redoLatest() triggered via Ctrl+Y or context menu
 *
 * EVENT FLOW:
 *   1. File operation completes → pushHistory(entry) adds to undoStack, clears redoStack
 *   2. User triggers undo → undoLatest() pops from undoStack, calls entry.revert(), pushes to redoStack
 *   3. User triggers redo → redoLatest() pops from redoStack, calls entry.apply(), pushes to undoStack
 *   4. historyState store updates reactively → UI reflects canUndo/canRedo and labels
 *
 * FUNCTIONS:
 *   - pushHistory(entry)    : Add a new reversible action to the undo stack
 *   - clearHistory()        : Reset both stacks (e.g., on app restart)
 *   - undoLatest()          : Revert the most recent action
 *   - redoLatest()          : Re-apply the most recently undone action
 *
 * EXPORTS (Stores):
 *   - historyState          : Derived store with canUndo, canRedo, labels, summaries
 *   - historyBias           : Derived store detecting consecutive same-kind operations
 *
 * REPORT: Undo/Redo stack service for reversible file operations with reactive UI state.
 * ═══════════════════════════════════════════════════════════════════════════════
 */

import { writable, derived, get } from 'svelte/store';

export type HistoryKind = 'copy' | 'move' | 'delete' | 'rename' | 'new-item' | 'unknown';

export interface HistoryEntry {
	id: string;
	kind: HistoryKind;
	// Short "what happened" summary for tooltip (user-facing)
	summary: string; // e.g. `"cake (4).htm" moved to Trash` - used for undo
	redoSummary?: string; // Optional separate summary for redo tooltip
	// Optional: more data if you need (paths, counts, etc.)
	meta?: Record<string, unknown>;

	// Runs the operation (for redo)
	apply(): Promise<void>;
	// Reverts the operation (for undo)
	revert(): Promise<void>;
}

interface HistoryState<Entry extends HistoryEntry> {
	undoStack: Entry[];
	redoStack: Entry[];
}

interface HistoryOptions<Entry extends HistoryEntry> {
	limit?: number;
	keepFailed?: boolean | ((error: unknown) => boolean);
	initialHistory?: HistoryState<Entry>;
}

function buildLabel(prefix: 'Undo' | 'Redo', kind: HistoryKind): string {
	switch (kind) {
		case 'delete': return `${prefix} Delete`;
		case 'copy': return `${prefix} Copy`;
		case 'move': return `${prefix} Move`;
		case 'rename': return `${prefix} Rename`;
		case 'new-item': return `${prefix} New Item`;
		default: return prefix;
	}
}

export function createHistory<Entry extends HistoryEntry = HistoryEntry>(
	{ limit = Infinity, keepFailed = false, initialHistory }: HistoryOptions<Entry> = {}
) {
	const undoStack = initialHistory?.undoStack.slice(-limit) ?? [];
	const redoLimit = limit - undoStack.length;
	const redoStack = redoLimit > 0 ? initialHistory?.redoStack.slice(-redoLimit) ?? [] : [];
	const state = writable<HistoryState<Entry>>({ undoStack, redoStack });
	const historyState = derived(state, ({ undoStack, redoStack }) => {
		const lastUndo = undoStack[undoStack.length - 1];
		const lastRedo = redoStack[redoStack.length - 1];
		return {
			canUndo: !!lastUndo,
			canRedo: !!lastRedo,
			nextUndoLabel: lastUndo ? buildLabel('Undo', lastUndo.kind) : null,
			nextUndoSummary: lastUndo?.summary ?? null,
			nextRedoLabel: lastRedo ? buildLabel('Redo', lastRedo.kind) : null,
			nextRedoSummary: lastRedo?.redoSummary ?? lastRedo?.summary ?? null
		};
	});
	const historyBias = derived(state, ({ undoStack }) => {
		const last = undoStack[undoStack.length - 1];
		const prev = undoStack[undoStack.length - 2];
		return last && prev && last.kind === prev.kind ? last.kind : null;
	});

	async function step(from: keyof HistoryState<Entry>): Promise<Entry | undefined> {
		const to = from === 'undoStack' ? 'redoStack' : 'undoStack';
		const stack = get(state)[from];
		const entry = stack[stack.length - 1];
		if (!entry) return;
		state.update((current) => ({ ...current, [from]: stack.slice(0, -1) }));
		try {
			await (from === 'undoStack' ? entry.revert() : entry.apply());
		} catch (error) {
			const keep = typeof keepFailed === 'function' ? keepFailed(error) : keepFailed;
			if (keep) state.update((current) => ({ ...current, [from]: [...current[from], entry] }));
			throw error;
		}
		state.update((current) => ({ ...current, [to]: [...current[to], entry] }));
		return entry;
	}

	return {
		historyState,
		historyBias,
		pushHistory(entry: Entry) {
			state.update(({ undoStack }) => ({ undoStack: [...undoStack, entry].slice(-limit), redoStack: [] }));
		},
		getSnapshot: () => {
			const { undoStack, redoStack } = get(state);
			return { undoStack: undoStack.slice(), redoStack: redoStack.slice() };
		},
		clearHistory: () => state.set({ undoStack: [], redoStack: [] }),
		undoLatest: () => step('undoStack'),
		redoLatest: () => step('redoStack')
	};
}

const panelHistory = createHistory();
export const { historyState, historyBias, pushHistory, clearHistory } = panelHistory;

export async function undoLatest(): Promise<void> {
	await panelHistory.undoLatest().catch((error) => console.error('[History] Undo failed', error));
}

export async function redoLatest(): Promise<void> {
	await panelHistory.redoLatest().catch((error) => console.error('[History] Redo failed', error));
}

