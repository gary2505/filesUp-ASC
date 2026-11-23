<!--
FILE: src/lib/P2/recent-full.svelte
USED BY: src/lib/P2/recent-view.svelte ("Show N more ›" link opens this screen)
PURPOSE: Full Recent list — both sections (folders + files) expanded to the full
	stored history (up to 50 each) as compact single-line rows, with its own
	search, sort (Last opened / Name), list/grid view toggle, per-section
	"Collapse to top 10" link, and a back button returning to the overview.
TRIGGER: Rendered by recent-view.svelte when showFull is true (Esc/← goes back).
EVENT FLOW: row interactions reuse the parent's handlers (select/open/remove);
	back → onBack; search/sort/view are local visual state only.
FUNCTIONS: sortedList (sort copy), sectionCount/toggleSection, handleWindowKeydown
CRITICAL: Like the overview, this edits the Recent LISTS only — nothing on disk.
	The parent keeps owning validation/selection/removal so both screens stay in
	sync (missingKeys/selectedKey are passed down as props).
-->
<script lang="ts">
	import { onMount } from 'svelte';
	import { _ } from 'svelte-i18n';
	import Input from '$lib/ui/tpl/input.svelte';
	import IconButton from '$lib/ui/tpl/icon-btn.svelte';
	import {
		recentFolders,
		recentFiles,
		normKey,
		RECENT_MAX,
		type RecentEntry
	} from '$lib/recent/recent-history.service';
	import RecentItemRow from '$lib/P2/parts/recent-item-row.svelte';

	type Props = {
		/** Section whose "more" link opened this screen — scrolled into view */
		focus: 'folders' | 'files';
		/** Shared selection key from the overview (parent owns selection) */
		selectedKey: string | null;
		/** Paths that failed validate_paths in the parent ("Not found" tags) */
		missingKeys: Set<string>;
		onBack: () => void;
		onSelect: (entry: RecentEntry) => void;
		onOpen: (entry: RecentEntry) => void;
		onRemove: (entry: RecentEntry) => void;
	};
	let {
		focus,
		selectedKey,
		missingKeys,
		onBack,
		onSelect,
		onOpen,
		onRemove
	}: Props = $props();

	const TOP_COUNT = 10;

	let searchQuery = $state('');
	let sortBy: 'opened' | 'name' = $state('opened');
	let viewMode: 'list' | 'grid' = $state('list');
	let foldersCollapsed = $state(false);
	let filesCollapsed = $state(false);

	// ─── Derived lists ─────────────────────────────────────────────────────────
	const query = $derived(searchQuery.trim().toLowerCase());
	const filteredFolders = $derived(
		query ? $recentFolders.filter((e) => e.name.toLowerCase().includes(query)) : $recentFolders
	);
	const filteredFiles = $derived(
		query ? $recentFiles.filter((e) => e.name.toLowerCase().includes(query)) : $recentFiles
	);
	const visibleFolders = $derived(
		sortedList(filteredFolders).slice(0, foldersCollapsed ? TOP_COUNT : RECENT_MAX)
	);
	const visibleFiles = $derived(
		sortedList(filteredFiles).slice(0, filesCollapsed ? TOP_COUNT : RECENT_MAX)
	);
	const hiddenFolderCount = $derived(Math.max(0, filteredFolders.length - TOP_COUNT));
	const hiddenFileCount = $derived(Math.max(0, filteredFiles.length - TOP_COUNT));

	/** Sort copy — stores stay newest-first ('opened' is the stored order) */
	function sortedList(list: RecentEntry[]): RecentEntry[] {
		if (sortBy === 'name') return [...list].sort((a, b) => a.name.localeCompare(b.name));
		return list;
	}

	// Scroll the section that triggered this screen into view once on mount
	onMount(() => {
		document.getElementById(`recent-full-${focus}`)?.scrollIntoView({ block: 'start' });
	});

	function handleWindowKeydown(e: KeyboardEvent) {
		if (e.key !== 'Escape') return;
		if (query) searchQuery = '';
		else onBack();
	}
</script>

<svelte:window onkeydown={handleWindowKeydown} />

