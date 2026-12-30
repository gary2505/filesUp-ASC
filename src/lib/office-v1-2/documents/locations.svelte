<script lang="ts">
	import Tabs from '$lib/ui/tpl/tabs.svelte';
	import Button from '$lib/ui/tpl/button.svelte';
	import Scrollbar from '$lib/ui/tpl/scrollbar.svelte';
	import FolderIcon from '$lib/ui/icons/folder.svelte';
	import { normalizePathId } from '$lib/shared/path-id';
	import FolderBranch from './folder-branch.svelte';
	import type { Filter, Location, LocationTab } from './model';

	let { locations, active, filter, busy, ready, onselect, onadd, onremove, onfile }: {
		locations: Location[];
		active: LocationTab;
		filter: Filter;
		busy: boolean;
		ready: boolean;
		onselect: (tab: LocationTab) => void;
		onadd: () => void;
		onremove: (path: string) => void;
		onfile: (path: string) => void;
	} = $props();

	const id = $props.id();
	const tabs = $derived([
		{ id: 'documents', label: 'Documents', icon: folderIcon, closable: false },
		{ id: 'onedrive', label: 'OneDrive', icon: folderIcon, closable: false },
		{ id: 'added', label: '+ Add Folders', closable: false }
	]);
	const roots = $derived(locations.filter((location) => location.tab === active));
</script>

{#snippet folderIcon()}
	<FolderIcon title="" class="text-primary" />
{/snippet}

<section aria-label="Locations" class="min-w-0 rounded-box border border-base-300 bg-base-100 p-2">
	<div class="flex flex-wrap items-center gap-x-3 gap-y-1">
		<h2 class="px-2 text-sm font-semibold">Locations</h2>
		<div class="min-w-0 flex-1">
			<Tabs id={`${id}-tabs`} {tabs} activeTabId={active} showClose={false}
				onSelectTab={(tab) => onselect(tab as LocationTab)} />
		</div>
		{#if active === 'added'}
			<Button id={`${id}-browse`} class="btn-outline btn-xs" disabled={busy} onclick={onadd}>Browse folders…</Button>
		{/if}
	</div>
	<Scrollbar id={`${id}-tree`} class="max-h-64 border-t border-base-300 p-1" as="section" ariaLabel="Location folder tree">
		{#each roots as { path, label } (normalizePathId(path))}
			<FolderBranch {path} {label} {filter} {onfile} root onremove={active === 'added' ? onremove : undefined} />
		{:else}
			<p class="p-2 text-sm text-base-content/65">
				{!ready && active !== 'added' ? 'Loading locations…' : active === 'added' ? 'Add a folder to browse its documents here.' : 'This location is unavailable.'}
			</p>
		{/each}
	</Scrollbar>
</section>
