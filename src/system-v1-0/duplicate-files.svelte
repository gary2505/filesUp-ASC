<script lang="ts">
	import { nativeSystemMessage } from './native-messages';
	import { _ } from 'svelte-i18n';
	import { onMount } from 'svelte';
	import {
		getDuplicatePreview, getDuplicateScanFolders, pickDuplicateScanFolder, recycleDuplicateCopies, scanDuplicateFiles
	} from '$lib/features/sidepanel/p0-bridge';
	import { base64PngToObjectUrl, isImageExt } from '$lib/folderTree/thumbnail/thumbnail.types';
	import { formatBytes } from '$lib/shared/format';
	import Chevron from '$lib/ui/icons/chevron-down.svelte';
	import FileIcon from '$lib/ui/icons/file.svelte';
	import FolderIcon from '$lib/ui/icons/folder.svelte';
	import RefreshIcon from '$lib/ui/icons/refresh.svelte';
	import ShieldIcon from '$lib/ui/icons/shield.svelte';
	import Button from '$lib/ui/tpl/button.svelte';
	import Popup from '$lib/ui/tpl/popup.svelte';
	import Scrollbar from '$lib/ui/tpl/scrollbar.svelte';
	import type { DuplicateProgress, DuplicateScan, RecycleResult, RecycleSelection } from './duplicate-model';
	import WorkspaceFrame from './workspace-frame.svelte';

	let { onopenfolder }: { onopenfolder: (path: string) => void } = $props();
	const id = $props.id();
	const pageSize = 20;
	const lifetime = new AbortController();
	let scanController = $state.raw<AbortController>();
	let folders = $state<string[]>([]);
	let scan = $state.raw<DuplicateScan>();
	let progress = $state<DuplicateProgress>();
	let loading = $state(true);
	let picking = $state(false);
	let moving = $state(false);
	let error = $state('');
	let message = $state('');
	let report = $state.raw<RecycleResult>();
	let page = $state(0);
	let activeGroup = $state(0);
	let keep = $state<Record<number, number>>({});
	let checked = $state<Record<number, number[]>>({});
	let confirmOpen = $state(false);
	let preview = $state('');
	let previewLoading = $state(false);

	let groups = $derived(scan?.groups ?? []);
	let pages = $derived(Math.ceil(groups.length / pageSize));
	let group = $derived(groups[activeGroup]);
	let keptCopy = $derived(group?.copies[keep[activeGroup] ?? 0]);
	let selections = $derived.by((): RecycleSelection[] => Object.entries(checked)
		.filter(([, copies]) => copies.length > 0)
		.map(([index, remove]) => ({ group: Number(index), keep: keep[Number(index)] ?? 0, remove: [...remove] })));
	let selectedCount = $derived(selections.reduce((total, { remove }) => total + remove.length, 0));
	let selectedBytes = $derived(selections.reduce((total, { group, remove }) => total + groups[group].bytes * remove.length, 0));

	onMount(() => {
		void initialize();
		return () => {
			lifetime.abort();
			scanController?.abort();
		};
	});

	$effect(() => {
		const path = keptCopy?.path;
		preview = '';
		previewLoading = false;
		if (!path || !isImageExt(path.slice(path.lastIndexOf('.') + 1).toLowerCase())) return;
		const controller = new AbortController();
		let url: string | undefined;
		previewLoading = true;
		void getDuplicatePreview(path, controller.signal).then((thumbnail) => {
			if (!controller.signal.aborted && thumbnail.base64_png) {
				url = base64PngToObjectUrl(thumbnail.base64_png);
				preview = url;
			}
		}).catch(() => {}).finally(() => {
			if (!controller.signal.aborted) previewLoading = false;
		});
		return () => {
			controller.abort();
			if (url) URL.revokeObjectURL(url);
		};
	});


	function clearResults(): void {
		checked = {};
		keep = {};
		scan = undefined;
		activeGroup = 0;
		page = 0;
	}

	async function initialize(): Promise<void> {
		try {
			folders = await getDuplicateScanFolders(lifetime.signal);
			if (folders.length) await runScan();
		} catch (cause) {
			if (!lifetime.signal.aborted) error = nativeSystemMessage($_, cause);
		} finally {
			loading = false;
		}
	}

	async function runScan(): Promise<void> {
		if (!folders.length || lifetime.signal.aborted) return;
		const controller = new AbortController();
		scanController = controller;
		loading = true;
		error = '';
		message = '';
		progress = undefined;
		clearResults();
		try {
			const result = await scanDuplicateFiles([...folders], controller.signal, (next) => {
				if (!controller.signal.aborted) progress = next;
			});
			if (!controller.signal.aborted) scan = result;
		} catch (cause) {
			if (!lifetime.signal.aborted) {
				if (controller.signal.aborted) message = $_('system.scan_canceled' /* Scan canceled. */);
				else error = nativeSystemMessage($_, cause);
			}
		} finally {
			scanController = undefined;
			loading = false;
		}
	}

	async function addFolder(): Promise<void> {
		picking = true;
		error = '';
		try {
			const path = await pickDuplicateScanFolder(folders[0] ?? null);
			if (!path || lifetime.signal.aborted || folders.some((folder) => folder.toLowerCase() === path.toLowerCase())) return;
			updateFolders([...folders, path]);
		} catch (cause) {
			if (!lifetime.signal.aborted) error = nativeSystemMessage($_, cause);
		} finally {
			picking = false;
		}
	}

	function updateFolders(next: string[]): void {
		folders = next;
		report = undefined;
		message = '';
		error = '';
		clearResults();
	}

	function setChecked(groupIndex: number, copyIndex: number, selected: boolean): void {
		activeGroup = groupIndex;
		const copies = checked[groupIndex] ?? [];
		checked[groupIndex] = selected ? [...copies, copyIndex] : copies.filter((copy) => copy !== copyIndex);
	}

	function setKeeper(index: number): void {
		keep[activeGroup] = index;
		setChecked(activeGroup, index, false);
	}

	function changePage(next: number): void {
		page = next;
		activeGroup = next * pageSize;
	}

	async function recycle(): Promise<void> {
		if (!scan || !selections.length || moving) return;
		const scanId = scan.scanId;
		const selected = selections;
		confirmOpen = false;
		moving = true;
		report = undefined;
		error = '';
		try {
			report = await recycleDuplicateCopies(scanId, selected);
			await runScan();
		} catch (cause) {
			clearResults();
			if (!lifetime.signal.aborted) error = nativeSystemMessage($_, cause);
		} finally {
			moving = false;
		}
	}
