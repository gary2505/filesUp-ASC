<script lang="ts">
	import { nativeSystemMessage } from './native-messages';
	import { _ } from 'svelte-i18n';
	import { onMount } from 'svelte';
	import Button from '$lib/ui/tpl/button.svelte';
	import GridView from '$lib/ui/tpl/grid-view.svelte';
	import Input from '$lib/ui/tpl/input.svelte';
	import Popup from '$lib/ui/tpl/popup.svelte';
	import Scrollbar from '$lib/ui/tpl/scrollbar.svelte';
	import Select from '$lib/ui/tpl/select.svelte';
	import Tabs from '$lib/ui/tpl/tabs.svelte';
	import RefreshIcon from '$lib/ui/icons/refresh.svelte';
	import ShieldIcon from '$lib/ui/icons/shield.svelte';
	import { clearBrowserCache, listBrowserProfiles, openBrowserPrivacySettings, scanBrowserPrivacy } from '$lib/features/sidepanel/p0-bridge';
	import { formatBytes } from '$lib/shared/format';
	import type { CleanupReport } from './cleanup-model';
	import { browserNames, privacyCategories, type BrowserPrivacyScan, type BrowserProfiles, type CleanupBrowser } from './browser-privacy-model';
	import BrowserIcon from './browser-icon.svelte';
	import WorkspaceFrame from './workspace-frame.svelte';

	const id = $props.id();
	let browsers = $state<BrowserProfiles[]>([]);
	let selectedBrowser = $state<CleanupBrowser>();
	let profileId = $state('');
	let result = $state<BrowserPrivacyScan>();
	let report = $state<CleanupReport>();
	let scanController = $state<AbortController>();
	let discovering = $state(false);
	let discovered = $state(false);
	let clearing = $state(false);
	let openingSettings = $state(false);
	let cacheSelected = $state(false);
	let confirmOpen = $state(false);
	let filter = $state('');
	let error = $state('');
	let notice = $state('');
	let destroyed = false;

	const active = $derived(browsers.find((item) => item.browser === selectedBrowser));
	const profileOptions = $derived(active?.profiles.map((profile) => ({ value: profile.id, label: profile.name })) ?? []);
	const visibleSites = $derived(result?.sites.filter((site) => site.includes(filter.trim().toLowerCase())) ?? []);
	const busy = $derived(Boolean(scanController) || clearing);

	onMount(() => {
		void scan(true);
		return () => { destroyed = true; scanController?.abort(); };
	});


	async function scan(refreshBrowsers = false): Promise<void> {
		if (scanController || destroyed) return;
		const controller = new AbortController();
		scanController = controller;
		error = '';
		notice = '';
		result = undefined;
		cacheSelected = false;
		try {
			if (refreshBrowsers) {
				discovering = true;
				browsers = await listBrowserProfiles(controller.signal);
				discovering = false;
				discovered = true;
				const retained = browsers.find((entry) => entry.browser === selectedBrowser);
				const browser = retained ?? browsers.find((entry) => entry.profiles.length > 0) ?? browsers[0];
				selectedBrowser = browser?.browser;
				if (!browser?.profiles.some((profile) => profile.id === profileId)) profileId = browser?.profiles[0]?.id ?? '';
			}
			if (!selectedBrowser || !profileId) return;
			const measured = await scanBrowserPrivacy(selectedBrowser, profileId, controller.signal);
			if (controller.signal.aborted) return;
			result = measured;
			cacheSelected = measured.removableFiles > 0;
		} catch (reason) {
			if (controller.signal.aborted) notice = $_('system.scan_canceled' /* Scan canceled. */);
			else error = nativeSystemMessage($_, reason, $_('system.could_not_scan_the_browser_profile' /* Could not scan the browser profile. */));
		} finally {
			discovering = false;
			scanController = undefined;
		}
	}

	function selectBrowser(browser: string): void {
		const next = browsers.find((item) => item.browser === browser);
		if (busy || !next || selectedBrowser === next.browser) return;
		selectedBrowser = next.browser;
		profileId = next.profiles[0]?.id ?? '';
		filter = '';
		report = undefined;
		void scan();
	}

	function selectProfile(): void {
		filter = '';
		report = undefined;
		void scan();
	}

	async function clear(): Promise<void> {
		if (busy || !result?.removableFiles || !cacheSelected) return;
		const scanId = result.scanId;
		confirmOpen = false;
		clearing = true;
		error = '';
		report = undefined;
		try {
			report = await clearBrowserCache(scanId);
			await scan();
		} catch (reason) {
			result = undefined;
			cacheSelected = false;
			error = `${nativeSystemMessage($_, reason, $_('system.could_not_finish_clearing_the_cache' /* Could not finish clearing the cache. */))} ${$_('system.scan_again_to_check_what_remains' /* Scan again to check what remains. */)}`;
		} finally {
			clearing = false;
		}
	}

	async function openSettings(): Promise<void> {
		if (!selectedBrowser || openingSettings) return;
		openingSettings = true;
		error = '';
		try {
			await openBrowserPrivacySettings(selectedBrowser, profileId || null);
		} catch (reason) {
			error = nativeSystemMessage($_, reason, $_('system.could_not_open_browser_privacy_settings' /* Could not open browser privacy settings. */));
		} finally {
			openingSettings = false;
		}
	}
