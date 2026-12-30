<!--
═══════════════════════════════════════════════════════════════════════════════
FILE: src/lib/P3/compare/CompareActions.svelte
═══════════════════════════════════════════════════════════════════════════════

PURPOSE:
  Action buttons for comparison operations.
  - Copy → / ← (L→R, R→L)
  - Move → / ← (Cut L→R, Cut R→L)
  - Sync → (Mirror Left → Right)
  - Delete L / Delete R

USED BY:
  - src/lib/P3/compare/P3Toolbar.svelte

PATTERN:
  - Svelte 5 with runes ($derived, $effect)
  - DaisyUI buttons with tooltips
  - Reuses existing delete/paste snackbars

═══════════════════════════════════════════════════════════════════════════════
-->
<script lang="ts">
	import { tFallback as uiText } from '$lib/features/languages/i18n';

	let { onactionComplete }: { onactionComplete?: () => void; } = $props();
		import { get } from 'svelte/store';
	import {
		canPerformActions,
		hasSelection,
		selectionCount,
		leftPath,
		rightPath,
		getSelectedItems
	} from './store';
	import {
		copyToRight,
		copyToLeft,
		moveToRight,
		moveToLeft,
		syncToRight,
		deleteLeft,
		deleteRight
	} from './operations';

	// Reactive state - subscribe to actual stores
	let canAct = $derived($canPerformActions);
	let hasSel = $derived($hasSelection);
	let selCount = $derived($selectionCount);

	// Operation state
	let isOperating = $state(false);

	async function handleCopyRight() {
		if (!canAct || isOperating) return;
		isOperating = true;

		try {
			const items = getSelectedItems();
			const destPath = get(rightPath);
			await copyToRight(items, destPath);
			onactionComplete?.();
		} finally {
			isOperating = false;
		}
	}

	async function handleCopyLeft() {
		if (!canAct || isOperating) return;
		isOperating = true;

		try {
			const items = getSelectedItems();
			const destPath = get(leftPath);
			await copyToLeft(items, destPath);
			onactionComplete?.();
		} finally {
			isOperating = false;
		}
	}

	async function handleMoveRight() {
		if (!canAct || isOperating) return;
		isOperating = true;

		try {
			const items = getSelectedItems();
			const destPath = get(rightPath);
			await moveToRight(items, destPath);
			onactionComplete?.();
		} finally {
			isOperating = false;
		}
	}

	async function handleMoveLeft() {
		if (!canAct || isOperating) return;
		isOperating = true;

		try {
			const items = getSelectedItems();
			const destPath = get(leftPath);
			await moveToLeft(items, destPath);
			onactionComplete?.();
		} finally {
			isOperating = false;
		}
	}

	async function handleSync() {
		if (!canAct || isOperating) return;
		isOperating = true;

		try {
			const items = getSelectedItems();
			const srcPath = get(leftPath);
			const destPath = get(rightPath);
			await syncToRight(items, srcPath, destPath);
			onactionComplete?.();
		} finally {
			isOperating = false;
		}
	}

	async function handleDeleteLeft() {
		if (!canAct || isOperating) return;
		isOperating = true;

		try {
			const items = getSelectedItems();
			await deleteLeft(items);
			onactionComplete?.();
		} finally {
			isOperating = false;
		}
	}

	async function handleDeleteRight() {
		if (!canAct || isOperating) return;
		isOperating = true;

		try {
			const items = getSelectedItems();
			await deleteRight(items);
			onactionComplete?.();
		} finally {
			isOperating = false;
		}
	}
</script>

