<!-- 
  SelectAllBar.svelte
  Floating action bar for bulk operations on selected items
  
  Based on NEW package, using DaisyUI styling
  No runes, Svelte 5 compatible
-->
<script lang="ts">
	import { tFallback as uiText } from '$lib/features/languages/i18n';
	let {
		total = 0,
		onCopy = () => {},
		onCut = () => {},
		onDelete = () => {},
		onDeselectAll = () => {},
		showCopy = true,
		showCut = true,
		showDelete = true,
		isDeleting = false,
		deleteProgress = 0
	}: {
		/** Number of selected items */
		total?: number;
		/** Callback for copy operation */
		onCopy?: () => void;
		/** Callback for cut operation */
		onCut?: () => void;
		/** Callback for delete operation */
		onDelete?: () => void;
		/** Callback for deselect all */
		onDeselectAll?: () => void;
		/** Optional: Show/hide specific actions */
		showCopy?: boolean;
		showCut?: boolean;
		showDelete?: boolean;
		/** Day 8: Delete progress tracking */
		isDeleting?: boolean;
		deleteProgress?: number;
	} = $props();

	function handleCopy() {
		console.log(`[SelectAllBar] Copy ${total} items`);
		onCopy();
	}

	function handleCut() {
		console.log(`[SelectAllBar] Cut ${total} items`);
		onCut();
	}

	function handleDelete() {
		console.log(`[SelectAllBar] Delete ${total} items`);
		onDelete();
	}

	function handleDeselect() {
		console.log('[SelectAllBar] Deselect all');
		onDeselectAll();
	}

	// Keyboard shortcuts
	function handleKeydown(e: KeyboardEvent) {
		if (total === 0) return;

		// Ctrl+C: Copy
		if (e.ctrlKey && e.key === 'c' && !e.shiftKey && showCopy) {
			e.preventDefault();
			handleCopy();
		}
		// Ctrl+X: Cut
		else if (e.ctrlKey && e.key === 'x' && !e.shiftKey && showCut) {
			e.preventDefault();
			handleCut();
		}
		// Delete key: Delete
		else if (e.key === 'Delete' && showDelete) {
			e.preventDefault();
			handleDelete();
		}
		// Escape: Deselect all
		else if (e.key === 'Escape') {
			e.preventDefault();
			handleDeselect();
		}
	}
</script>

<svelte:window onkeydown={handleKeydown} />

{#if total > 0}
	<!-- Floating action bar -->
	<div
		class="fixed bottom-4 left-1/2 -translate-x-1/2 rounded-2xl shadow-xl bg-base-200 border border-base-300 px-4 py-2 flex gap-2 items-center z-50 animate-fade-in"
		role="toolbar"
		aria-label={$uiText("ui.toolsbar.bulk_actions" /* Bulk actions */, "Bulk actions")}
	>
		<!-- Selection count -->
		<span class="opacity-70 font-semibold text-sm">
			{total}
			{total === 1 ? $uiText("ui.copy.item" /* item */, "item") : $uiText("ui.copy.items" /* items */, "items")} selected
		</span>

		<!-- Divider -->
		<div class="divider divider-horizontal mx-0"></div>

		<!-- Action buttons -->
		{#if showCopy}
			<button class="btn btn-sm btn-ghost gap-1" onclick={handleCopy} title={$uiText("ui.toolsbar.copy_ctrl_c" /* Copy (Ctrl+C) */, "Copy (Ctrl+C)")}>
				{$uiText("ui.toolsbar.copy" /* 📋 Copy */, "📋 Copy")}
			</button>
		{/if}

		{#if showCut}
			<button class="btn btn-sm btn-ghost gap-1" onclick={handleCut} title={$uiText("ui.toolsbar.cut_ctrl_x" /* Cut (Ctrl+X) */, "Cut (Ctrl+X)")}>
				{$uiText("ui.toolsbar.cut" /* ✂️ Cut */, "✂️ Cut")}
			</button>
		{/if}

		{#if showDelete}
			<button
				class="btn btn-sm btn-error gap-1"
				onclick={handleDelete}
				title={$uiText("ui.toolsbar.delete_delete_key" /* Delete (Delete key) */, "Delete (Delete key)")}
				disabled={isDeleting}
			>
				{#if isDeleting}
					<span class="loading loading-spinner loading-xs"></span>
					{$uiText("ui.copy.deleting" /* Deleting... {value1}% */, "Deleting... {value1}%", { value1: (deleteProgress) })}
				{:else}
					{$uiText("ui.syswatch.delete" /* 🗑️ Delete */, "🗑️ Delete")}
				{/if}
			</button>
		{/if}

		<!-- Deselect button -->
		<div class="divider divider-horizontal mx-0"></div>
		<button class="btn btn-sm btn-ghost" onclick={handleDeselect} title={$uiText("ui.toolsbar.deselect_all_esc" /* Deselect all (Esc) */, "Deselect all (Esc)")}>
			{$uiText("ui.toolsbar.clear" /* ✖️ Clear */, "✖️ Clear")}
		</button>
	</div>
{/if}

<style>
	@keyframes fade-in {
		from {
			opacity: 0;
			transform: translate(-50%, 10px);
		}
		to {
			opacity: 1;
			transform: translate(-50%, 0);
		}
	}

	.animate-fade-in {
		animation: fade-in 0.2s ease-out;
	}
</style>
