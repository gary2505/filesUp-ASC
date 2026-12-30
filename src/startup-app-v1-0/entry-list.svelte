<script lang="ts">
	import { _, locale } from 'svelte-i18n';
	import Button from '$lib/ui/tpl/button.svelte';
	import GridView from '$lib/ui/tpl/grid-view.svelte';
	import IconButton from '$lib/ui/tpl/icon-btn.svelte';
	import Input from '$lib/ui/tpl/input.svelte';
	import Select from '$lib/ui/tpl/select.svelte';
	import Switcher from '$lib/ui/tpl/switcher.svelte';
	import AppIcon from './app-icon.svelte';
	import {
		idFor,
		impact,
		impactLabels,
		needsReview,
		readOnlyReason,
		sourceFilters,
		sources,
		type Entry
	} from './model';

	let {
		entries,
		selectedId,
		busy,
		loading,
		failed,
		onselect,
		ontoggle
	}: {
		entries: Entry[];
		selectedId: string | null;
		busy: boolean;
		loading: boolean;
		failed: boolean;
		onselect: (entry: Entry) => void;
		ontoggle: (entry: Entry, enabled: boolean) => Promise<boolean>;
	} = $props();

	const id = $props.id();
	const tabs = $derived([
		{ label: $_('system.all' /* All */), match: () => true },
		{ label: $_('system.enabled' /* Enabled */), match: (entry: Entry) => entry.enabled === true },
		{ label: $_('system.disabled' /* Disabled */), match: (entry: Entry) => entry.enabled === false },
		{ label: $_('system.needs_review' /* Needs review */), match: needsReview }
	]);
	const columns = [
		{ key: 'app', labelKey: 'system.app' /* App */, className: 'app-column' },
		{ key: 'impact', labelKey: 'system.impact' /* Impact */, className: 'impact-column' },
		{ key: 'sign-in', labelKey: 'system.start_at_sign_in' /* Start at sign-in */, className: 'setting-column' }
	] as const;
	type Column = (typeof columns)[number]['key'];
	const impactOrder = { high: 3, medium: 2, low: 1, none: 0 };
	const collate = $derived(new Intl.Collator($locale ?? undefined, { numeric: true, sensitivity: 'base' }));

	let query = $state('');
	let filter = $state('all');
	let active = $state(0);
	let sort = $state<{ column: Column; direction: 'ascending' | 'descending' }>({
		column: 'app',
		direction: 'ascending'
	});
	let pending = $state<{ id: string; enabled: boolean } | null>(null);
	const availableFilters = $derived(
		sourceFilters.filter(
			({ value, match }) => value === 'all' || entries.some(({ key }) => match(key.source))
		)
	);
	const matching = $derived.by(() => {
		const text = query.trim().toLocaleLowerCase();
		const match = availableFilters.find(({ value }) => value === filter)?.match;
		return entries.filter((entry) => {
			return (
				(!match || match(entry.key.source)) &&
				(!text ||
					[entry.label, entry.publisher, entry.path].some((value) =>
						value?.toLocaleLowerCase().includes(text)
					))
			);
		});
	});
	const shown = $derived(matching.filter(tabs[active].match).sort(compare));

	function toggleSort(column: Column): void {
		const direction =
			sort.column === column
				? sort.direction === 'ascending'
					? 'descending'
					: 'ascending'
				: column === 'app'
					? 'ascending'
					: 'descending';
		sort = { column, direction };
	}

	function value(entry: Entry): number | null {
		if (sort.column === 'sign-in') return entry.enabled === null ? null : Number(entry.enabled);
		const rating = impact(entry);
		return rating in impactOrder ? impactOrder[rating as keyof typeof impactOrder] : null;
	}

	function compare(first: Entry, second: Entry): number {
		const names =
			collate.compare(first.label, second.label) || collate.compare(idFor(first), idFor(second));
		const direction = sort.direction === 'ascending' ? 1 : -1;
		if (sort.column === 'app') return names * direction;
		const a = value(first);
		const b = value(second);
		if (a === null || b === null) return Number(a === null) - Number(b === null) || names;
		return (a - b) * direction || names;
	}

	async function toggle(entry: Entry, enabled: boolean): Promise<void> {
		pending = { id: idFor(entry), enabled };
		try {
			await ontoggle(entry, enabled);
		} finally {
			pending = null;
		}
	}
