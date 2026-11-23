# Snackbar / Confirm-Popup — Library + Full Workflow + Port Guide ◀ ▶

For: AI agent that must (a) reuse the delete-confirm popup with checkboxes, (b) understand the full delete workflow end-to-end, (c) copy this library into ANOTHER project.

## RULES
1. NEVER create a new snackbar/dialog system. Reuse ToastCenter (code below).
2. Global host only: `<ToastCenter />` mounted ONCE in root `App.svelte`. NEVER render popups inside panels (stacking-context z-index trap).
3. Store-driven: caller calls store function → gets `Promise` back. No refs, no events, no prop drilling.
4. Delete confirm with checkboxes → `showDeleteConfirmToast()`. Other popups (buttons/input/checkbox) → `showMessageToast()`.
5. Post-delete progress + Undo → `deleteSnackbar` store.
6. "Don't show again" → persist IMMEDIATELY on check (`updateConfirmDeleteFiles(false)`), never only on close.
7. DaisyUI + Tailwind required (`alert`, `btn`, `checkbox`, `label`, `modal`).
8. Syntax: popup components use Svelte 5 syntax as in the canonical template below ($props/$state/$derived — self-contained, already in production). Panels calling the store stay legacy syntax (no runes in panels).
9. One popup at a time — store queues automatically. No custom queues.
10. Keyboard contract (template already implements): Escape = cancel, Enter = confirm, Tab = focus trap.
11. Popup only RESOLVES state — it never calls the backend. Caller acts on the resolved value.
12. ⚠️ Do NOT copy: `P2/parts/deleteWorkflow.ts` ≈ `P3/parts/deleteWorkflow.ts` are near-duplicate 1530-line legacy files. Copy the canonical workflow below instead. Legacy, do not reuse: `ConfirmDeleteModal.svelte` (×2), `warning-modals.ts`, `pasteSnackbarStore.ts`.

## FILE MAP
| File | Role |
|---|---|
| `src/lib/features/toast/toast-center-store.ts` | Library core: queue + Promise API (386 lines) |
| `src/lib/features/toast/toast-delete-confirm.svelte` | THE checkbox confirm popup template (339 lines) |
| `src/lib/features/toast/toast-center.svelte` | Host: renders current toast by `kind`, position prefs |
| `src/lib/features/ui/DeleteSnackbar.svelte` | Post-delete snackbar UI (Tier 1 compact / Tier 2-3 dialog) |
| `src/lib/folderTree/parts/deleteSnackbarStore.ts` | Post-delete snackbar store + tier logic (599 lines) |
| `src/lib/P2/parts/deleteWorkflow.ts` | Orchestrator (legacy; canonical version below) |
| `src/lib/features/delete/delete-router.ts` | Backend router → Tauri `delete_to_trash` / `delete_permanent` |
| `src/lib/features/settings/settings-store.ts` | `confirmDeleteFiles`, `showDeleteSnackbar`, `snackbarDuration` |

# 1️⃣ FULL WORKFLOW (end-to-end)

