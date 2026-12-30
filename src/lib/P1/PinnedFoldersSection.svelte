<script lang="ts">
	import { uiMessage } from '$lib/features/languages/i18n';
	import { tFallback as uiText } from '$lib/features/languages/i18n';

	let {
		onpinnedFolderSelected,
		onpinnedContextMenu,
		onpinnedDrop
	}: {
		onpinnedFolderSelected?: (detail: { path: string; name: string; isDirectory: boolean; isPinned?: boolean }) => void;
		onpinnedContextMenu?: (item: StorePinnedItem, ev: MouseEvent) => void;
		/** Drop of FilesUP items onto a pinned folder; the panel executes it. */
		onpinnedDrop?: (detail: DropItemsDetail) => void;
	} = $props();
	import { onMount, onDestroy } from 'svelte';
	import { get } from 'svelte/store';
	import {
		pinnedRaw,
		pinnedVisible,
		getOSKey,
		normalizePinned,
		type PinnedItem,
		type StorePinnedItem
	} from '$lib/stores/pinned.store';
	import {
		acceptDragOver,
		clearDragOver,
		getDragPaths,
		hasDragPaths,
		setDragPaths,
		type DropItemsDetail
	} from '$lib/folderTree/parts/drag-drop';
	import { invoke } from '@tauri-apps/api/core';
	import { notifyHint } from '$lib/shared/ui/notify';
	import { toast } from '$lib/shared/toast';
	import type { PinnedListV1 } from '$lib/shared/core-types';
	import { createDebugLogger } from '$lib/system/logging/unified-logger';
	// LLOG-T:TPNV — trace why P1 pinned click (e.g. Pictures) fails "Can't access this path"
	/* LLOG-T:TPNV:start */
	import { llog } from '$lib/system/logging/llog';
	function logP1P(ev: string, path: string, note: string) {
		llog('P1P', ev, path, `TPNV ${note}`);
	}
	/* LLOG-T:TPNV:end */
	import { Request } from '$lib/system/async/request';
	import { CanceledError, TimeoutError } from '$lib/system/async/errors';
	import { panelStates } from '$lib/features/sidepanel/side-panel-store';
	import {
		canLoadPinnedFolders,
		startupCoordinator
	} from '$lib/system/operations/startup-coordinator';
	// Global OS state (initialized in main.ts) — OneDrive pinned items are Windows-only
	import { globalIsWindows } from '$lib/stores/platform-store';

	const request = new Request();
	const log = createDebugLogger('PinnedFoldersSection');
	const SCOPE = 'ui' as const;

	let isWin = false;
	let loading = $state(false);

	// ✅ Proper abort controller management
	let ac: AbortController | null = null;

	onMount(async () => {
		isWin = globalIsWindows(); // gate dynamic OneDrive items to Windows
		console.log('🚀 PinnedFoldersSection mounted - loading immediately'); // Force console output
		log.debug(SCOPE, 'mount', 'PinnedFoldersSection mounted - loading immediately');
		await loadPinnedFolders();

		// Debug: Log what's in the stores after loading
		pinnedVisible.subscribe((items) => {
			console.log('🔍 [PinnedFoldersSection] pinnedVisible updated:', items);
			log.debug(SCOPE, 'store.update', 'pinnedVisible store updated', { items });
		});
	});

	onDestroy(() => {
		if (ac) ac.abort('unmount');
	});

	async function loadPinnedFolders() {
		// Abort any in-flight call
		if (ac) ac.abort('superseded');
		ac = new AbortController();

		// ✅ Wait until startup allows us to load pinned (prevents early empty state)
		try {
			// If it's a Svelte store, wait for true once
			if ((canLoadPinnedFolders as any)?.subscribe) {
				if (!get(canLoadPinnedFolders as any)) {
					await new Promise<void>((resolve) => {
						const unsub = (canLoadPinnedFolders as any).subscribe((v: boolean) => {
							if (v) {
								unsub();
								resolve();
							}
						});
						ac!.signal.addEventListener('abort', () => {
							try {
								unsub();
							} catch {}
						});
					});
				}
			}
		} catch {
			// ignore gating errors; we'll attempt to load anyway
		}

		try {
			loading = true;

			// ✅ Use universal async system with proper cancellation and timeout
			const result = await request.run(
				{ opName: 'mypc.loadPinnedFolders', signal: ac.signal },
				async (signal) => {
					const osKey = getOSKey();
					// Use invoke directly - timeout/retry handled by request.run policy
					const pinnedList = await invoke<PinnedListV1>('load_pinned_list', { osKey });

					if (signal.aborted) throw new CanceledError();

					if (!pinnedList) {
						log.warn(SCOPE, 'load.empty', 'No pinned list returned from backend');
						return [];
					}

					const items = pinnedList.items || [];
					if (items.length === 0) {
						log.info(SCOPE, 'load.empty', 'Backend returned empty pinned list');
						return [];
					}

					// ⚡ PERF: Show all pinned items immediately — NO validation at load time.
					// Validation is deferred to click time (handlePinnedClick already does this).
					// This eliminates N sequential IPC calls that blocked the list from rendering.
					return items;
				}
			);

			pinnedRaw.set(normalizePinned(result));
			// Async existence check — hide pinned rows whose path no longer exists (fire-and-forget)
			void hideMissingPinned(result);
			log.info(SCOPE, 'load.success', 'Pinned folders loaded successfully', {
				count: result?.length ?? 0
			});
			log.debug(SCOPE, 'load.raw', 'Pinned folders raw result', { result });
			log.debug(SCOPE, 'load.normalized', 'Pinned folders normalized', {
				normalized: normalizePinned(result)
			});
			console.log('🔍 [PinnedFoldersSection] Raw result:', result);
			console.log('🔍 [PinnedFoldersSection] Normalized:', normalizePinned(result));
		} catch (err: any) {
			// Only log real errors; AbortError is fine.
			if (
				err?.name === 'AbortError' ||
				err?.message?.includes('aborted') ||
				err instanceof CanceledError
			) {
				log.debug(SCOPE, 'load.abort', 'Request aborted (expected during remount/HMR)');
			} else if (err instanceof TimeoutError) {
				log.warn(SCOPE, 'load.timeout', 'Pinned folders loading timed out');
				notifyHint({ messageKey: 'pinned.load_timeout' });
				// ✅ Set empty array on timeout so "No pinned folders" message shows
				pinnedRaw.set([]);
			} else {
				log.error(SCOPE, 'load.error', 'Pinned folders load failed', { error: String(err) });
				notifyHint({ messageKey: 'pinned.load_failed' });
				// ✅ Set empty array on error so "No pinned folders" message shows
				pinnedRaw.set([]);
			}
		} finally {
			loading = false;
			// Signal completion whether success or error (async, but don't await)
			startupCoordinator
				.completePinnedFoldersLoading(panelStates)
				.catch((e) =>
					log.warn(SCOPE, 'startup.complete', 'Failed to signal pinned folders completion', {
						error: String(e)
					})
				);
		}
	}

	// Batch existence check via Rust (runs on a blocking thread); marks missing paths so P1 hides them
	async function hideMissingPinned(items: StorePinnedItem[]) {
		try {
			const flags = await invoke<boolean[]>('validate_pinned_paths', {
				paths: items.map((i) => i.path)
			});
			const missingByPath = new Map<string, boolean>();
			items.forEach((it, idx) => missingByPath.set(it.path, flags[idx] === false));
			pinnedRaw.update((cur) => {
				if (!cur.some((it) => missingByPath.get(it.path))) return cur;
				return cur.map((it) =>
					missingByPath.get(it.path) ? { ...it, _missingPath: true } : it
				);
			});
			for (const [path, missing] of missingByPath) {
				if (missing) logP1P('TPN6', path, 'hidden missing'); // LLOG-T:TPNV
			}
		} catch (err) {
			log.warn(SCOPE, 'validate.missing', 'Pinned path existence check failed', {
				error: String(err)
			});
		}
	}

	async function handlePinnedClick(item: StorePinnedItem) {
		log.debug(SCOPE, 'click', 'Pinned folder clicked', { item });
		logP1P('TPN1', item.path, `click name=${item.name}`); // LLOG-T:TPNV

		// use a fresh controller for this validation
		const ctl = new AbortController();

		try {
			await request.run(
				{ opName: 'mypc.validatePinnedPath', signal: ctl.signal },
				async (signal) => {
					// use invoke directly - timeout/retry handled by request.run policy
					const ok = await invoke<boolean>('validate_pinned_path', { path: item.path });
					if (signal.aborted) throw new CanceledError();
					if (!ok) throw new Error('Path not available');
				}
			);
			logP1P('TPN2', item.path, 'validate ok'); // LLOG-T:TPNV

			// Path is valid → navigate
			onpinnedFolderSelected?.({
				path: item.path,
				name: item.name,
				isDirectory: true,
				isPinned: true
			});
			window.dispatchEvent(
				new CustomEvent('folderSelected', {
					detail: { path: item.path, name: item.name, isDirectory: true, isPinned: true }
				})
			);
		} catch (error) {
			if (error instanceof CanceledError) {
				log.debug(SCOPE, 'validation.cancel', 'Pinned folder validation cancelled');
				return;
			}
			log.warn(SCOPE, 'navigation.error', 'Cannot navigate to pinned folder', {
				name: item.name,
				error: String(error)
			});
			logP1P('TPN3', item.path, `err=${String(error)}`); // LLOG-T:TPNV
			notifyHint({
				messageKey: 'pinned.panel.cannot_access'
			});
			item._missingPath = true;
			item._lastError = String(error);
			pinnedRaw.update((items) => [...items]); // trigger reactivity
		}
	}

	function getPinnedIcon(iconType: string): string {
		switch (iconType) {
			case 'desktop':
				return 'M9.75 17L9 20l-1 1h8l-1-1-.75-3M3 13h18M5 17h14a2 2 0 002-2V5a2 2 0 00-2-2H5a2 2 0 00-2 2v10a2 2 0 002 2z';
			case 'documents':
				return 'M9 2a1 1 0 000 2h6a1 1 0 100-2H9z M4 5a2 2 0 012-2v0a2 2 0 012 2v6.586l.293-.293a1 1 0 011.414 1.414l-2 2a1 1 0 01-1.414 0l-2-2a1 1 0 111.414-1.414L6 11.586V5z';
			case 'downloads':
				return 'M12 10l0 6m0 0l-3-3m3 3l3-3m2 8H7a2 2 0 01-2-2V5a2 2 0 012-2h5.586a1 1 0 01.707.293l5.414 5.414a1 1 0 01.293.707V19a2 2 0 01-2 2z';
			case 'pictures':
				return 'M4 16l4.586-4.586a2 2 0 012.828 0L16 16m-2-2l1.586-1.586a2 2 0 012.828 0L20 14m-6-6h.01M6 20h12a2 2 0 002-2V6a2 2 0 00-2-2H6a2 2 0 00-2 2v12a2 2 0 002 2z';
			case 'music':
				return 'M9 19V6l12-3v13M9 19c0 1.105-1.343 2-3 2s-3-.895-3-2 1.343-2 3-2 3 .895 3 2z M21 16c0 1.105-1.343 2-3 2s-3-.895-3-2 1.343-2 3-2 3 .895 3 2z';
			case 'videos':
				return 'M15 10l4.553-2.276A1 1 0 0121 8.618v6.764a1 1 0 01-1.447.894L15 14M5 18h8a2 2 0 002-2V8a2 2 0 00-2-2H5a2 2 0 00-2 2v8a2 2 0 002 2z';
			case 'folder':
				return 'M3 7v10a2 2 0 002 2h14a2 2 0 002-2V9a2 2 0 00-2-2H5a2 2 0 00-2 2z';
			default:
				return 'M3 7v10a2 2 0 002 2h14a2 2 0 002-2V9a2 2 0 00-2-2H5a2 2 0 00-2 2z';
		}
	}

	function openManageModal() {
		// TODO: Implement pinned folders management modal
		toast.info(uiMessage("ui.copy.manage_pinned_folders_coming_soon" /* Manage pinned folders - coming soon! */, "Manage pinned folders - coming soon!"));
	}

	async function handleUnpin(item: StorePinnedItem) {
		try {
			const osKey = getOSKey();
			const pinnedList = await invoke<PinnedListV1>('load_pinned_list', { osKey });
			const items = (pinnedList?.items ?? []).filter((entry) => entry.path !== item.path);
			const updatedList: PinnedListV1 = {
				version: pinnedList?.version ?? 1,
				items
			};

			await invoke<void>('save_pinned_list', {
				osKey,
				list: updatedList,
				isWindows: osKey === 'windows'
			});

			pinnedRaw.set(normalizePinned(updatedList.items));
		} catch (error) {
			console.error('[PinnedFoldersSection] Failed to unpin item', error);
			toast.error(uiMessage("ui.copy.failed_to_update_pinned_items" /* Failed to update pinned items */, "Failed to update pinned items"));
		}
	}
