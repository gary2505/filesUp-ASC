<script lang="ts">
	import { nativeSystemMessage } from './native-messages';
	import { _, locale } from 'svelte-i18n';
	import { onMount } from 'svelte';
	import { readRecentChanges, refreshRecentChanges } from '$lib/features/sidepanel/p0-bridge';
	import { formatBytes } from '$lib/shared/format';
	import Chevron from '$lib/ui/icons/chevron-down.svelte';
	import FolderIcon from '$lib/ui/icons/folder.svelte';
	import RefreshIcon from '$lib/ui/icons/refresh.svelte';
	import Button from '$lib/ui/tpl/button.svelte';
	import Select from '$lib/ui/tpl/select.svelte';
	import {
		changeCategory, changeDateRange, changeDetail, changeFilters, changeTitle, changeValue, dateInputValue, dateFormat,
		datePresets, dayFormat, offsetDay, signedBytes, summarizeChanges, type ChangeEvent, type DatePreset, type RecentChangesReport
	} from './recent-changes-model';
	import ToolIcon from './tool-icon.svelte';
	import WorkspaceFrame from './workspace-frame.svelte';

	let { report = $bindable(), onopenfolder }: {
		report?: RecentChangesReport;
		onopenfolder: (path: string) => void;
	} = $props();
	const id = $props.id();
	const dateLabel = $derived(new Intl.DateTimeFormat($locale ?? undefined, dateFormat));
	const dayLabel = $derived(new Intl.DateTimeFormat($locale ?? undefined, dayFormat));
	const timeLabel = $derived(new Intl.DateTimeFormat($locale ?? undefined, { hour: 'numeric', minute: '2-digit' }));
	const limit = 80;
	const today = new Date();
	let now = $state(today);
	let preset = $state<DatePreset>('week');
	let from = $state(dateInputValue(offsetDay(today, -6)));
	let to = $state(dateInputValue(today));
	let category = $state('all');
	let shown = $state(limit);
	let pending = $state.raw<AbortController>();
	let error = $state('');
	let destroyed = false;

	const range = $derived(changeDateRange(preset, now, from, to));
	const rangeTitle = $derived(range.valid ? dateLabel.formatRange(range.start, range.end) : $_('system.choose_a_date_range' /* Choose a date range */));
	const inRange = $derived(report?.events.filter(({ at }) => range.valid && at >= range.start.getTime() && at < range.until.getTime()) ?? []);
	const stats = $derived(summarizeChanges(inRange));
	const matching = $derived(inRange.filter((event) => category === 'all' || changeCategory(event) === category));
	const days = $derived.by(() => {
		const groups = new Map<string, ChangeEvent[]>();
		for (const event of matching.slice(0, shown)) {
			const day = dateInputValue(new Date(event.at));
			const group = groups.get(day);
			if (group) group.push(event);
			else groups.set(day, [event]);
		}
		return [...groups.values()];
	});

	onMount(() => {
		void refresh();
		return () => { destroyed = true; pending?.abort(); };
	});

	async function refresh(): Promise<void> {
		if (pending) return;
		const active = new AbortController();
		pending = active;
		error = '';
		try {
			if (!report) {
				try {
					const previous = await readRecentChanges(active.signal);
					if (!active.signal.aborted) report = previous;
				} catch {
					// Refresh still runs when the initial history read is unavailable.
				}
			}
			if (active.signal.aborted) return;
			const next = await refreshRecentChanges(active.signal);
			if (!active.signal.aborted) {
				now = new Date();
				report = next;
			}
		} catch (reason) {
			if (!destroyed) error = nativeSystemMessage($_, reason, $_('system.could_not_refresh_recent_changes' /* Could not refresh Recent Changes. */));
		} finally {
			pending = undefined;
		}
	}

	function selectPreset(next: DatePreset): void {
		preset = next;
		shown = limit;
	}

	function dayHeading(at: number): string {
		const date = new Date(at);
		const start = offsetDay(date).getTime();
		if (start === offsetDay(now).getTime()) return $_('system.today_date' /* Today, {date} */, { values: { date: dayLabel.format(date) } });
		if (start === offsetDay(now, -1).getTime()) return $_('system.yesterday_date' /* Yesterday, {date} */, { values: { date: dayLabel.format(date) } });
		return dateLabel.format(date);
	}

	function icon(event: ChangeEvent): 'storage' | 'startup' | 'apps' | 'privacy' | 'cleanup' | 'duplicates' {
		const group = changeCategory(event);
		if (group !== 'cleanup') return group;
		if (event.kind === 'browser-cleanup') return 'privacy';
		return event.kind === 'recycled' ? 'duplicates' : 'cleanup';
	}