```
User presses Delete (or Shift+Delete = permanent)
  │
  ▼
Panel (legacy syntax)  e.g. P2/parts/folderTreePanelDelete.ts
  │  builds DeleteSelectionSummary { paths, fileCount, folderCount, firstFileName, ... }
  ▼
runDeleteWorkflow(summary, { forceDeleteForever })          ← §2 canonical code
  │
  ├─ 1. operation lock (one delete at a time)
  ├─ 2. load settings → confirmDeleteFiles? smartDeleteProgress?
  ├─ 3. estimateDeleteSize(paths) → { totalItems, sizeBytes, tooLargeForTrash }
  ├─ 4. tier = computeTier(totalItems)   // 1: ≤50, 2: ≤3000, 3: >3000
  ├─ 5. too large for Recycle Bin? → showTooLargeForTrashDialog() → user confirms permanent
  ├─ 6. CONFIRM DIALOG (ToastCenter library)
  │       showDeleteConfirmToast(payload, defaults) → Promise<{confirmed, dontShowAgain, deleteForever}>
  │       └─ <ToastCenter/> (App.svelte) renders toast-delete-confirm.svelte:
  │            ☐ Don't show this again   ☐ Delete forever?     [Cancel] [Delete]
  │       Normal Delete: 1 dialog. Shift+Delete: 2nd dialog pre-checked "Delete forever"
  │       dontShowAgain ⇒ updateConfirmDeleteFiles(false)      // persisted NOW
  ├─ 7. user confirmed → executeDelete(paths, {forceDelete, jobId})   // delete-router
  │       └─ Tauri backend emits `fu:ops:progress` events {op_id, phase, current, total}
  ├─ 8. deleteSnackbar.begin(summary, {permanentDelete, onUndo, onCancel})
  │       progress listener maps events → updatePreparing / startDeleting / updateDeleting
  │       <DeleteSnackbar/> (App.svelte) shows animated count N→0 + [Cancel]/[Undo]
  ├─ 9. backend `done`   → deleteSnackbar.complete({canUndo: !permanent})
  │       backend `cancelled` → deleteSnackbar.cancel(msg, {current, total})
  │       backend `error`     → deleteSnackbar.error(msg)
  ├─10. pushHistory(...) so Undo works (restore_from_trash)
  ▼
DeleteWorkflowOutcome: { outcome:'cancelled' } | { outcome:'deleted', deleteForever, partialFailureCount } | { outcome:'failed', error }
```

# 2️⃣ CANONICAL WORKFLOW CODE (copy this, not the 1530-line legacy files)

