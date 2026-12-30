<script lang="ts">
	import { onDestroy, onMount, untrack } from 'svelte';
	import { recentFiles, recentFolders } from '$lib/recent/recent-history.service';
	import { basenameOf } from '$lib/global-search-v1/path-utils';
	import { SearchScheduler, type SearchInput } from '$lib/global-search-v1/search-schedule';
	import { pickFolder } from '$lib/tauri/file-picker';
	import { normalizePathId } from '$lib/shared/path-id';
	import ArrowBtn from '$lib/ui/tpl/arrow-btn.svelte';
	import Button from '$lib/ui/tpl/button.svelte';
	import Input from '$lib/ui/tpl/input.svelte';
	import Select from '$lib/ui/tpl/select.svelte';
	import Scrollbar from '$lib/ui/tpl/scrollbar.svelte';
	import WorkspaceIcon from '$lib/home-page/homepage-v1-0/workspace-icon.svelte';
	import DropZone from '$lib/home-page/homepage-v1-0/drop-zone.svelte';
	import Locations from './locations.svelte';
	import Results from './results.svelte';
	import Commands from './commands.svelte';
	import FileDetails from './file-details.svelte';
	import FilterBar from './filter-bar.svelte';
	import {
		ALL_DRIVES, CONFIGURED, documentFormat, loadPreferences, savePreferences,
		uniquePaths, type DocumentRow, type Location, type LocationTab
	} from './model';
	import { createDocument, documentStats, findDocuments, loadLocations, pickDocuments, revealDocument } from './service';

	let { explorerPath, dragged = false, canBack, onback, onopen, ondropfiles }: {
		explorerPath: string;
		dragged?: boolean;
		canBack: boolean;
		onback: () => void;
		onopen: (paths: string[], isCurrent: () => boolean) => Promise<void>;
		ondropfiles: (paths: string[]) => void;
	} = $props();

	const views = [{ id: 'recent', label: 'Recent' }, { id: 'favorites', label: 'Favorites' }, { id: 'all', label: 'All documents' }] as const;
	const id = $props.id();
	const lifespan = new AbortController();
	const isCurrent = () => !lifespan.signal.aborted;
	let preferences = $state(loadPreferences());
	let defaults = $state.raw<Location[]>([]);
	let locationsReady = $state(false);
	let locationsError = $state(false);
	let query = $state('');
	let content = $state(false);
	let library = $state<(typeof views)[number]['id']>('recent');
	let rows = $state.raw<DocumentRow[]>([]);
	let stats = $state.raw(new Map<string, { size?: number; date?: number }>());
	let selected = $state('');
	let status = $state('');
	let error = $state('');
	let busy = $state(false);

	const added = $derived<Location[]>(preferences.folders.map((path) => ({ path, label: basenameOf(path) || path, tab: 'added' })));
	const locations = $derived(uniquePaths([...defaults, ...added]));
	const favorites = $derived(new Set(preferences.favorites.map((path) => normalizePathId(path))));
	const locationOptions = $derived([
		{ value: CONFIGURED, label: 'All configured locations' },
		...locations.map(({ path, label }) => ({ value: normalizePathId(path), label })),
		{ value: ALL_DRIVES, label: 'All drives' }
	]);
	const scopedLocations = $derived(preferences.scope === CONFIGURED ? locations :
		locations.filter(({ path }) => normalizePathId(path) === preferences.scope));
	const searching = $derived(Boolean(query.trim()) || library === 'all');
	const input = $derived<SearchInput>({
		query: query.trim() || (library === 'all' ? '*' : ''), names: true, text: content && Boolean(query.trim())
	});
	const historyRows = $derived.by<DocumentRow[]>(() => {
		const opened = $recentFiles.map(({ path, name }) => ({ path, name }));
		const files = library === 'favorites'
			? uniquePaths([...opened.filter(({ path }) => favorites.has(normalizePathId(path))),
				...preferences.favorites.map((path) => ({ path, name: basenameOf(path) }))])
			: opened.filter(({ path }) => documentFormat(path) || favorites.has(normalizePathId(path)));
		return preferences.filter === 'all' ? files : files.filter(({ path }) => documentFormat(path) === preferences.filter);
	});
	const listing = $derived(searching ? rows : historyRows);
	const visibleRows = $derived(listing.map((row) => ({ ...row, ...stats.get(normalizePathId(row.path)) })));
	const showDetails = $derived(listing.some(({ path }) => path === selected));
	const pickerPath = $derived(scopedLocations.length === 1 ? scopedLocations[0].path :
		locations.find(({ tab }) => tab === preferences.locationTab)?.path ?? (explorerPath || null));

	const scheduler = new SearchScheduler({
		hold(hint) {
			status = hint ? `Type ${hint.min} characters or press Enter to search.` : '';
		},
		start(seq, branches, hint) {
			const controller = new AbortController();
			status = 'Searching…';
			void findDocuments(input.query, preferences.filter, preferences.scope, scopedLocations, branches, controller.signal)
				.then((result) => {
					if (scheduler.isStale(seq)) return;
					rows = result.rows;
					if (!result.scopes) status = 'No folders are available in this search location.';
					else if (result.failed === result.scopes) status = 'Could not search this location.';
					else {
						const count = rows.length === 1 ? '1 document found.' : `${rows.length} documents found.`;
						status = [count, result.failed ? 'Some searches could not finish.' : '',
							result.incomplete ? 'Some results or file contents were skipped.' : '',
							hint ? 'Press Enter to include content matches.' : ''].filter(Boolean).join(' ');
					}
				}).catch(() => {
					if (!scheduler.isStale(seq)) status = 'Could not search this location.';
				}).finally(() => scheduler.finish(seq));
			return [() => controller.abort()];
		}
	});

	$effect(() => savePreferences($state.snapshot(preferences)));
	$effect(() => {
		const request = input;
		const ready = locationsReady || preferences.scope === ALL_DRIVES;
		void [scopedLocations, preferences.scope, preferences.filter];
		untrack(() => {
			rows = [];
			scheduler.stop();
			status = request.query ? 'Preparing search…' : '';
			if (ready) {
				if (library === 'all' && !query.trim()) scheduler.runNow(request);
				else scheduler.schedule(request);
			}
		});
	});
	$effect(() => {
		const paths = listing.filter(({ size }) => size == null).map(({ path }) => path);
		const controller = new AbortController();
		stats = new Map();
		if (paths.length) void documentStats(paths, controller.signal).then((value) => {
			if (!controller.signal.aborted) stats = value;
		}).catch(() => {});
		return () => controller.abort();
	});

	onMount(() => {
		if (!dragged) focusSearch();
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

	function openRow(path: string) {
		void run(() => onopen([path], isCurrent), 'Could not open the selected file.');
	}

	export function pick(start: string | null = null) {
		return run(async () => {
			const paths = await pickDocuments(start ?? pickerPath, lifespan.signal);
			if (paths.length && isCurrent()) await onopen(paths, isCurrent);
		}, 'Could not open the selected files.');
	}

	function create(format: string) {
		return run(async () => {
			const path = await createDocument(format, pickerPath, lifespan.signal);
			if (path && isCurrent()) await onopen([path], isCurrent);
		}, 'Could not create the document.');
	}

	function selectLocation(tab: LocationTab) {
		preferences.locationTab = tab;
	}

	function addFolder() {
		return run(async () => {
			const path = await pickFolder(pickerPath);
			if (!path || !isCurrent()) return;
			const key = normalizePathId(path);
			if (!added.some((folder) => normalizePathId(folder.path) === key)) preferences.folders.push(path);
			preferences.scope = key;
		}, 'Could not add the folder.');
	}

	function removeFolder(path: string) {
		const key = normalizePathId(path);
		preferences.folders = preferences.folders.filter((folder) => normalizePathId(folder) !== key);
		if (preferences.scope === key && !defaults.some((folder) => normalizePathId(folder.path) === key)) preferences.scope = CONFIGURED;
	}

	function toggleFavorite(path: string) {
		const key = normalizePathId(path);
		preferences.favorites = favorites.has(key)
			? preferences.favorites.filter((favorite) => normalizePathId(favorite) !== key)
			: [path, ...preferences.favorites];
	}
</script>

<Scrollbar id={`${id}-page`} as="section" ariaLabel="Documents" class="h-full bg-base-200" x={false}>
	<div class="mx-auto max-w-[94rem] space-y-4 p-3 sm:p-5">
		<header class="flex flex-wrap items-center justify-between gap-4">
			<div class="flex min-w-0 items-center gap-3">
				<ArrowBtn id={`${id}-back`} label="Go back" title="Go back (Alt+Left)" aria-keyshortcuts="Alt+ArrowLeft"
					direction="left" disabled={!canBack} onclick={onback} />
				<span class="text-5xl"><WorkspaceIcon name="documents" /></span>
				<div>
					<h1 class="text-2xl font-bold sm:text-3xl">Documents</h1>
					<p class="text-sm text-base-content/75">Find, open, create, and edit your documents</p>
				</div>
			</div>
			<Commands filter={preferences.filter} {busy} {locations} recent={$recentFolders} onpick={pick} oncreate={create} />
		</header>

		{#if dragged}<DropZone label="Drag and drop documents here" onfiles={ondropfiles} />{/if}

		<form class="space-y-2.5" onsubmit={(event) => {
			event.preventDefault();
			if (locationsReady || preferences.scope === ALL_DRIVES) scheduler.runNow(input);
		}}>
			<div class="flex max-w-4xl items-center gap-2 rounded-box border border-base-300 bg-base-100 p-1 pr-2 shadow-sm">
				<div class="min-w-0 flex-1">
					<Input id={`${id}-search`} type="search" ariaLabel="Find documents" placeholder="Search documents by name or content…" bind:value={query} borderless />
				</div>
				<kbd class="kbd kbd-sm shrink-0">Ctrl + F</kbd>
			</div>
			<div class="flex flex-wrap items-center justify-between gap-3">
				<FilterBar value={preferences.filter} onchange={(filter) => preferences.filter = filter} />
				<div class="flex flex-wrap items-center gap-2 text-xs">
					<span>Search in</span>
					<Select id={`${id}-scope`} size="sm" ariaLabel="Search location" items={locationOptions}
						placeholder={locationsReady ? 'Unavailable location' : 'Loading locations…'} bind:value={preferences.scope} class="min-w-[11rem] max-w-full" />
					<label class="flex cursor-pointer items-center gap-1.5" title="Search readable file contents up to 8 MB per file">
						<input class="checkbox checkbox-xs checkbox-primary" type="checkbox" bind:checked={content} /> Include file contents
					</label>
				</div>
			</div>
		</form>

		{#if error}<p class="text-sm text-error" role="alert">{error}</p>{/if}
		{#if !query.trim()}
			<Locations locations={[...defaults, ...added].filter(({ tab }) => !!tab)} active={preferences.locationTab}
				filter={preferences.filter} {busy} ready={locationsReady} onselect={selectLocation}
				onadd={addFolder} onremove={removeFolder} onfile={openRow} />
			{#if locationsError}<p class="text-xs text-base-content/70" role="status">Could not load the default search locations.</p>{/if}
		{/if}

		<div class="grid items-start gap-3 xl:grid-cols-[minmax(0,1fr)_minmax(14rem,19rem)]">
			<section aria-label="Document library" class="min-w-0 rounded-box border border-base-300 bg-base-100 p-3">
				{#if !query.trim()}
					<div class="mb-2 flex flex-wrap gap-1 border-b border-base-300 pb-1" role="group" aria-label="Document lists">
						{#each views as view}
							<Button id={`${id}-${view.id}`} class={`btn-ghost btn-sm border-b-2 ${library === view.id ? 'border-primary text-primary' : 'border-transparent'}`}
								aria-pressed={library === view.id} onclick={() => library = view.id}>{view.label}</Button>
						{/each}
					</div>
				{/if}
				{#if searching}<p class="mb-2 text-xs text-base-content/75" role="status">{status}</p>{/if}
				{#if visibleRows.length}
					<Results rows={visibleRows} label={searching ? 'Document search results' : 'Document library'} {selected} {favorites} {busy}
						onselect={(path) => selected = path} onopen={openRow} ontoggle={toggleFavorite}
						onreveal={(path) => void run(() => revealDocument(path, lifespan.signal), 'Could not show the file in Explorer.')} />
				{:else if !searching}
					<p class="p-4 text-center text-sm text-base-content/65">
						{library === 'favorites' ? 'Star a document to add it to Favorites.' : 'Opened documents will appear here.'}
					</p>
				{/if}
			</section>
			{#if showDetails}
				<FileDetails path={selected} onopen={openRow} />
			{:else}
				<aside class="hidden rounded-box border border-base-300 bg-base-100 px-3 py-6 text-center text-sm text-base-content/65 xl:block">
					Select a document to preview it.
				</aside>
			{/if}
		</div>
		{#if !dragged}<DropZone label="Drag and drop documents here" onfiles={ondropfiles} />{/if}
	</div>
</Scrollbar>
