<script lang="ts">
	import { onDestroy, onMount, untrack, type ComponentProps } from 'svelte';
	import { SvelteMap } from 'svelte/reactivity';
	import { recentFiles } from '$lib/recent/recent-history.service';
	import { bookmarkGroupsStore } from '$lib/features/bookmarks/bookmarks-groups-store';
	import { bookmarksStore } from '$lib/features/bookmarks/bookmarks-store';
	import { statusBarActions } from '$lib/features/statusbar/statusbar.store';
	import { pairProblem } from '$lib/compare-v1/service';
	import { basenameOf } from '$lib/global-search-v1/path-utils';
	import { extOf } from '$lib/P3/Preview/filetypes';
	import { SearchScheduler, type SearchInput } from '$lib/global-search-v1/search-schedule';
	import { pickFolder, readPickerDirectory, type PickerDirectory } from '$lib/tauri/file-picker';
	import { normalizePathId, pathEq } from '$lib/shared/path-id';
	import { copyToClipboard } from '$lib/shared/copyPathUtils';
	import { notifyHint } from '$lib/shared/ui/notify';
	import { PREVIEW_TRASH_ITEM_MISSING } from '$lib/features/delete/delete-router';
	import { acceptPreviewDrag, getDragPaths } from '$lib/folderTree/parts/drag-drop';
	import ArrowBtn from '$lib/ui/tpl/arrow-btn.svelte';
	import Input from '$lib/ui/tpl/input.svelte';
	import Select from '$lib/ui/tpl/select.svelte';
	import Scrollbar from '$lib/ui/tpl/scrollbar.svelte';
	import Tabs from '$lib/ui/tpl/tabs.svelte';
	import Button from '$lib/ui/tpl/button.svelte';
	import IconButton from '$lib/ui/tpl/icon-btn.svelte';
	import Popup from '$lib/ui/tpl/popup.svelte';
	import { tFallback as uiText } from '$lib/features/languages/i18n';
	import UndoRedoIcon from '$lib/ui/icons/undo-redo.svelte';
	import DropZone from '$lib/home-page/homepage-v1-0/drop-zone.svelte';
	import Locations from './locations.svelte';
	import Results from './results.svelte';
	import Commands from './commands.svelte';
	import FileDetails from './file-details.svelte';
	import FilterBar from './filter-bar.svelte';
	import Glyph from './glyph.svelte';
	import DraftEditor from './draft-editor.svelte';
	import { documentDrafts, type DocumentDraft } from './drafts.svelte';
	import { documentTrash } from './trash.svelte';
	import { folderLabel } from './grid-labels';
	import type { DocumentPreviewTarget } from '../documents/open';
	import {
		ALL_DRIVES, CONFIGURED, documentExtensions, documentFormat, loadPreferences, matchesFilter, savePreferences,
		uniquePaths, type DocumentRow, type FolderRow, type Location
	} from './model';
	import { documentSearchPath, documentStats, findDocuments, loadDrives, loadLocations, pickDocuments, revealDocument, type DocumentStats } from './service';

	let { explorerPath, dragged = false, canBack, onback, onopen, oncompare, ondropfiles }: {
		explorerPath: string;
		dragged?: boolean;
		canBack: boolean;
		onback: () => void;
		onopen: (paths: string[], isCurrent: () => boolean, target?: DocumentPreviewTarget) => Promise<void>;
		oncompare: (left: string, right: string, isCurrent: () => boolean) => Promise<void>;
		ondropfiles: (paths: string[]) => void;
	} = $props();

	type Tab = ComponentProps<typeof Tabs>['tabs'][number];
	const builtInTabs: Tab[] = [
		{ id: 'recent', label: 'Recent', icon: recentIcon, closable: false },
		{ id: 'favorites', label: 'Favorites', icon: favoritesIcon, closable: false },
		{ id: 'documents', label: 'Documents', icon: folderIcon, alwaysShowClose: true },
		{ id: 'downloads', label: 'Downloads', icon: downloadsIcon, alwaysShowClose: true },
		{ id: 'onedrive', label: 'OneDrive', icon: oneDriveIcon, alwaysShowClose: true },
		{ id: 'this-pc', label: 'This PC', icon: pcIcon, alwaysShowClose: true }
	];
	const CURRENT_TAB = 'current-tab';
	const folderId = (path: string) => 'folder-' + encodeURIComponent(normalizePathId(path));
	const pickerFilter = { kind: 'documents', extensions: documentExtensions('all'), documentLibrary: true } as const;
	const id = $props.id();
	const lifespan = new AbortController();
	const isCurrent = () => !lifespan.signal.aborted;
	let preferences = $state(loadPreferences());
	let defaults = $state.raw<Location[]>([]);
	let locationsReady = $state(false);
	let locationsError = $state(false);
	let drives = $state.raw<Location[]>();
	let drivesError = $state(false);
	let directory = $state.raw<PickerDirectory>();
	let directoryError = $state(false);
	let visited = $state<string[]>([]);
	let favoriteGroupId = $state<string>();
	let tabScope = $state(CURRENT_TAB);
	let query = $state('');
	let content = $state(true);
	let rows = $state.raw<DocumentRow[]>([]);
	let stats = $state.raw(new Map<string, DocumentStats | null>());
	let selected = $state('');
	const checked = new SvelteMap<string, string>();
	const compareProblem = $derived.by(() => {
		if (checked.size !== 2) return null;
		const [left, right] = checked.values();
		return pairProblem(left, right);
	});
	let status = $state('');
	let error = $state('');
	let busy = $state(false);
	let pendingClose = $state.raw<DocumentDraft>();
	let confirmingClose = $state(false);
	let submittedSearch = false;
	let appliedTrashChange = documentTrash.change;
	const nextRestore = $derived(documentTrash.next);
	const activeDraft = $derived(documentDrafts.tabs.find(({ id }) => id === documentDrafts.active));
	const editorTabs = $derived<Tab[]>([
		{ id: 'library', label: $uiText('ui.documents.library', 'Library'), closable: false },
		...documentDrafts.tabs.map((tab) => ({
			id: tab.id, label: tab.name, title: tab.templatePath ?? tab.format.toUpperCase()
		}))
	]);

	const added = $derived(uniquePaths(preferences.folders.map((path) => ({
		path, label: basenameOf(path.replace(/[/\\]+$/, '')) || path
	}))));
	const folders = $derived([...defaults, ...added]);
	const locations = $derived(uniquePaths(folders));
	const bookmarks = $derived(uniquePaths(defaults.filter(({ pinned }) => pinned)));
	const defaultRootsForTab = (tabId: string) => uniquePaths(defaults.filter(({ tab }) => tab === tabId));
	const orderedTabs = $derived.by<Tab[]>(() => {
		const items = new Map(builtInTabs.map((tab) => {
			const title = defaultRootsForTab(tab.id).map(({ path }) => path).join('\n') || undefined;
			return [tab.id, { ...tab, title }] as const;
		}));
		for (const { path, label } of added) {
			const tabId = folderId(path);
			items.set(tabId, { id: tabId, label, shortLabel: folderLabel(label), title: path, icon: folderIcon });
		}
		const order = new Set([...preferences.tabOrder, ...items.keys()]);
		return [...order].flatMap((tabId) => items.get(tabId) ?? []);
	});
	const tabs = $derived(orderedTabs.filter(({ id }) => !preferences.closedLocations.includes(id)));
	const library = $derived(tabs.some(({ id }) => id === preferences.activeTab) ? preferences.activeTab : 'recent');
	const canRestoreLocations = $derived(preferences.closedLocations.length > 0);
	const canRecloseLocations = $derived(!canRestoreLocations && preferences.restoredLocations.length > 0);
	const activeTab = $derived(tabs.find((tab) => tab.id === library));
	const showingRecent = $derived(library === 'recent');
	const showingFavorites = $derived(library === 'favorites');
	const browsing = $derived(!showingRecent && (!showingFavorites || visited.length > 0));
	const activeFolder = $derived(added.find(({ path }) => folderId(path) === library));
	const roots = $derived(library === 'this-pc' ? drives ?? [] : activeFolder ? [activeFolder] :
		defaultRootsForTab(library));
	const directoryPath = $derived(visited.at(-1) ?? (roots.length === 1 && library !== 'this-pc' ? roots[0].path : ''));
	const viewReady = $derived(library === 'this-pc' ? !!drives || drivesError : !!activeFolder || showingFavorites || locationsReady);
	const usesTabScope = $derived(showingRecent || browsing);
	const scope = $derived(usesTabScope ? tabScope : preferences.scope);
	const searchingRecent = $derived(showingRecent && scope === CURRENT_TAB);
	const favorites = $derived(new Set(preferences.favorites.map((path) => normalizePathId(path))));
	const favoriteGroup = $derived(showingFavorites ? $bookmarkGroupsStore.find(({ id }) => id === favoriteGroupId) : undefined);
	const upDestination = $derived.by(() => {
		const parent = visited.at(-2);
		if (parent) return basenameOf(parent.replace(/[/\\]+$/, '')) || parent;
		if (visited.length) return favoriteGroup?.name ?? activeTab?.label;
		return favoriteGroup ? activeTab?.label : undefined;
	});
	const bookmarkItems = $derived((favoriteGroup?.items ?? $bookmarksStore.filter(({ hidden }) => !hidden))
		.filter(({ type, path }) => type !== 'SEPARATOR' && Boolean(path)));
	const locationOptions = $derived([
		...(usesTabScope ? [{ value: CURRENT_TAB, label: activeTab?.label ?? 'Current tab' }] : []),
		{ value: CONFIGURED, label: 'All configured locations' },
		...locations.map(({ path, label }) => ({ value: normalizePathId(path), label })),
		...(bookmarks.length ? [{ value: 'bookmarks', label: 'Bookmarks' }] : []),
		{ value: ALL_DRIVES, label: 'This PC (all drives)' }
	]);
	const scopedLocations = $derived(searchingRecent ? [] : scope === CURRENT_TAB ? directoryPath ? [{ path: directoryPath, label: directoryPath }] : roots :
		scope === CONFIGURED ? locations : scope === 'bookmarks' ? bookmarks :
		locations.filter(({ path }) => normalizePathId(path) === scope));
	const exactPath = $derived(documentSearchPath(query));
	const searchReady = $derived(Boolean(exactPath) || searchingRecent || (scope === CURRENT_TAB ? viewReady : locationsReady || scope === ALL_DRIVES));
	const searching = $derived(Boolean(query.trim()));
	const favoriteFolders = $derived<FolderRow[]>(showingFavorites && !browsing && !searching ? [
		...(favoriteGroup ? [] : $bookmarkGroupsStore.map(({ id, name }) => ({ id: 'group-' + id, name }))),
		...bookmarkItems.filter(({ isDir }) => isDir).map(({ id, path, name }) => ({ id: 'item-' + id, path, name }))
	] : []);
	const input = $derived<SearchInput>({
		query: query.trim(), names: true, text: content && searching && !exactPath
	});
	const historyRows = $derived.by<DocumentRow[]>(() => {
		const opened = $recentFiles.map(({ path, name }) => ({ path, name }));
		const files = showingFavorites
			? uniquePaths([...bookmarkItems.filter(({ isDir }) => !isDir), ...(favoriteGroup ? [] : [
				...opened.filter(({ path }) => favorites.has(normalizePathId(path))),
				...preferences.favorites.map((path) => ({ path, name: basenameOf(path) }))
			])])
			: opened.filter(({ path }) => documentFormat(path) || favorites.has(normalizePathId(path)));
		return preferences.filter === 'all' ? files : files.filter(({ path }) => matchesFilter(path, preferences.filter));
	});
	const recentSearchRows = $derived(searchingRecent && !exactPath ? historyRows : undefined);
	const folderRows = $derived((directory?.entries ?? []).filter(({ is_directory, path }) =>
		!is_directory && (preferences.filter === 'all' || matchesFilter(path, preferences.filter))));
	const subfolders = $derived(directoryPath
		? (directory?.entries ?? []).filter(({ is_directory }) => is_directory).map(({ path, name }) => ({ path, label: name }))
		: roots);
	const listing = $derived<DocumentRow[]>(searching ? rows : browsing ? folderRows : historyRows);
	const visibleRows = $derived(listing.flatMap((row) => {
		const metadata = stats.get(normalizePathId(row.path));
		return metadata === null ? [] : [{ ...row, ...metadata }];
	}));
	const selectedRow = $derived(visibleRows.find(({ path }) => normalizePathId(path) === normalizePathId(selected)));
	const pickerPath = $derived(directoryPath || (scopedLocations.length === 1 ? scopedLocations[0].path : explorerPath || null));

	const scheduler = new SearchScheduler({
		hold(hint) {
			status = hint ? `Type ${hint.min} characters or press Enter to search.` : '';
		},
		start(seq, branches, hint) {
			const controller = new AbortController();
			const searchingByPath = Boolean(exactPath);
			status = 'Searching…';
			void findDocuments(input.query, preferences.filter, scope, scopedLocations, branches, controller.signal, recentSearchRows)
				.then((result) => {
					if (scheduler.isStale(seq)) return;
					rows = result.rows;
					if (searchingByPath && !rows.length) status = 'No accessible file at this path.';
					else if (!result.scopes) status = 'No folders are available in this search location.';
					else if (result.failed === result.scopes) status = 'Could not search this location.';
					else {
						const count = rows.length === 1 ? '1 document found.' : `${rows.length} documents found.`;
						status = [count, result.failed ? 'Some searches could not finish.' : '',
							result.incomplete ? 'Some results or file contents were skipped.' : '',
							hint ? 'Press Enter to include content matches.' : ''].filter(Boolean).join(' ');
					}
				}).catch(() => {
					if (!scheduler.isStale(seq)) status = searchingByPath ? 'Could not look up this file path.' : 'Could not search this location.';
				}).finally(() => scheduler.finish(seq));
			return [() => controller.abort()];
		}
	});

	$effect(() => savePreferences($state.snapshot(preferences)));
	$effect(() => {
		const request = input;
		const ready = searchReady;
		void [scopedLocations, scope, preferences.filter, recentSearchRows];
		untrack(() => {
			submittedSearch = false;
			rows = [];
			scheduler.stop();
			status = request.query ? 'Preparing search…' : '';
			if (ready) scheduler.schedule(request);
		});
	});
	$effect(() => {
		const change = documentTrash.change;
		if (!change || change === appliedTrashChange) return;
		appliedTrashChange = change;
		untrack(() => {
			const { path, removed } = change;
			const key = normalizePathId(path);
			const metadata = new Map(stats);
			if (removed) {
				metadata.set(key, null);
				checked.delete(key);
				if (pathEq(selected, path)) selected = '';
				rows = rows.filter((row) => !pathEq(row.path, path));
				if (directory) directory = { ...directory, entries: directory.entries.filter((entry) => !pathEq(entry.path, path)) };
			} else {
				metadata.delete(key);
			}
			stats = metadata;
			if (searching && searchReady) {
				scheduler.stop();
				if (submittedSearch) scheduler.runNow(input);
				else scheduler.schedule(input);
			}
		});
	});
	$effect(() => {
		if (library !== 'this-pc' || drives) return;
		const controller = new AbortController();
		drivesError = false;
		void loadDrives(controller.signal).then((entries) => {
			if (!controller.signal.aborted) drives = entries;
		}).catch(() => {
			if (!controller.signal.aborted) drivesError = true;
		});
		return () => controller.abort();
	});
	$effect(() => {
		const path = directoryPath;
		void documentTrash.change;
		untrack(() => { if (directory && !pathEq(directory.path, path)) directory = undefined; });
		directoryError = false;
		if (!path) return;
		const controller = new AbortController();
		void readPickerDirectory(path, pickerFilter, controller.signal).then((value) => {
			if (!controller.signal.aborted) directory = value;
		}).catch(() => {
			if (!controller.signal.aborted) directoryError = true;
		});
		return () => controller.abort();
	});
	$effect(() => {
		const paths = listing.filter(({ size }) => size == null).map(({ path }) => path);
		void documentTrash.change;
		const controller = new AbortController();
		if (paths.length) void documentStats(paths, controller.signal).then((value) => {
			if (controller.signal.aborted) return;
			stats = value;
			for (const key of checked.keys()) {
				if (value.get(key) === null) checked.delete(key);
			}
		}).catch(() => {});
		else stats = new Map();
		return () => controller.abort();
	});

	onMount(() => {
		if (!dragged && !activeDraft) focusSearch();
		void loadLocations(lifespan.signal).then((result) => {
			if (isCurrent()) defaults = result;
		}).catch(() => {
			if (isCurrent()) locationsError = true;
		}).finally(() => {
			if (isCurrent()) locationsReady = true;
		});
	});
	onDestroy(() => {
		lifespan.abort();
		scheduler.stop();
	});

	export function focusSearch(): boolean {
		const field = document.getElementById(`${id}-search`);
		field?.focus({ preventScroll: true });
		return !!field;
	}

	export function selectPreviewedFile(path: string) {
		const key = normalizePathId(path);
		const row = listing.find((file) => normalizePathId(file.path) === key);
		if (row) selected = row.path;
	}

	async function run(action: () => Promise<void>, failure: string) {
		if (busy) return;
		busy = true;
		error = '';
		try {
			await action();
		} catch (cause) {
			if (isCurrent()) {
				const reason = cause instanceof Error ? cause.message : typeof cause === 'string' ? cause : '';
				error = reason ? `${failure} ${reason}` : failure;
			}
		} finally {
			if (isCurrent()) busy = false;
		}
	}

	function openRow(path: string, target: DocumentPreviewTarget) {
		void run(() => onopen([path], isCurrent, target), 'Could not open the selected file.');
	}

	function openInPreviewPanel(path: string) {
		openRow(path, 'panel');
	}

	function setChecked(path: string, checkedNow: boolean) {
		const key = normalizePathId(path);
		if (checkedNow) checked.set(key, path);
		else checked.delete(key);
	}

	function compareSelected() {
		if (checked.size !== 2) return;
		const [left, right] = checked.values();
		if (compareProblem) {
			notifyHint({ messageKey: `diff.error.${compareProblem}` });
			return;
		}
		void run(() => oncompare(left, right, isCurrent), 'Could not open Compare.');
	}

	function trashRow({ path, name }: DocumentRow) {
		return run(() => documentTrash.remove(path, name), $uiText('ui.documents.recycle_failed', 'Could not move the file to the Recycle Bin.'));
	}

	function restoreRow() {
		return run(async () => {
			try {
				await documentTrash.undo();
			} catch (cause) {
				if (cause !== PREVIEW_TRASH_ITEM_MISSING) throw cause;
				if (isCurrent()) error = $uiText('ui.documents.recycle_missing', 'The file is no longer in the Recycle Bin.');
			}
		}, $uiText('ui.documents.restore_failed', 'Could not restore the file.'));
	}

	function showInExplorer(path: string) {
		void run(() => revealDocument(path, lifespan.signal), 'Could not show the file in Explorer.');
	}

	function copyPath(path: string) {
		void run(async () => {
			await copyToClipboard(path);
			if (isCurrent()) statusBarActions.setMessage('Path copied to clipboard', 'success', 3000);
		}, 'Could not copy the file path.');
	}

	function dropOnPage(event: DragEvent) {
		if (event.defaultPrevented) return;
		const paths = getDragPaths(event);
		if (!paths?.length) return;
		event.preventDefault();
		ondropfiles(paths);
	}

	export function pick() {
		return run(async () => {
			const paths = await pickDocuments(pickerPath, preferences.filter, lifespan.signal);
			if (paths.length && isCurrent()) {
				await onopen(paths, isCurrent, paths.length === 1 ? 'panel' : undefined);
			}
		}, 'Could not open the selected files.');
	}

	function create(format: string) {
		return run(() => documentDrafts.create(format), 'Could not create the document.');
	}

	async function finishDraft(tab: DocumentDraft, action: 'save' | 'discard', closeAfterSave = false, chooseFormat = false) {
		if (tab.locked) return;
		tab.locked = true;
		tab.error = '';
		try {
			const path = action === 'save' ? await tab.save(pickerPath, chooseFormat) : null;
			if (action === 'save' && !path) return;
			await documentDrafts.close(tab);
			confirmingClose = false;
			if (path && !closeAfterSave && isCurrent()) await onopen([path], isCurrent);
		} catch (cause) {
			const message = cause instanceof Error ? cause.message : String(cause);
			tab.error = message;
			if (!documentDrafts.tabs.includes(tab)) error = message;
		} finally {
			tab.locked = false;
		}
	}

	function closeDraft(tabId: string) {
		const tab = documentDrafts.tabs.find(({ id }) => id === tabId);
		if (!tab || tab.locked) return;
		if (!tab.modified) {
			void finishDraft(tab, 'discard');
			return;
		}
		pendingClose = tab;
		confirmingClose = true;
	}

	function fromTemplate() {
		return run(async () => {
			const [path] = await pickDocuments(pickerPath, 'template', lifespan.signal);
			if (path && isCurrent()) await documentDrafts.create(extOf(basenameOf(path)), path);
		}, 'Could not create a document from the template.');
	}

	function selectTab(tabId: string) {
		if (preferences.activeTab === tabId) return;
		preferences.activeTab = tabId;
		visited = [];
		favoriteGroupId = undefined;
		tabScope = CURRENT_TAB;
		selected = '';
	}

	function enterFolder(path: string) {
		visited = [...visited, path];
		selected = '';
	}

	function openFavoriteFolder(folder: FolderRow) {
		if (folder.path) enterFolder(folder.path);
		else {
			favoriteGroupId = folder.id.slice('group-'.length);
			selected = '';
		}
	}

	export function goUp(): boolean {
		if (activeDraft || searching || !upDestination) return false;
		if (visited.length) visited = visited.slice(0, -1);
		else favoriteGroupId = undefined;
		selected = '';
		return true;
	}

	function addFolder() {
		return run(async () => {
			const path = await pickFolder(pickerPath);
			if (!path || !isCurrent()) return;
			const tabId = folderId(path);
			if (!added.some((folder) => folderId(folder.path) === tabId)) preferences.folders.push(path);
			query = '';
			selectTab(tabId);
		}, 'Could not add the folder.');
	}

	function closeTab(tabId: string) {
		const builtInTab = builtInTabs.find(({ id }) => id === tabId);
		if (builtInTab) {
			if (builtInTab.closable === false) return;
			preferences.closedLocations = [...preferences.closedLocations, tabId];
			preferences.restoredLocations = [];
			if (preferences.activeTab === tabId) selectTab('recent');
			return;
		}
		const folder = added.find(({ path }) => folderId(path) === tabId);
		if (!folder) return;
		preferences.folders = preferences.folders.filter((path) => folderId(path) !== tabId);
		preferences.tabOrder = preferences.tabOrder.filter((id) => id !== tabId);
		const key = normalizePathId(folder.path);
		if (preferences.scope === key && !defaults.some(({ path }) => normalizePathId(path) === key)) preferences.scope = CONFIGURED;
		if (preferences.activeTab === tabId) selectTab('recent');
	}

	function reorderTabs(order: string[]) {
		const moved = order.values();
		preferences.tabOrder = orderedTabs.map(({ id }) => preferences.closedLocations.includes(id) ? id : moved.next().value ?? id);
	}

	function toggleLocationTabs() {
		if (canRestoreLocations) {
			preferences.restoredLocations = [...preferences.closedLocations];
			preferences.closedLocations = [];
		} else if (canRecloseLocations) {
			preferences.closedLocations = [...preferences.restoredLocations];
			preferences.restoredLocations = [];
			if (preferences.closedLocations.includes(preferences.activeTab)) selectTab('recent');
		}
	}

	function toggleFavorite(path: string) {
		const key = normalizePathId(path);
		preferences.favorites = favorites.has(key)
			? preferences.favorites.filter((favorite) => normalizePathId(favorite) !== key)
			: [path, ...preferences.favorites];
	}