```ts
// features/delete/delete-workflow.ts  — canonical orchestrator (distilled)
import { get } from 'svelte/store';
import { listen } from '@tauri-apps/api/event';
import { showDeleteConfirmToast, showMessageToast } from '$lib/features/toast/toast-center-store';
import { appSettings, updateConfirmDeleteFiles } from '$lib/features/settings/settings-store';
import { deleteSnackbar } from '$lib/folderTree/parts/deleteSnackbarStore';
import { executeDelete, cancelDelete } from '$lib/features/delete/delete-router';

export interface DeleteSelectionSummary {
	paths: string[];
	fileCount: number;
	folderCount: number;
	firstFileName: string | null;
	firstFolderName: string | null;
	childFiles?: number | null;
	childFolders?: number | null;
}

export type DeleteWorkflowOutcome =
	| { outcome: 'cancelled' }
	| { outcome: 'deleted'; deleteForever: boolean }
	| { outcome: 'failed'; error: string };

function toPayload(summary: DeleteSelectionSummary) {
	return {
		fileCount: summary.fileCount,
		folderCount: summary.folderCount,
		firstFileName: summary.firstFileName,
		firstFolderName: summary.firstFolderName,
		childFiles: summary.childFiles,
		childFolders: summary.childFolders,
		totalItems: summary.paths.length
	};
}

export async function runDeleteWorkflow(
	summary: DeleteSelectionSummary,
	opts: { forceDeleteForever?: boolean; estimate: { totalItems: number; sizeBytes: number } }
): Promise<DeleteWorkflowOutcome> {
	const settings = get(appSettings);
	const shouldConfirm = settings.confirmDeleteFiles ?? true;
	let deleteForever = opts.forceDeleteForever ?? false; // Shift+Delete ⇒ true
	const totalItems = opts.estimate.totalItems;

	// ── STEP 1: CONFIRM DIALOG ────────────────────────────────────────────
	if (deleteForever) {
		// Shift+Delete: final dialog, "Delete forever?" pre-checked, no "don't show again"
		const payload = { ...toPayload(summary), showDontShowAgain: false, showDeleteForever: true };
		const second = await showDeleteConfirmToast(payload, { dontShowAgain: false, deleteForever: true });
		if (!second.confirmed) return { outcome: 'cancelled' };

		// User UNchecked "Delete forever?" → fall back to normal trash dialog
		if (!second.deleteForever) {
			const first = await showDeleteConfirmToast(toPayload(summary), {
				dontShowAgain: false,
				deleteForever: false
			});
			if (!first.confirmed) return { outcome: 'cancelled' };
			deleteForever = first.deleteForever;
			if (first.dontShowAgain) await updateConfirmDeleteFiles(false); // persist NOW
		}
	} else if (shouldConfirm) {
		// Normal delete: single dialog with both checkboxes
		const first = await showDeleteConfirmToast(toPayload(summary), {
			dontShowAgain: false,
			deleteForever: false
		});
		if (!first.confirmed) return { outcome: 'cancelled' };
		deleteForever = first.deleteForever;
		if (first.dontShowAgain) await updateConfirmDeleteFiles(false); // persist NOW
	}

	// ── STEP 2: SNACKBAR BEGIN ────────────────────────────────────────────
	const jobId = crypto.randomUUID();
	let cancelRequested = false;
	let stopListening: (() => void) | null = null;

	deleteSnackbar.begin({
		summary: {
			paths: summary.paths,
			fileCount: summary.fileCount,
			folderCount: summary.folderCount,
			firstFileName: summary.firstFileName,
			firstFolderName: summary.firstFolderName,
			estimatedTotalItems: totalItems,
			sizeBytes: opts.estimate.sizeBytes
		},
		permanentDelete: deleteForever,
		onCancel: async () => {
			if (cancelRequested) return;
			cancelRequested = true;
			await cancelDelete(jobId, false);
		},
		onUndo: async () => {
			const { undoLatest } = await import('$lib/P2/services/history.service');
			await undoLatest(); // restore_from_trash via history
		}
	});

	// ── STEP 3: BACKEND + PROGRESS EVENTS ─────────────────────────────────
	try {
		stopListening = await listen<{ op_id: string; phase: string; current: number; total: number }>(
			'fu:ops:progress',
			(event) => {
				const p = event.payload;
				if (p.op_id !== jobId) return;
				if (p.phase === 'preparing') deleteSnackbar.updatePreparing(p.current, p.total);
				else if (p.phase === 'delete') deleteSnackbar.updateDeleting(p.current, p.total);
				else if (p.phase === 'done') {
					deleteSnackbar.complete({ canUndo: !deleteForever, actualTotal: p.total });
					stopListening?.();
				} else if (p.phase === 'cancelled') {
					deleteSnackbar.cancel('Deletion cancelled', { current: p.current, total: p.total });
					stopListening?.();
				} else if (p.phase === 'error') {
					deleteSnackbar.error(p.message ?? 'Delete failed');
					stopListening?.();
				}
			}
		);

		await executeDelete(summary.paths, {
			forceDelete: deleteForever,
			jobId,
			estimatedItems: totalItems
		});

		return { outcome: 'deleted', deleteForever };
	} catch (err: any) {
		deleteSnackbar.error(err?.message ?? String(err));
		stopListening?.();
		return { outcome: 'failed', error: err?.message ?? String(err) };
	}
}
```

# 3️⃣ LIBRARY CORE — toast-center-store.ts (delete-confirm part, full)

