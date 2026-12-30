<script lang="ts">
	import { nativeSystemMessage } from './native-messages';
	import { _ } from 'svelte-i18n';
	import { onMount, tick } from 'svelte';
	import Button from '$lib/ui/tpl/button.svelte';
	import { openSystemTool } from '$lib/features/sidepanel/p0-bridge';
	import ClockIcon from '$lib/ui/icons/clock.svelte';
	import RefreshIcon from '$lib/ui/icons/refresh.svelte';
	import { isWindowsStore } from '$lib/stores/platform-store';
	import EntryList from '../startup-app-v1-0/entry-list.svelte';
	import Details from '../startup-app-v1-0/details.svelte';
	import AddDialog from '../startup-app-v1-0/add-dialog.svelte';
	import HistoryDialog from '../startup-app-v1-0/history-dialog.svelte';
	import { idFor, type Entry, type Snapshot, type Update } from '../startup-app-v1-0/model';
	import { startup } from '../startup-app-v1-0/service';
	import HistoryArrows from './history-arrows.svelte';
	import ToolIcon from './tool-icon.svelte';

	const id = $props.id();
	let heading: HTMLHeadingElement;
	let entries = $state.raw<Entry[]>([]);
	let warnings = $state<string[]>([]);
	let selectedId = $state<string | null>(null);
	let selected = $derived(entries.find((entry) => idFor(entry) === selectedId));
	let scan = $state.raw<AbortController>();
	let loaded = $state(false);
	let impactRequiresAccess = $state(false);
	let readingImpact = $state(false);
	let loadError = $state('');
	let changeError = $state('');
	let changeNotice = $state('');
	let historyWarning = $state('');
	let mutating = $state(false);
	let adding = $state(false);
	let historyOpen = $state(false);
	let detailsTrigger: HTMLElement | null = null;
	let destroyed = false;
	const loading = $derived(!!scan);
	const busy = $derived(loading || mutating || adding || readingImpact);
	const enabledCount = $derived(entries.filter((entry) => entry.enabled === true).length);
	const disabledCount = $derived(entries.filter((entry) => entry.enabled === false).length);

	function sorted(values: Entry[]): Entry[] {
		return values.sort((first, second) => first.label.localeCompare(second.label));
	}

	function showSnapshot(snapshot: Snapshot): void {
		entries = sorted(snapshot.entries);
		warnings = snapshot.warnings;
		impactRequiresAccess = snapshot.impactRequiresAccess;
	}

	async function load(): Promise<void> {
		if (busy || destroyed) return;
		const controller = new AbortController();
		scan = controller;
		loadError = '';
		try {
			const snapshot = await startup.list(controller.signal);
			if (controller.signal.aborted) return;
			showSnapshot(snapshot);
			if (!loaded || (selectedId !== null && !selected)) selectedId = entries[0] ? idFor(entries[0]) : null;
			loaded = true;
		} catch (error) {
			if (!controller.signal.aborted) loadError = nativeSystemMessage($_, error, $_('system.could_not_load_startup_apps' /* Could not load startup apps. */));
		} finally {
			scan = undefined;
		}
	}

	function refresh(): void {
		changeError = '';
		changeNotice = '';
		void load();
	}

	async function readImpact(): Promise<void> {
		if (busy) return;
		readingImpact = true;
		changeError = '';
		changeNotice = '';
		try {
			const wasSelected = selectedId !== null;
			const snapshot = await startup.readImpact();
			if (destroyed) return;
			showSnapshot(snapshot);
			if (wasSelected && !selected) selectedId = entries[0] ? idFor(entries[0]) : null;
			if (!entries.some((entry) => entry.enabled && entry.measurement)) {
				changeError = $_('system.the_windows_reports_contain_no_measurements_matching_enabled_start' /* The Windows reports contain no measurements matching enabled startup apps. */);
			}
		} catch (error) {
			changeError = nativeSystemMessage($_, error, $_('system.could_not_read_windows_startup_impact' /* Could not read Windows startup impact. */));
		} finally {
			readingImpact = false;
		}
	}

	function select(entry: Entry): void {
		detailsTrigger = document.activeElement instanceof HTMLElement ? document.activeElement : null;
		selectedId = idFor(entry);
	}

	async function closeDetails(): Promise<void> {
		selectedId = null;
		await tick();
		(detailsTrigger?.isConnected ? detailsTrigger : heading).focus({ preventScroll: true });
	}

	function apply({ entry, historyWarning: warning }: Update): void {
		const key = idFor(entry);
		const previous = entries.find((item) => idFor(item) === key);
		if (previous && previous.path === entry.path && previous.command === entry.command) {
			entry.measurement ??= previous.measurement;
		}
		entries = previous
			? entries.map((item) => (item === previous ? entry : item))
			: sorted([...entries, entry]);
		historyWarning = warning ?? '';
	}

	async function toggle(entry: Entry, enabled: boolean): Promise<boolean> {
		if (busy || loadError || !entry.canChange || entry.enabled === null) return false;
		mutating = true;
		changeError = '';
		changeNotice = '';
		historyWarning = '';
		try {
			const result = await startup.setEnabled(entry, enabled);
			apply(result);
			changeNotice = result.entry.enabled ? $_('system.app_enabled_at_sign_in' /* {app} enabled at sign-in. */, { values: { app: result.entry.label } }) : $_('system.app_disabled_at_sign_in' /* {app} disabled at sign-in. */, { values: { app: result.entry.label } });
			return true;
		} catch (error) {
			changeError = nativeSystemMessage($_, error, $_('system.could_not_change_the_sign_in_setting' /* Could not change the sign-in setting. */));
			return false;
		} finally {
			mutating = false;
			if (changeError && !destroyed) void load();
		}
	}

	async function add(path: string, name: string): Promise<void> {
		mutating = true;
		changeError = '';
		try {
			const result = await startup.add(path, name);
			apply(result);
			selectedId = idFor(result.entry);
		} finally {
			mutating = false;
		}
	}

	async function reveal(path: string): Promise<void> {
		changeError = '';
		try {
			await startup.reveal(path);
		} catch (error) {
			changeError = nativeSystemMessage($_, error, $_('system.could_not_open_the_file_location' /* Could not open the file location. */));
		}
	}

	async function openSettings(): Promise<void> {
		changeError = '';
		try {
			await openSystemTool('startup-apps');
		} catch (error) {
			changeError = nativeSystemMessage($_, error, $_('system.could_not_open_windows_startup_apps' /* Could not open Windows Startup Apps. */));
		}
	}

	onMount(() => {
		heading.focus({ preventScroll: true });
		void load();
		return () => { destroyed = true; scan?.abort(); };
	});