</script>

{#snippet commands()}
	<Commands {busy} filter={preferences.filter} onpick={pick} oncreate={create}
		oncompare={!activeDraft && checked.size === 2 ? compareSelected : undefined}
		compareTooltip={compareProblem === 'extension' ? $uiText('errors.diff.extension', 'Please select files with the same extension.') : undefined}
		ontemplate={fromTemplate} defaultType={preferences.defaultType} ondefault={(type) => preferences.defaultType = type} />
{/snippet}

{#snippet recentIcon()}<Glyph name="recent" />{/snippet}
{#snippet favoritesIcon()}<Glyph name="favorites" />{/snippet}
{#snippet folderIcon()}<Glyph name="folder" />{/snippet}
{#snippet downloadsIcon()}<Glyph name="downloads" />{/snippet}
{#snippet oneDriveIcon()}<Glyph name="onedrive" />{/snippet}
{#snippet pcIcon()}<Glyph name="this-pc" />{/snippet}
{#snippet undoRedoIcon()}<UndoRedoIcon redo={canRecloseLocations} />{/snippet}

<section aria-label="Documents" class="docs-page flex h-full min-h-0 flex-col">
{#if documentDrafts.tabs.length}
	<div class="min-w-0 border-b border-base-300 bg-base-100 text-base-content">
		<Tabs id={id + '-editors'} tabs={editorTabs} activeTabId={activeDraft?.id ?? 'library'}
			onSelectTab={(tabId) => documentDrafts.select(tabId === 'library' ? null : tabId)} onCloseTab={closeDraft}
			onReorderTabs={(ids) => documentDrafts.reorder(ids.filter((tabId) => tabId !== 'library'))} />
	</div>
{/if}
{#if documentDrafts.error}<p class="px-3 py-2 text-sm text-error" role="alert">{documentDrafts.error}</p>{/if}
{#if activeDraft}
	<div class="px-3 py-2">{@render commands()}</div>
	{#if error}<p class="px-3 text-sm text-error" role="alert">{error}</p>{/if}
	{#key activeDraft.id}
		<DraftEditor tab={activeDraft} onsave={(chooseFormat) => activeDraft && void finishDraft(activeDraft, 'save', false, chooseFormat)} />
	{/key}
{:else}
<Scrollbar id={id + '-page'} as="section" ariaLabel="Document library" class="min-h-0 flex-1" x={false}>
	<div class="docs-home" role="presentation" ondragover={acceptPreviewDrag} ondrop={dropOnPage}>
		<header class="docs-hero">
			<div class="min-w-0 space-y-3">
				<div class="flex items-center gap-4">
					{#if canBack}
						<ArrowBtn id={id + '-back'} label="Go back" title="Go back (Alt+Left)" aria-keyshortcuts="Alt+ArrowLeft"
							direction="left" onclick={onback} />
					{/if}
					<span class="shrink-0 text-6xl sm:text-[5.45rem]"><Glyph name="documents" /></span>
					<div>
						<h1 class="text-3xl font-bold leading-tight tracking-tight sm:text-[2.5rem]">Documents</h1>
						<p class="mt-1">Find, open, create, and edit your documents</p>
					</div>
				</div>
				{@render commands()}
			</div>

			<form class="docs-search-form space-y-3" onsubmit={(event) => {
				event.preventDefault();
				if (searchReady) {
					submittedSearch = true;
					scheduler.runNow(input);
				}
			}}>
				<div class="docs-search docs-surface">
					<span class="text-2xl text-[var(--docs-icon)]"><Glyph name="search" /></span>
					<div class="min-w-0 flex-1">
						<Input id={id + '-search'} type="search" ariaLabel="Find documents" placeholder="Search by name, content, or full path…" bind:value={query} borderless />
					</div>
					<kbd class="kbd kbd-sm hidden shrink-0 sm:inline-flex">Ctrl + F</kbd>
				</div>
				<FilterBar value={preferences.filter} onchange={(filter) => preferences.filter = filter} />
				{#if searching && !exactPath}
					<div class="flex flex-wrap items-center gap-2 text-xs">
						<span>Search in</span>
						<Select id={id + '-scope'} size="sm" ariaLabel="Search location" items={locationOptions}
							placeholder={locationsReady ? 'Unavailable location' : 'Loading locations…'} value={scope}
							onchange={(next) => { if (usesTabScope) tabScope = next; else preferences.scope = next; }}
							class="min-w-[11rem] max-w-full" />
						<label class="flex cursor-pointer items-center gap-1.5" title="Search readable file contents up to 8 MB per file">
							<input class="checkbox checkbox-xs checkbox-primary" type="checkbox" bind:checked={content} /> Include file contents
						</label>
					</div>
				{/if}
			</form>
		</header>

		{#if dragged}<DropZone label="Drag and drop documents here" onfiles={ondropfiles} />{/if}
		{#if error}<p class="text-sm text-error" role="alert">{error}</p>{/if}
		{#if locationsError}<p class="text-xs text-base-content/70" role="status">Could not load the default search locations.</p>{/if}

		<div class="docs-library-layout">
			<section aria-label="Document library" class="docs-surface docs-library">
				<div class="docs-library-tabs">
					<Tabs id={id + '-library'} {tabs} activeTabId={library} showClose={false} showOverflowClose
						addTabLabelKey="system.add_folder" onAddTab={addFolder} onSelectTab={selectTab}
						trailingActions={[{
							id: 'restore-locations',
							label: canRecloseLocations ? 'Redo closing location tabs' : 'Undo closing location tabs',
							icon: undoRedoIcon,
							action: toggleLocationTabs,
							disabled: !canRestoreLocations && !canRecloseLocations
						}]}
						onCloseTab={closeTab} onReorderTabs={reorderTabs} />
				</div>
				{#if !searching && (browsing || favoriteGroup)}
					<Locations path={directoryPath || favoriteGroup?.name || ''} folders={subfolders}
						{upDestination} onup={goUp} onfolder={enterFolder} />
				{/if}
				{#if searching}<p class="mb-2 text-sm text-base-content/75" role="status">{status}</p>{/if}
				<div class:hidden={!visibleRows.length && !favoriteFolders.length}>
					<Results rows={visibleRows} folders={favoriteFolders} label={searching ? 'Document search results' : 'Document library'} {selected} {favorites}
						busy={busy || documentTrash.busy} ontrash={trashRow}
						{checked} oncheck={setChecked}
						onselect={(path) => selected = path} onopen={openInPreviewPanel} ontoggle={toggleFavorite}
						onpreview={(path) => openRow(path, 'window')} onreveal={showInExplorer} oncopypath={copyPath}
						onfolder={openFavoriteFolder} />
				</div>
				{#if !visibleRows.length && !favoriteFolders.length && !searching && (!subfolders.length || !browsing)}
					<p class="px-3 py-10 text-center text-sm text-base-content/65" role="status">
						{#if browsing}
							{#if drivesError && library === 'this-pc'}Could not load drives.
							{:else if directoryError}Could not read this folder.
							{:else if !viewReady || (directoryPath && !directory)}Loading folders…
							{:else if !directoryPath}This location is unavailable.
							{:else}No matching documents in this folder.{/if}
						{:else if favoriteGroup}No matching items in this bookmark group.
						{:else if showingFavorites}Bookmarks and starred documents will appear here.
						{:else}Opened documents will appear here.{/if}
					</p>
				{/if}
				{#if nextRestore || (!selectedRow && visibleRows.length)}
					<div class="docs-hint">
						{#if !selectedRow && visibleRows.length}
							<span class="text-xl text-[var(--docs-accent)]"><Glyph name="info" /></span>
							<p>{$uiText('ui.documents.preview_hint', 'Select a document to preview and access quick actions.')}</p>
						{/if}
						{#if nextRestore}
							<IconButton id={id + '-restore-file'} class="ms-auto shrink-0 text-[var(--docs-icon)]"
								label={$uiText('ui.documents.restore_file', 'Restore {name}', { name: nextRestore.name })}
								disabled={busy || documentTrash.busy} onclick={restoreRow}>
								<UndoRedoIcon />
							</IconButton>
						{/if}
					</div>
				{/if}
			</section>
			{#if selectedRow}
				<FileDetails path={selectedRow.path} {busy} onopen={openInPreviewPanel} onreveal={showInExplorer} />
			{:else}
				<aside class="docs-surface docs-empty-preview" aria-label="Document preview">
					<span class="text-4xl opacity-45"><Glyph name="file" /></span>
					<p>Document preview</p>
				</aside>
			{/if}
		</div>
	</div>
</Scrollbar>
{/if}
</section>

{#if pendingClose}
	<Popup id={id + '-close-draft'} bind:open={confirmingClose}
		title={$uiText('ui.documents.draft_close_title', 'Save changes to {name}?', { name: pendingClose.name })}
		description={$uiText('ui.documents.draft_close_description', "Your changes will be lost if you don't save them.")}>
		{#if pendingClose.error}<p class="mb-2 text-sm text-error" role="alert">{pendingClose.error}</p>{/if}
		<div class="flex flex-wrap justify-end gap-2">
			<Button id={id + '-close-cancel'} disabled={pendingClose.locked}
				onclick={() => confirmingClose = false}>{$uiText('common.cancel', 'Cancel')}</Button>
			<Button id={id + '-close-discard'} disabled={pendingClose.locked}
				onclick={() => pendingClose && void finishDraft(pendingClose, 'discard')}>{$uiText('ui.documents.draft_dont_save', "Don't Save")}</Button>
			<Button id={id + '-close-save'} class="btn-primary" disabled={pendingClose.locked}
				onclick={() => pendingClose && void finishDraft(pendingClose, 'save', true)}>{$uiText('diff.toolbar.save', 'Save')}</Button>
		</div>
	</Popup>
{/if}

<style>
	:global(.docs-page) {
		--docs-accent: #005fe0;
		--docs-icon: #294575;
		--docs-border: #c9d7ed;
		--docs-panel: #f6f9ff;
		--docs-control: #fbfcff;
		--docs-tint: #e8effb;
		--docs-hover: #e0ecff;
		--docs-selected: #d2e3fc;
		--docs-focus: #c1d9fc;
		--docs-shadow: 0 2px 3px #233f7314;
		background: radial-gradient(ellipse at 100% 10%, #d9e8fd, transparent 70%), #edf3fc;
		color: #12213d;
	}
	:global([data-theme='dark'] .docs-page) {
		--docs-accent: #7bb5ff;
		--docs-icon: #a5c3ec;
		--docs-border: #374b68;
		--docs-panel: #182435;
		--docs-control: #1f2e43;
		--docs-tint: #22344d;
		--docs-hover: #2c476b;
		--docs-selected: #324f76;
		--docs-focus: #3b6090;
		--docs-shadow: 0 2px 3px #0003;
		background: radial-gradient(ellipse at 100% 10%, #263e60, transparent 70%), #141e2c;
		color: #ebf3ff;
	}
	.docs-home {
		box-sizing: border-box;
		display: flex;
		flex-direction: column;
		container-type: inline-size;
		gap: 1rem;
		min-height: 100%;
		padding: clamp(1rem, 2.2vw, 2.25rem);
	}
	.docs-hero {
		display: grid;
		grid-template-columns: minmax(0, 5fr) minmax(0, 7fr);
		align-items: start;
		gap: 1rem;
	}
	.docs-hero p { font-size: 1.05rem; }
	.docs-search-form {
		justify-self: end;
		min-width: 0;
		width: 100%;
		max-width: 49rem;
	}
	:global(.docs-page .docs-surface) {
		border: 1px solid var(--docs-border);
		border-radius: 1rem;
		background: var(--docs-panel);
	}
	.docs-search {
		display: flex;
		align-items: center;
		gap: 0.4rem;
		min-height: 3.55rem;
		padding: 0.18rem 0.75rem 0.18rem 1rem;
		box-shadow: var(--docs-shadow);
	}
	.docs-search:focus-within { outline: 2px solid var(--docs-accent); outline-offset: -1px; }
	.docs-search :global(input) { background: transparent; color: inherit; font-size: 1.05rem; }
	.docs-search :global(input::placeholder) { color: inherit; opacity: 0.73; }
	.docs-search :global(kbd) {
		border: 0;
		border-radius: 0.6rem;
		padding-inline: 0.5rem;
		background: var(--docs-tint);
		color: inherit;
		font-family: inherit;
	}
	:global(.docs-page .docs-button) {
		border: 1px solid var(--docs-border);
		border-radius: 0.75rem;
		background: var(--docs-control);
		color: inherit;
		box-shadow: var(--docs-shadow);
	}
	:global(.docs-page .docs-button:hover) { background: var(--docs-hover); border-color: var(--docs-border); }
	:global(.docs-page .docs-primary) {
		border-color: #0769e8;
		background: linear-gradient(#087aff, #0060df);
		color: #fff;
	}
	:global(.docs-page .docs-primary:hover) { background: #0055c6; border-color: #0055c6; }
	:global(.docs-page .docs-button:focus-visible) { outline: 2px solid var(--docs-accent); outline-offset: 2px; }
	.docs-library-layout {
		display: grid;
		flex: 1;
		grid-template-columns: minmax(0, 1fr) minmax(13.5rem, 25%);
		gap: 0.75rem;
	}
	.docs-library {
		display: flex;
		flex-direction: column;
		gap: 0.8rem;
		min-width: 0;
		padding: 0.9rem;
	}
	.docs-library-tabs {
		min-width: 0;
		border-bottom: 1px solid var(--docs-border);
	}
	.docs-library-tabs :global([role='tab']) {
		min-height: 2.5rem;
		border-bottom: 3px solid transparent;
		background: transparent;
		color: inherit;
	}
	.docs-library-tabs :global([role='tab'][aria-selected='true']) { border-bottom-color: var(--docs-accent); }
	.docs-library-tabs :global([role='tab']:hover) { background: var(--docs-tint); }
	.docs-hint {
		display: flex;
		align-items: center;
		gap: 0.65rem;
		margin-top: auto;
		padding: 0.8rem;
		border: 1px solid var(--docs-border);
		border-radius: 0.75rem;
		background: var(--docs-tint);
		font-size: 0.875rem;
	}
	.docs-empty-preview {
		display: grid;
		align-content: center;
		justify-items: center;
		gap: 0.65rem;
		min-height: 15rem;
		color: var(--docs-icon);
		font-size: 0.875rem;
	}
	@container (max-width: 51rem) {
		.docs-hero { grid-template-columns: minmax(0, 1fr); }
		.docs-search-form { justify-self: start; }
		.docs-library-layout { grid-template-columns: minmax(0, 1fr); }
		.docs-empty-preview { display: none; }
	}
	@container (min-width: 65rem) {
		:global(.docs-page .docs-command) { min-height: 3.05rem; padding-inline: 1.25rem; font-size: 1.05rem; }
		:global(.docs-page .docs-filter) { min-height: 3.35rem; padding-inline: 1.4rem; font-size: 1.05rem; }
	}
</style>