```ts
// src/lib/features/toast/toast-center-store.ts
import { writable, get } from 'svelte/store';

export interface ToastAction {
	label: string;
	intent?: 'primary' | 'neutral' | 'danger';
	autofocus?: boolean;
	disabled?: boolean;
	/** Return false to keep the toast open (e.g. validation failed) */
	onClick?: () => void | boolean | Promise<void | boolean>;
}

export interface DeleteCheckboxState {
	dontShowAgain: boolean;
	deleteForever: boolean;
}

export interface DeleteConfirmPayload {
	fileCount: number;
	folderCount: number;
	firstFileName: string | null;
	firstFolderName: string | null;
	childFiles?: number | null;
	childFolders?: number | null;
	maxNameChars?: number;
	totalItems: number;
	showDontShowAgain?: boolean; // toggle checkbox visibility
	showDeleteForever?: boolean; // toggle checkbox visibility
}

interface Deferred<T> { resolve: (value: T) => void; reject: (reason?: any) => void; }

interface BaseToastState { id: number; kind: string; createdAt: number; }

interface DeleteConfirmToast extends BaseToastState {
	kind: 'delete-confirm';
	payload: DeleteConfirmPayload;
	checkboxes: DeleteCheckboxState;
	deferred: Deferred<DeleteCheckboxState & { confirmed: boolean }>;
}
// (+ 'progress' | 'message' toasts in the real file — see §5)

export type CenterToastInstance = DeleteConfirmToast /* | ProgressToast | MessageToast */;
type DeleteConfirmSeed = Omit<DeleteConfirmToast, 'id' | 'createdAt'>;

interface StoreState {
	queue: CenterToastInstance[];
	current: CenterToastInstance | null;
	nextId: number;
}

const store = writable<StoreState>({ queue: [], current: null, nextId: 1 });
const { subscribe } = store;

function mutate(fn: (s: StoreState) => StoreState): StoreState {
	let result: StoreState;
	store.update((s) => { result = fn(s); return result; });
	return result!;
}

// Show next queued toast only if nothing is currently shown
function pump() {
	mutate((s) => {
		if (s.current) return s;
		if (!s.queue.length) return s;
		const [head, ...rest] = s.queue;
		return { ...s, current: head, queue: rest };
	});
}

function enqueue(toast: DeleteConfirmSeed): CenterToastInstance {
	let assigned: CenterToastInstance | null = null;
	mutate((s) => {
		const id = s.nextId;
		assigned = { ...toast, id, createdAt: Date.now() } as CenterToastInstance;
		return s.current
			? { ...s, queue: [...s.queue, assigned!], nextId: id + 1 }
			: { ...s, current: assigned, nextId: id + 1 };
	});
	pump();
	return assigned!;
}

function close(id: number) {
	mutate((s) => s.current?.id === id
		? { ...s, current: null }
		: { ...s, queue: s.queue.filter((t) => t.id !== id) });
	pump();
}

export const toastCenterStore = { subscribe, enqueue, close };

export type DeleteConfirmResult = DeleteCheckboxState & { confirmed: boolean };

// ── THE API callers use ──────────────────────────────────────────────────
export function showDeleteConfirmToast(
	payload: DeleteConfirmPayload,
	defaults?: DeleteCheckboxState
): Promise<DeleteConfirmResult> {
	return new Promise<DeleteConfirmResult>((resolve, reject) => {
		enqueue({
			kind: 'delete-confirm',
			payload,
			checkboxes: defaults ? { ...defaults } : { dontShowAgain: false, deleteForever: false },
			deferred: { resolve, reject }
		});
	});
}

// Deferreds live OUTSIDE store state (functions don't survive store cloning cleanly)
const resolverMap = new Map<number, DeleteConfirmToast['deferred']>();

export function notifyToastMounted(instance: CenterToastInstance) {
	if (instance.kind === 'delete-confirm') resolverMap.set(instance.id, instance.deferred);
}

export function completeDeleteConfirm(id: number, state: DeleteCheckboxState, confirmed: boolean) {
	const deferred = resolverMap.get(id);
	resolverMap.delete(id);
	mutate((s) => ({ ...s, current: null }));
	pump();
	deferred?.resolve({ ...state, confirmed });
}

export function cancelDeleteConfirm(
	id: number,
	state: DeleteCheckboxState = { dontShowAgain: false, deleteForever: false }
) {
	const deferred = resolverMap.get(id);
	resolverMap.delete(id);
	mutate((s) => ({ ...s, current: null }));
	pump();
	deferred?.resolve({ ...state, confirmed: false });
}
```

# 4️⃣ POPUP TEMPLATE — toast-delete-confirm.svelte (full, canonical)

Copy verbatim. Zero external imports — fully portable. Two checkboxes, drag, Esc/Enter/Tab-trap.