</script>

{#snippet chromeIcon()}<BrowserIcon browser="chrome" />{/snippet}
{#snippet edgeIcon()}<BrowserIcon browser="edge" />{/snippet}
{#snippet firefoxIcon()}<BrowserIcon browser="firefox" />{/snippet}

<WorkspaceFrame title={$_('browser_privacy' /* Browser Privacy */)} icon="privacy" navigationDisabled={clearing}>
	{#snippet subtitle()}
		<p class="system-scan-status" role="status">
			{#if clearing}{$_('system.clearing_browser_cache' /* Clearing browser cache… */)}
			{:else if discovering}{$_('system.finding_installed_browsers' /* Finding installed browsers… */)}
			{:else if scanController}{$_('system.measuring_local_browser_data' /* Measuring local browser data… */)}
			{:else if result}<span class="system-scan-complete" aria-hidden="true">✓</span> {$_('system.scan_complete_browsers_found' /* Scan complete · {count, plural, one {# browser} other {# browsers}} found */, { values: { count: browsers.length } })}
			{:else if discovered && !browsers.length}{$_('system.no_supported_browsers_found' /* No supported browsers found */)}
			{:else if discovered && !profileId}{$_('system.no_supported_local_profile_found' /* No supported local profile found */)}
			{/if}
		</p>
	{/snippet}
	{#snippet actions()}
		<div class="system-scan-actions">
			{#if scanController && !clearing}
				<Button id={`${id}-cancel-scan`} class="system-scan-action" onclick={() => scanController?.abort()}>{$_('system.cancel_scan' /* Cancel scan */)}</Button>
			{:else}
				<Button id={`${id}-rescan`} class="system-scan-action" disabled={busy} onclick={() => { report = undefined; void scan(true); }}>
					<RefreshIcon size={23} title="" class="text-success" /> {$_('system.scan_again' /* Scan again */)}
				</Button>
			{/if}
		</div>
	{/snippet}

	{#if report}
		<p class="privacy-card message" role="status">
			{$_('system.removed_cache_files_size' /* Removed {count, plural, one {# cache file} other {# cache files}} ({size}). */, { values: { count: report.removedItems, size: formatBytes(report.removedBytes) } })}
			{#if report.skippedItems} {$_('system.value1_locked_or_changed_files_were_skipped' /* {value1} locked or changed files were skipped. */, { values: { value1: report.skippedItems } })}{/if}
		</p>
	{/if}
	{#if error}<p class="privacy-card message text-error" role="alert">{error}</p>{/if}
	{#if notice}<p class="privacy-card message" role="status">{notice}</p>{/if}

	{#if browsers.length}
		<div class="privacy-card browser-strip">
			<div class="browser-tabs" inert={busy}>
				<Tabs id={`${id}-browser-tabs`} activeTabId={selectedBrowser ?? ''} showClose={false}
					tabs={browsers.map(({ browser }) => ({ id: browser, label: browserNames[browser], closable: false,
						icon: browser === 'chrome' ? chromeIcon : browser === 'edge' ? edgeIcon : firefoxIcon }))}
					onSelectTab={selectBrowser} />
			</div>
			<Select id={`${id}-profile`} ariaLabel={$_('system.browser_profile' /* Browser profile */)} bind:value={profileId} items={profileOptions}
				disabled={!profileOptions.length || busy} placeholder={$_('system.no_local_profile' /* No local profile */)} onchange={selectProfile} />
		</div>
	{/if}

	{#if active}
		<div class="privacy-grid">
			<section class="privacy-card data-card" aria-labelledby={`${id}-data`}>
				<GridView id={`${id}-data-table`} ariaLabel={$_('system.value1_data' /* {value1} data */, { values: { value1: browserNames[active.browser] } })} tableClass="privacy-table">
					{#snippet headers()}
						<tr><th colspan="2" scope="col"><h2 id={`${id}-data`}>{$_('system.value1_data' /* {value1} data */, { values: { value1: browserNames[active.browser] } })}</h2></th><th scope="col" class="size">{$_('system.size' /* Size */)}</th></tr>
					{/snippet}
					{#each result?.rows ?? [] as row (row.id)}
						{@const category = privacyCategories[row.id]}
						<tr class:checked={row.id === 'cache' && cacheSelected}>
							<td class="check-cell">
								{#if row.id === 'cache'}
									<input id={`${id}-select-cache`} type="checkbox" class="checkbox checkbox-primary" bind:checked={cacheSelected} disabled={busy || !result?.removableFiles} />
								{:else}
									<span class="managed" title={$_('system.manage_in_browser_settings' /* Manage in browser settings */)}><span aria-hidden="true">–</span><span class="sr-only">{$_('system.managed_in_browser_settings' /* Managed in browser settings */)}</span></span>
								{/if}
							</td>
							<td>
								{#snippet rowLabel()}<span class={`data-icon ${row.id}`} aria-hidden="true">{category.icon}</span><span>{$_(category.labelKey)}</span>{/snippet}
								{#if row.id === 'cache'}<label class="data-label" for={`${id}-select-cache`}>{@render rowLabel()}</label>
								{:else}<span class="data-label">{@render rowLabel()}</span>{/if}
							</td>
							<td class="size" title={row.bytes === null ? $_('system.no_readable_local_store_found' /* No readable local store found */) : undefined}>
								{row.bytes === null ? '—' : formatBytes(row.bytes)}{#if row.skipped}<span title={$_('system.some_entries_could_not_be_measured' /* Some entries could not be measured */)}>*</span>{/if}
							</td>
						</tr>
					{:else}
						<tr><td colspan="3">{scanController ? $_('system.measuring_local_files' /* Measuring local files… */) : $_('system.no_scan_results_for_this_profile' /* No scan results for this profile. */)}</td></tr>
					{/each}
				</GridView>
				{#if result}
					<p class="privacy-note">{$_('system.sizes_reflect_local_stores_browsers_share_a_database_for_browsing' /* Sizes reflect local stores. Browsers share a database for browsing and download history. */)}</p>
					{#if result.rows.some((row) => row.skipped)}<p class="privacy-note">{$_('system.some_entries_could_not_be_measured_2' /* * Some entries could not be measured. */)}</p>{/if}
				{/if}
			</section>

			<section class="privacy-card site-card" aria-labelledby={`${id}-sites`}>
				<header><ShieldIcon size={32} title="" class="text-success" /><h2 id={`${id}-sites`}>{$_('system.keep_me_signed_in' /* Keep me signed in */)}</h2></header>
				<p>{$_('system.cache_cleanup_keeps_cookies_saved_passwords_and_website_storage_in' /* Cache cleanup keeps cookies, saved passwords, and website storage intact. */)}</p>
				<div class="site-tools">
					{#if result?.sites.length}
						<Input id={`${id}-search-sites`} type="search" ariaLabel={$_('system.search_websites' /* Search websites */)} placeholder={$_('system.search_websites' /* Search websites */)} bind:value={filter} />
					{/if}
					<Button id={`${id}-browser-settings`} class="btn-outline btn-primary" disabled={clearing} loading={openingSettings}
						onclick={() => void openSettings()}>{$_('system.browser_settings' /* Browser settings */)}</Button>
				</div>
				{#if result?.sites.length}
					<div class="site-heading"><strong>{$_('system.sites_with_local_storage' /* Sites with local storage */)}</strong><span>{$_('system.during_cache_cleanup' /* During cache cleanup */)}</span></div>
					<Scrollbar id={`${id}-site-list`} as="section" ariaLabel={$_('system.sites_with_local_storage' /* Sites with local storage */)} class="max-h-64">
						<ul class="site-list">
							{#each visibleSites as site (site)}
								<li><span>{site}</span><span class="site-status"><span aria-hidden="true">✓ </span>{$_('system.kept' /* Kept */)}</span></li>
							{:else}
								<li>{$_('system.no_sites_match_your_search' /* No sites match your search. */)}</li>
							{/each}
						</ul>
					</Scrollbar>
				{:else if result}
					<p class="privacy-note">{$_('system.no_website_domains_were_identified_in_this_profile_s_local_storage' /* No website domains were identified in this profile’s local storage folders. */)}</p>
				{/if}
				<p class="privacy-note">{$_('system.manage_cookies_history_autofill_and_passwords_in_the_browser' /* Manage cookies, history, autofill, and passwords in the browser. */)}</p>
			</section>
		</div>

		<footer class="privacy-card privacy-footer">
			<div class="privacy-totals" aria-live="polite">
				<strong>{cacheSelected ? $_('system.1_data_type_selected' /* 1 data type selected */) : $_('system.0_data_types_selected' /* 0 data types selected */)}</strong>
				<span><ShieldIcon size={20} title="" class="text-success" /> {$_('system.cookies_kept' /* Cookies kept */)}</span>
				{#if cacheSelected && result}<span>{$_('system.value1_eligible_cache' /* {value1} eligible cache */, { values: { value1: formatBytes(result.removableBytes) } })}</span>{/if}
			</div>
			<Button id={`${id}-review`} class="btn-primary clear-cache" disabled={busy || !cacheSelected || !result?.removableFiles}
				loading={clearing} onclick={() => (confirmOpen = true)}>{$_('system.clear_selected_data' /* Clear selected data */)}</Button>
		</footer>
	{:else if discovered && !browsers.length}
		<p class="privacy-card">{$_('system.filesup_scans_local_profiles_for_google_chrome_microsoft_edge_and' /* FilesUp scans local profiles for Google Chrome, Microsoft Edge, and Firefox on Windows. */)}</p>
	{/if}
</WorkspaceFrame>

<Popup closeLabel={$_('system.close' /* Close */)} titleClass="font-semibold system-dialog-title" bodyClass="system-ui" id={`${id}-confirm`} bind:open={confirmOpen} title={$_('system.clear_browser_cache' /* Clear browser cache? */)} width="460px">
	<p>{$_('system.remove_value1_scanned_cache_files_from_this_profile_websites_may_l' /* Remove {value1} scanned cache files from this profile? Websites may load more slowly while the browser rebuilds its cache. */, { values: { value1: result?.removableFiles ?? 0 } })}</p>
	<p class="mt-2 system-text-sm">{$_('system.cookies_and_website_storage_stay_intact' /* Cookies and website storage stay intact. */)}</p>
	<div class="mt-4 flex flex-wrap justify-end gap-2">
		<Button id={`${id}-dismiss`} class="btn-ghost" data-popup-initial-focus="true" onclick={() => (confirmOpen = false)}>{$_('system.cancel' /* Cancel */)}</Button>
		<Button id={`${id}-clear-cache`} class="btn-primary" disabled={busy || !result?.removableFiles} onclick={() => void clear()}>{$_('system.clear_cache' /* Clear cache */)}</Button>
	</div>
</Popup>

<style>
	.privacy-card {
		min-width: 0;
		padding: clamp(.8rem, 1.65cqi, 1.55rem);
		border: 1px solid var(--edge);
		border-radius: clamp(.85rem, 1.45cqi, 1.35rem);
		background: linear-gradient(145deg, var(--surface), var(--card));
		box-shadow: var(--card-shadow);
	}
	.browser-strip { display: flex; flex-wrap: wrap; align-items: center; gap: .7rem; padding-block: .45rem; margin-bottom: .8rem; }
	.browser-tabs { flex: 1 1 16rem; min-width: 0; }
	.browser-tabs :global([data-tab-id]) {
		min-height: 2.65rem;
		gap: .55rem;
		padding-inline: .7rem;
		font-size: var(--system-size-md);
	}
	.browser-tabs :global([data-tab-id] > [id$='-icon']) { display: inline-grid; place-items: center; width: 1.3em; height: 1.3em; }
	.browser-tabs :global([data-tab-id][aria-selected='true']) { border-bottom: 3px solid #0875ee; }
	.privacy-grid { --p: .56 .22 255; --pc: 1 0 0; display: grid; grid-template-columns: repeat(2, minmax(0, 1fr)); gap: clamp(.75rem, 1.15cqi, 1.1rem); }
	.message { margin-bottom: .75rem; padding-block: .65rem; }
	h2 { font-size: var(--system-size-lg); font-weight: 750; line-height: 1.12; letter-spacing: -.035em; }
	.data-card :global(.privacy-table) { border-collapse: collapse; table-layout: auto; }
	.data-card :global(.privacy-table thead) { background: transparent; }
	.data-card th, .data-card td { border-bottom: 1px solid color-mix(in srgb, var(--edge), var(--surface) 25%); }
	.data-card th { padding-bottom: .75rem; text-align: start; font-size: var(--system-size-lg); font-weight: 750; }
	.data-card td { height: clamp(2.7rem, 4.4cqi, 4rem); font-size: var(--system-size-md); }
	.data-card .size { width: 1%; text-align: end; white-space: nowrap; font-variant-numeric: tabular-nums; }
	.data-card tr.checked { background: color-mix(in srgb, var(--surface) 73%, #5ba8f0); }
	.check-cell { width: 1%; text-align: center; }
	.check-cell input { vertical-align: middle; }
	.managed { color: var(--muted); }
	.data-label { display: flex; gap: clamp(.4rem, 1.12cqi, .9rem); align-items: center; }
	label.data-label { cursor: pointer; }
	.data-icon { display: inline-grid; place-items: center; flex: none; width: 1.45em; height: 1.45em; border-radius: .3em; font-size: 1.1em; }
	.data-icon.cache { color: #faf2ff; background: #884ce5; }
	.data-icon.autofill { color: #eaf6ff; background: #087fec; }
	.site-card header { display: flex; align-items: center; gap: .65rem; margin-bottom: .5rem; }
	.site-card header :global(svg) { flex: none; }
	.site-card p { color: var(--muted); }
	.site-tools { display: flex; flex-wrap: wrap; align-items: center; gap: .6rem; margin-block: .8rem; }
	.site-tools :global(input) { flex: 1 1 9rem; min-width: 0; }
	.site-heading, .site-list li { display: flex; flex-wrap: wrap; align-items: baseline; justify-content: space-between; gap: .4rem 1rem; border-bottom: 1px solid var(--edge); padding: .55rem .15rem; }
	.site-heading span { color: var(--muted); font-size: var(--system-size-sm); }
	.site-list li { overflow-wrap: anywhere; }
	.site-status { color: #168147; white-space: nowrap; }
	.privacy-note { margin-top: .65rem; color: var(--muted); font-size: var(--system-size-sm); }
	.privacy-footer, .privacy-totals { display: flex; flex-wrap: wrap; align-items: center; gap: .75rem 1.25rem; }
	.privacy-footer { justify-content: space-between; margin-top: .9rem; padding-block: .85rem; }
	.privacy-totals { font-size: var(--system-size-md); }
	.privacy-totals span { display: inline-flex; gap: .4rem; align-items: center; }
	.privacy-footer :global(.clear-cache) { min-height: 3rem; padding-inline: clamp(1rem, 2.3cqi, 2.3rem); font-size: var(--system-size-md); }
	.privacy-footer :global(.clear-cache:enabled) { border-color: #0575f4; background: linear-gradient(155deg, #0797ef, #0053ee); color: white; }
	@container (max-width: 740px) { .privacy-grid { grid-template-columns: minmax(0, 1fr); } }
</style>