<div class="flex flex-col items-center gap-1 w-full px-1">
	<!-- Selection info -->
	{#if hasSel}
		<span class="text-[9px] opacity-60">{$uiText("ui.copy.sel" /* {value1} sel */, "{value1} sel", { value1: (selCount) })}</span>
	{/if}

	<!-- Copy Section -->
	<div class="flex flex-col items-center gap-0.5">
		<span class="text-[8px] opacity-50 uppercase">{$uiText("gs.menu.copy" /* Copy */, "Copy")}</span>
		<div class="flex gap-0.5">
			<button
				class="btn btn-xs btn-ghost px-1"
				disabled={!canAct || isOperating}
				onclick={handleCopyRight}
				title={$uiText("ui.p3.copy_to_right_copy_selected_items_from_left_folder_p2" /* Copy to Right: Copy selected items from left folder (P2) to right folder (P3) */, "Copy to Right: Copy selected items from left folder (P2) to right folder (P3)")}
			>
				→
			</button>
			<button
				class="btn btn-xs btn-ghost px-1"
				disabled={!canAct || isOperating}
				onclick={handleCopyLeft}
				title={$uiText("ui.p3.copy_to_left_copy_selected_items_from_right_folder_p3" /* Copy to Left: Copy selected items from right folder (P3) to left folder (P2) */, "Copy to Left: Copy selected items from right folder (P3) to left folder (P2)")}
			>
				←
			</button>
		</div>
	</div>

	<!-- Move Section -->
	<div class="flex flex-col items-center gap-0.5">
		<span class="text-[8px] opacity-50 uppercase">{$uiText("ui.common.move", "Move")}</span>
		<div class="flex gap-0.5">
			<button
				class="btn btn-xs btn-ghost px-1"
				disabled={!canAct || isOperating}
				onclick={handleMoveRight}
				title={$uiText("ui.p3.move_to_right_move_selected_items_from_left_folder_p2" /* Move to Right: Move selected items from left folder (P2) to right folder (P3) */, "Move to Right: Move selected items from left folder (P2) to right folder (P3)")}
			>
				→
			</button>
			<button
				class="btn btn-xs btn-ghost px-1"
				disabled={!canAct || isOperating}
				onclick={handleMoveLeft}
				title={$uiText("ui.p3.move_to_left_move_selected_items_from_right_folder_p3" /* Move to Left: Move selected items from right folder (P3) to left folder (P2) */, "Move to Left: Move selected items from right folder (P3) to left folder (P2)")}
			>
				←
			</button>
		</div>
	</div>

	<!-- Sync Section -->
	<div class="flex flex-col items-center gap-0.5">
		<span class="text-[8px] opacity-50 uppercase">{$uiText("ui.p3.sync" /* Sync */, "Sync")}</span>
		<button
			class="btn btn-xs btn-warning px-2"
			disabled={!canAct || isOperating}
			onclick={handleSync}
			title={$uiText("ui.p3.sync_make_right_p3_look_like_left_p2_copies_new_change" /* Sync-Make Right (P3) look like Left (P2). Copies new/changed items and deletes items that exist only on the right. */, "Sync-Make Right (P3) look like Left (P2). Copies new/changed items and deletes items that exist only on the right.")}
		>
			→
		</button>
	</div>

	<!-- Delete Section -->
	<div class="flex flex-col items-center gap-0.5">
		<span class="text-[8px] opacity-50 uppercase">{$uiText("common.delete", "Delete")}</span>
		<div class="flex gap-0.5">
			<button
				class="btn btn-xs btn-ghost px-1 hover:btn-error group"
				disabled={!canAct || isOperating}
				onclick={handleDeleteLeft}
				title={$uiText("ui.p3.delete_left_delete_selected_items_from_left_folder_p2" /* Delete Left: Delete selected items from left folder (P2) */, "Delete Left: Delete selected items from left folder (P2)")}
			>
				<svg
					xmlns="http://www.w3.org/2000/svg"
					class="h-3 w-3 group-hover:text-error-content"
					fill="none"
					viewBox="0 0 24 24"
					stroke="currentColor"
				>
					<path
						stroke-linecap="round"
						stroke-linejoin="round"
						stroke-width="2"
						d="M19 7l-.867 12.142A2 2 0 0116.138 21H7.862a2 2 0 01-1.995-1.858L5 7m5 4v6m4-6v6m1-10V4a1 1 0 00-1-1h-4a1 1 0 00-1 1v3M4 7h16"
					/>
				</svg>
				<span class="text-[8px]">L</span>
			</button>
			<button
				class="btn btn-xs btn-ghost px-1 hover:btn-error group"
				disabled={!canAct || isOperating}
				onclick={handleDeleteRight}
				title={$uiText("ui.p3.delete_right_delete_selected_items_from_right_folder_p" /* Delete Right: Delete selected items from right folder (P3) */, "Delete Right: Delete selected items from right folder (P3)")}
			>
				<svg
					xmlns="http://www.w3.org/2000/svg"
					class="h-3 w-3 group-hover:text-error-content"
					fill="none"
					viewBox="0 0 24 24"
					stroke="currentColor"
				>
					<path
						stroke-linecap="round"
						stroke-linejoin="round"
						stroke-width="2"
						d="M19 7l-.867 12.142A2 2 0 0116.138 21H7.862a2 2 0 01-1.995-1.858L5 7m5 4v6m4-6v6m1-10V4a1 1 0 00-1-1h-4a1 1 0 00-1 1v3M4 7h16"
					/>
				</svg>
				<span class="text-[8px]">R</span>
			</button>
		</div>
	</div>

	<!-- Loading indicator -->
	{#if isOperating}
		<span class="loading loading-spinner loading-xs"></span>
	{/if}
</div>