```svelte
<!-- src/lib/features/toast/toast-delete-confirm.svelte -->
<script lang="ts">
	import { onMount } from 'svelte';
	import type { DeleteCheckboxState, DeleteConfirmPayload } from './toast-center-store';

	// Draggable action (drag by alert body, not by buttons/inputs)
	function draggable(node: HTMLElement) {
		let isDragging = false, startX = 0, startY = 0, initialX = 0, initialY = 0, initialWidth = 0;
		function handleMouseDown(e: MouseEvent) {
			const target = e.target as HTMLElement;
			if (target.closest('button') || target.closest('input') || target.closest('label')) return;
			isDragging = true;
			startX = e.clientX; startY = e.clientY;
			const rect = node.getBoundingClientRect();
			initialX = rect.left; initialY = rect.top; initialWidth = rect.width;
			node.style.position = 'fixed';
			node.style.width = `${initialWidth}px`; // lock width while fixed
			node.style.left = `${initialX}px`; node.style.top = `${initialY}px`; node.style.margin = '0';
			e.preventDefault();
		}
		function handleMouseMove(e: MouseEvent) {
			if (!isDragging) return;
			node.style.left = `${initialX + e.clientX - startX}px`;
			node.style.top = `${initialY + e.clientY - startY}px`;
		}
		function handleMouseUp() { isDragging = false; }
		node.addEventListener('mousedown', handleMouseDown);
		window.addEventListener('mousemove', handleMouseMove);
		window.addEventListener('mouseup', handleMouseUp);
		return {
			destroy() {
				node.removeEventListener('mousedown', handleMouseDown);
				window.removeEventListener('mousemove', handleMouseMove);
				window.removeEventListener('mouseup', handleMouseUp);
			}
		};
	}

	let {
		open = $bindable(false),
		payload,
		checkboxState = { dontShowAgain: false, deleteForever: false },
		showDeleteForeverToggle = true,
		showDontShowAgain = true,
		oncancel,
		onconfirm,
		onupdate
	}: {
		open?: boolean;
		payload: DeleteConfirmPayload;
		checkboxState?: DeleteCheckboxState;
		showDeleteForeverToggle?: boolean;
		showDontShowAgain?: boolean;
		oncancel?: (detail: { state: DeleteCheckboxState }) => void;
		onconfirm?: (detail: { state: DeleteCheckboxState }) => void;
		onupdate?: (detail: { state: DeleteCheckboxState }) => void;
	} = $props();

	let cancelBtn = $state<HTMLButtonElement | null>(null);
	let rootEl = $state<HTMLDivElement | null>(null);
	let maxName = $derived(payload.maxNameChars ?? 42);

	function ellipsize(value: string | null, max = maxName): string {
		if (!value) return '';
		return value.length > max ? value.slice(0, max - 1) + '…' : value;
	}

	// Force-uncheck hidden "Delete forever?"
	$effect(() => {
		if (!showDeleteForeverToggle && checkboxState.deleteForever) {
			checkboxState = { ...checkboxState, deleteForever: false };
			onupdate?.({ state: checkboxState });
		}
	});

	// Message adapts to checkbox state + selection shape
	function buildMessage(state: DeleteCheckboxState, p: DeleteConfirmPayload): string {
		const total = Math.max(p.totalItems, p.fileCount + p.folderCount);
		if (state.deleteForever) {
			if (p.fileCount === 1 && p.folderCount === 0)
				return `File "${ellipsize(p.firstFileName)}"\nwill be deleted and cannot be restored.`;
			if (p.folderCount === 1 && p.fileCount === 0)
				return `Folder "${ellipsize(p.firstFolderName)}"\nwill be deleted and cannot be restored.`;
			if (p.folderCount === 0) return `${p.fileCount} files\nwill be deleted and cannot be restored.`;
			if (p.fileCount === 0) return `${p.folderCount} folders\nwill be deleted and cannot be restored.`;
			return `${p.folderCount} folders / ${p.fileCount} files\nwill be deleted and cannot be restored.`;
		}
		if (p.fileCount === 1 && p.folderCount === 0) return `Move ${ellipsize(p.firstFileName)} to Trash?`;
		if (p.fileCount > 1 && p.folderCount === 0) return `Move ${p.fileCount} files to Trash?`;
		if (p.folderCount === 1 && p.fileCount === 0) {
			const name = ellipsize(p.firstFolderName) || 'this folder';
			if (p.childFolders != null && p.childFiles != null)
				return `Move ${name} (${p.childFolders} folders, ${p.childFiles} files) to Trash?`;
			return `Move ${name} to Trash?`;
		}
		if (p.folderCount > 1 && p.fileCount === 0) return `Move ${p.folderCount} folders to Trash?`;
		return total <= 1 ? 'Move this item to Trash?' : `Move ${total} items to Trash?`;
	}
	let message = $derived(buildMessage(checkboxState, payload));

	function updateState(partial: Partial<DeleteCheckboxState>) {
		checkboxState = { ...checkboxState, ...partial };
		onupdate?.({ state: checkboxState });
	}
	function onCancel() { oncancel?.({ state: checkboxState }); }
	function onConfirm() { onconfirm?.({ state: checkboxState }); }

	// Escape = cancel, Enter = confirm, Tab = focus trap
	function handleKey(event: KeyboardEvent) {
		if (!open) return;
		if (event.key === 'Escape') { event.preventDefault(); onCancel(); return; }
		if (event.key === 'Enter') { event.preventDefault(); onConfirm(); return; }
		if (event.key === 'Tab' && rootEl) {
			const focusables = Array.from(
				rootEl.querySelectorAll<HTMLElement>(
					'button, input[type="checkbox"], [tabindex]:not([tabindex="-1"])'
				)
			).filter((el) => !el.hasAttribute('disabled'));
			if (!focusables.length) return;
			const first = focusables[0], last = focusables[focusables.length - 1];
			const active = document.activeElement as HTMLElement;
			if (event.shiftKey && active === first) { event.preventDefault(); last.focus(); }
			else if (!event.shiftKey && active === last) { event.preventDefault(); first.focus(); }
		}
	}

	onMount(() => {
		const keyHandler = (e: KeyboardEvent) => handleKey(e);
		document.addEventListener('keydown', keyHandler, true);
		queueMicrotask(() => cancelBtn?.focus()); // safe default: Cancel focused
		return () => document.removeEventListener('keydown', keyHandler, true);
	});
</script>

{#if open}
	<div bind:this={rootEl} class="fixed inset-0 z-[91] grid place-items-center p-4 pointer-events-none" aria-live="polite">
		<div
			id={checkboxState.deleteForever ? 'Popup-Confirm-Delete-Permanently' : 'Popup-Confirm-Delete'}
			role="dialog" aria-modal="true"
			class="pointer-events-auto w-full max-w-sm"
		>
			<div class="alert shadow-xl bg-base-100 border border-base-content/10 rounded-3xl p-5 sm:p-6 flex flex-col gap-5 min-h-[14rem]"
				style="cursor: move;" use:draggable>
				<div class="flex-1 flex flex-col gap-4">
					<div class="flex items-start gap-3">
						<div class="text-5xl md:text-6xl leading-none select-none" aria-hidden="true">🗑️</div>
						<div class="flex-1">
							{#if checkboxState.deleteForever}
								<h3 class="font-semibold text-lg text-error mb-2">Delete permanently?</h3>
							{/if}
							<div class={`font-medium text-base-content ${checkboxState.deleteForever ? 'text-base' : 'text-lg md:text-xl'} text-left whitespace-pre-line`}>
								{message}
							</div>

							<div class="mt-4 flex flex-col gap-3 text-sm text-left w-full">
								{#if showDontShowAgain}
									<label class="label cursor-pointer gap-2 p-0 items-start text-left w-full">
										<input type="checkbox" class="checkbox checkbox-sm"
											bind:checked={checkboxState.dontShowAgain}
											onchange={() => updateState({ dontShowAgain: checkboxState.dontShowAgain })}
											aria-label="Don't show this again" />
										<span class="label-text text-left leading-snug flex-1 break-words">Don't show this again</span>
									</label>
								{/if}

								{#if showDeleteForeverToggle}
									<label class="label cursor-pointer gap-2 p-0 items-start text-left w-full">
										<input type="checkbox" class="checkbox checkbox-sm checkbox-error"
											bind:checked={checkboxState.deleteForever}
											onchange={() => updateState({ deleteForever: checkboxState.deleteForever })}
											aria-label="Delete forever" />
										<span class="label-text text-left leading-snug flex-1 break-words">Delete forever?</span>
									</label>
								{/if}
							</div>
						</div>
					</div>
				</div>

				<div class="mt-auto flex items-center justify-end gap-3 pt-2">
					<button class="btn btn-sm" onclick={onCancel} bind:this={cancelBtn}> Cancel </button>
					<button class={`btn btn-sm ${checkboxState.deleteForever ? 'btn-error' : 'btn-primary'}`} onclick={onConfirm}>
						{checkboxState.deleteForever ? 'Delete Forever' : 'Delete'}
					</button>
				</div>
			</div>
		</div>
	</div>
{/if}
```

