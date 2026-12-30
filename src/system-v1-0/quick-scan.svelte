<script lang="ts">
	import { nativeSystemMessage } from './native-messages';
	import { _, locale } from 'svelte-i18n';
	import { onMount } from 'svelte';
	import { formatBytes } from '$lib/shared/format';
	import Chevron from '$lib/ui/icons/chevron-down.svelte';
	import RefreshIcon from '$lib/ui/icons/refresh.svelte';
	import ShieldIcon from '$lib/ui/icons/shield.svelte';
	import Button from '$lib/ui/tpl/button.svelte';
	import Popup from '$lib/ui/tpl/popup.svelte';
	import type { DuplicateProgress } from './duplicate-model';
	import type { CleanupEstimate, QuickScanArea, QuickScanHistoryEntry, QuickScanResult } from './quick-scan-model';
	import { getQuickScanHistory, recordQuickScan, runQuickScan } from './run-quick-scan';
	import { systemTools, type SystemToolId } from './tool-catalog';
	import ToolIcon from './tool-icon.svelte';
	import WorkspaceFrame from './workspace-frame.svelte';

	let { result = $bindable(), onopen }: {
		result?: QuickScanResult;
		onopen: (tool: SystemToolId) => void;
	} = $props();

	const id = $props.id();
	const areaCount = systemTools.length;
	const dateTime = $derived(new Intl.DateTimeFormat($locale ?? undefined, { dateStyle: 'medium', timeStyle: 'short' }));
	let controller = $state.raw<AbortController>();
	let areas = $state.raw<Partial<Record<SystemToolId, QuickScanArea>>>({});
	let liveEstimate = $state.raw<CleanupEstimate>();
	let duplicateProgress = $state<DuplicateProgress>();
	let notice = $state('');
	let destroyed = false;
	let historyOpen = $state(false);
	let historyLoading = $state(false);
	let historyError = $state('');
	let history = $state.raw<QuickScanHistoryEntry[]>([]);
	let historyWriteError = $state('');

	const finished = $derived(Object.keys(areas).length);
	const visibleAreas = $derived(controller ? areas : result?.areas);
	const summary = $derived(controller ? liveEstimate : result?.cleanup);

	onMount(() => {
		if (!result) void scan();
		return () => {
			destroyed = true;
			controller?.abort();
		};
	});

	async function scan(): Promise<void> {
		if (controller) return;
		const active = new AbortController();
		controller = active;
		areas = {};
		liveEstimate = undefined;
		duplicateProgress = undefined;
		notice = '';
		historyWriteError = '';
		try {
			const next = await runQuickScan(active.signal, (tool, area, estimate) => {
				areas = { ...areas, [tool]: area };
				if (estimate) liveEstimate = estimate;
			}, (progress) => {
				if (!active.signal.aborted) duplicateProgress = progress;
			});
			if (active.signal.aborted) return;
			result = next;
			void recordQuickScan(next).catch(() => {
				if (!destroyed) historyWriteError = $_('system.could_not_save_this_scan_to_history' /* Could not save this scan to history. */);
			});
		} catch {
			if (!destroyed) {
				notice = active.signal.aborted
					? result ? $_('system.scan_canceled_showing_the_previous_results' /* Scan canceled. Showing the previous results. */) : $_('system.scan_canceled' /* Scan canceled. */)
					: $_('system.quick_scan_could_not_finish' /* Quick Scan could not finish. */);
			}
		} finally {
			controller = undefined;
		}
	}

	async function openHistory(): Promise<void> {
		historyOpen = true;
		if (historyLoading) return;
		historyLoading = true;
		historyError = '';
		try {
			history = await getQuickScanHistory();
		} catch {
			historyError = $_('system.could_not_load_scan_history' /* Could not load scan history. */);
		} finally {
			historyLoading = false;
		}
	}
</script>

