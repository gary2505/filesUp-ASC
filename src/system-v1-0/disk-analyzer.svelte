<script module lang="ts">
	import type { DiskUsage } from './disk-usage-model';
	let lastCompleted: { usage: DiskUsage; at: number } | undefined;
</script>

<script lang="ts">
	import { nativeSystemMessage } from './native-messages';
	import { _, locale } from 'svelte-i18n';
	import { onMount } from 'svelte';
	import Button from '$lib/ui/tpl/button.svelte';
	import GridView from '$lib/ui/tpl/grid-view.svelte';
	import Popup from '$lib/ui/tpl/popup.svelte';
	import RefreshIcon from '$lib/ui/icons/refresh.svelte';
	import FolderIcon from '$lib/ui/icons/folder.svelte';
	import FileIcon from '$lib/ui/icons/file.svelte';
	import { scanDiskUsage } from '$lib/features/sidepanel/p0-bridge';
	import { formatBytes } from '$lib/shared/format';
	import { usageBreakdown, type DiskScanProgress, type RankedDiskItem } from './disk-usage-model';
	import WorkspaceFrame from './workspace-frame.svelte';

	let { onopenfolder }: { onopenfolder: (path: string) => void } = $props();
	const id = $props.id();
	const numberFormat = $derived(new Intl.NumberFormat($locale ?? undefined));
	const dateFormat = $derived(new Intl.DateTimeFormat($locale ?? undefined, { dateStyle: 'medium', timeStyle: 'short' }));
	type List = 'folders' | 'files' | 'changes';

	let result = $state(lastCompleted);
	let progress = $state<DiskScanProgress>();
	let controller = $state<AbortController>();
	let scanMessage = $state('');
	let scanError = $state('');
	let expanded = $state<List>('folders');
	let listOpen = $state(false);
	const usage = $derived(result?.usage);
	const breakdown = $derived(usage ? usageBreakdown(usage) : undefined);
	const scanning = $derived(controller !== undefined);
	const listTitle = $derived(expanded === 'changes' ? $_('system.changes_since_last_scan' /* Changes since last scan */) : expanded === 'folders' ? $_('system.largest_folders' /* Largest folders */) : $_('system.largest_files' /* Largest files */));

	onMount(() => {
		if (!result) void scan();
		return () => controller?.abort();
	});

	async function scan(): Promise<void> {
		if (controller) return;
		const active = new AbortController();
		controller = active;
		progress = undefined;
		scanMessage = '';
		scanError = '';
		try {
			const usage = await scanDiskUsage(active.signal, (next) => {
				if (!active.signal.aborted) progress = next;
			});
			if (!active.signal.aborted) {
				lastCompleted = { usage, at: Date.now() };
				result = lastCompleted;
			}
		} catch (error) {
			if (active.signal.aborted) scanMessage = $_('system.scan_canceled' /* Scan canceled. */);
			else scanError = nativeSystemMessage($_, error, $_('system.could_not_scan_the_windows_drive' /* Could not scan the Windows drive. */));
		} finally {
			controller = undefined;
		}
	}

	function showList(list: List): void {
		expanded = list;
		listOpen = true;
	}

	function openLocation(path: string, isFile = false): void {
		const separator = path.lastIndexOf('\\');
		if (isFile && separator < 2) return;
		const location = isFile ? path.slice(0, separator === 2 ? 3 : separator) : path;
		if (!location) return;
		listOpen = false;
		onopenfolder(location);
	}

	function formatDelta(bytes: number): string {
		const sign = bytes < 0 ? '−' : bytes > 0 ? '+' : '';
		return `${sign}${formatBytes(Math.abs(bytes))}`;
	}
</script>