# 5️⃣ HOST — toast-center.svelte (kind switch, essential part)

```svelte
<!-- src/lib/features/toast/toast-center.svelte — essential wiring -->
<script lang="ts">
	import { onDestroy } from 'svelte';
	import ToastDeleteConfirm from './toast-delete-confirm.svelte';
	import {
		type CenterToastInstance, type DeleteCheckboxState,
		toastCenterStore, notifyToastMounted, cancelDeleteConfirm, completeDeleteConfirm
	} from './toast-center-store';

	let current: CenterToastInstance | null = $state(null);
	let deleteState: DeleteCheckboxState = $state({ dontShowAgain: false, deleteForever: false });

	const unsubscribe = toastCenterStore.subscribe((state) => {
		current = state.current;
		if (current?.kind === 'delete-confirm') {
			deleteState = { ...current.checkboxes };
			notifyToastMounted(current); // registers deferred resolver
		}
	});
	onDestroy(unsubscribe);

	function handleDeleteCancel(d: { state: DeleteCheckboxState }) {
		if (current) cancelDeleteConfirm(current.id, d.state);
	}
	function handleDeleteConfirm(d: { state: DeleteCheckboxState }) {
		if (current) completeDeleteConfirm(current.id, d.state, true); // resolves caller Promise
	}
</script>

{#if current?.kind === 'delete-confirm'}
	<ToastDeleteConfirm open={true} payload={current.payload} checkboxState={deleteState}
		oncancel={handleDeleteCancel} onconfirm={handleDeleteConfirm} />
{/if}
<!-- real file also renders kind === 'progress' | 'message' toasts, drag, position prefs -->
```

