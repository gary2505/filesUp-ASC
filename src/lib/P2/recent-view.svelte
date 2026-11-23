<!--
FILE: src/lib/P2/recent-view.svelte
PURPOSE: "Recent" special view for the P2 panel — two-column MRU overview of
	recently opened folders (left) and files (right) with search, per-item removal
	with Undo, Clear-all confirmation, and a "Show N more ›" link per column that
	opens the full-list screen (recent-full.svelte) when more than 10 items exist.
TRIGGER: Rendered by Tab1Layout when p2Mode store === 'RECENT'
	(SideBar "Recent" item switches the mode and opens the explorer tab).
EVENT FLOW: mount → hydrate from recent-history stores → batch validate_paths for
	missing items; row dblclick → folder: onOpenFolder (Tab1Layout switches back to
	FILES and navigates P2) / file: p3Actions preview (records automatically);
	× → remove + Undo snackbar; Clear all → showMessageToast confirm; ✕/Esc → onClose;
	"Show N more ›" → recent-full.svelte (back returns here).
FUNCTIONS: handleOpen, handleSelect, handleRemove, handleClearAll, validateMissing,
	handleContainerKeydown (↑/↓ selection, Esc closes)
CRITICAL: Everything here edits the Recent LISTS only — no file/folder on disk is
	ever deleted, moved or modified. Search filters the FULL stored history (up to
	50 per type), not just the 10 initially displayed rows.