</script>

<main class="startup system-ui" aria-labelledby={id + '-title'}>
	<div class="frame">
		<header class="heading">
			<div>
				<HistoryArrows disabled={mutating || adding} />
				<div class="title-row">
					<span class="title-icon"><ToolIcon name="startup" /></span>
					<div>
						<h1 id={id + '-title'} bind:this={heading} tabindex="-1">{$_('startup_apps' /* Startup Apps */)}</h1>
						<p class="counts" role="status">
							{#if loading}{$_('system.reading_windows_startup_settings' /* Reading Windows startup settings… */)}
							{:else if loaded}{$_('system.startup_app_counts' /* {count, plural, one {# app} other {# apps}} · {enabled, number} enabled · {disabled, number} disabled */, { values: { count: entries.length, enabled: enabledCount, disabled: disabledCount } })}
								{#if enabledCount + disabledCount < entries.length} {$_('system.value1_unknown' /* · {value1} unknown */, { values: { value1: entries.length - enabledCount - disabledCount } })}{/if}
							{:else}{$_('system.manage_which_apps_start_when_you_sign_in' /* Manage which apps start when you sign in. */)}{/if}
						</p>
					</div>
				</div>
			</div>
			{#if $isWindowsStore}
				<div class="actions">
					<Button id={id + '-refresh'} class="btn-outline history-button"
						loading={loading} disabled={mutating || adding || readingImpact} onclick={refresh}>
						<RefreshIcon title="" size={22} /> {$_('system.refresh' /* Refresh */)}
					</Button>
					{#if impactRequiresAccess}
						<Button
							id={id + '-read-impact'}
							class="btn-outline history-button"
							title={$_('system.read_the_windows_startup_reports_with_administrator_approval' /* Read the Windows startup reports with administrator approval */)}
							loading={readingImpact}
							disabled={loading || mutating || adding}
							onclick={() => void readImpact()}>{$_('system.read_windows_impact' /* Read Windows impact */)}</Button
						>
					{/if}
					<Button
						id={id + '-history'}
						class="btn-outline history-button"
						disabled={mutating}
						onclick={() => (historyOpen = true)}
					>
						<ClockIcon title="" size={22} /> {$_('system.history' /* History */)}
					</Button>
					<Button
						id={id + '-add'}
						class="btn-primary add-button"
						disabled={loading || mutating || readingImpact || !!loadError}
						onclick={() => (adding = true)}
					>
						<svg
							viewBox="0 0 24 24"
							fill="none"
							stroke="currentColor"
							stroke-width="1.8"
							aria-hidden="true"
						>
							<path d="M12 3v18M3 12h18" />
						</svg>
						{$_('system.add_app' /* Add app */)}
					</Button>
				</div>
			{/if}
		</header>

		{#if loadError || changeError}
			<div class="feedback" role="alert">
				<span>{loadError || changeError}</span>
				{#if loadError}
					<Button id={id + '-retry'} class="btn-ghost btn-sm" onclick={refresh}
						>{$_('system.retry' /* Retry */)}</Button
					>
				{/if}
			</div>
		{/if}
		{#if changeNotice}<p class="feedback confirmed" role="status">{changeNotice}</p>{/if}
		{#if historyWarning}<p class="feedback" role="status">{nativeSystemMessage($_, historyWarning)}</p>{/if}
		{#if warnings.length}
			<ul class="feedback" role="status">
				{#each warnings as warning}<li>{nativeSystemMessage($_, warning)}</li>{/each}
			</ul>
		{/if}

		<div class="content-grid" class:with-details={selected}>
			<EntryList
				{entries}
				{selectedId}
				{loading}
				busy={busy || !!loadError}
				failed={!!loadError}
				onselect={select}
				ontoggle={toggle}
			/>
			{#if selected}
				{#key selectedId}
					<Details
						entry={selected}
						busy={busy || !!loadError}
						onclose={() => void closeDetails()}
						ontoggle={toggle}
						onreveal={(path) => void reveal(path)}
						onopensettings={() => void openSettings()}
					/>
				{/key}
			{/if}
		</div>
	</div>
</main>

<AddDialog bind:open={adding} onadd={add} />
<HistoryDialog bind:open={historyOpen} />

<style>
	.startup {
		--startup-accent: #075fcc;
		--startup-warning: #a15d09;
		--startup-surface: oklch(var(--b1));
		--startup-muted: oklch(var(--bc) / 0.75);
		--startup-background: color-mix(in srgb, var(--startup-surface) 91%, #6b92c2);
		--startup-border: color-mix(in srgb, var(--startup-surface) 74%, #576b88);
		--startup-field: color-mix(in srgb, var(--startup-surface) 96%, #576b88);
		--startup-tint: color-mix(in srgb, var(--startup-surface) 91%, #68a6f3);
		--startup-selected: color-mix(in srgb, var(--startup-surface) 77%, #68a6f3);
		height: 100%;
		min-width: 0;
		overflow: auto;
		background: var(--startup-background);
		color: oklch(var(--bc));
	}
	:global([data-theme='dark']) .startup {
		--startup-accent: #85baff;
		--startup-warning: #f0bd67;
	}
	.frame {
		container-type: inline-size;
		display: flex;
		flex-direction: column;
		gap: 0.8rem;
		height: 100%;
		min-height: 26rem;
		padding: clamp(0.6rem, 1.25vw, 1.2rem);
	}
	.heading {
		display: flex;
		align-items: end;
		flex-wrap: wrap;
		justify-content: space-between;
		gap: 0.65rem;
		padding: 0.15rem 0.4rem 0.35rem;
	}
	.title-row { display: flex; align-items: center; gap: .75rem; }
	.title-icon { display: inline-flex; font-size: clamp(2rem, 4vw, 3.2rem); }
	.counts { margin-top: .25rem; color: var(--startup-muted); }
	h1 {
		font-size: var(--system-size-xl);
		font-weight: 775;
		line-height: 1.15;
		letter-spacing: -0.025em;
	}
	h1:focus {
		outline: none;
	}
	.actions {
		display: flex;
		flex-wrap: wrap;
		align-items: center;
		gap: clamp(0.45rem, 1.3vw, 1.25rem);
	}
	.actions :global(.btn) {
		min-height: 2.65rem;
		height: auto;
		padding: 0.4rem 0.85rem;
	}
	.actions :global(.history-button) {
		background: var(--startup-surface);
		border-color: var(--startup-border);
	}
	.actions :global(.add-button) {
		background: #0968de;
		border-color: #0968de;
		color: white;
	}
	.actions :global(.add-button:not(:disabled):hover) {
		background: #0758bf;
	}
	.actions svg {
		width: 1.3rem;
	}
	.feedback {
		display: flex;
		align-items: center;
		flex-wrap: wrap;
		gap: 0.45rem;
		padding: 0.45rem 0.7rem;
		border: 1px solid var(--startup-border);
		border-radius: 0.65rem;
		background: var(--startup-surface);
		color: var(--startup-warning);
		font-size: var(--system-size-sm);
	}
	.feedback li {
		flex-basis: 100%;
	}
	.confirmed { color: oklch(var(--bc)); }
	.content-grid {
		display: grid;
		grid-template-columns: minmax(0, 1fr);
		flex: 1;
		gap: 0.65rem;
		min-height: 0;
	}
	.content-grid.with-details {
		grid-template-columns: minmax(0, 1.45fr) minmax(0, 1fr);
	}
	.startup :global(.startup-card) {
		min-width: 0;
		min-height: 0;
		border: 1px solid var(--startup-border);
		border-radius: 0.75rem;
		background: var(--startup-surface);
	}
	@container (max-width: 51rem) {
		.content-grid.with-details {
			grid-template-columns: minmax(0, 1fr);
			grid-template-rows: minmax(14rem, 1fr) auto;
			min-height: min-content;
		}
	}
</style>