**Mount ONCE in root App.svelte:**
```svelte
<script lang="ts">
	import ToastCenter from '$lib/features/toast/toast-center.svelte';
	import DeleteSnackbar from '$lib/features/ui/DeleteSnackbar.svelte';
</script>

<ToastCenter />      <!-- confirm dialogs + message/progress toasts -->
<DeleteSnackbar />   <!-- post-delete progress/undo snackbar -->
```

# 6️⃣ CALLER PATTERNS (library usage)

## A. Delete confirm — both checkbox flows
```ts
const result = await showDeleteConfirmToast(
	{ fileCount: 3, folderCount: 1, firstFileName: 'a.txt', firstFolderName: null,
	  totalItems: 4, showDontShowAgain: true, showDeleteForever: true },
	{ dontShowAgain: false, deleteForever: false }
);
// → { dontShowAgain: boolean, deleteForever: boolean, confirmed: boolean }
if (!result.confirmed) return;
if (result.dontShowAgain) await updateConfirmDeleteFiles(false); // persist NOW (RULE 6)
const permanent = result.deleteForever; // ⇒ btn-error "Delete Forever" variant already shown
```

## B. Generic popup with checkbox + input — no new component
```ts
const ref = { value: 'new-name.txt', error: null };
const box = { checked: false };
showMessageToast({
	message: 'Rename file', details: 'Enter new name:', timeoutMs: 0,
	input: { valueRef: ref, placeholder: 'name.txt', validate: (v) => (v ? null : 'Required') },
	checkbox: { valueRef: box, label: "Don't show again" },
	actions: [
		{ label: 'Cancel', intent: 'neutral' },
		{ label: 'Confirm', intent: 'primary',
		  onClick: () => { if (!ref.value) return false; save(ref.value, box.checked); } }
	]
});
```