-->
<script lang="ts">
	import { onDestroy } from 'svelte';
	import { get } from 'svelte/store';
	import { invoke } from '@tauri-apps/api/core';
	import { _ } from 'svelte-i18n';
	import Input from '$lib/ui/tpl/input.svelte';
	import Button from '$lib/ui/tpl/button.svelte';
	import IconButton from '$lib/ui/tpl/icon-btn.svelte';
	import {
		recentFolders,
		recentFiles,
		recentHistory,
		normKey,
		RECENT_MAX,
		RECENT_GROUP_ID_FOLDERS,
		RECENT_GROUP_ID_FILES,
		type RecentEntry
	} from '$lib/recent/recent-history.service';
	import { bookmarkGroupsStore } from '$lib/features/bookmarks/bookmarks-groups-store';
	import { p3Actions } from '$lib/P3/Preview/stores/p3.store';
	import { kindOf } from '$lib/P3/Preview/filetypes';
	import { showSnackbar } from '$lib/features/ui/snackbar.store';
	import { showMessageToast } from '$lib/features/toast/toast-center-store';
	import { safeInvoke, CancelToken } from '$lib/services/safeInvoke';
	import RecentItemRow from '$lib/P2/parts/recent-item-row.svelte';
	import RecentFull from '$lib/P2/recent-full.svelte';

	type Props = {
		/** ✕ close: restore previous P2 FILES view */
		onClose: () => void;
		/** Open a folder: parent switches P2 back to FILES at this path */
		onOpenFolder: (path: string, name: string) => void;
	};
	let { onClose, onOpenFolder }: Props = $props();

	const INITIAL_COUNT = 10;

	let searchQuery = $state('');
	let showFull = $state(false);
	/** Which column's "more" link opened the full screen (scrolled into view there) */
	let fullFocus: 'folders' | 'files' = $state('folders');
	let selectedKey: string | null = $state(null);
	let missingKeys = $state(new Set<string>());
	/** True after a file open → file-focused layout: ONE column, folders section
	    collapsed on top, files expanded full-width below (P3 preview is beside
	    P2, so horizontal space is scarce — idle state stays two-column). */
	let fileFocus = $state(false);
	/** Folders section collapse in the fileFocus layout (chevron in its header) */
	let foldersCollapsed = $state(true);
	/** Files section collapse in the fileFocus layout (expanded by default) */
	let filesCollapsed = $state(false);
	let containerEl: HTMLElement | null = null;

	// ─── Derived lists ─────────────────────────────────────────────────────────
	// Search matches the FULL stored history; the idle overview always shows 10 —
	// anything beyond that is reached via the full-list screen.
	const query = $derived(searchQuery.trim().toLowerCase());
	const filteredFolders = $derived(
		query ? $recentFolders.filter((e) => e.name.toLowerCase().includes(query)) : $recentFolders
	);
	const filteredFiles = $derived(
		query ? $recentFiles.filter((e) => e.name.toLowerCase().includes(query)) : $recentFiles
	);
	const visibleFolders = $derived(
		query ? filteredFolders.slice(0, RECENT_MAX) : $recentFolders.slice(0, INITIAL_COUNT)
	);
	const visibleFiles = $derived(
		query ? filteredFiles.slice(0, RECENT_MAX) : $recentFiles.slice(0, INITIAL_COUNT)
	);
	const hiddenFolderCount = $derived(
		Math.max(0, Math.min($recentFolders.length, RECENT_MAX) - INITIAL_COUNT)
	);
	const hiddenFileCount = $derived(
		Math.max(0, Math.min($recentFiles.length, RECENT_MAX) - INITIAL_COUNT)
	);
	/** Folders rows hidden = fileFocus layout + collapsed + no active search
	    (a query always reveals matches). Same for files. */
	const foldersHidden = $derived(fileFocus && foldersCollapsed && !query);
	const filesHidden = $derived(fileFocus && filesCollapsed && !query);
	/** ★ link state: the linked top-bar group exists */
	const foldersStarred = $derived(
		$bookmarkGroupsStore.some((g) => g.id === RECENT_GROUP_ID_FOLDERS)
	);
	const filesStarred = $derived($bookmarkGroupsStore.some((g) => g.id === RECENT_GROUP_ID_FILES));

	// ─── Missing-item detection (batched, debounced — never auto-removes) ─────
	let validateTimer: ReturnType<typeof setTimeout> | null = null;
	let validating = false;
	const listsSignature = $derived(`${$recentFolders.length}:${$recentFiles.length}`);
	$effect(() => {
		if (listsSignature) scheduleValidate();
	});

	onDestroy(() => {
		if (validateTimer) clearTimeout(validateTimer);
	});

	function scheduleValidate() {
		if (validateTimer) clearTimeout(validateTimer);
		validateTimer = setTimeout(() => void validateMissing(), 300);
	}

	async function validateMissing() {
		if (validating) return;
		validating = true;
		try {
			const all = [...get(recentFolders), ...get(recentFiles)];
			if (!all.length) {
				missingKeys = new Set();
				return;
			}
			const res = await safeInvoke<Array<{ path: string; exists: boolean }>>(
				'validate_paths',
				{ paths: all.map((e) => e.path) },
				() => [],
				new CancelToken()
			);
			const byPath = new Map(res.map((r) => [r.path, r]));
			// Keep unavailable entries listed ("Not found" tag) — history is only
			// ever pruned by an explicit user action.
			missingKeys = new Set(
				all.filter((e) => !byPath.get(e.path)?.exists).map((e) => normKey(e.path))
			);
		} catch {
			/* validation is best-effort; rows simply show no tag */
		} finally {
			validating = false;
		}
	}

	// ─── Row actions ───────────────────────────────────────────────────────────

	/** "Show N more ›" — opens the full-list screen focused on that column */
	function openFull(which: 'folders' | 'files') {
		fullFocus = which;
		showFull = true;
	}


	/** Single click selects (click again clears) — mirrors explorer row behavior */
	function handleSelect(entry: RecentEntry) {
		const key = normKey(entry.path);
		selectedKey = selectedKey === key ? null : key;
	}

	function handleOpen(entry: RecentEntry) {
		if (entry.isDirectory) {
			onOpenFolder(entry.path, entry.name);
			return;
		}
		// Keep the opened row selected even though focus moves to P3
		selectedKey = normKey(entry.path);
		const kind = kindOf(entry.path);
		if (kind === 'pdf') {
			p3Actions.openPdfV2(entry.path); // records via p3.store hook
			enterFileFocus();
			return;
		}
		if (kind === 'unknown') {
			// Unknown types were recorded via an OS-level open — reopen the same way
			// (no P3 preview → keep the two-column layout, focus stays in P2)
			void invoke('open_with_default_app', { path: entry.path });
			recentHistory.recordOpen(entry.path, false);
			return;
		}
		p3Actions.openPreview(entry.path, 'P2'); // records via p3.store hook
		enterFileFocus();
	}

	/** After a P3 preview open: switch to the single-column file-focused layout
	    (folders collapse on top) and move DOM focus into the preview text. */
	function enterFileFocus() {
		fileFocus = true;
		foldersCollapsed = true;
		p3Actions.requestPreviewFocus();
	}

	/** × — removes the entry from Recent ONLY, with Undo */
	function handleRemove(entry: RecentEntry) {
		const removed = recentHistory.remove(entry.path, entry.isDirectory);
		if (!removed) return;
		if (selectedKey === normKey(entry.path)) selectedKey = null;
		showSnackbar({
			message: $_('recent.removed'),
			kind: 'info',
			actionLabel: $_('recent.undo'),
			onAction: () => recentHistory.restore(removed)
		});
	}

	// ─── Clear all (confirm dialog — disk contents are never touched) ─────────

	function confirmClearAll(): Promise<boolean> {
		return new Promise((resolve) => {
			showMessageToast({
				message: $_('recent.clearTitle'),
				details: $_('recent.clearMessage'),
				actions: [
					{ label: $_('recent.cancel'), intent: 'neutral', onClick: () => resolve(false) },
					{
						label: $_('recent.clearConfirm'),
						intent: 'danger',
						autofocus: true,
						onClick: () => resolve(true)
					}
				],
				timeoutMs: 0,
				dismissible: true,
				onDismiss: () => resolve(false)
			});
		});
	}

	async function handleClearAll() {
		if (await confirmClearAll()) recentHistory.clearAll();
	}

	// ─── Keyboard: ↑/↓ move selection across both columns, Esc closes ─────────

	function handleContainerKeydown(e: KeyboardEvent) {
		// Full screen owns its keys (Esc → back) — don't double-handle here
		if (showFull) return;
		if (e.key === 'Escape') {
			if (query) searchQuery = '';
			else onClose();
			return;
		}
	if (e.key !== 'ArrowDown' && e.key !== 'ArrowUp') return;
	// Collapsed section rows aren't rendered — skip them in arrow navigation
	const folderCount = foldersHidden ? 0 : visibleFolders.length;
	const entries = [
		...(foldersHidden ? [] : visibleFolders),
		...(filesHidden ? [] : visibleFiles)
	];
	if (!entries.length) return;
	const keys = entries.map((en) => normKey(en.path));
	const idx = selectedKey ? keys.indexOf(selectedKey) : -1;
	const nextIdx =
		e.key === 'ArrowDown' ? Math.min(idx + 1, entries.length - 1) : Math.max(idx - 1, 0);
	selectedKey = keys[nextIdx];
	const rowId =
		nextIdx < folderCount ? `fld-${nextIdx}` : `fil-${nextIdx - folderCount}`;
		(containerEl?.querySelector(`[data-key="${rowId}"]`) as HTMLElement | null)?.focus();
		e.preventDefault();
	}