{#snippet ranking(rows: RankedDiskItem[], kind: 'folders' | 'files', wide: boolean)}
	{@const largest = rows[0]?.bytes ?? 0}
	<GridView id={`${id}-${kind}-${wide ? 'expanded' : 'summary'}`} ariaLabel={kind === 'folders' ? $_('system.largest_folders' /* Largest folders */) : $_('system.largest_files' /* Largest files */)} mode="list">
		{#each rows as item, index (item.path)}
			<div class="item-row">
				<Button id={`${id}-${kind}-${wide ? 'expanded' : 'summary'}-${index}`} class="btn-ghost item-button"
					title={item.path} onclick={() => openLocation(item.path, kind === 'files')}>
					<span class="item-content">
						<span class="item-icon" class:folder={kind === 'folders'} aria-hidden="true">
							{#if kind === 'folders'}<FolderIcon size={24} title="" />{:else}<FileIcon size={22} title="" />{/if}
						</span>
						<span class="item-name"><strong>{item.name}</strong>{#if wide}<small>{item.path}</small>{/if}</span>
						{#if !wide && kind === 'folders' && largest}
							<span class="bar" aria-hidden="true"><span style:width={`${item.bytes / largest * 100}%`}></span></span>
						{/if}
						<span class="item-size">{formatBytes(item.bytes)}{item.partial ? '*' : ''}</span>
						<span class="chevron" aria-hidden="true">›</span>
					</span>
				</Button>
			</div>
		{:else}
			<p class="empty">{kind === 'folders' ? $_('system.no_allocated_folders_were_found' /* No allocated folders were found. */) : $_('system.no_allocated_files_were_found' /* No allocated files were found. */)}</p>
		{/each}
	</GridView>
{/snippet}

{#snippet changeList(limit: number, wide: boolean)}
	<GridView id={`${id}-changes-${wide ? 'expanded' : 'summary'}`} ariaLabel={$_('system.folder_changes' /* Folder changes */)} mode="list">
		{#each usage?.changes?.folders.slice(0, limit) ?? [] as change, index (change.path)}
			<div class="item-row">
				<Button id={`${id}-change-${wide ? 'expanded' : 'summary'}-${index}`} class="btn-ghost item-button"
					title={change.path} onclick={() => openLocation(change.path)}>
					<span class="item-content">
						<span class="item-icon folder" aria-hidden="true"><FolderIcon size={24} title="" /></span>
						<span class="item-name"><strong>{change.name}</strong>{#if wide}<small>{change.path}</small>{/if}</span>
						<span class="item-size change-size" class:decreased={change.delta < 0}>{formatDelta(change.delta)}</span>
					</span>
				</Button>
			</div>
		{:else}
			<p class="empty">{$_('system.no_comparable_folders_changed' /* No comparable folders changed. */)}</p>
		{/each}
	</GridView>
{/snippet}

<WorkspaceFrame title={$_('disk_analyzer' /* Disk Analyzer */)} icon="storage">
	{#snippet subtitle()}
		<p class="system-scan-status" role="status">
			{#if scanning}
				{progress ? $_('system.scanning_windows_drive_count_number_files' /* Scanning Windows drive · {count, number} files */, { values: { count: progress.files } }) : $_('system.scanning_windows_drive' /* Scanning Windows drive… */)}
			{:else if usage}
				<span class="system-scan-complete" aria-hidden="true">✓</span>
				{$_('system.disk_scan_complete' /* Scan complete · Windows ({value1}) */, { values: { value1: usage.drive } })}
			{:else if scanMessage || scanError}
				{$_('system.scan_needed' /* Scan needed */)}
			{/if}
		</p>
	{/snippet}
	{#snippet actions()}
		<div class="system-scan-actions">
			{#if scanning}
				<Button id={`${id}-cancel`} class="system-scan-action" onclick={() => controller?.abort()}>{$_('system.cancel_scan' /* Cancel scan */)}</Button>
			{:else}
				<Button id={`${id}-rescan`} class="system-scan-action" onclick={() => void scan()}>
					<RefreshIcon size={24} title="" class="text-success" /> {$_('system.scan_again' /* Scan again */)}
				</Button>
			{/if}
		</div>
	{/snippet}

	{#if scanError}<p class="analyzer-card message text-error" role="alert">{scanError}</p>{/if}
	{#if scanMessage}<p class="analyzer-card message" role="status">{scanMessage}</p>{/if}
	{#if usage && breakdown && result}
		<div class="analyzer-grid">
			<section class="analyzer-card" aria-labelledby={`${id}-usage-title`}>
				<h2 id={`${id}-usage-title`}>{$_('system.disk_usage' /* Disk usage */)}</h2>
				<div class="breakdown">
					<div class="disk-chart" style:background={breakdown.gradient} role="img" aria-label={$_('system.percent_used' /* {value1}% used */, { values: { value1: breakdown.percent } })}>
						<div class="chart-center"><strong>{breakdown.percent}%</strong><span>{$_('system.used' /* used */)}</span></div>
					</div>
					<ul class="legend" aria-label={$_('system.disk_space_breakdown' /* Disk space breakdown */)}>
						{#each breakdown.rows as row (row.labelKey)}
							<li><span class="dot" style:background={row.color} aria-hidden="true"></span><span>{$_(row.labelKey)}</span><strong>{formatBytes(row.bytes)}</strong></li>
						{/each}
					</ul>
				</div>
				<p class="disk-total"><strong>{formatBytes(breakdown.used)}</strong> {$_('system.used_of_value1' /* used of {value1} */, { values: { value1: formatBytes(usage.totalBytes) } })}</p>
				{#if breakdown.inconsistent}<p class="scan-note">{$_('system.the_chart_uses_windows_volume_totals_file_allocations_changed_duri' /* The chart uses Windows volume totals. File allocations changed during the scan. */)}</p>{/if}
			</section>

			<section class="analyzer-card" aria-labelledby={`${id}-changes-title`}>
				<header>
					<h2 id={`${id}-changes-title`}>{$_('system.since_last_scan' /* Since last scan */)}</h2>
					{#if usage.changes?.folders.length}
						<Button id={`${id}-all-changes`} class="btn-ghost card-action" onclick={() => showList('changes')}>
							<FolderIcon size={20} title="" /> {$_('system.view_changes' /* View changes */)}
						</Button>
					{/if}
				</header>
				{#if usage.changes}
					<p class="usage-change">
						{usage.changes.usedDelta === 0 ? $_('system.no_change_in_used_space' /* No change in used space */) : $_('system.disk_usage_difference' /* {size} {direction, select, more {more} other {less}} used */, { values: { size: formatBytes(Math.abs(usage.changes.usedDelta)), direction: usage.changes.usedDelta > 0 ? 'more' : 'less' } })}
					</p>
					<p class="previous-date">{$_('system.since_value1' /* Since {value1} */, { values: { value1: dateFormat.format(usage.changes.since) } })}</p>
					{@render changeList(4, false)}
				{:else}
					<p class="empty">{usage.historySaved ? $_('system.this_is_your_first_scan_scan_again_to_see_what_changed' /* This is your first scan. Scan again to see what changed. */) : $_('system.no_previous_scan_is_available' /* No previous scan is available. */)}</p>
				{/if}
				{#if !usage.historySaved}<p class="scan-note">{$_('system.could_not_save_this_scan_for_the_next_comparison' /* Could not save this scan for the next comparison. */)}</p>{/if}
			</section>

			{#each (['folders', 'files'] as const) as kind (kind)}
				<section class="analyzer-card" aria-labelledby={`${id}-${kind}-title`}>
					<header>
						<h2 id={`${id}-${kind}-title`}>{kind === 'folders' ? $_('system.largest_folders' /* Largest folders */) : $_('system.largest_files' /* Largest files */)}</h2>
						{#if usage[kind].length}
							<Button id={`${id}-all-${kind}`} class="btn-ghost card-action" onclick={() => showList(kind)}>
								{#if kind === 'folders'}<FolderIcon size={20} title="" />{:else}<FileIcon size={20} title="" />{/if} {$_('system.view_all' /* View all */)}
							</Button>
						{/if}
					</header>
					{@render ranking(usage[kind].slice(0, 4), kind, false)}
				</section>
			{/each}
		</div>
		<p class="scan-note">
			{$_('system.scanned_value1_value2_files' /* Scanned {value1} · {value2} files. */, { values: { value1: dateFormat.format(result.at), value2: numberFormat.format(usage.progress.files) } })}
			{#if usage.progress.skippedFolders} {$_('system.value1_unreadable_folders_skipped_partial_folder_size' /* {value1} unreadable folders skipped. * Partial folder size. */, { values: { value1: numberFormat.format(usage.progress.skippedFolders) } })}{/if}
			{#if !breakdown.inconsistent && breakdown.rows.some((row) => row.labelKey === 'system.unattributed' /* Unattributed */)} {$_('system.unattributed_space_includes_protected_files_and_file_system_overhe' /* Unattributed space includes protected files and file system overhead. */)}{/if}
		</p>
	{:else if scanning}
		<div class="analyzer-card loading-card">
			<p>{$_('system.measuring_files_and_folders_on_the_windows_drive' /* Measuring files and folders on the Windows drive. */)}</p>
			<progress class="progress progress-primary" aria-label={$_('system.disk_scan_in_progress' /* Disk scan in progress */)}></progress>
		</div>
	{/if}
</WorkspaceFrame>

<Popup closeLabel={$_('system.close' /* Close */)} titleClass="font-semibold system-dialog-title" bodyClass="system-ui" id={`${id}-list`} bind:open={listOpen} title={listTitle} width="660px">
	{#if usage && expanded === 'changes'}
		<p class="list-note">{$_('system.folder_changes_compare_locations_measured_completely_in_both_scans' /* Folder changes compare locations measured completely in both scans. */)}</p>
		{@render changeList(usage.changes?.folders.length ?? 0, true)}
	{:else if usage && expanded !== 'changes'}
		{#if usage[expanded].length === 100}<p class="list-note">{expanded === 'folders' ? $_('system.showing_the_100_largest_folders' /* Showing the 100 largest folders. */) : $_('system.showing_the_100_largest_files' /* Showing the 100 largest files. */)}</p>{/if}
		{@render ranking(usage[expanded], expanded, true)}
	{/if}
</Popup>

<style>
	.analyzer-grid {
		--p: .56 .22 255;
		--pc: 1 0 0;
		display: grid;
		grid-template-columns: repeat(2, minmax(0, 1fr));
		gap: clamp(.75rem, 1.15cqi, 1.2rem);
	}
	.analyzer-card {
		min-width: 0;
		padding: clamp(.85rem, 1.75cqi, 1.55rem);
		border: 1px solid var(--edge);
		border-radius: clamp(.85rem, 1.45cqi, 1.35rem);
		background: linear-gradient(145deg, var(--surface), var(--card));
		box-shadow: var(--card-shadow);
	}
	.analyzer-card header { display: flex; flex-wrap: wrap; align-items: center; justify-content: space-between; gap: .5rem; margin-bottom: .45rem; }
	.analyzer-card h2 { font-size: var(--system-size-lg); font-weight: 750; line-height: 1.15; letter-spacing: -.035em; }
	.analyzer-card :global(.card-action) { padding-inline: .4rem; min-height: 2.2rem; height: auto; color: oklch(var(--p)); font-weight: 600; }
	.message { margin-bottom: .75rem; padding-block: .65rem; }
	.loading-card { display: grid; gap: .8rem; }
	.breakdown { display: grid; grid-template-columns: minmax(0, .92fr) minmax(0, 1fr); align-items: center; gap: clamp(.65rem, 2.2cqi, 1.7rem); margin-block: .85rem; }
	.disk-chart { display: grid; place-items: center; width: min(100%, 14.5rem); aspect-ratio: 1; justify-self: center; border-radius: 50%; }
	.chart-center { display: grid; place-content: center; width: 62%; height: 62%; border-radius: 50%; background: var(--surface); text-align: center; }
	.chart-center strong { font-size: var(--system-size-lg); line-height: 1; letter-spacing: -.045em; }
	.chart-center span { font-size: var(--system-size-sm); }
	.legend li { display: grid; grid-template-columns: auto minmax(0, 1fr) auto; align-items: center; gap: .5rem; padding-block: .24rem; font-size: var(--system-size-sm); }
	.legend li + li, .disk-total { border-top: 1px solid var(--edge); }
	.legend strong, .item-size { white-space: nowrap; font-variant-numeric: tabular-nums; }
	.dot { width: .8em; height: .8em; border-radius: 50%; }
	.disk-total { padding-top: .5rem; text-align: center; font-size: var(--system-size-md); }
	.usage-change { margin-top: .8rem; font-weight: 750; font-size: var(--system-size-lg); letter-spacing: -.035em; }
	.previous-date, .scan-note, .empty { color: var(--muted, oklch(var(--bc) / .75)); }
	.previous-date { margin-bottom: .55rem; }
	.scan-note, .list-note { margin-top: .7rem; font-size: var(--system-size-sm); }
	.list-note { margin: 0 0 .65rem; }
	.empty { padding-block: .65rem; }
	.item-row :global(.item-button) { width: 100%; height: auto; min-height: 2.65rem; padding: .45rem .12rem; text-align: start; font-weight: 500; }
	.item-row :global(.item-button > span) { display: block; width: 100%; }
	.item-content { display: flex; align-items: center; gap: clamp(.35rem, 1cqi, .8rem); width: 100%; }
	.item-icon { display: inline-grid; place-items: center; flex: none; color: #087cec; }
	.item-icon.folder { color: #ae7200; }
	.item-name { min-width: 0; flex: 1; }
	.item-name strong { display: block; overflow: hidden; text-overflow: ellipsis; white-space: nowrap; }
	.item-name small { display: block; overflow-wrap: anywhere; font-weight: 400; }
	.item-size { flex: none; font-weight: 650; }
	.bar { flex: .85; min-width: 1rem; }
	.bar, .bar span { height: .48rem; border-radius: 1rem; background: oklch(var(--bc) / .12); }
	.bar span { display: block; background: linear-gradient(90deg, #0799f7, #0867ed); }
	.chevron { font-size: 1.35em; line-height: 1; }
	.change-size { color: #a25906; }
	.change-size.decreased { color: #167a41; }
	@container (max-width: 760px) { .analyzer-grid { grid-template-columns: minmax(0, 1fr); } }
	@container (max-width: 380px) { .bar { display: none; } }
</style>