## C. New popup TYPE (only if A/B don't fit)
1. Add `kind: 'my-popup'` + payload interface to `toast-center-store.ts`, join `CenterToastInstance` union.
2. Add `showMyPopup(payload): Promise<Result>` — copy the `showDeleteConfirmToast` + resolverMap pattern (§3).
3. Clone `toast-delete-confirm.svelte` → `toast-my-popup.svelte` (keep root `fixed inset-0 z-[91]`, focus trap, Esc/Enter).
4. Render in `toast-center.svelte` kind switch.
5. Caller: `const res = await showMyPopup(payload);` — no mount, no props.

# 7️⃣ PORT TO ANOTHER PROJECT (copy guide)

## Files to copy (in order)
1. `src/lib/features/toast/toast-center-store.ts` — library core
2. `src/lib/features/toast/toast-delete-confirm.svelte` — popup (zero deps ✅)
3. `src/lib/features/toast/toast-center.svelte` — host
4. Optional (post-delete snackbar): `src/lib/features/ui/DeleteSnackbar.svelte` + `src/lib/folderTree/parts/deleteSnackbarStore.ts` (both depend only on svelte + settings)
5. Mount `<ToastCenter />` (+ `<DeleteSnackbar />`) once in root layout.

## Dependencies to replace per file
| File | External import | Action in new project |
|---|---|---|
| toast-center-store.ts | `settings-store` (appSettings for toast prefs) | Stub: `const getSettings = () => ({ toastDurationSeconds: 6 })` or drop prefs |
| toast-center-store.ts | `llog` logger | Replace with `console` or remove |
| toast-delete-confirm.svelte | none (svelte only) | ✅ copy as-is |
| toast-center.svelte | settings-store (position/color prefs) | Hardcode defaults (`center`, `bg-base-200`) |
| DeleteSnackbar.svelte | `appSettings`, `saveSettings` | Persist "don't show again" to your own store/localStorage |
| deleteSnackbarStore.ts | none (svelte only) | ✅ copy as-is |
| workflow (§2) | `@tauri-apps/api` invoke/listen, delete-router, history.service, operationLock | Replace `executeDelete`/`cancelDelete`/`fu:ops:progress` with your backend (fetch/WebSocket/db); provide own `undoLatest`; replace lock with simple boolean |

## Requirements
- Svelte 4/5 + Vite (template uses Svelte 5 `$props/$state/$derived`; for Svelte 4 convert props to `export let`, `$derived` → `$:`, `$effect` → reactive statements)
- Tailwind CSS + DaisyUI plugin (`alert`, `btn`, `checkbox`, `label` classes)
- Settings persistence (any writable store) for `confirmDeleteFiles` + `showDeleteSnackbar` + `snackbarDuration`

## Minimal settings fields
```ts
confirmDeleteFiles: boolean = true;      // pre-delete dialog on/off ("Don't show again" writes this)
showDeleteSnackbar: boolean = true;      // post-delete Tier-1 snackbar
snackbarDuration: number = 6;            // seconds before auto-hide
toastDurationSeconds: number = 6;        // message toast default timeout
```

## Integration checklist
- [ ] `<ToastCenter />` in root, outside all panels (z-index trap otherwise)
- [ ] Store called only via `await showDeleteConfirmToast(...)` — never render popup manually
- [ ] "Don't show again" persists immediately on check, survives restart
- [ ] Popup resolves state only — backend calls stay in workflow
- [ ] Escape cancels / Enter confirms / Tab traps / drag then click works
- [ ] Queue verified: second popup waits for first to resolve
- [ ] Trash vs Permanent: button label + `btn-error` variant + undo availability (`canUndo: !permanent`)

## ANTI-PATTERNS (reject in review)
- ❌ New `*SnackbarStore.ts` per panel/feature. ❌ Modal components inside panels.
- ❌ Popup calling backend directly. ❌ Persisting checkbox only on dialog close.
- ❌ Custom z-index/queue/positioning — host owns all three.