<WorkspaceFrame title={$_('quick_scan' /* Quick Scan */)} icon="scan">
	{#snippet subtitle()}
		<p class="system-scan-status" role="status">
			{#if controller}
				<span class="loading loading-spinner loading-sm" aria-hidden="true"></span>
				{$_('system.quick_scan_progress' /* Scanning · {finished} of {areaCount} checks finished */, { values: { finished: finished, areaCount: areaCount } })}
			{:else if result?.checked === areaCount}
				<span class="system-scan-complete" aria-hidden="true">✓</span>
				{$_('system.scan_complete_value1_areas_checked' /* Scan complete · {value1} areas checked */, { values: { value1: result.checked } })}
			{:else if result}
				{$_('system.quick_scan_partial_results' /* {value1} of {areaCount} areas checked · {value2} unavailable */, { values: { value1: result.checked, areaCount: areaCount, value2: areaCount - result.checked } })}
			{:else}
				{$_('system.check_storage_browsers_and_apps' /* Check storage, browsers and apps. */)}
			{/if}
		</p>
	{/snippet}
	{#snippet actions()}
		<div class="system-scan-actions">
			{#if controller}
				<Button id={`${id}-cancel`} class="system-scan-action" onclick={() => controller?.abort()}>{$_('system.cancel_scan' /* Cancel scan */)}</Button>
			{:else}
				<Button id={`${id}-scan`} class="system-scan-action" onclick={() => void scan()}>
					<RefreshIcon size={24} title="" class="text-success" /> {result ? $_('system.scan_again' /* Scan again */) : $_('system.scan' /* Scan */)}
				</Button>
			{/if}
		</div>
	{/snippet}

	{#if notice}<p class="notice" role="status">{notice}</p>{/if}
	{#if historyWriteError}<p class="notice text-error" role="status">{historyWriteError}</p>{/if}

	<div class="results-layout">
		<section class="surface results" aria-labelledby={`${id}-results`}>
			<h2 id={`${id}-results`}>{$_('system.scan_results' /* Scan results */)}</h2>
			<ul class="scan-rows">
				{#each systemTools as tool (tool.id)}
					{@const area = visibleAreas?.[tool.id]}
					{@const detail = area?.details?.map((message) => typeof message === 'string'
						? nativeSystemMessage($_, message) : $_(message.key, { values: message.values })).join(' · ')}
					<li>
						<Button id={`${id}-${tool.id}`} class={`scan-row ${tool.id === 'free-up-disk' ? 'cleanup-row' : ''}`}
							disabled={!!controller} onclick={() => onopen(tool.id)}
							title={detail}>
							<span class="scan-row-content">
								<span class="row-icon"><ToolIcon name={tool.icon} /></span>
								<span class="row-title">{$_(tool.titleKey)}</span>
								<span class="row-values">
									<span class:unavailable={area?.status === 'unavailable'}>
										{area ? $_(area.label.key, { values: area.label.values })
											: controller ? $_('system.checking' /* Checking… */) : $_('system.awaiting_scan' /* Awaiting scan */)}
									</span>
									{#if detail}
										<small>{detail}</small>
									{:else if controller && tool.id === 'duplicate-files' && duplicateProgress}
										<small>{$_('system.files_found' /* {count, plural, one {# file found} other {# files found}} */, { values: { count: duplicateProgress.files } })}</small>
									{/if}
								</span>
								<span class="row-arrow"><Chevron size={19} title="" /></span>
							</span>
						</Button>
					</li>
				{/each}
			</ul>
		</section>

		<section class="surface cleanup" aria-labelledby={`${id}-cleanup`}>
			<h2 id={`${id}-cleanup`}>{$_('system.cleanup_summary' /* Cleanup summary */)}</h2>
			{#if summary}
				<div class="cleanup-ring" style:--segments={summary.gradient}>
					<div class="ring-label">
						<strong>{formatBytes(summary.totalBytes)}</strong>
						<span>{$_('system.estimated_to_free' /* estimated to free */)}</span>
					</div>
				</div>
				<ul class="cleanup-legend">
					{#each summary.rows as row (row.id)}
						<li>
							<span class="key" style:--key-color={row.color} aria-hidden="true"></span>
							<span>{$_(row.labelKey)}</span>
							<strong>{row.bytes === null ? $_('system.unavailable' /* Unavailable */) : formatBytes(row.bytes)}</strong>
						</li>
					{/each}
				</ul>
				{#if summary.skipped}
					<p class="cleanup-note">{$_('system.entries_skipped_in_the_estimate' /* {count, plural, one {# entry} other {# entries}} skipped in the estimate. */, { values: { count: summary.skipped } })}</p>
				{/if}
			{:else}
				<p class="cleanup-empty">{controller ? $_('system.measuring_temporary_files_and_caches' /* Measuring temporary files and caches… */) : $_('system.cleanup_estimate_unavailable' /* Cleanup estimate unavailable. */)}</p>
			{/if}
			<Button id={`${id}-review`} class="btn-primary review" disabled={!summary || !!controller}
				onclick={() => onopen('free-up-disk')}>{$_('system.review_cleanup' /* Review cleanup */)}</Button>
		</section>
	</div>

	<footer class="surface scan-footer">
		<p><ShieldIcon size={26} title="" class="text-success" /> {$_('system.quick_scan_leaves_files_and_system_settings_intact' /* Quick Scan leaves files and system settings intact. */)}</p>
		<Button id={`${id}-history`} class="btn-link" onclick={() => void openHistory()}>{$_('system.view_scan_history' /* View scan history */)}</Button>
	</footer>
</WorkspaceFrame>

<Popup closeLabel={$_('system.close' /* Close */)} titleClass="font-semibold system-dialog-title" bodyClass="system-ui" id={`${id}-scan-history`} bind:open={historyOpen} title={$_('system.quick_scan_history' /* Quick Scan history */)} width="520px">
	{#if historyLoading}
		<p role="status">{$_('system.loading_scan_history' /* Loading scan history… */)}</p>
	{:else if historyError}
		<p class="text-error" role="alert">{historyError}</p>
	{:else if history.length}
		<ul class="history-list">
			{#each history as entry}
				<li>
					<time datetime={new Date(entry.at).toISOString()}>{dateTime.format(entry.at)}</time>
					<span>{$_('system.quick_scan_checked_areas' /* {value1} of {areaCount} areas checked */, { values: { value1: entry.checked, areaCount: areaCount } })}</span>
					<strong>{entry.cleanupBytes === null ? $_('system.estimate_unavailable' /* Estimate unavailable */) : $_('system.size_to_clean' /* {size} to clean */, { values: { size: formatBytes(entry.cleanupBytes) } })}</strong>
				</li>
			{/each}
		</ul>
	{:else}
		<p>{$_('system.no_quick_scan_results_have_been_saved_yet' /* No Quick Scan results have been saved yet. */)}</p>
	{/if}
</Popup>

<style>
	.results-layout { display: grid; grid-template-columns: minmax(0, 1.25fr) minmax(0, .95fr); gap: .75rem; }
	.surface { border: 1px solid var(--edge); border-radius: 1.05rem; background: var(--card); box-shadow: var(--card-shadow); }
	.results, .cleanup { min-width: 0; padding: clamp(.8rem, 1.5cqi, 1.35rem); }
	h2 { font-size: var(--system-size-lg); font-weight: 750; line-height: 1.2; }
	.scan-rows { margin-top: 1rem; display: grid; gap: .22rem; }
	.scan-rows :global(.scan-row) {
		width: 100%;
		height: auto;
		border-radius: .65rem;
		border: 1px solid color-mix(in srgb, var(--edge) 62%, transparent);
		padding: 0;
		text-align: left;
		font-weight: 500;
		color: var(--ink);
		background: color-mix(in srgb, var(--surface) 70%, var(--card));
	}
	.scan-rows :global(.scan-row > span:first-child) { display: block; width: 100%; }
	.scan-row-content {
		display: grid;
		grid-template-columns: clamp(1.8rem, 3.8cqi, 3.5rem) minmax(0, 1fr) minmax(0, auto) auto;
		align-items: center;
		gap: clamp(.35rem, 1.15cqi, .95rem);
		min-height: clamp(3.25rem, 5.65cqi, 4.5rem);
		padding: .4rem .8rem;
	}
	.scan-rows :global(.cleanup-row) {
		box-shadow: inset 4px 0 #136cff;
		background: color-mix(in srgb, var(--card) 80%, #82baf6);
	}
	.scan-rows :global(.scan-row:not(:disabled):hover) {
		background: color-mix(in srgb, var(--card) 66%, #82baf6);
	}
	.row-icon { display: inline-flex; font-size: clamp(1.6rem, 3.7cqi, 3.35rem); }
	.row-title { font-size: var(--system-size-md); font-weight: 750; overflow-wrap: anywhere; }
	.row-values { display: grid; min-width: 0; max-width: 28ch; text-align: right; font-variant-numeric: tabular-nums; }
	.row-values small { display: block; overflow: hidden; text-overflow: ellipsis; white-space: nowrap; color: var(--muted); }
	.unavailable { color: var(--muted); }
	.row-arrow { display: grid; place-items: center; transform: rotate(-90deg); }
	.cleanup { display: flex; flex-direction: column; gap: .75rem; }
	.cleanup-ring {
		display: grid;
		place-items: center;
		position: relative;
		isolation: isolate;
		width: clamp(8.8rem, 19cqi, 15rem);
		max-width: 100%;
		margin-inline: auto;
		aspect-ratio: 1;
		border-radius: 50%;
		background: var(--segments);
	}
	.cleanup-ring::before { content: ''; position: absolute; z-index: -1; inset: 12%; border-radius: 50%; background: var(--card); }
	.ring-label { display: grid; text-align: center; line-height: 1.15; }
	.ring-label strong { font-size: var(--system-size-lg); font-weight: 800; }
	.ring-label span { margin-top: .3rem; font-size: var(--system-size-sm); }
	.cleanup-legend li { display: grid; grid-template-columns: auto minmax(0, 1fr) auto; align-items: center; gap: .65rem; padding: .38rem .1rem; }
	.cleanup-legend li + li { border-top: 1px solid color-mix(in srgb, var(--edge) 70%, transparent); }
	.cleanup-legend strong { font-variant-numeric: tabular-nums; }
	.key { width: .9rem; height: .9rem; background: var(--key-color); border-radius: 50%; }
	.cleanup-note, .cleanup-empty { color: var(--muted); }
	.cleanup-note { font-size: var(--system-size-sm); }
	.cleanup-empty { padding-block: 1rem; }
	.cleanup :global(.review) { margin-top: auto; width: 100%; font-size: var(--system-size-md); }
	.cleanup :global(.review:enabled) { border-color: #0575f4; background: linear-gradient(155deg, #0797ef, #0053ee); color: white; }
	.notice { margin-bottom: .65rem; }
	.scan-footer {
		display: flex;
		flex-wrap: wrap;
		align-items: center;
		justify-content: space-between;
		gap: .2rem .75rem;
		margin-top: .8rem;
		padding: .45rem 1rem;
		background: color-mix(in srgb, var(--surface) 94%, #80e5bb);
	}
	.scan-footer p { display: flex; align-items: center; gap: .55rem; }
	.scan-footer p :global(svg) { flex: none; }
	.history-list li { display: flex; flex-wrap: wrap; justify-content: space-between; gap: .35rem .75rem; border-bottom: 1px solid oklch(var(--b3)); padding: .55rem 0; }
	.history-list strong { margin-left: auto; }
	@container (max-width: 52rem) { .results-layout { grid-template-columns: 1fr; } }
	@container (max-width: 31rem) {
		.scan-row-content { grid-template-columns: auto minmax(0, 1fr) auto; }
		.row-icon { grid-row: span 2; }
		.row-values { grid-column: 2; grid-row: 2; text-align: left; }
		.row-arrow { grid-column: 3; grid-row: 1 / span 2; }
	}
</style>