</script>

<section class="startup-card entry-list" aria-label={$_('system.startup_app_list' /* Startup app list */)}>
	<div class="list-tools">
		<div class="search">
			<svg
				viewBox="0 0 24 24"
				fill="none"
				stroke="currentColor"
				stroke-width="1.8"
				aria-hidden="true"
			>
				<circle cx="10.5" cy="10.5" r="6.5" /><path d="m16 16 4.5 4.5" />
			</svg>
			<Input
				id={id + '-search'}
				bind:value={query}
				type="search"
				ariaLabel={$_('system.search_apps_or_publishers' /* Search apps or publishers */)}
				placeholder={$_('system.search_apps_or_publishers' /* Search apps or publishers */)}
			/>
		</div>
		<div class="source-filter">
			<svg
				viewBox="0 0 24 24"
				fill="none"
				stroke="currentColor"
				stroke-width="1.8"
				aria-hidden="true"
			>
				<path stroke-linejoin="round" d="M3 4h18l-7 8v6l-4 2v-8z" />
			</svg>
			<Select
				id={id + '-filter'}
				items={availableFilters.map(({ value, labelKey }) => ({ value, label: $_(labelKey) }))}
				bind:value={filter}
				ariaLabel={$_('system.filter_by_startup_source' /* Filter by startup source */)}
			/>
		</div>
	</div>

	<div class="status-filters" role="group" aria-label={$_('system.filter_by_startup_status' /* Filter by startup status */)}>
		{#each tabs as tab, index (index)}
			<Button
				id={id + '-status-' + index}
				class="btn-ghost status-filter"
				aria-pressed={active === index}
				onclick={() => (active = index)}
			>
				{tab.label} <span class="badge badge-sm">{matching.filter(tab.match).length}</span>
			</Button>
		{/each}
	</div>

	<GridView {id} ariaLabel={$_('startup_apps' /* Startup apps */)} class="flex-1" tableClass="min-w-[24rem]">
		{#snippet headers()}
			<tr>
				{#each columns as column (column.key)}
					<th
						scope="col"
						class={column.className}
						aria-sort={sort.column === column.key ? sort.direction : undefined}
					>
						<Button
							id={id + '-sort-' + column.key}
							class="btn-ghost sort-header"
							title={$_('system.sort_by_column' /* Sort by {column} */, { values: { column: $_(column.labelKey) } })}
							onclick={() => toggleSort(column.key)}
						>
							{$_(column.labelKey)}
							<span aria-hidden="true" class="sort-arrow">
								{sort.column === column.key ? (sort.direction === 'ascending' ? '↑' : '↓') : '↕'}
							</span>
						</Button>
					</th>
				{/each}
				<th scope="col" class="info-column"><span class="sr-only">{$_('system.details' /* Details */)}</span></th>
			</tr>
		{/snippet}
		{#each shown as entry (idFor(entry))}
			{@const detailsId = id + '-app-' + encodeURIComponent(idFor(entry))}
			{@const selected = selectedId === idFor(entry)}
			{@const rating = impact(entry)}
			<tr class:chosen={selected}>
				<th scope="row">
					<button
						id={detailsId}
						type="button"
						class="app-link"
						aria-pressed={selected}
						title={entry.label + ' · ' + $_(sources[entry.key.source])}
						onclick={() => onselect(entry)}
					>
						<AppIcon {entry} />
						<span class="min-w-0">
							<strong class="block truncate">{entry.label}</strong>
							<span class="publisher block truncate">{entry.publisher ?? $_('system.unknown_publisher' /* Unknown publisher */)}</span>
						</span>
					</button>
				</th>
				<td>
					<div class="impact" class:review={needsReview(entry)}>
						{#if rating === 'high' || rating === 'medium' || rating === 'low'}
							<span class="rating-dot {rating}" aria-hidden="true"></span>
						{:else if rating === 'missing' || rating === 'unresolved' || rating === 'unknown'}
							<svg
								viewBox="0 0 24 24"
								fill="none"
								stroke="currentColor"
								stroke-width="1.8"
								aria-hidden="true"
							>
								<path
									d="M12 8v5m0 3v1m-2-13L2.8 17A2 2 0 0 0 4.6 20h14.8a2 2 0 0 0 1.8-3L14 4a2.3 2.3 0 0 0-4 0Z"
								/>
							</svg>
						{/if}
						<span>{$_(impactLabels[rating])}</span>
					</div>
				</td>
				<td>
					{#if entry.enabled === null || !entry.canChange}
						<span class="text-base-content/70" title={$_(readOnlyReason(entry))}>
							{entry.enabled === null ? $_('system.unknown' /* Unknown */) : entry.enabled ? $_('system.on_read_only' /* On · Read-only */) : $_('system.off_read_only' /* Off · Read-only */)}
						</span>
					{:else}
						<Switcher
							id={detailsId + '-switch'}
							label=""
							ariaLabel={$_('system.start_app_at_sign_in' /* Start {app} at sign-in */, { values: { app: entry.label } })}
							checked={pending?.id === idFor(entry) ? pending.enabled : entry.enabled}
							disabled={busy || !entry.canChange}
							onLabel={$_('system.on' /* On */)}
							offLabel={$_('system.off' /* Off */)}
							onchange={(next) => void toggle(entry, next)}
						/>
						{#if entry.requiresAdministrator}
							<span class="block system-text-sm text-base-content/70" role="status">
								{pending?.id === idFor(entry) ? $_('system.waiting_for_windows_approval' /* Waiting for Windows approval… */) : $_('system.administrator_approval' /* Administrator approval */)}
							</span>
						{:else if pending?.id === idFor(entry)}
							<span class="sr-only" role="status">{$_('system.saving_sign_in_setting' /* Saving sign-in setting… */)}</span>
						{/if}
					{/if}
				</td>
				<td>
					<IconButton
						id={detailsId + '-info'}
						label={$_('system.details_for_app' /* Details for {app} */, { values: { app: entry.label } })}
						aria-pressed={selected}
						onclick={() => onselect(entry)}
					>
						<svg
							class="h-5 w-5"
							viewBox="0 0 24 24"
							fill="none"
							stroke="currentColor"
							stroke-width="1.8"
							aria-hidden="true"
						>
							<circle cx="12" cy="12" r="9" /><path d="M12 11v6m0-10v1" />
						</svg>
					</IconButton>
				</td>
			</tr>
		{:else}
			<tr
				><td colspan="4">
					<p class="empty" role="status">
						{loading
							? $_('system.loading_startup_apps' /* Loading startup apps… */)
							: failed
								? $_('system.the_startup_list_is_unavailable' /* The startup list is unavailable. */)
								: entries.length
									? $_('system.no_apps_match_these_filters' /* No apps match these filters. */)
									: $_('system.no_startup_apps_were_found' /* No startup apps were found. */)}
					</p>
				</td></tr
			>
		{/each}
	</GridView>
</section>

<style>
	.entry-list {
		display: flex;
		flex-direction: column;
		padding: 0.7rem;
	}
	.list-tools {
		display: grid;
		grid-template-columns: minmax(0, 1fr) minmax(8rem, auto);
		gap: clamp(0.5rem, 2vw, 1.65rem);
		padding: 0.35rem 0.35rem 0.8rem;
	}
	.search,
	.source-filter {
		position: relative;
	}
	.search svg,
	.source-filter > svg {
		position: absolute;
		inset: 50% auto auto 0.85rem;
		transform: translateY(-50%);
		width: 1.25rem;
		color: var(--startup-muted);
		pointer-events: none;
	}
	.search :global(input) {
		padding-inline-start: 2.6rem;
		border-color: var(--startup-border);
		background: var(--startup-field);
	}
	.search :global(input::placeholder) {
		color: var(--startup-muted);
	}
	.search :global(input:focus) {
		border-color: var(--startup-accent);
	}
	.source-filter > svg {
		z-index: 1;
	}
	.source-filter :global(button) {
		padding-inline-start: 2.5rem;
		border-color: var(--startup-border);
	}
	.source-filter :global(button:focus-visible) {
		border-color: var(--startup-accent);
	}
	.status-filters {
		display: flex;
		flex-wrap: wrap;
		gap: 0.22rem;
		margin: 0 0.35rem 0.8rem;
	}
	.status-filters :global(.status-filter) {
		min-height: 2.35rem;
		height: auto;
		padding: 0.45rem 0.7rem;
		font-size: var(--system-size-md);
		font-weight: 500;
		border-bottom: 2px solid transparent;
		border-radius: 0.55rem 0.55rem 0.25rem 0.25rem;
	}
	.status-filters :global(.status-filter[aria-pressed='true']) {
		background: var(--startup-tint);
		border-bottom-color: var(--startup-accent);
		color: var(--startup-accent);
		font-weight: 700;
	}
	.badge {
		margin-inline-start: 0.22rem;
		border: 0;
		border-radius: 0.4rem;
		background: var(--startup-field);
		font-weight: 650;
	}
	.entry-list :global(thead th) {
		text-align: left;
	}
	.entry-list :global(.app-column) {
		width: 48%;
	}
	.entry-list :global(.impact-column) {
		width: 20%;
	}
	.entry-list :global(.setting-column) {
		width: 24%;
	}
	.info-column {
		width: 8%;
	}
	.entry-list :global(thead) {
		background: var(--startup-field);
	}
	.entry-list :global(thead tr th) {
		height: 2.65rem;
		font-weight: 650;
	}
	.entry-list :global(.sort-header) {
		min-height: 2rem;
		height: auto;
		padding: 0.15rem 0;
		gap: 0.3rem;
		font: inherit;
		text-align: start;
	}
	.sort-arrow {
		color: var(--startup-muted);
	}
	th[aria-sort] .sort-arrow {
		color: var(--startup-accent);
	}
	.entry-list :global(tbody tr:not(:last-child)) {
		border-color: var(--startup-border);
	}
	.entry-list :global(tbody tr th) {
		padding: 0.4rem 0.75rem;
	}
	.entry-list :global(tbody tr.chosen) {
		background: var(--startup-selected);
	}
	.entry-list :global(tbody td:last-child) {
		padding-inline: 0;
		text-align: center;
	}
	.entry-list :global(.toggle:checked) {
		border-color: var(--startup-accent);
		background-color: var(--startup-accent);
		color: var(--startup-accent);
	}
	.app-link {
		display: flex;
		width: 100%;
		align-items: center;
		gap: 0.85rem;
		min-height: 3.7rem;
		text-align: start;
		border-radius: 0.4rem;
	}
	.app-link:focus-visible {
		outline: 2px solid var(--startup-accent);
	}
	.app-link strong {
		font-size: var(--system-size-md);
		font-weight: 700;
	}
	.publisher {
		color: var(--startup-muted);
		font-weight: 400;
	}
	.impact {
		display: flex;
		align-items: center;
		gap: 0.35rem;
		color: var(--startup-muted);
	}
	.impact svg {
		width: 1rem;
		flex: none;
		color: var(--startup-warning);
	}
	.impact.review {
		color: inherit;
	}
	.rating-dot {
		width: 0.62rem;
		height: 0.62rem;
		flex: none;
		border-radius: 50%;
	}
	.rating-dot.high {
		background: #cf3733;
	}
	.rating-dot.medium {
		background: #e8ac08;
	}
	.rating-dot.low {
		background: #209344;
	}
	.empty {
		padding: 1rem 0.25rem;
		color: var(--startup-muted);
	}
</style>
