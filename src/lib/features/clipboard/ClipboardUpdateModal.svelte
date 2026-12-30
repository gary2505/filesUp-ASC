<!--
  ClipboardUpdateModal.svelte — Ask user whether to remove unselected item(s) from clipboard.

  Usage:
    import { showClipboardUpdateModal } from '$lib/features/clipboard/ClipboardUpdateModal.svelte';
    showClipboardUpdateModal([{ path, kind }]);
-->
<script module lang="ts">
	import { writable } from 'svelte/store';

	export interface ClipboardUpdateItem {
		path: string;
		kind: string; // 'folder' | 'file'
	}

	interface ClipboardUpdateModalState {
		visible: boolean;
		items: ClipboardUpdateItem[];
	}

	const initial: ClipboardUpdateModalState = { visible: false, items: [] };
	export const clipboardUpdateModalStore = writable<ClipboardUpdateModalState>(initial);

	export function showClipboardUpdateModal(items: ClipboardUpdateItem[]): void {
		if (!items.length) return;
		clipboardUpdateModalStore.set({ visible: true, items });
	}

	export function closeClipboardUpdateModal(): void {
		clipboardUpdateModalStore.set(initial);
	}

	// 🔍 SEARCH: clipboard-update-label — plural-aware item description
	export function buildItemLabel(items: ClipboardUpdateItem[]): string {
		const nFolders = items.filter((i) => i.kind === 'folder').length;
		const nFiles = items.filter((i) => i.kind !== 'folder').length;

		if (nFolders > 0 && nFiles > 0) {
			return nFolders === 1 && nFiles === 1
				? 'a folder and a file'
				: 'folders and files';
		}
		if (nFolders > 0) return nFolders === 1 ? 'a folder' : 'folders';
		if (nFiles > 0) return nFiles === 1 ? 'a file' : 'files';
		return 'an item';
	}
</script>

<script lang="ts">
	import { tFallback as uiText } from '$lib/features/languages/i18n';
	import { onMount, onDestroy } from 'svelte';
	import { get } from 'svelte/store';
	import { removeClipboardItem } from '$lib/features/clipboard/clipboard.store';
	import { appSettings } from '$lib/features/settings/settings-store';

	let modalState = $derived($clipboardUpdateModalStore);
	let itemLabel = $derived(buildItemLabel(modalState.items));

	let rememberChoice = $state(false);

	// Draggable
	let dialogRef: HTMLDivElement | null = $state(null);
	let isDragging = false;
	let dragOffset = { x: 0, y: 0 };
	let position = $state({ x: 0, y: 0 });
	let initialized = false;

	$effect(() => {
		if (modalState.visible && !initialized) {
			centerModal();
			initialized = true;
		}
	});
	$effect(() => {
		if (!modalState.visible) {
			initialized = false;
			rememberChoice = false;
		}
	});

	function centerModal() {
		if (typeof window !== 'undefined') {
			position = {
				x: Math.max(0, (window.innerWidth - 400) / 2),
				y: Math.max(0, (window.innerHeight - 260) / 3)
			};
		}
	}

	function handleMouseDown(event: MouseEvent) {
		if ((event.target as HTMLElement).closest('.modal-header')) {
			isDragging = true;
			dragOffset = { x: event.clientX - position.x, y: event.clientY - position.y };
			event.preventDefault();
		}
	}
	function handleMouseMove(event: MouseEvent) {
		if (isDragging) {
			position = {
				x: Math.max(0, Math.min(window.innerWidth - 400, event.clientX - dragOffset.x)),
				y: Math.max(0, Math.min(window.innerHeight - 200, event.clientY - dragOffset.y))
			};
		}
	}
	function handleMouseUp() { isDragging = false; }

	function handleKeydown(event: KeyboardEvent) {
		if (event.key === 'Escape' && modalState.visible) closeClipboardUpdateModal();
	}

	async function onYesRemove() {
		if (rememberChoice) {
			appSettings.update((s) => ({ ...s, clipboardUpdateOnUnselect: 'remove' }));
		}
		for (const item of modalState.items) {
			await removeClipboardItem(item.path);
		}
		closeClipboardUpdateModal();
	}

	function onNoKeep() {
		if (rememberChoice) {
			appSettings.update((s) => ({ ...s, clipboardUpdateOnUnselect: 'keep' }));
		}
		closeClipboardUpdateModal();
	}

	onMount(() => {
		window.addEventListener('keydown', handleKeydown);
		window.addEventListener('mousemove', handleMouseMove);
		window.addEventListener('mouseup', handleMouseUp);
	});
	onDestroy(() => {
		window.removeEventListener('keydown', handleKeydown);
		window.removeEventListener('mousemove', handleMouseMove);
		window.removeEventListener('mouseup', handleMouseUp);
	});