</script>

<WorkspaceFrame title={$_('duplicate_files' /* Duplicate Files */)} icon="duplicates" navigationDisabled={moving}>
	{#snippet subtitle()}
		<p class="system-scan-status" role="status">
			{#if moving}
				<span class="loading loading-spinner loading-sm" aria-hidden="true"></span>
				{loading ? $_('system.refreshing_duplicate_groups' /* Refreshing duplicate groups… */) : $_('system.verifying_and_recycling_selected_copies' /* Verifying and recycling selected copies… */)}
			{:else if loading}
				<span class="loading loading-spinner loading-sm" aria-hidden="true"></span>
				{$_('system.duplicate_scan_progress' /* {stage, select, comparing {Comparing} other {Scanning}}{count, select, unknown {…} other { · {count, number} files found}} */, { values: { stage: progress?.stage ?? 'listing', count: progress?.files ?? 'unknown' } })}
			{:else if scan}
				<span class="system-scan-complete" aria-hidden="true">✓</span>
				{$_('system.scan_complete_groups_of_identical_files' /* Scan complete · {count, plural, one {# group} other {# groups}} of identical files */, { values: { count: groups.length } })}
			{:else}
				{folders.length ? $_('system.scan_selected_folders_for_identical_files' /* Scan selected folders for identical files. */) : $_('system.choose_folders_to_scan' /* Choose folders to scan. */)}
			{/if}
		</p>
	{/snippet}
	{#snippet actions()}
		<div class="system-scan-actions">
			{#if loading && !moving && scanController}
				<Button id={`${id}-cancel`} class="system-scan-action" onclick={() => scanController?.abort()}>{$_('system.cancel_scan' /* Cancel scan */)}</Button>
			{:else}
				<Button id={`${id}-scan`} class="system-scan-action" disabled={loading || moving || picking || !folders.length}
					onclick={() => { report = undefined; void runScan(); }}>
					<RefreshIcon size={24} title="" class="text-success" /> {scan ? $_('system.scan_again' /* Scan again */) : $_('system.scan_folders' /* Scan folders */)}
				</Button>
			{/if}
		</div>
	{/snippet}

	<div class="scope surface" aria-label={$_('system.scan_folders' /* Scan folders */)}>
		<strong>{$_('system.scan_folders' /* Scan folders */)}</strong>
		<div class="flex flex-1 flex-wrap gap-2">
			{#each folders as folder, index (folder)}
				<span class="folder-chip" title={folder}>
					{folder}
					<Button id={`${id}-remove-${index}`} class="btn-ghost btn-xs btn-circle" aria-label={$_('system.remove_value1_from_scan' /* Remove {value1} from scan */, { values: { value1: folder } })}
						disabled={loading || picking || moving} onclick={() => updateFolders(folders.filter((path) => path !== folder))}>×</Button>
				</span>
			{/each}
		</div>
		<Button id={`${id}-folder`} class="btn-outline btn-sm" disabled={loading || picking || moving}
			onclick={() => void addFolder()}><FolderIcon title="" size={18} /> {$_('system.add_folder' /* Add folder */)}</Button>
	</div>

	{#if error}<p class="notice surface text-error" role="alert">{error}</p>{/if}
	{#if message}<p class="notice surface" role="status">{message}</p>{/if}
	{#if report}
		<div class="notice surface" role="status">
			{$_('system.moved_copies_size_to_the_recycle_bin' /* Moved {count, plural, one {# copy} other {# copies}} ({size}) to the Recycle Bin. */, { values: { count: report.moved, size: formatBytes(report.bytes) } })}
			{#if report.skipped.length}
				<details class="mt-1">
					<summary class="cursor-pointer">{$_('system.value1_skipped' /* {value1} skipped */, { values: { value1: report.skipped.length } })}</summary>
					<ul class="max-h-36 overflow-y-auto">
						{#each report.skipped as skip (skip.path)}
							<li class="break-all">{skip.path} · {nativeSystemMessage($_, skip.reason)}</li>
						{/each}
					</ul>
				</details>
			{/if}
		</div>
	{/if}
	{#if scan}
		<p class="scan-count">
			{$_('system.files_found_entries_skipped' /* {count, plural, one {# file found} other {# files found}}{skipped, plural, =0 {} one { · # entry skipped} other { · # entries skipped}} */, { values: { count: scan.files, skipped: scan.skipped } })}
		</p>
	{/if}

	<div class="panels">
		<section class="surface panel" aria-labelledby={`${id}-groups`}>
			<header class="panel-title">
				<h2 id={`${id}-groups`}>{$_('system.duplicate_groups' /* Duplicate groups */)}</h2>
				{#if groups.length}<span>{$_('system.check_copies_to_remove' /* Check copies to remove */)}</span>{/if}
			</header>
			{#if groups.length}
				<Scrollbar id={`${id}-group-scroll-${page}`} ariaLabel={$_('system.duplicate_groups' /* Duplicate groups */)} class="group-scroll">
					<div class="group-list">
						{#each groups.slice(page * pageSize, (page + 1) * pageSize) as entry, index (`${scan?.scanId}-${page * pageSize + index}`)}
							{@const groupIndex = page * pageSize + index}
							<details class="group-card" open={index < 3}>
								<summary onclick={() => (activeGroup = groupIndex)}>
									<FileIcon size={27} title="" class="text-primary" />
									<strong class="truncate" title={entry.name}>{entry.name}</strong>
									<span class="copy-count">{$_('system.copies' /* {count, plural, one {# copy} other {# copies}} */, { values: { count: entry.copies.length } })}</span>
									<Chevron size={18} title="" />
								</summary>
								<ul class="copy-list">
									{#each entry.copies as copy, copyIndex (copy.path)}
										{@const kept = copyIndex === (keep[groupIndex] ?? 0)}
										<li class:active={groupIndex === activeGroup && kept}>
											<input type="checkbox" class="checkbox checkbox-primary checkbox-sm" disabled={kept || moving}
												checked={checked[groupIndex]?.includes(copyIndex) ?? false}
												aria-label={$_('system.remove_value1' /* Remove {value1} */, { values: { value1: copy.path } })}
												onchange={(event) => setChecked(groupIndex, copyIndex, event.currentTarget.checked)} />
											<button type="button" title={copy.path} class="path-button truncate" onclick={() => (activeGroup = groupIndex)}>
												{copy.path}
											</button>
											{#if kept}<span class="badge badge-success badge-sm">{$_('system.keep' /* Keep */)}</span>{/if}
											<span class="copy-size">{formatBytes(entry.bytes)}</span>
										</li>
									{/each}
								</ul>
							</details>
						{/each}
					</div>
				</Scrollbar>
				{#if pages > 1}
					<nav class="pagination" aria-label={$_('system.duplicate_group_pages' /* Duplicate group pages */)}>
						<Button id={`${id}-previous`} class="btn-ghost btn-sm" disabled={page === 0}
							onclick={() => changePage(page - 1)}>{$_('system.previous' /* Previous */)}</Button>
						<span>{$_('system.page_value1_of_pages' /* Page {value1} of {pages} */, { values: { value1: page + 1, pages: pages } })}</span>
						<Button id={`${id}-next`} class="btn-ghost btn-sm" disabled={page >= pages - 1}
							onclick={() => changePage(page + 1)}>{$_('system.next' /* Next */)}</Button>
					</nav>
				{/if}
			{:else}
				<p class="empty">{loading ? $_('system.finding_identical_files' /* Finding identical files… */) : scan ? $_('system.no_duplicate_files_found_in_these_folders' /* No duplicate files found in these folders. */) : $_('system.scan_folders_to_find_duplicate_files' /* Scan folders to find duplicate files. */)}</p>
			{/if}
		</section>
		{#if group && keptCopy}
			<section class="surface panel detail" aria-labelledby={`${id}-detail`}>
				<header class="panel-title">
					<h2 id={`${id}-detail`} class="min-w-0 break-all">{group.name}</h2>
					<strong class="shrink-0">{formatBytes(group.bytes)}</strong>
				</header>
				<div class="file-preview">
					{#if preview}
						<img src={preview} alt={$_('system.preview_of_value1' /* Preview of {value1} */, { values: { value1: group.name } })} />
					{:else if previewLoading}
						<span class="loading loading-spinner" aria-label={$_('system.loading_preview' /* Loading preview */)}></span>
					{:else}
						<FileIcon title="" size={62} class="text-primary" />
					{/if}
				</div>
				<fieldset class="keeper" disabled={moving}>
					<legend>{$_('system.which_copy_to_keep' /* Which copy to keep? */)}</legend>
					<div class="keeper-options">
						{#each group.copies as copy, index (copy.path)}
							<label title={copy.path}>
								<input type="radio" class="radio radio-primary radio-sm" name={`${id}-keep`}
									checked={index === (keep[activeGroup] ?? 0)} onchange={() => setKeeper(index)} />
								<span class="break-all">{copy.path}</span>
							</label>
						{/each}
					</div>
				</fieldset>
				<p class="verified"><ShieldIcon size={21} title="" class="text-success" /> {$_('system.all_copies_had_identical_content_at_scan_time' /* All copies had identical content at scan time. */)}</p>
				<Button id={`${id}-location`} class="btn-link self-start px-0" onclick={() => onopenfolder(keptCopy!.folder)}>
					<FolderIcon size={23} title="" /> {$_('system.open_file_location' /* Open file location */)}
				</Button>
			</section>
		{/if}
	</div>

	<footer class="surface selection-footer">
		<strong>{$_('system.copies_selected_size' /* {count, plural, one {# copy} other {# copies}} selected · {size} */, { values: { count: selectedCount, size: formatBytes(selectedBytes) } })}</strong>
		<Button id={`${id}-recycle`} class="btn-primary" disabled={!selectedCount || moving || loading}
			loading={moving} onclick={() => (confirmOpen = true)}>{$_('system.move_to_recycle_bin' /* Move to Recycle Bin */)}</Button>
	</footer>
</WorkspaceFrame>

<Popup closeLabel={$_('system.close' /* Close */)} titleClass="font-semibold system-dialog-title" bodyClass="system-ui" id={`${id}-confirm`} bind:open={confirmOpen} title={$_('system.move_selected_copies_to_the_recycle_bin' /* Move selected copies to the Recycle Bin? */)} width="480px">
	<p>{$_('system.move_copies_size_to_the_recycle_bin_the_copy_marked_keep_in_each_g' /* Move {count, plural, one {# copy} other {# copies}} ({size}) to the Recycle Bin. The copy marked Keep in each group stays in place. */, { values: { count: selectedCount, size: formatBytes(selectedBytes) } })}</p>
	<div class="mt-4 flex flex-wrap justify-end gap-2">
		<Button id={`${id}-dismiss`} class="btn-ghost" data-popup-initial-focus="true" onclick={() => (confirmOpen = false)}>{$_('system.cancel' /* Cancel */)}</Button>
		<Button id={`${id}-confirm-move`} class="btn-primary" onclick={() => void recycle()}>{$_('system.move_copies' /* Move copies */)}</Button>
	</div>
</Popup>

<style>
	.surface { border: 1px solid var(--edge); border-radius: 1.05rem; background: var(--card); box-shadow: var(--card-shadow); }
	.scope, .notice { padding: .65rem .9rem; margin-bottom: .7rem; }
	.scope { display: flex; flex-wrap: wrap; align-items: center; gap: .65rem; }
	.folder-chip { display: inline-flex; align-items: center; gap: .2rem; border-radius: .5rem; padding-inline: .5rem .15rem; background: oklch(var(--b2)); font-size: var(--system-size-sm); overflow-wrap: anywhere; }
	.scan-count { padding-inline: .35rem; margin: 0 0 .45rem; color: var(--muted); font-size: var(--system-size-sm); }
	.panels { display: grid; grid-template-columns: minmax(0, 1.25fr) minmax(0, 1fr); gap: .75rem; align-items: stretch; }
	.panel { min-width: 0; padding: clamp(.85rem, 1.65cqi, 1.35rem); }
	.panel-title { display: flex; flex-wrap: wrap; align-items: center; justify-content: space-between; gap: .4rem .7rem; margin-bottom: .85rem; }
	h2 { font-size: var(--system-size-lg); line-height: 1.15; font-weight: 750; }
	.panel-title span, .copy-count, .empty { color: var(--muted); }
	.empty { padding: 1rem 0; }
	.panel :global(.group-scroll) { max-height: min(57vh, 39rem); }
	.group-list { display: grid; gap: .7rem; padding: 1px; }
	.group-card { border: 1px solid color-mix(in srgb, var(--edge) 65%, transparent); border-radius: .7rem; overflow: hidden; }
	.group-card > summary { display: flex; align-items: center; gap: .65rem; list-style: none; background: oklch(var(--b2) / .75); padding: .5rem .6rem; cursor: pointer; }
	.group-card > summary::-webkit-details-marker { display: none; }
	.group-card > summary > :global(svg) { flex: none; }
	.group-card > summary > :global(svg:last-child) { margin-left: auto; transform: rotate(-90deg); }
	.group-card[open] > summary > :global(svg:last-child) { transform: rotate(0deg); }
	.copy-count { flex: none; font-size: var(--system-size-sm); }
	.copy-list { max-height: 19rem; overflow-y: auto; }
	.copy-list li { display: flex; gap: .5rem; align-items: center; border-top: 1px solid color-mix(in srgb, var(--edge) 58%, transparent); padding: .36rem .65rem; }
	.copy-list li.active { background: color-mix(in srgb, oklch(var(--p)) 16%, var(--card)); box-shadow: inset 3px 0 oklch(var(--p)); }
	.copy-list input, .copy-list :global(.badge), .copy-size { flex: none; }
	.copy-size { font-variant-numeric: tabular-nums; font-size: var(--system-size-sm); }
	.path-button { flex: 1; min-width: 0; text-align: left; padding-block: .15rem; }
	.path-button:hover { text-decoration: underline; }
	.detail { display: flex; flex-direction: column; gap: .7rem; }
	.detail .panel-title { margin-bottom: 0; }
	.file-preview { display: grid; place-items: center; height: clamp(7rem, 19cqi, 14rem); border-radius: .8rem; overflow: hidden; background: oklch(var(--b2) / .7); }
	.file-preview img { width: 100%; height: 100%; min-height: 0; object-fit: contain; }
	.keeper { min-width: 0; }
	.keeper legend { margin-bottom: .4rem; font-size: var(--system-size-lg); font-weight: 750; }
	.keeper-options { display: grid; gap: .45rem; max-height: 9rem; overflow-y: auto; }
	.keeper label, .verified { display: flex; align-items: center; gap: .5rem; }
	.keeper input, .verified :global(svg) { flex: none; }
	.pagination, .selection-footer { display: flex; flex-wrap: wrap; justify-content: space-between; align-items: center; gap: .55rem; }
	.pagination { margin-top: .65rem; }
	.selection-footer { margin-top: .8rem; padding: .65rem 1rem; }
	.selection-footer strong { font-size: var(--system-size-lg); }
	@container (max-width: 56rem) { .panels { grid-template-columns: 1fr; } }
</style>
