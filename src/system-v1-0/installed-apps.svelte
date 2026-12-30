<script lang="ts">
	import { nativeSystemMessage } from './native-messages';
	import { _, locale } from 'svelte-i18n';
	import { onMount } from 'svelte';
	import Button from '$lib/ui/tpl/button.svelte';
	import GridView from '$lib/ui/tpl/grid-view.svelte';
	import Input from '$lib/ui/tpl/input.svelte';
	import Popup from '$lib/ui/tpl/popup.svelte';
	import Select from '$lib/ui/tpl/select.svelte';
	import FolderIcon from '$lib/ui/icons/folder.svelte';
	import RefreshIcon from '$lib/ui/icons/refresh.svelte';
	import { changeInstalledApp, checkInstalledAppUpdates, getSystemAppIcon, openInstalledAppDetails, scanInstalledApps } from '$lib/features/sidepanel/p0-bridge';
	import { formatBytes } from '$lib/shared/format';
	import type { InstalledApp, InstalledAppChange, InstalledAppsScan, InstalledAppUpdate } from './installed-apps-model';
	import ToolIcon from './tool-icon.svelte';
	import WorkspaceFrame from './workspace-frame.svelte';

	let { onopenfolder }: { onopenfolder: (path: string) => void } = $props();
	const id = $props.id();
	const dates = $derived(new Intl.DateTimeFormat($locale ?? undefined, { dateStyle: 'medium', timeStyle: 'short' }));
	const pageSize = 28;
	const filters = $derived([
		{ value: 'all', label: $_('system.all_apps' /* All apps */) },
		{ value: 'updates', label: $_('system.updates_available' /* Updates available */) },
		{ value: 'desktop', label: $_('system.desktop_apps' /* Desktop apps */) },
		{ value: 'packaged', label: $_('system.packaged_apps' /* Packaged apps */) }
	]);

	let result = $state<InstalledAppsScan>();
	let updates = $state<Map<string, InstalledAppUpdate>>(new Map());
	let controller = $state<AbortController>();
	let checking = $state(false);
	let changing = $state<InstalledAppChange>();
	let prompt = $state<{ scanId: string; app: InstalledApp; action: InstalledAppChange; version?: string }>();
	let confirmOpen = $state(false);
	let historyOpen = $state(false);
	let notice = $state('');
	let error = $state('');
	let updateNotice = $state('');
	let query = $state('');
	let filter = $state('all');
	let page = $state(0);
	let selectedId = $state('');
	let destroyed = false;

	const busy = $derived(Boolean(controller || changing));
	const counts = $derived(Array.from(updates.values()).filter((entry) => entry.availableVersion !== null).length);
	const filtered = $derived((result?.apps ?? []).filter((app) => {
		const matchesQuery = [app.name, app.publisher, app.version].some((value) => value?.toLowerCase().includes(query.trim().toLowerCase()));
		return matchesQuery && (filter === 'all' || filter === app.kind || (filter === 'updates' && !!updates.get(app.id)?.availableVersion));
	}));
	const lastPage = $derived(Math.max(0, Math.ceil(filtered.length / pageSize) - 1));
	const pageIndex = $derived(Math.min(page, lastPage));
	const visible = $derived(filtered.slice(pageIndex * pageSize, (pageIndex + 1) * pageSize));
	const selected = $derived(visible.find((app) => app.id === selectedId) ?? visible[0]);
	const selectedUpdate = $derived(selected ? updates.get(selected.id) : undefined);

	onMount(() => {
		void scan();
		return () => { destroyed = true; controller?.abort(); };
	});


	async function scan(): Promise<void> {
		if (controller || destroyed) return;
		const active = new AbortController();
		controller = active;
		error = '';
		updateNotice = '';
		updates = new Map();
		try {
			const inventory = await scanInstalledApps(active.signal);
			if (active.signal.aborted) return;
			result = inventory;
			if (!inventory.canCheckUpdates) {
				updateNotice = $_('system.winget_is_unavailable_installed_apps_are_shown_with_their_local_de' /* WinGet is unavailable. Installed apps are shown with their local details. */);
				return;
			}
			checking = true;
			const matched = await checkInstalledAppUpdates(inventory.scanId, active.signal);
			if (!active.signal.aborted) updates = new Map(matched.map((entry) => [entry.appId, entry]));
		} catch (reason) {
			if (checking) updateNotice = active.signal.aborted ? $_('system.update_check_canceled' /* Update check canceled. */) : nativeSystemMessage($_, reason, $_('system.could_not_check_for_updates' /* Could not check for updates. */));
			else if (!active.signal.aborted) error = nativeSystemMessage($_, reason, $_('system.could_not_read_installed_applications' /* Could not read installed applications. */));
		} finally {
			checking = false;
			controller = undefined;
		}
	}

	function review(action: InstalledAppChange): void {
		if (busy || !selected || !result) return;
		const version = selectedUpdate?.availableVersion ?? undefined;
		if ((action === 'update' && !version) || (action === 'uninstall' && !selectedUpdate?.canUninstall)) return;
		prompt = { scanId: result.scanId, app: selected, action, version };
		confirmOpen = true;
	}

	async function applyChange(): Promise<void> {
		if (busy || !prompt || prompt.scanId !== result?.scanId) return;
		const { scanId, app, action } = prompt;
		confirmOpen = false;
		changing = action;
		notice = '';
		error = '';
		let completed = false;
		try {
			const outcome = await changeInstalledApp(scanId, app.id, action);
			notice = action === 'update' ? $_('system.updated_app' /* Updated {app}. */, { values: { app: app.name } }) : $_('system.uninstalled_app' /* Uninstalled {app}. */, { values: { app: app.name } });
			if (!outcome.historySaved) notice += ' ' + $_('system.the_update_could_not_be_saved_to_history' /* The update could not be saved to history. */);
			completed = true;
		} catch (reason) {
			const current = new Map(updates);
			current.delete(app.id);
			updates = current;
			error = `${nativeSystemMessage($_, reason, $_('system.the_installer_did_not_finish_successfully' /* The installer did not finish successfully. */))} ${$_('system.scan_again_to_refresh_this_application' /* Scan again to refresh this application. */)}`;
		} finally {
			changing = undefined;
		}
		if (completed) await scan();
	}

	async function openDetails(details: 'website' | 'windows-settings'): Promise<void> {
		if (busy || !result || !selected) return;
		try {
			await openInstalledAppDetails(result.scanId, selected.id, details);
		} catch (reason) {
			error = nativeSystemMessage($_, reason, $_('system.could_not_open_the_selected_application_information' /* Could not open the selected application information. */));
		}
	}