<div class="flex h-full flex-col bg-base-100">
	<!-- Header: back + title/subtitle + search + sort + view toggle -->
	<div class="flex flex-wrap items-center gap-3 border-b border-base-300 px-4 py-3">
		<IconButton
			id="recent-full-back"
			label={$_('recent.back')}
			title={$_('recent.back')}
			class="shrink-0"
			onclick={onBack}
		>
			<svg class="h-4 w-4" viewBox="0 0 20 20" fill="currentColor" aria-hidden="true">
				<path
					fill-rule="evenodd"
					d="M12.707 5.293a1 1 0 010 1.414L9.414 10l3.293 3.293a1 1 0 01-1.414 1.414l-4-4a1 1 0 010-1.414l4-4a1 1 0 011.414 0z"
					clip-rule="evenodd"
				/>
			</svg>
		</IconButton>

		<div class="min-w-0 flex-1">
			<div class="flex items-center gap-2">
				<span class="text-xl leading-none" aria-hidden="true">🕒</span>
				<h3 class="truncate text-lg font-semibold">{$_('recent.title')}</h3>
			</div>
			<p class="truncate text-xs text-base-content/60">{$_('recent.subtitle')}</p>
		</div>

		<div class="flex min-w-0 flex-wrap items-center justify-end gap-2">
			<div class="w-56 max-w-full">
				<Input
					id="recent-full-search"
					type="search"
					placeholder={$_('recent.search')}
					ariaLabel={$_('recent.search')}
					bind:value={searchQuery}
				/>
			</div>

			<!-- Native <details> dropdown: no focus-within trap, no JS state -->
			<details class="dropdown dropdown-end">
				<summary class="btn btn-ghost btn-sm min-w-0 gap-1 text-base-content/70">
					<span class="hidden sm:inline">{$_('recent.sortBy')}:</span>
					<span class="font-medium">
						{sortBy === 'opened' ? $_('recent.sortLastOpened') : $_('recent.sortName')}
					</span>
					<svg class="h-3 w-3" viewBox="0 0 20 20" fill="currentColor" aria-hidden="true">
						<path
							fill-rule="evenodd"
							d="M5.293 7.293a1 1 0 011.414 0L10 10.586l3.293-3.293a1 1 0 111.414 1.414l-4 4a1 1 0 01-1.414 0l-4-4a1 1 0 010-1.414z"
							clip-rule="evenodd"
						/>
					</svg>
				</summary>
				<ul class="menu dropdown-content z-50 rounded-box border border-base-300 bg-base-100 p-1 shadow-lg">
					<li>
						<button
							class:list={[{ active: sortBy === 'opened' }, 'text-sm']}
							onclick={(e) => {
								sortBy = 'opened';
								e.currentTarget.closest('details')?.removeAttribute('open');
							}}
						>
							{$_('recent.sortLastOpened')}
						</button>
					</li>
					<li>
						<button
							class:list={[{ active: sortBy === 'name' }, 'text-sm']}
							onclick={(e) => {
								sortBy = 'name';
								e.currentTarget.closest('details')?.removeAttribute('open');
							}}
						>
							{$_('recent.sortName')}
						</button>
					</li>
				</ul>
			</details>

			<div class="flex shrink-0 items-center gap-1">
				<IconButton
					id="recent-full-view-list"
					label={$_('recent.listView')}
					title={$_('recent.listView')}
					class={viewMode === 'list' ? 'bg-primary/15 border-primary/40 text-primary' : ''}
					onclick={() => (viewMode = 'list')}
				>
					<svg class="h-4 w-4" viewBox="0 0 20 20" fill="currentColor" aria-hidden="true">
						<path
							fill-rule="evenodd"
							d="M3 5a1 1 0 011-1h12a1 1 0 110 2H4a1 1 0 01-1-1zm0 5a1 1 0 011-1h12a1 1 0 110 2H4a1 1 0 01-1-1zm0 5a1 1 0 011-1h12a1 1 0 110 2H4a1 1 0 01-1-1z"
							clip-rule="evenodd"
						/>
					</svg>
				</IconButton>
				<IconButton
					id="recent-full-view-grid"
					label={$_('recent.gridView')}
					title={$_('recent.gridView')}
					class={viewMode === 'grid' ? 'bg-primary/15 border-primary/40 text-primary' : ''}
					onclick={() => (viewMode = 'grid')}
				>
					<svg class="h-4 w-4" viewBox="0 0 20 20" fill="currentColor" aria-hidden="true">
						<path
							fill-rule="evenodd"
							d="M3 4a1 1 0 011-1h4a1 1 0 011 1v4a1 1 0 01-1 1H4a1 1 0 01-1-1V4zm8 0a1 1 0 011-1h4a1 1 0 011 1v4a1 1 0 01-1 1h-4a1 1 0 01-1-1V4zM3 12a1 1 0 011-1h4a1 1 0 011 1v4a1 1 0 01-1 1H4a1 1 0 01-1-1v-4zm8 0a1 1 0 011-1h4a1 1 0 011 1v4a1 1 0 01-1 1h-4a1 1 0 01-1-1v-4z"
							clip-rule="evenodd"
						/>
					</svg>
				</IconButton>
			</div>
		</div>
	</div>

	<!-- Stacked full-width sections -->
	<div class="flex-1 overflow-y-auto">
		<!-- Recent Folders -->
		<section id="recent-full-folders" class="full-section" aria-label={$_('recent.folders')}>
			<header class="full-section-header">
				<span aria-hidden="true">📁</span>
				<span class="full-section-title">
					{$_('recent.folders')} ({filteredFolders.length})
				</span>
				{#if !query && hiddenFolderCount > 0}
					<button
						id="recent-full-folders-toggle"
						class="full-section-link"
						onclick={() => (foldersCollapsed = !foldersCollapsed)}
					>
						{#if foldersCollapsed}
							{$_('recent.showMore', { values: { n: hiddenFolderCount } })}
						{:else}
							<span class="full-section-caret" aria-hidden="true">⌃</span>
							{$_('recent.collapse')}
						{/if}
					</button>
				{/if}
			</header>
			<!-- Static class + class: directive — class:list hides the selector from the
			     CSS scanner and Svelte prunes .full-rows/.full-rows.grid styles -->
			<div class="full-rows" class:grid={viewMode === 'grid'}>
				{#each visibleFolders as entry, i (entry.path)}
					<RecentItemRow
						entry={entry}
						rowId="ffld-{i}"
						variant={viewMode === 'grid' ? 'card' : 'line'}
						selected={selectedKey === normKey(entry.path)}
						missing={missingKeys.has(normKey(entry.path))}
						{onSelect}
						{onOpen}
						{onRemove}
					/>
				{/each}
				{#if !filteredFolders.length}
					<div class="full-empty">
						{query ? $_('recent.noMatches') : $_('recent.emptyFolders')}
					</div>
				{/if}
			</div>
		</section>

		<!-- Recent Files -->
		<section id="recent-full-files" class="full-section" aria-label={$_('recent.files')}>
			<header class="full-section-header">
				<span aria-hidden="true">📄</span>
				<span class="full-section-title">
					{$_('recent.files')} ({filteredFiles.length})
				</span>
				{#if !query && hiddenFileCount > 0}
					<button
						id="recent-full-files-toggle"
						class="full-section-link"
						onclick={() => (filesCollapsed = !filesCollapsed)}
					>
						{#if filesCollapsed}
							{$_('recent.showMore', { values: { n: hiddenFileCount } })}
						{:else}
							<span class="full-section-caret" aria-hidden="true">⌃</span>
							{$_('recent.collapse')}
						{/if}
					</button>
				{/if}
			</header>
			<!-- Static class + class: directive — class:list hides the selector from the
			     CSS scanner and Svelte prunes .full-rows/.full-rows.grid styles -->
			<div class="full-rows" class:grid={viewMode === 'grid'}>
				{#each visibleFiles as entry, i (entry.path)}
					<RecentItemRow
						entry={entry}
						rowId="ffil-{i}"
						variant={viewMode === 'grid' ? 'card' : 'line'}
						selected={selectedKey === normKey(entry.path)}
						missing={missingKeys.has(normKey(entry.path))}
						{onSelect}
						{onOpen}
						{onRemove}
					/>
				{/each}
				{#if !filteredFiles.length}
					<div class="full-empty">{query ? $_('recent.noMatches') : $_('recent.emptyFiles')}</div>
				{/if}
			</div>
		</section>
	</div>
</div>

<style>
	/* Bordered section bands — pale primary tint headers like the design
	   (--bc alpha borders — --b3 was invisible in the light theme) */
	.full-section {
		border-bottom: 1px solid hsl(var(--bc) / 0.14);
	}

	.full-section:last-child {
		border-bottom: 0;
	}

	.full-section-header {
		display: flex;
		align-items: center;
		gap: 8px;
		padding: 8px 16px;
		background: hsl(var(--p) / 0.1);
		border-bottom: 1px solid hsl(var(--bc) / 0.14);
		position: sticky;
		top: 0;
		z-index: 1;
	}

	.full-section-title {
		font-size: 0.85rem;
		font-weight: 600;
		color: hsl(var(--bc) / 0.85);
		overflow: hidden;
		text-overflow: ellipsis;
		white-space: nowrap;
	}

	.full-section-link {
		margin-left: auto;
		display: flex;
		align-items: center;
		gap: 4px;
		flex: 0 0 auto;
		font-size: 0.78rem;
		color: hsl(var(--p));
		cursor: pointer;
	}

	.full-section-link:hover {
		text-decoration: underline;
	}

	.full-section-caret {
		font-size: 0.85rem;
		line-height: 1;
	}

	.full-rows {
		display: flex;
		flex-direction: column;
		gap: 2px;
		padding: 5px 10px 7px;
	}

	/* Grid view: same rows as responsive cards */
	.full-rows.grid {
		display: grid;
		grid-template-columns: repeat(auto-fill, minmax(300px, 1fr));
		align-items: start;
	}

	.full-empty {
		padding: 18px 12px;
		text-align: center;
		font-size: 0.8rem;
		color: hsl(var(--bc) / 0.45);
	}
</style>