</script>

<!-- svelte-ignore a11y_no_noninteractive_element_interactions -->
<div
	class="recent-view flex h-full flex-col bg-base-100"
	bind:this={containerEl}
	role="region"
	aria-label={$_('recent.title')}
	onkeydown={handleContainerKeydown}
>
	{#if showFull}
		<!-- Next screen: full 50-item lists with its own search/sort/header -->
		<RecentFull
			focus={fullFocus}
			selectedKey={selectedKey}
			{missingKeys}
			onBack={() => (showFull = false)}
			onSelect={handleSelect}
			onOpen={handleOpen}
			onRemove={handleRemove}
		/>
	{:else}
		<!-- Header: title + search + Clear all + ✕ close -->
		<div
			class="flex flex-wrap items-center justify-between gap-2 border-b border-base-300 px-3 py-2"
		>
			<div class="flex min-w-0 items-center gap-2">
				<span class="text-xl leading-none" aria-hidden="true">🕒</span>
				<h3 class="truncate text-lg font-semibold">{$_('recent.title')}</h3>
			</div>
			<div class="flex min-w-0 items-center gap-2">
				<div class="w-56 max-w-full">
					<Input
						id="recent-search"
						type="search"
						placeholder={$_('recent.search')}
						ariaLabel={$_('recent.search')}
						bind:value={searchQuery}
					/>
				</div>
				<Button
					id="recent-clear-all"
					class="btn-ghost btn-sm shrink-0 text-base-content/70"
					disabled={!$recentFolders.length && !$recentFiles.length}
					onclick={handleClearAll}
				>
					{$_('recent.clearAll')}
				</Button>
				<IconButton
					id="recent-close"
					label={$_('recent.close')}
					title={$_('recent.close')}
					class="shrink-0"
					onclick={onClose}
				>
					<svg class="h-4 w-4" viewBox="0 0 20 20" fill="currentColor" aria-hidden="true">
						<path
							fill-rule="evenodd"
							d="M4.293 4.293a1 1 0 011.414 0L10 8.586l4.293-4.293a1 1 0 111.414 1.414L11.414 10l4.293 4.293a1 1 0 01-1.414 1.414L10 11.414l-4.293 4.293a1 1 0 01-1.414-1.414L8.586 10 4.293 5.707a1 1 0 010-1.414z"
							clip-rule="evenodd"
						/>
					</svg>
				</IconButton>
			</div>
		</div>

		<!-- Idle: two equal columns. After a file open (P3 preview beside P2):
		     single column — folders collapse on top, files full-width -->
		<div class="flex-1 overflow-y-auto p-2">
			<div class="recent-columns" class:single={fileFocus}>
				<!-- Recent Folders — in fileFocus layout the section collapses to
				     its header (chevron toggle); a search query always expands it -->
				<section class="recent-column" aria-label={$_('recent.folders')}>
					<header class="recent-column-header">
						{#if fileFocus}
							<button
								type="button"
								class="recent-col-toggle"
								onclick={() => (foldersCollapsed = !foldersCollapsed)}
								aria-expanded={!foldersCollapsed}
								title={foldersCollapsed
									? $_('recent.expandSection')
									: $_('recent.collapseSection')}
							>
								<svg
									class="recent-col-caret"
									class:collapsed={foldersCollapsed}
									viewBox="0 0 16 16"
									fill="none"
									stroke="currentColor"
									stroke-width="2"
									stroke-linecap="round"
									stroke-linejoin="round"
									aria-hidden="true"
								>
									<polyline points="4,6 8,10 12,6" />
								</svg>
							</button>
						{/if}
						<span class="recent-column-icon" aria-hidden="true">📁</span>
						<span class="recent-column-title">
							{$_('recent.folders')} ({$recentFolders.length})
						</span>
						<!-- ★ link toggle: show/hide this list as a live group in the
						     top bookmarks bar (recentHistory mirrors items into it) -->
						<button
							type="button"
							class="recent-star-toggle"
							class:active={foldersStarred}
							aria-pressed={foldersStarred}
							title={foldersStarred ? $_('recent.removeGroup') : $_('recent.showAsGroup')}
							onclick={() => recentHistory.toggleGroup('folders', $_('recent.folders'))}
						>
							{#if foldersStarred}★{:else}☆{/if}
						</button>
					</header>
					{#if !foldersHidden}
						<div class="recent-rows">
							{#each visibleFolders as entry, i (entry.path)}
								<RecentItemRow
									entry={entry}
									rowId="fld-{i}"
									selected={selectedKey === normKey(entry.path)}
									missing={missingKeys.has(normKey(entry.path))}
									onSelect={handleSelect}
									onOpen={handleOpen}
									onRemove={handleRemove}
								/>
							{/each}
							{#if !$recentFolders.length}
								<div class="recent-empty">{$_('recent.emptyFolders')}</div>
							{:else if query && !filteredFolders.length}
								<div class="recent-empty">{$_('recent.noMatches')}</div>
							{/if}
						</div>
						{#if !query && hiddenFolderCount > 0}
							<div class="recent-footer">
								<button
									id="recent-folders-more"
									class="recent-more-link"
									onclick={() => openFull('folders')}
								>
									{$_('recent.showMore', { values: { n: hiddenFolderCount } })}
									<span class="recent-more-chevron" aria-hidden="true">›</span>
								</button>
							</div>
						{/if}
					{/if}
				</section>

				<!-- Recent Files — same left chevron collapse as Folders (fileFocus layout) -->
				<section class="recent-column" aria-label={$_('recent.files')}>
					<header class="recent-column-header">
						{#if fileFocus}
							<button
								type="button"
								class="recent-col-toggle"
								onclick={() => (filesCollapsed = !filesCollapsed)}
								aria-expanded={!filesCollapsed}
								title={filesCollapsed
									? $_('recent.expandFiles')
									: $_('recent.collapseFiles')}
							>
								<svg
									class="recent-col-caret"
									class:collapsed={filesCollapsed}
									viewBox="0 0 16 16"
									fill="none"
									stroke="currentColor"
									stroke-width="2"
									stroke-linecap="round"
									stroke-linejoin="round"
									aria-hidden="true"
								>
									<polyline points="4,6 8,10 12,6" />
								</svg>
							</button>
						{/if}
						<span class="recent-column-icon" aria-hidden="true">📄</span>
						<span class="recent-column-title">
							{$_('recent.files')} ({$recentFiles.length})
						</span>
						<button
							type="button"
							class="recent-star-toggle"
							class:active={filesStarred}
							aria-pressed={filesStarred}
							title={filesStarred ? $_('recent.removeGroup') : $_('recent.showAsGroup')}
							onclick={() => recentHistory.toggleGroup('files', $_('recent.files'))}
						>
							{#if filesStarred}★{:else}☆{/if}
						</button>
					</header>
					{#if !filesHidden}
						<div class="recent-rows">
							{#each visibleFiles as entry, i (entry.path)}
								<RecentItemRow
									entry={entry}
									rowId="fil-{i}"
									selected={selectedKey === normKey(entry.path)}
									missing={missingKeys.has(normKey(entry.path))}
									onSelect={handleSelect}
									onOpen={handleOpen}
									onRemove={handleRemove}
								/>
							{/each}
							{#if !$recentFiles.length}
								<div class="recent-empty">{$_('recent.emptyFiles')}</div>
							{:else if query && !filteredFiles.length}
								<div class="recent-empty">{$_('recent.noMatches')}</div>
							{/if}
						</div>
						{#if !query && hiddenFileCount > 0}
							<div class="recent-footer">
								<button
									id="recent-files-more"
									class="recent-more-link"
									onclick={() => openFull('files')}
								>
									{$_('recent.showMore', { values: { n: hiddenFileCount } })}
									<span class="recent-more-chevron" aria-hidden="true">›</span>
								</button>
							</div>
						{/if}
					{/if}
				</section>
			</div>
		</div>
	{/if}
</div>

<style>
	/* Hard-coded contrast tokens: theme --b2/--b3 proved invisible against the
	   light bg — light theme gets darker grays, dark theme lighter ones. */
	.recent-view {
		--recent-border: #9aa1ab;
		--recent-header: #d7dbe1;
	}

	:global([data-theme='dark']) .recent-view {
		--recent-border: #6b7280;
		--recent-header: #333941;
	}

	/* minmax(0,…) keeps long filenames truncating instead of blowing out the grid */
	/* stretch (grid default): both blocks share the tallest block's height */
	.recent-columns {
		display: grid;
		grid-template-columns: minmax(0, 1fr) minmax(0, 1fr);
		gap: 8px;
		align-items: stretch;
	}

	/* File-focused layout (after opening a file → P3 preview): ONE column,
	   folders collapsed on top, files full-width. align-items:start so the
	   collapsed folders block doesn't stretch to the files block's height. */
	.recent-columns.single {
		grid-template-columns: minmax(0, 1fr);
		align-items: start;
	}

	/* Flex column so rows fill the shared height and the footer anchors bottom */
	.recent-column {
		display: flex;
		flex-direction: column;
		border: 1px solid var(--recent-border);
		border-radius: 12px;
		background: hsl(var(--bc) / 0.06);
		overflow: hidden;
	}

	.recent-column-header {
		display: flex;
		align-items: center;
		gap: 6px;
		padding: 5px 8px;
		border-bottom: 1px solid var(--recent-border);
		background: var(--recent-header);
	}

	.recent-column-icon {
		flex: 0 0 auto;
		font-size: 1rem;
		line-height: 1;
	}

	.recent-column-title {
		font-size: 0.85rem;
		font-weight: 600;
		color: hsl(var(--bc) / 0.85);
		overflow: hidden;
		text-overflow: ellipsis;
		white-space: nowrap;
	}

	/* ★ link toggle — pinned to the header's RIGHT edge (margin-left:auto).
	   Filled + yellow when the Recent list is mirrored into the bookmarks bar. */
	.recent-star-toggle {
		margin-left: auto;
		flex: 0 0 auto;
		display: inline-flex;
		align-items: center;
		padding: 2px 4px;
		border-radius: 6px;
		font-size: 0.95rem;
		line-height: 1;
		color: hsl(var(--bc) / 0.45);
		cursor: pointer;
	}

	.recent-star-toggle:hover {
		background: hsl(var(--bc) / 0.1);
		color: hsl(var(--bc) / 0.9);
	}

	.recent-star-toggle.active {
		color: #eab308;
	}

	/* Section collapse chevron (fileFocus layout only) — sits at the header's
	   LEFT edge before the section icon; caret points down when expanded,
	   rotated right when collapsed */
	.recent-col-toggle {
		flex: 0 0 auto;
		display: inline-flex;
		align-items: center;
		padding: 2px;
		border-radius: 6px;
		color: hsl(var(--bc) / 0.6);
		cursor: pointer;
	}

	.recent-col-toggle:hover {
		background: hsl(var(--bc) / 0.1);
		color: hsl(var(--bc) / 0.9);
	}

	.recent-col-caret {
		width: 14px;
		height: 14px;
		transition: transform 0.12s ease;
	}

	.recent-col-caret.collapsed {
		transform: rotate(-90deg);
	}

	.recent-rows {
		display: flex;
		flex-direction: column;
		gap: 2px;
		padding: 3px;
		flex: 1 1 auto;
	}

	.recent-empty {
		padding: 18px 12px;
		text-align: center;
		font-size: 0.8rem;
		color: hsl(var(--bc) / 0.45);
	}

	.recent-footer {
		border-top: 1px solid var(--recent-border);
		background: var(--recent-header);
	}

	/* "Show N more ›" — accent link, left-aligned like the rows above it */
	.recent-more-link {
		display: flex;
		width: 100%;
		align-items: center;
		justify-content: flex-start;
		gap: 4px;
		padding: 5px 8px;
		font-size: 0.8rem;
		color: hsl(var(--p));
		cursor: pointer;
	}

	.recent-more-link:hover {
		text-decoration: underline;
	}

	.recent-more-chevron {
		font-size: 1rem;
		line-height: 1;
		transition: transform 0.12s ease;
	}

	.recent-more-link:hover .recent-more-chevron {
		transform: translateX(2px);
	}
</style>