</script>

{#snippet appIcon(path: string | null)}
	{#if path}
		{#await getSystemAppIcon(path)}
			<ToolIcon name="apps" />
		{:then source}
			{#if source}<img src={source} alt="" />{:else}<ToolIcon name="apps" />{/if}
		{/await}
	{:else}<ToolIcon name="apps" />{/if}
{/snippet}

<WorkspaceFrame title={$_('installed_apps' /* Installed Apps */)} icon="apps" navigationDisabled={!!changing}>
	{#snippet subtitle()}
		<p class="system-scan-status" role="status">
			{#if changing === 'update'}{$_('system.updating_selected_application' /* Updating selected application… */)}
			{:else if changing === 'uninstall'}{$_('system.uninstalling_selected_application' /* Uninstalling selected application… */)}
			{:else if checking}{$_('system.checking_winget_for_updates' /* Checking WinGet for updates… */)}
			{:else if controller}{$_('system.scanning_windows_applications' /* Scanning Windows applications… */)}
			{:else if result}<span class="system-scan-complete" aria-hidden="true">✓</span> {$_('system.scan_complete_apps_found' /* Scan complete · {count, plural, one {# app} other {# apps}} found */, { values: { count: result.apps.length } })}
			{/if}
		</p>
	{/snippet}
	{#snippet actions()}
		<div class="system-scan-actions">
			{#if controller}
				<Button id={`${id}-cancel-scan`} class="system-scan-action" onclick={() => controller?.abort()}>{$_('system.cancel_scan' /* Cancel scan */)}</Button>
			{:else}
				<Button id={`${id}-rescan`} class="system-scan-action" disabled={busy} onclick={() => { notice = ''; void scan(); }}>
					<RefreshIcon size={24} title="" class="text-success" /> {$_('system.scan_again' /* Scan again */)}
				</Button>
			{/if}
		</div>
	{/snippet}

	{#if notice}<p class="apps-card message" role="status">{notice}</p>{/if}
	{#if error}<p class="apps-card message text-error" role="alert">{error}</p>{/if}
	{#if result?.warnings.length}<p class="apps-card message" role="status">{result.warnings.map(warning => nativeSystemMessage($_, warning)).join(' ')}</p>{/if}

	<div class="apps-grid">
		<section class="apps-card app-list" aria-label={$_('system.installed_applications' /* Installed applications */)}>
			<div class="list-controls">
				<Input id={`${id}-search`} type="search" ariaLabel={$_('system.search_apps' /* Search apps */)} placeholder={$_('system.search_apps' /* Search apps */)} bind:value={query} oninput={() => (page = 0)} />
				<Select id={`${id}-filter`} ariaLabel={$_('system.filter_installed_apps' /* Filter installed apps */)} items={filters} bind:value={filter} onchange={() => { page = 0; }} />
			</div>
			<GridView id={`${id}-inventory`} ariaLabel={$_('system.installed_applications' /* Installed applications */)} class="max-h-[25rem]" tableClass="apps-table min-w-[27rem]">
				{#snippet headers()}
					<tr><th scope="col">{$_('system.application' /* Application */)}</th><th scope="col" class="size">{$_('system.size' /* Size */)}</th><th scope="col">{$_('system.version' /* Version */)}</th><th scope="col">{$_('system.available_update' /* Available update */)}</th></tr>
				{/snippet}
				{#each visible as app, index (app.id)}
					{@const match = updates.get(app.id)}
					<tr class:active={selected?.id === app.id}>
						<td>
							<Button id={`${id}-app-${index}`} class="btn-ghost app-name" aria-pressed={selected?.id === app.id}
								title={app.name} onclick={() => (selectedId = app.id)}>
								<span class="app-icon small" aria-hidden="true">{@render appIcon(app.iconPath)}</span>
								<span class="app-label">{app.name}</span>
							</Button>
						</td>
						<td class="size" title={app.estimatedBytes === null ? $_('system.the_installer_did_not_report_a_size' /* The installer did not report a size */) : $_('system.installer_reported_estimate' /* Installer-reported estimate */)}>{app.estimatedBytes === null ? '—' : formatBytes(app.estimatedBytes)}</td>
						<td class="version" title={app.version ?? undefined}>{app.version ?? '—'}</td>
						<td class="update-cell" class:available={!!match?.availableVersion}>
							{#if match?.availableVersion}<span aria-hidden="true">↑&nbsp;</span>{match.availableVersion}
							{:else if match}{$_('system.no_update_found' /* No update found */)}
							{:else if checking}{$_('system.checking' /* Checking… */)}
							{:else}<span title={$_('system.no_verified_winget_match' /* No verified WinGet match */)}>—</span>{/if}
						</td>
					</tr>
				{:else}
					<tr><td colspan="4">{!result && controller ? $_('system.reading_installed_applications' /* Reading installed applications… */) : $_('system.no_applications_match_this_view' /* No applications match this view. */)}</td></tr>
				{/each}
			</GridView>
			{#if lastPage > 0}
				<div class="pages" aria-label={$_('system.application_pages' /* Application pages */)}>
					<span>{$_('system.value1_value2_of_value3' /* {value1}–{value2} of {value3} */, { values: { value1: pageIndex * pageSize + 1, value2: Math.min((pageIndex + 1) * pageSize, filtered.length), value3: filtered.length } })}</span>
					<Button id={`${id}-previous`} class="btn-ghost btn-sm" disabled={pageIndex === 0} onclick={() => (page = pageIndex - 1)}>{$_('system.previous' /* Previous */)}</Button>
					<Button id={`${id}-next`} class="btn-ghost btn-sm" disabled={pageIndex === lastPage} onclick={() => (page = pageIndex + 1)}>{$_('system.next' /* Next */)}</Button>
				</div>
			{/if}
		</section>

		{#if selected}
			<section class="apps-card app-details" aria-labelledby={`${id}-name`}>
				<header>
					<span class="app-icon large" aria-hidden="true">{@render appIcon(selected.iconPath)}</span>
					<div class="min-w-0"><h2 id={`${id}-name`}>{selected.name}</h2>{#if selected.publisher}<p>{selected.publisher}</p>{/if}</div>
				</header>
				{#if selected.description}<p class="description">{selected.description}</p>{/if}
				<dl>
					<div><dt>{$_('system.installed_version' /* Installed version */)}</dt><dd>{selected.version ?? $_('system.not_reported' /* Not reported */)}</dd></div>
					<div><dt>{$_('system.available_update' /* Available update */)}</dt><dd class:available={!!selectedUpdate?.availableVersion}>{selectedUpdate?.availableVersion
						?? (selectedUpdate ? $_('system.no_update_found' /* No update found */) : checking ? $_('system.checking' /* Checking… */) : $_('system.unknown' /* Unknown */))}</dd></div>
				</dl>
				<div class="detail-actions">
					<Button id={`${id}-update`} class="btn-primary update-button" loading={changing === 'update'}
						disabled={busy || !selectedUpdate?.availableVersion} onclick={() => review('update')}>{$_('system.update_button' /* ↓ Update */)}</Button>
					{#if selectedUpdate?.canUninstall}
						<Button id={`${id}-uninstall`} class="btn-outline btn-error" disabled={busy} loading={changing === 'uninstall'} onclick={() => review('uninstall')}>{$_('system.uninstall' /* Uninstall */)}</Button>
					{:else}
						<Button id={`${id}-windows-settings`} class="btn-outline" disabled={busy} onclick={() => void openDetails('windows-settings')}>{$_('system.manage_in_windows' /* Manage in Windows */)}</Button>
					{/if}
				</div>
				<div class="detail-links">
					{#if selected.location}
						<Button id={`${id}-location`} class="btn-ghost detail-link" onclick={() => selected?.location && onopenfolder(selected.location)}>
							<FolderIcon size={23} title="" /> {$_('system.open_file_location' /* Open file location */)}
						</Button>
					{/if}
					{#if selected.website}
						<Button id={`${id}-website`} class="btn-ghost detail-link" disabled={busy} onclick={() => void openDetails('website')}>{$_('system.publisher_website' /* ↗ Publisher website */)}</Button>
					{/if}
				</div>
			</section>
		{/if}
	</div>

	{#if result}
		<footer class="apps-card updates-footer">
			<div class="update-summary" role="status">
				<RefreshIcon size={25} title="" class="text-primary" />
				{#if checking}<strong>{$_('system.checking_for_updates' /* Checking for updates… */)}</strong>
				{:else if updateNotice}<span>{updateNotice}</span>
				{:else if !updates.size}<span>{$_('system.no_installed_apps_matched_the_winget_catalog' /* No installed apps matched the WinGet catalog. */)}</span>
				{:else}<strong>{$_('system.winget_updates_available' /* {count, plural, one {# WinGet update} other {# WinGet updates}} available */, { values: { count: counts } })}</strong>{/if}
			</div>
			<Button id={`${id}-history`} class="btn-ghost detail-link" onclick={() => (historyOpen = true)}>{$_('system.view_update_history' /* View update history */)}</Button>
		</footer>
	{/if}
</WorkspaceFrame>

<Popup closeLabel={$_('system.close' /* Close */)} titleClass="font-semibold system-dialog-title" bodyClass="system-ui" id={`${id}-confirm`} bind:open={confirmOpen} title={prompt?.action === 'uninstall' ? $_('system.uninstall_application' /* Uninstall application? */) : $_('system.update_application' /* Update application? */)} width="480px">
	{#if prompt}
		<p>{prompt.action === 'uninstall' ? $_('system.uninstall_app_through_winget' /* Uninstall {app} through WinGet? */, { values: { app: prompt.app.name } }) : prompt.version ? $_('system.update_app_to_version_through_winget' /* Update {app} to {version} through WinGet? */, { values: { app: prompt.app.name, version: prompt.version } }) : $_('system.update_app_through_winget' /* Update {app} through WinGet? */, { values: { app: prompt.app.name } })}</p>
		<p class="mt-2 system-text-sm">{$_('system.windows_may_open_an_installer_or_ask_for_approval' /* Windows may open an installer or ask for approval. */)}</p>
	{/if}
	<div class="mt-4 flex flex-wrap justify-end gap-2">
		<Button id={`${id}-dismiss`} class="btn-ghost" data-popup-initial-focus="true" onclick={() => (confirmOpen = false)}>{$_('system.cancel' /* Cancel */)}</Button>
		<Button id={`${id}-apply`} class={prompt?.action === 'uninstall' ? 'btn-error' : 'btn-primary'} disabled={busy || !prompt}
			onclick={() => void applyChange()}>{prompt?.action === 'uninstall' ? $_('system.uninstall' /* Uninstall */) : $_('system.update' /* Update */)}</Button>
	</div>
</Popup>

<Popup closeLabel={$_('system.close' /* Close */)} titleClass="font-semibold system-dialog-title" bodyClass="system-ui" id={`${id}-update-history`} bind:open={historyOpen} title={$_('system.update_history' /* Update history */)} width="560px">
	{#if result?.history.length}
		<ul class="divide-y divide-base-300">
			{#each result.history as record (record.at + record.name)}
				<li class="flex flex-wrap items-baseline justify-between gap-2 py-3">
					<div><strong>{record.name}</strong><p class="system-text-sm">{record.from} → {record.to}</p></div>
					<time datetime={new Date(record.at).toISOString()} class="system-text-sm">{dates.format(record.at)}</time>
				</li>
			{/each}
		</ul>
	{:else}<p>{$_('system.filesup_has_recorded_no_application_updates_yet' /* FilesUp has recorded no application updates yet. */)}</p>{/if}
</Popup>

<style>
	.apps-grid { display: grid; grid-template-columns: minmax(0, 1.28fr) minmax(0, 1fr); gap: clamp(.75rem, 1.15cqi, 1.1rem); }
	.apps-card {
		min-width: 0;
		padding: clamp(.8rem, 1.6cqi, 1.5rem);
		border: 1px solid var(--edge);
		border-radius: clamp(.85rem, 1.45cqi, 1.35rem);
		background: linear-gradient(145deg, var(--surface), var(--card));
		box-shadow: var(--card-shadow);
		--p: .56 .22 255;
		--pc: 1 0 0;
	}
	.message { margin-bottom: .65rem; padding-block: .65rem; }
	.list-controls { display: grid; grid-template-columns: minmax(0, 1fr) minmax(8rem, .42fr); gap: .75rem; margin-bottom: .9rem; }
	.app-list :global(.apps-table) { table-layout: auto; border-collapse: collapse; }
	.app-list :global(.apps-table thead) { background: color-mix(in srgb, var(--surface), #a9b9d0 18%); }
	.app-list th { white-space: nowrap; text-align: start; font-weight: 750; font-size: var(--system-size-sm); }
	.app-list tr.active { background: color-mix(in srgb, var(--surface) 72%, #5ba8f0); }
	.app-list tr.active td:first-child { box-shadow: inset 3px 0 #075dee; }
	.app-list td { border-bottom: 1px solid color-mix(in srgb, var(--edge), var(--surface) 38%); }
	.app-list .size { text-align: end; white-space: nowrap; }
	.app-list .version { max-width: 8rem; overflow: hidden; text-overflow: ellipsis; white-space: nowrap; }
	.update-cell { max-width: 10rem; overflow: hidden; text-overflow: ellipsis; white-space: nowrap; }
	.available { color: oklch(var(--p)); font-weight: 750; }
	.app-list :global(.app-name) { width: 100%; justify-content: flex-start; text-align: start; padding: .25rem; min-height: 2.25rem; height: auto; gap: .55rem; }
	.app-list :global(.app-name > span) { justify-content: flex-start; }
	.app-label { min-width: 0; overflow: hidden; display: -webkit-box; line-clamp: 2; -webkit-line-clamp: 2; -webkit-box-orient: vertical; }
	.app-icon { display: inline-grid; place-items: center; flex: none; width: 1.15em; height: 1.15em; }
	.app-icon.small { font-size: 1.6rem; }
	.app-icon.large { font-size: clamp(2.65rem, 6cqi, 5.5rem); }
	.app-icon img { width: 100%; height: 100%; object-fit: contain; }
	.app-details { display: flex; flex-direction: column; gap: .9rem; }
	.app-details header { display: flex; align-items: center; gap: .85rem; }
	.app-details h2 { overflow-wrap: anywhere; font-size: var(--system-size-lg); font-weight: 750; line-height: 1.14; letter-spacing: -.035em; }
	.app-details header p, .description { margin-top: .3rem; color: var(--muted); font-size: var(--system-size-md); overflow-wrap: anywhere; }
	.app-details dl { margin-block: .35rem; }
	.app-details dl div { display: flex; flex-wrap: wrap; justify-content: space-between; gap: .4rem .8rem; border-top: 1px solid var(--edge); padding-block: .6rem; }
	.app-details dt { font-weight: 700; }
	.app-details dd { overflow-wrap: anywhere; }
	.detail-actions, .detail-links, .updates-footer, .pages, .update-summary { display: flex; flex-wrap: wrap; align-items: center; gap: .6rem; }
	.detail-actions :global(.btn) { flex: 1; min-width: max-content; }
	.detail-actions :global(.update-button:enabled) { border-color: #0575f4; background: linear-gradient(155deg, #0797ef, #0053ee); color: white; }
	.detail-links { margin-top: auto; }
	.detail-links :global(.detail-link), .updates-footer :global(.detail-link) { color: oklch(var(--p)); padding-inline: .45rem; }
	.updates-footer { justify-content: space-between; margin-top: .9rem; padding-block: .75rem; }
	.update-summary { font-size: var(--system-size-sm); }
	.pages { justify-content: flex-end; font-size: var(--system-size-sm); color: var(--muted); margin-top: .45rem; }
	@container (max-width: 780px) { .apps-grid { grid-template-columns: minmax(0, 1fr); } }
	@container (max-width: 370px) { .list-controls { grid-template-columns: minmax(0, 1fr); } }
</style>