</script>

<WorkspaceFrame title={$_('recent_changes' /* Recent Changes */)} icon="history">
	{#snippet subtitle()}<p>{rangeTitle}</p>{/snippet}
	{#snippet actions()}
		<div class="system-scan-actions">
			<Button id={`${id}-refresh`} class="system-scan-action" loading={!!pending} onclick={() => void refresh()}>
				<RefreshIcon size={24} title="" class="text-success" /> {$_('system.refresh' /* Refresh */)}
			</Button>
		</div>
	{/snippet}

	<div class="surface filters">
		<div class="presets" role="group" aria-label={$_('system.date_range' /* Date range */)}>
			{#each datePresets as option (option.id)}
				<Button id={`${id}-${option.id}`} class={preset === option.id ? 'btn-primary active-filter' : 'btn-ghost'}
					aria-pressed={preset === option.id} onclick={() => selectPreset(option.id)}>{$_(option.labelKey)}</Button>
			{/each}
			<Button id={`${id}-custom`} class={preset === 'custom' ? 'btn-primary active-filter' : 'btn-ghost'}
				aria-pressed={preset === 'custom'} onclick={() => selectPreset('custom')}>
				{$_('system.custom_range' /* Custom range */)} <Chevron size={16} title="" />
			</Button>
		</div>
		<Select id={`${id}-category`} class="category" ariaLabel={$_('system.change_type' /* Change type */)} items={changeFilters.map(({ value, labelKey }) => ({ value, label: $_(labelKey) }))}
			bind:value={category} onchange={() => { shown = limit; }} />
		{#if preset === 'custom'}
			<div class="custom-range">
				<label>{$_('system.from' /* From */)} <input class="input input-bordered input-sm" type="date" bind:value={from} onchange={() => (shown = limit)} /></label>
				<label>{$_('system.through' /* Through */)} <input class="input input-bordered input-sm" type="date" bind:value={to} onchange={() => (shown = limit)} /></label>
				{#if !range.valid}<p class="text-error" role="alert">{$_('system.choose_a_start_date_on_or_before_the_end_date' /* Choose a start date on or before the end date. */)}</p>{/if}
			</div>
		{/if}
	</div>

	<div class="change-stats" aria-label={$_('system.changes_in_the_selected_date_range' /* Changes in the selected date range */)}>
		<div class="surface stat-card">
			<span class="stat-icon"><ToolIcon name="storage" /></span>
			<div><strong>{stats.diskDelta === null ? '—' : signedBytes(stats.diskDelta)}</strong><span>{$_('system.disk_space_used' /* Disk space used */)}</span></div>
		</div>
		<div class="surface stat-card">
			<span class="stat-icon"><ToolIcon name="startup" /></span>
			<div><strong>{stats.startupAdded.toLocaleString()}</strong><span>{$_('system.new_startup_apps' /* New startup apps */)}</span></div>
		</div>
		<div class="surface stat-card" title={$_('system.sizes_reported_by_completed_file_removals' /* Sizes reported by completed file removals */)}>
			<span class="stat-icon"><ToolIcon name="cleanup" /></span>
			<div><strong>{formatBytes(stats.freed)}</strong><span>{$_('system.space_freed' /* Space freed */)}</span></div>
		</div>
	</div>

	{#if pending}<p class="status-line" role="status">{$_('system.checking_windows_for_changes' /* Checking Windows for changes… */)}</p>{/if}
	{#if error}<p class="status-line text-error" role="alert">{error}</p>{/if}
	{#if report?.warnings.length}
		<ul class="status-line" aria-label={$_('system.checks_that_need_attention' /* Checks that need attention */)}>
			{#each report.warnings as warning}<li>{nativeSystemMessage($_, warning)}</li>{/each}
		</ul>
	{/if}
	<section class="surface change-timeline" aria-label={$_('system.change_timeline' /* Change timeline */)}>
		{#if days.length}
			{#each days as events, dayIndex (dateInputValue(new Date(events[0].at)))}
				<div class="timeline-day">
					<h2>{dayHeading(events[0].at)}</h2>
					{#each events as event, eventIndex}
						{@const detail = changeDetail(event, $_)}
						<details class="event-row">
							<summary>
								<time datetime={new Date(event.at).toISOString()}>{timeLabel.format(event.at)}</time>
								<span class="event-icon">
									{#if event.kind === 'folder'}<FolderIcon size={24} title="" class="text-warning" />
									{:else}<ToolIcon name={icon(event)} />{/if}
								</span>
								<span class="event-title">{changeTitle(event, $_)}</span>
								<span class="event-value" class:grew={changeCategory(event) === 'storage' && event.bytes > 0}
									class:freed={event.kind === 'cleanup' || event.kind === 'browser-cleanup'}>
									{changeValue(event, $_)}
								</span>
								<Chevron size={18} title="" />
							</summary>
							<div class="event-detail">
								{#if event.since !== null}
									<p>{$_('system.change_snapshot_dates' /* Detected {value1} at {value2}. Previous snapshot {value3} at {value4}. */, { values: { value1: dateLabel.format(event.at), value2: timeLabel.format(event.at), value3: dateLabel.format(event.since), value4: timeLabel.format(event.since) } })}</p>
								{:else}
									<p>{$_('system.recorded_by_filesup' /* Recorded by FilesUp. */)}</p>
								{/if}
								{#if event.items !== null}<p>{$_('system.items' /* {count, plural, one {# item} other {# items}} */, { values: { count: event.items } })}</p>{/if}
								{#if detail && detail !== changeValue(event, $_)}<p class="break-all">{detail}</p>{/if}
								{#if event.kind === 'folder' && event.detail}
									<Button id={`${id}-folder-${dayIndex}-${eventIndex}`} class="btn-link px-0" onclick={() => onopenfolder(event.detail!)}>
										{$_('system.open_folder' /* Open folder */)}
									</Button>
								{/if}
							</div>
						</details>
					{/each}
				</div>
			{/each}
			{#if matching.length > shown}
				<Button id={`${id}-more`} class="btn-ghost mt-2" onclick={() => (shown += limit)}>{$_('system.show_more_changes' /* Show more changes */)}</Button>
			{/if}
		{:else if !pending && range.valid}
			<p class="empty">{$_('system.no_recorded_changes_match_these_filters' /* No recorded changes match these filters. */)}</p>
		{/if}
		{#if !pending}
			<p class="timeline-footnote">
				{$_('system.windows_changes_are_detected_between_checks_folder_changes_come_fr' /* Windows changes are detected between checks. Folder changes come from Disk Analyzer scans. */)}
				{#if report?.checkedAt}{$_('system.last_checked_value1_at_value2' /* Last checked {value1} at {value2}. */, { values: { value1: dateLabel.format(report.checkedAt), value2: timeLabel.format(report.checkedAt) } })}{/if}
			</p>
		{/if}
	</section>
</WorkspaceFrame>

<style>
	.surface { border: 1px solid var(--edge); border-radius: 1.05rem; background: var(--card); box-shadow: var(--card-shadow); }
	.filters, .presets, .custom-range, .custom-range label { display: flex; align-items: center; flex-wrap: wrap; gap: .4rem; }
	.filters { justify-content: space-between; padding: .55rem .75rem; }
	.filters :global(.category) { min-width: min(13rem, 100%); }
	.filters :global(.active-filter) { border-color: #0575f4; background: linear-gradient(155deg, #0797ef, #0053ee); color: white; }
	.custom-range { width: 100%; gap: .65rem; padding-top: .45rem; }
	.change-stats { display: grid; grid-template-columns: repeat(3, minmax(0, 1fr)); gap: .8rem; margin-block: 1rem; }
	.stat-card { display: flex; align-items: center; gap: clamp(.7rem, 1.5cqi, 1.45rem); padding: clamp(.8rem, 1.7cqi, 1.6rem); }
	.stat-icon { display: inline-flex; flex: none; font-size: clamp(1.8rem, 4.2cqi, 3.7rem); border-right: 1px solid var(--edge); padding-right: clamp(.4rem, 1.45cqi, 1.3rem); }
	.stat-card div { display: grid; min-width: 0; }
	.stat-card strong { font-size: var(--system-size-lg); line-height: 1.15; font-weight: 780; font-variant-numeric: tabular-nums; }
	.stat-card div span { color: var(--muted); }
	.change-timeline { padding: .85rem; }
	.timeline-day + .timeline-day { margin-top: .8rem; }
	.change-timeline h2 { border-radius: .55rem; background: color-mix(in srgb, var(--card) 72%, #83b8f2); padding: .4rem .65rem; font-size: var(--system-size-lg); font-weight: 750; }
	.event-row + .event-row { border-top: 1px solid color-mix(in srgb, var(--edge) 74%, transparent); }
	.event-row summary { display: grid; align-items: center; grid-template-columns: minmax(5.5rem, .32fr) 2.6rem minmax(0, 2fr) minmax(0, .84fr) auto; gap: .75rem; min-height: 3rem; padding: .35rem .65rem; cursor: pointer; list-style: none; }
	.event-row summary::-webkit-details-marker { display: none; }
	.event-row summary:hover { background: color-mix(in srgb, var(--card) 78%, #b0d3f9); }
	.event-row[open] summary > :global(svg:last-child) { transform: rotate(180deg); }
	.event-row time, .event-detail, .timeline-footnote, .status-line, .empty { color: var(--muted); }
	.event-row time, .event-value { font-variant-numeric: tabular-nums; }
	.event-icon { display: inline-flex; align-items: center; justify-self: center; font-size: 1.8rem; }
	.event-title, .event-value { overflow-wrap: anywhere; }
	.event-value { justify-self: start; }
	.grew, .freed { padding: .13rem .55rem; border-radius: .9rem; font-weight: 650; }
	.grew { color: #5e3d05; background: #ffe6a1; }
	.freed { color: #164321; background: #d5f7cf; }
	.event-detail { padding: .4rem .65rem .7rem; font-size: var(--system-size-sm); }
	.timeline-footnote { padding: .65rem .65rem 0; font-size: var(--system-size-sm); }
	.status-line { margin: .5rem .25rem; }
	.empty { padding: .25rem .65rem; }
	@container (max-width: 42rem) {
		.change-stats { grid-template-columns: 1fr; gap: .45rem; }
		.event-row summary { grid-template-columns: auto minmax(0, 1fr) auto; gap: .3rem .45rem; }
		.event-icon { grid-column: 1; grid-row: 2; }
		.event-title { grid-column: 2; grid-row: 1; }
		.event-value { grid-column: 2; grid-row: 2; }
		.event-row summary > :global(svg:last-child) { grid-column: 3; grid-row: 1 / span 2; }
	}
</style>
