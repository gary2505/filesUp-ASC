<script lang="ts">
	import { nativeSystemMessage } from './native-messages';
	import { _ } from 'svelte-i18n';
	import { onMount } from 'svelte';
	import Button from '$lib/ui/tpl/button.svelte';
	import GridView from '$lib/ui/tpl/grid-view.svelte';
	import Popup from '$lib/ui/tpl/popup.svelte';
	import RefreshIcon from '$lib/ui/icons/refresh.svelte';
	import FolderIcon from '$lib/ui/icons/folder.svelte';
	import ShieldIcon from '$lib/ui/icons/shield.svelte';
	import { cleanDiskCategories, openCleanupLocation, scanDiskCleanup } from '$lib/features/sidepanel/p0-bridge';
	import { showSnackbar } from '$lib/features/ui/snackbar.store';
	import { formatBytes } from '$lib/shared/format';
	import { categoryInfo, type CleanupCategory, type CleanupReport, type CleanupRow, type CleanupScan } from './cleanup-model';
	import BrowserIcon from './browser-icon.svelte';
	import WorkspaceFrame from './workspace-frame.svelte';

	let { onprivacy }: { onprivacy: () => void } = $props();
	const id = $props.id();
	const lifetime = new AbortController();

	let result = $state<CleanupScan>();
	let scanning = $state(false);
	let cleaning = $state(false);
	let error = $state('');
	let report = $state<CleanupReport>();
	let activeCategory = $state<CleanupCategory>('chrome-cache');
	let checked = $state<Partial<Record<CleanupCategory, boolean>>>({});
	let confirmOpen = $state(false);
	let locationRow = $state<CleanupRow>();
	let locationsOpen = $state(false);

	const rows = $derived(result?.categories ?? []);
	const activeRow = $derived(rows.find((row) => row.id === activeCategory));
	const selected = $derived(rows.filter((row) => selectable(row) && checked[row.id]));
	const estimatedBytes = $derived(selected.reduce((total, row) => total + row.bytes, 0));
	const busy = $derived(scanning || cleaning);

	onMount(() => {
		void scan();
		return () => lifetime.abort();
	});

	function selectable(row: CleanupRow): boolean {
		return row.available && row.canClean && row.items > 0;
	}


	async function scan(): Promise<void> {
		if (scanning || lifetime.signal.aborted) return;
		scanning = true;
		error = '';
		result = undefined;
		try {
			const next = await scanDiskCleanup(lifetime.signal);
			result = next;
			checked = Object.fromEntries(next.categories.map((row) => [row.id, selectable(row) && categoryInfo[row.id].defaultSelected]));
			if (!next.categories.some((row) => row.id === activeCategory && row.available)) {
				activeCategory = (next.categories.find((row) => row.available) ?? next.categories[0])?.id ?? activeCategory;
			}
		} catch (reason) {
			if (!lifetime.signal.aborted) error = nativeSystemMessage($_, reason, $_('system.could_not_scan_for_files' /* Could not scan for files. */));
		} finally {
			scanning = false;
		}
	}

	async function clean(): Promise<void> {
		if (busy || !result || !selected.length) return;
		const scanId = result.scanId;
		const categories = selected.map((row) => row.id);
		confirmOpen = false;
		cleaning = true;
		report = undefined;
		try {
			report = await cleanDiskCategories(scanId, categories);
			await scan();
		} catch (reason) {
			result = undefined;
			error = `${nativeSystemMessage($_, reason, $_('system.cleanup_could_not_finish' /* Cleanup could not finish. */))} ${$_('system.scan_again_to_check_what_remains' /* Scan again to check what remains. */)}`;
		} finally {
			cleaning = false;
		}
	}

	async function openLocation(path: string): Promise<void> {
		try {
			await openCleanupLocation(path);
		} catch (reason) {
			showSnackbar({ message: nativeSystemMessage($_, reason, $_('system.could_not_open_the_location' /* Could not open the location. */)), kind: 'error' });
		}
	}

	function viewFiles(row: CleanupRow): void {
		if (row.locations.length === 1) {
			void openLocation(row.locations[0]);
		} else if (row.locations.length > 1) {
			locationRow = row;
			locationsOpen = true;
		}
	}
</script>