</script>

<!-- Pinned Folders Section -->
<div class="section" style="padding: 0 10px 8px 10px;">
	{#if loading}
		<div class="flex items-center justify-center p-2">
			<div class="loading loading-spinner loading-xs" aria-label={$uiText("ui.p1.loading_pinned_folders" /* Loading pinned folders */, "Loading pinned folders")}></div>
			<span class="ml-2 text-xs text-base-content/70">{$uiText("diff.status.loading", "Loading…")}</span>
		</div>
	{:else}
		<div class="space-y-1" role="list">
			{#each $pinnedVisible.filter((i) => !i._missingPath && (isWin || !i.dynamic)) as item (item.id ?? item.path)}
				<!-- 🔍 SEARCH: "pinned row unified hover" -->
				<!-- CRITICAL for next agent: row container owns hover/focus background so the unpin icon does not render its own bubble. -->
				<div class="group flex items-center gap-1 rounded transition-colors duration-150 hover:bg-base-200 focus-within:bg-base-200">
					<button
						type="button"
						class="flex flex-1 items-center gap-2 rounded p-1 text-left focus:outline-none"
						class:opacity-60={item._missingPath || item._inaccessible}
						onclick={() => handlePinnedClick(item)}
						oncontextmenu={(ev) => onpinnedContextMenu?.(item, ev)}
						draggable={!item._inaccessible}
						ondragstart={(ev) => setDragPaths(ev, [item.path])}
						ondragover={(ev) => {
							if (!onpinnedDrop || !hasDragPaths(ev)) return;
							acceptDragOver(ev);
							ev.currentTarget.classList.add('drag-over');
						}}
						ondragleave={clearDragOver}
						ondrop={(ev) => {
							clearDragOver(ev);
							const sourcePaths = getDragPaths(ev);
							if (!sourcePaths || !onpinnedDrop) return;
							ev.preventDefault();
							onpinnedDrop({
								sourcePaths,
								targetPath: item.path,
								operation: ev.ctrlKey ? 'copy' : 'move'
							});
						}}
						title={item._missingPath ? $uiText("ui.copy.missing_path" /* Missing path */, "Missing path") : item._inaccessible ? $uiText("ui.p1.no_access" /* No access */, "No access") : item.path}
					>
						<svg
							class="w-4 h-4 flex-shrink-0"
							fill="none"
							stroke="currentColor"
							viewBox="0 0 24 24"
							aria-hidden="true"
							style="color: #eab308;"
						>
							<path
								stroke-linecap="round"
								stroke-linejoin="round"
								stroke-width="2"
								d={getPinnedIcon(item.icon)}
							/>
						</svg>
						<span class="text-sm text-base-content truncate flex-1">{item.name}</span>
						{#if item._missingPath}
							<span class="badge badge-error badge-xs">{$uiText("ui.p1.missing" /* Missing */, "Missing")}</span>
						{:else if item._inaccessible}
							<span class="badge badge-warning badge-xs">{$uiText("ui.p1.no_access" /* No access */, "No access")}</span>
						{/if}
					</button>
					{#if !item.dynamic}
					<div class="tooltip tooltip-left" data-tip={$uiText("ui.common.unpin_sidebar", "Unpin from Sidebar")}>
						<button
							type="button"
							class="mr-1 inline-flex h-3.5 w-3.5 items-center justify-center text-[10px] leading-none text-base-content/60 opacity-0 transition-[opacity,color] duration-150 group-hover:opacity-100 group-focus-within:opacity-100 hover:text-error focus-visible:text-error focus-visible:outline-none"
							onclick={(event) => {
								event.stopPropagation();
								void handleUnpin(item);
							}}
							title={$uiText("ui.common.unpin_sidebar", "Unpin from Sidebar")}
							aria-label={$uiText("ui.common.unpin_sidebar", "Unpin from Sidebar")}
						>
							✕
						</button>
					</div>
					{/if}
				</div>
			{/each}

			{#if $pinnedVisible.length === 0}
				<div class="p-2 text-center text-base-content/55 text-xs">{$uiText("ui.p1.no_pinned_folders" /* No pinned folders */, "No pinned folders")}</div>
			{/if}
		</div>
	{/if}
</div>

<style>
	/* Drop target while a FilesUP drag hovers the pinned folder */
	button:global(.drag-over) {
		outline: 2px dashed oklch(var(--p));
		outline-offset: -2px;
	}
</style>