</script>

	{#if modalState.visible}
	<!-- Backdrop (light, non-blocking feel) -->
	<div
		class="fixed inset-0 bg-black/20 z-[93]"
		role="presentation"
		onclick={closeClipboardUpdateModal}
		onkeydown={handleKeydown}
	></div>

	<!-- Modal -->
	<div
		bind:this={dialogRef}
		class="fixed z-[94] w-[400px] max-w-[90vw] bg-base-100 text-base-content rounded-xl shadow-2xl border border-base-300"
		style="left: {position.x}px; top: {position.y}px;"
		role="alertdialog"
		aria-modal="true"
		aria-labelledby="clip-update-title"
		tabindex="-1"
		onmousedown={handleMouseDown}
	>
		<!-- Header -->
		<div class="modal-header flex items-center justify-between px-4 py-3 cursor-move border-b border-base-300">
			<div class="flex items-center gap-2">
				<!-- Clipboard icon -->
				<svg xmlns="http://www.w3.org/2000/svg" class="h-5 w-5 text-primary" fill="none" viewBox="0 0 24 24" stroke="currentColor">
					<path stroke-linecap="round" stroke-linejoin="round" stroke-width="2"
						d="M9 5H7a2 2 0 00-2 2v12a2 2 0 002 2h10a2 2 0 002-2V7a2 2 0 00-2-2h-2M9 5a2 2 0 002 2h2a2 2 0 002-2M9 5a2 2 0 012-2h2a2 2 0 012 2" />
				</svg>
				<h3 id="clip-update-title" class="font-semibold text-base">{$uiText("ui.clipboard.update_your_copy" /* Update your copy? */, "Update your copy?")}</h3>
			</div>
			<button
				class="btn btn-ghost btn-xs btn-circle"
				onclick={closeClipboardUpdateModal}
				aria-label={$uiText("gs.close" /* Close */, "Close")}
			>
				<svg xmlns="http://www.w3.org/2000/svg" class="h-4 w-4" fill="none" viewBox="0 0 24 24" stroke="currentColor">
					<path stroke-linecap="round" stroke-linejoin="round" stroke-width="2" d="M6 18L18 6M6 6l12 12" />
				</svg>
			</button>
		</div>

		<!-- Body -->
		<div class="px-5 py-4 space-y-4">
			<p class="text-sm leading-relaxed">
				{$uiText("ui.clipboard.you_ve_unselected" /* You've unselected */, "You've unselected")} <span class="font-medium">{itemLabel}</span> {$uiText("ui.clipboard.that_was_part_of_your_copied_items" /* that was part of your copied items. */, "that was part of your copied items.")}<br />
				{$uiText("ui.clipboard.should_it_be_removed_from_the_clipboard_as_well" /* Should it be removed from the clipboard as well? */, "Should it be removed from the clipboard as well?")}
			</p>

			<!-- Remember choice -->
			<label class="flex items-center gap-2 cursor-pointer select-none text-sm text-base-content/70">
				<input
					type="checkbox"
					class="checkbox checkbox-sm"
					bind:checked={rememberChoice}
				/>
				<span>{$uiText("ui.clipboard.remember_my_choice_and_don_t_ask_again" /* Remember my choice and don't ask again */, "Remember my choice and don't ask again")}</span>
			</label>

			<!-- Buttons -->
			<div class="flex gap-2 justify-end pt-1">
				<button
					class="btn btn-ghost btn-sm"
					onclick={onNoKeep}
				>
					{$uiText("ui.clipboard.no_keep_it" /* No, Keep it */, "No, Keep it")}
				</button>
				<button
					class="btn btn-primary btn-sm"
					onclick={onYesRemove}
				>
					{$uiText("ui.clipboard.yes_remove" /* Yes, Remove */, "Yes, Remove")}
				</button>
			</div>
		</div>
	</div>
{/if}