{#snippet categoryIcon(category: CleanupCategory)}
	<span class={`category-icon ${category}`} aria-hidden="true">
		{#if category === 'chrome-cache'}<BrowserIcon browser="chrome" />{:else}{categoryInfo[category].icon}{/if}
	</span>
{/snippet}

<WorkspaceFrame title={$_('free_up_disk' /* Free Up Disk */)} icon="cleanup" navigationDisabled={cleaning}>
	{#snippet subtitle()}
		<p class="system-scan-status" role="status">
			{#if cleaning}
				{$_('system.cleaning_selected_categories' /* Cleaning selected categories… */)}
			{:else if scanning}
				{$_('system.checking_files_and_caches' /* Checking files and caches… */)}
			{:else if result}
				<span class="system-scan-complete" aria-hidden="true">✓</span>
				{result.systemDrive ? $_('system.scan_complete_windows_drive' /* Scan complete · Windows ({drive}) */, { values: { drive: result.systemDrive } }) : $_('system.scan_complete' /* Scan complete */)}
			{:else if error}
				{$_('system.scan_needed' /* Scan needed */)}
			{/if}
		</p>
	{/snippet}
	{#snippet actions()}
		<div class="system-scan-actions">
			<Button id={`${id}-rescan`} class="system-scan-action" disabled={busy} loading={scanning} onclick={() => void scan()}>
				<RefreshIcon size={24} title="" class="text-success" /> {$_('system.scan_again' /* Scan again */)}
			</Button>
		</div>
	{/snippet}

	{#if report}
		<p class="cleanup-message" role="status">
			{$_('system.removed_items_size' /* Removed {count, plural, one {# item} other {# items}} ({size}). */, { values: { count: report.removedItems, size: formatBytes(report.removedBytes) } })}
			{#if report.skippedItems} {$_('system.value1_skipped_because_they_were_locked_changed_or_unavailable' /* {value1} skipped because they were locked, changed or unavailable. */, { values: { value1: report.skippedItems } })}{/if}
		</p>
	{/if}
	{#if error}<p class="cleanup-message text-error" role="alert">{error}</p>{/if}

	<div class="results-grid">
		<div class="cleanup-card categories">
			<GridView id={`${id}-categories`} ariaLabel={$_('system.cleaning_categories' /* Cleaning categories */)} tableClass="w-full results-table">
				{#snippet headers()}
					<tr>
						<th colspan="2" scope="col">{$_('system.cleaning_categories' /* Cleaning categories */)}</th>
						<th scope="col" class="size">{$_('system.size' /* Size */)}</th>
					</tr>
				{/snippet}
				{#each rows as row (row.id)}
					<tr class:active={row.id === activeCategory}>
						<td class="check-cell">
							<input id={`${id}-select-${row.id}`} type="checkbox" class="checkbox checkbox-primary"
								aria-label={$_('system.clean_value1' /* Clean {value1} */, { values: { value1: $_(categoryInfo[row.id].labelKey) } })} checked={checked[row.id] === true}
								disabled={busy || !selectable(row)}
								onchange={(event) => {
									checked = { ...checked, [row.id]: event.currentTarget.checked };
									activeCategory = row.id;
								}} />
						</td>
						<td class="category-cell">
							<Button id={`${id}-details-${row.id}`} class="btn-ghost category-button"
								aria-pressed={row.id === activeCategory} onclick={() => (activeCategory = row.id)}>
								{@render categoryIcon(row.id)}
								<span>{$_(categoryInfo[row.id].labelKey)}</span>
							</Button>
						</td>
						<td class="size" title={row.available ? undefined : $_('system.location_unavailable' /* Location unavailable */)}>
							{row.available ? formatBytes(row.bytes) : '—'}
							{#if row.skipped}<span aria-label={$_('system.partial_scan' /* Partial scan */)} title={$_('system.some_entries_could_not_be_measured' /* Some entries could not be measured */)}>*</span>{/if}
						</td>
					</tr>
				{:else}
					<tr><td colspan="3" class="py-5">{scanning ? $_('system.scanning_windows_locations' /* Scanning Windows locations… */) : $_('system.no_scan_results_yet' /* No scan results yet. */)}</td></tr>
				{/each}
			</GridView>
			{#if rows.some((row) => row.skipped > 0)}
				<p class="scan-note">{$_('system.some_entries_could_not_be_measured_2' /* * Some entries could not be measured. */)}</p>
			{/if}
		</div>

		{#if activeRow}
			{@const info = categoryInfo[activeRow.id]}
			<section class="cleanup-card detail" aria-labelledby={`${id}-detail-title`}>
				<header>
					{@render categoryIcon(activeRow.id)}
					<h2 id={`${id}-detail-title`}>{$_(info.labelKey)}</h2>
					<span class="detail-size">{activeRow.available ? formatBytes(activeRow.bytes) : '—'}</span>
				</header>
				<p>{$_(info.aboutKey)}</p>
				{#if !activeRow.available}<p class="scan-note">{$_('system.no_readable_location_was_found_for_this_category' /* No readable location was found for this category. */)}</p>{/if}
				<div class="effects">
					<h3>{activeRow.canClean ? $_('system.what_happens_if_deleted' /* What happens if deleted? */) : $_('system.manage_these_files' /* Manage these files */)}</h3>
					<p>{$_(info.effectKey)}</p>
				</div>
				{#if 'preservedKey' in info}
					<div class="preserved">
						<ShieldIcon size={28} title="" /> <strong>{$_(info.preservedKey)}</strong>
					</div>
				{/if}
				<div class="detail-actions">
					<Button id={`${id}-view-files`} class="btn-outline btn-primary" disabled={!activeRow.locations.length}
						onclick={() => viewFiles(activeRow)}><FolderIcon size={22} title="" /> {$_('system.view_files' /* View files */)}</Button>
					{#if activeRow.id === 'browser-history' || activeRow.id === 'cookies'}
						<Button id={`${id}-privacy`} class="btn-ghost" onclick={onprivacy}>{$_('browser_privacy' /* Browser Privacy */)}</Button>
					{/if}
				</div>
			</section>
		{/if}
	</div>

	<footer class="cleanup-card cleanup-footer">
		<div class="totals" aria-live="polite">
			<span>{$_('system.categories_selected' /* {count, plural, one {# category} other {# categories}} selected */, { values: { count: selected.length } })}</span>
			<span class="estimate"><strong>{formatBytes(estimatedBytes)}</strong> {$_('system.estimated_space_to_free' /* Estimated space to free */)}</span>
		</div>
		<Button id={`${id}-review`} class="btn-primary clean-selected" disabled={busy || !selected.length}
			loading={cleaning} onclick={() => (confirmOpen = true)}>{$_('system.clean_selected' /* Clean selected */)}</Button>
	</footer>
</WorkspaceFrame>

<Popup closeLabel={$_('system.close' /* Close */)} titleClass="font-semibold system-dialog-title" bodyClass="system-ui" id={`${id}-confirm`} bind:open={confirmOpen} title={$_('system.clean_selected_categories' /* Clean selected categories? */)} width="460px">
	<p>{$_('system.this_permanently_deletes_eligible_items_in_the_categories_below' /* This permanently deletes eligible items in the categories below. */)}</p>
	<ul class="my-3 list-disc space-y-1 pl-5">
		{#each selected as row (row.id)}
			<li>{$_(categoryInfo[row.id].labelKey)} · {formatBytes(row.bytes)}</li>
		{/each}
	</ul>
	<div class="mt-4 flex flex-wrap justify-end gap-2">
		<Button id={`${id}-cancel`} class="btn-ghost" data-popup-initial-focus="true" onclick={() => (confirmOpen = false)}>{$_('system.cancel' /* Cancel */)}</Button>
		<Button id={`${id}-confirm-clean`} class="btn-error" disabled={busy || !selected.length} onclick={() => void clean()}>{$_('system.clean_selected' /* Clean selected */)}</Button>
	</div>
</Popup>

<Popup closeLabel={$_('system.close' /* Close */)} titleClass="font-semibold system-dialog-title" bodyClass="system-ui" id={`${id}-locations`} bind:open={locationsOpen} title={locationRow ? $_(categoryInfo[locationRow.id].labelKey) : $_('system.file_locations' /* File locations */)} width="620px">
	<ul class="space-y-2">
		{#each locationRow?.locations ?? [] as location, index (location)}
			<li class="flex flex-wrap items-center justify-between gap-2 border-b border-base-300 pb-2">
				<span class="min-w-0 flex-1 break-all system-text-sm">{location}</span>
				<Button id={`${id}-location-${index}`} class="btn-outline btn-sm" onclick={() => void openLocation(location)}>{$_('system.open_folder' /* Open folder */)}</Button>
			</li>
		{/each}
	</ul>
</Popup>

<style>
	.detail-actions {
		display: flex;
		flex-wrap: wrap;
		align-items: center;
		gap: .6rem;
	}

	.results-grid {
		--p: .56 .22 255;
		--pc: 1 0 0;
		display: grid;
		grid-template-columns: minmax(0, 1.18fr) minmax(0, 1fr);
		gap: clamp(.75rem, 1.1cqi, 1.2rem);
	}
	.cleanup-card, .cleanup-message {
		border: 1px solid var(--edge);
		border-radius: clamp(.85rem, 1.45cqi, 1.35rem);
		background: linear-gradient(145deg, var(--surface), var(--card));
		box-shadow: var(--card-shadow);
		padding: clamp(.8rem, 2cqi, 1.85rem);
	}
	.cleanup-message { margin-bottom: .8rem; padding-block: .7rem; }
	.categories { min-width: 0; }
	.categories :global(.results-table) { border-collapse: collapse; table-layout: auto; }
	.categories :global(.results-table thead) { background: transparent; }
	.categories th, .categories td { border-bottom: 1px solid color-mix(in srgb, var(--edge), var(--surface) 25%); }
	.categories th { padding: 0 0 .65rem; text-align: start; font-size: var(--system-size-lg); font-weight: 750; }
	.categories .size { width: 1%; text-align: end; white-space: nowrap; font-variant-numeric: tabular-nums; }
	.categories td { font-size: var(--system-size-md); }
	.categories tr.active { background: color-mix(in srgb, var(--surface) 75%, #5ba8f0); }
	.check-cell { width: 1%; padding-inline: .25rem clamp(.4rem, 1.05cqi, 1rem); }
	.active .check-cell { box-shadow: inset 3px 0 #0675ed; }
	.check-cell input { vertical-align: middle; }
	.category-cell :global(.category-button) {
		width: 100%;
		height: auto;
		min-height: clamp(2.4rem, 4cqi, 3.45rem);
		justify-content: flex-start;
		padding: .4rem .15rem;
		border-radius: .45rem;
		text-align: start;
		font-weight: 550;
		gap: clamp(.4rem, 1.05cqi, 1rem);
	}
	.category-cell :global(.category-button > span) { justify-content: flex-start; }
	.category-icon {
		display: inline-grid;
		place-items: center;
		flex: none;
		width: 1.25em;
		height: 1.25em;
		font-size: clamp(1.2rem, 2.5cqi, 2.05rem);
		color: #007cef;
		line-height: 1;
		font-weight: 700;
	}
	.category-icon.app-cache { color: #8150f4; }
	.scan-note { margin-top: .65rem; color: var(--muted); font-size: var(--system-size-sm); }
	.detail { min-width: 0; }
	.detail header { display: flex; flex-wrap: wrap; align-items: center; gap: clamp(.5rem, 1.3cqi, 1.2rem); }
	.detail header .category-icon { font-size: clamp(1.8rem, 4cqi, 3.35rem); }
	.detail h2, .detail-size { font-weight: 750; font-size: var(--system-size-lg); }
	.detail-size { margin-inline-start: auto; white-space: nowrap; }
	.detail p { font-size: var(--system-size-md); line-height: 1.4; }
	.detail header + p { margin-top: .65rem; }
	.effects { margin-top: 1rem; padding-top: 1rem; border-top: 1px solid var(--edge); }
	.effects h3 { margin-bottom: .4rem; font-size: var(--system-size-lg); font-weight: 750; }
	.preserved {
		display: flex; align-items: center; gap: .75rem; padding: .9rem;
		margin-top: 1rem; border-radius: .75rem;
		background: color-mix(in srgb, var(--surface) 80%, #4ed45d); color: var(--ink);
	}
	.preserved :global(svg) { flex: none; color: #158822; }
	.detail-actions { margin-top: 1rem; }
	.cleanup-footer {
		display: flex; flex-wrap: wrap; justify-content: space-between; align-items: center;
		gap: .8rem; margin-top: clamp(.8rem, 1.9cqi, 1.5rem); padding-block: .9rem;
	}
	.totals { display: flex; flex-wrap: wrap; align-items: center; gap: .65rem clamp(.8rem, 2.6cqi, 2rem); font-size: var(--system-size-md); }
	.estimate { display: flex; flex-wrap: wrap; align-items: center; gap: .55rem; border-inline-start: 1px solid var(--edge); padding-inline-start: clamp(.8rem, 2.6cqi, 2rem); }
	.estimate strong { font-size: var(--system-size-lg); font-weight: 750; white-space: nowrap; }
	.cleanup-footer :global(.clean-selected) { min-height: 3rem; padding-inline: clamp(1rem, 2.3cqi, 2.3rem); font-size: var(--system-size-md); }
	.cleanup-footer :global(.clean-selected:enabled) { border-color: #0575f4; background: linear-gradient(155deg, #0797ef, #0053ee); color: white; }

	@container (max-width: 740px) {
		.results-grid { grid-template-columns: minmax(0, 1fr); }
	}
	@container (max-width: 475px) {
		.estimate { border-inline-start: 0; padding-inline-start: 0; }
	}
</style>
