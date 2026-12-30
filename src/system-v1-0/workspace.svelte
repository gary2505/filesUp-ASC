<script lang="ts">
	import { getContext } from 'svelte';
	import { _, locale } from 'svelte-i18n';
	import Button from '$lib/ui/tpl/button.svelte';
	import { readRecentChanges } from '$lib/features/sidepanel/p0-bridge';
	import { isWindowsStore } from '$lib/stores/platform-store';
	import BrowserPrivacy from './browser-privacy.svelte';
	import DiskAnalyzer from './disk-analyzer.svelte';
	import DiskCleanup from './disk-cleanup.svelte';
	import DuplicateFiles from './duplicate-files.svelte';
	import HistoryArrows from './history-arrows.svelte';
	import InstalledApps from './installed-apps.svelte';
	import { SYSTEM_NAVIGATION_HISTORY, type SystemNavigationHistory } from './navigation-history.svelte';
	import type { QuickScanResult } from './quick-scan-model';
	import QuickScan from './quick-scan.svelte';
	import { changeTitle, changeValue, dayFormat, type RecentChangesReport } from './recent-changes-model';
	import RecentChanges from './recent-changes.svelte';
	import { systemTools } from './tool-catalog';
	import ToolIcon from './tool-icon.svelte';
	import WorkspaceFrame from './workspace-frame.svelte';

	const id = $props.id();
	const dayLabel = $derived(new Intl.DateTimeFormat($locale ?? undefined, dayFormat));
	let { onopenfolder }: { onopenfolder: (path: string) => void } = $props();
	const history = getContext<SystemNavigationHistory>(SYSTEM_NAVIGATION_HISTORY);
	const systemTool = $derived(history.current);
	let quickResult = $state.raw<QuickScanResult>();
	let recent = $state.raw<RecentChangesReport>();
	let recentLoading = $state(false);
	let recentError = $state(false);

	$effect(() => {
		if (systemTool || !$isWindowsStore) return;
		const controller = new AbortController();
		recentLoading = true;
		recentError = false;
		void readRecentChanges(controller.signal).then((report) => {
			if (!controller.signal.aborted) recent = report;
		}).catch(() => {
			if (!controller.signal.aborted) recentError = true;
		}).finally(() => {
			if (!controller.signal.aborted) recentLoading = false;
		});
		return () => controller.abort();
	});

	function openQuickScan(): void {
		quickResult = undefined;
		history.open('quick-scan');
	}
</script>

{#snippet startupStatus(message: string, failed: boolean)}
	<div class="system-ui p-4">
		<HistoryArrows />
		<p class="system-text-sm" class:text-error={failed} role={failed ? 'alert' : 'status'}>{message}</p>
	</div>
{/snippet}

{#if systemTool === 'quick-scan'}
	<QuickScan bind:result={quickResult} onopen={(tool) => history.open(tool)} />
{:else if systemTool === 'recent-changes'}
	<RecentChanges bind:report={recent} {onopenfolder} />
{:else if systemTool === 'free-up-disk'}
	<DiskCleanup onprivacy={() => history.open('browser-privacy')} />
{:else if systemTool === 'disk-analyzer'}
	<DiskAnalyzer {onopenfolder} />
{:else if systemTool === 'browser-privacy'}
	<BrowserPrivacy />
{:else if systemTool === 'installed-apps'}
	<InstalledApps {onopenfolder} />
{:else if systemTool === 'duplicate-files'}
	<DuplicateFiles {onopenfolder} />
{:else if systemTool === 'startup-apps'}
	{#await import('./startup-apps.svelte')}
		{@render startupStatus($_('system.loading_startup_apps' /* Loading Startup apps… */), false)}
	{:then { default: StartupApps }}
		<StartupApps />
	{:catch}
		{@render startupStatus($_('system.could_not_open_startup_apps' /* Could not open Startup apps. */), true)}
	{/await}
{:else}
	<WorkspaceFrame title={$_('system_tools' /* System Tools */)} icon="monitor">
		{#snippet subtitle()}
			<p>{$_('system.manage_storage_apps_and_privacy' /* Manage storage, apps and privacy. */)}</p>
		{/snippet}
		{#snippet actions()}
			<div class="quick-scan-action">
				<Button id={`${id}-scan`} class="btn-primary quick-scan" disabled={!$isWindowsStore}
					onclick={openQuickScan}>
					<ToolIcon name="scan" /> {$_('quick_scan' /* Quick Scan */)}
				</Button>
			</div>
		{/snippet}

		<ul class="tools-grid" aria-label={$_('system_tools' /* System tools */)}>
			{#each systemTools as tool (tool.id)}
				<li>
					<Button id={`${id}-${tool.icon}`} class="card tool-card"
						disabled={!$isWindowsStore}
						title={!$isWindowsStore ? $_('system.available_on_windows' /* Available on Windows */) : undefined}
						onclick={() => history.open(tool.id)}>
						<span class="tool-tile">
							<span class="tile-icon"><ToolIcon name={tool.icon} /></span>
							<strong>{$_(tool.titleKey)}</strong>
							<span class="tool-description">{$_(tool.descriptionKey)}</span>
							<span class="tool-arrow" aria-hidden="true"></span>
						</span>
					</Button>
				</li>
			{/each}
		</ul>

		<section class="card recent-changes" aria-labelledby={`${id}-changes`}>
			<header>
				<h2 id={`${id}-changes`}>{$_('recent_changes' /* Recent changes */)}</h2>
				<Button id={`${id}-history`} class="btn-ghost btn-sm history" disabled={!$isWindowsStore}
					onclick={() => history.open('recent-changes')}>{$_('system.view_history' /* View history */)}</Button>
			</header>
			{#if recent?.events.length}
				<ul class="recent-preview">
					{#each recent.events.slice(0, 3) as event}
						<li><span>{changeTitle(event, $_)}</span><strong>{changeValue(event, $_)}</strong><time datetime={new Date(event.at).toISOString()}>{dayLabel.format(event.at)}</time></li>
					{/each}
				</ul>
			{:else if recentLoading}
				<p role="status">{$_('system.loading_recent_changes' /* Loading recent changes… */)}</p>
			{:else if recentError}
				<p>{$_('system.could_not_load_recent_changes' /* Could not load recent changes. */)}</p>
			{:else}
				<p>{$_('system.no_system_changes_have_been_recorded' /* No system changes have been recorded. */)}</p>
			{/if}
		</section>
	</WorkspaceFrame>

{/if}

<style>
	h2, strong { font-weight: 750; letter-spacing: -.035em; }

	.quick-scan-action :global(.quick-scan) {
		min-height: clamp(2.65rem, 5.2cqi, 4.4rem);
		padding-inline: clamp(1rem, 2.45cqi, 2.2rem);
		border: 1px solid #c6e7ff;
		border-radius: clamp(.7rem, 1.3cqi, 1.1rem);
		background: linear-gradient(160deg, #008ef5, #0649e6 75%);
		box-shadow: 0 4px 11px #004ac652;
		color: white;
		font-size: var(--system-size-md);
		gap: .6em;
	}

	.tools-grid {
		display: grid;
		grid-template-columns: repeat(3, minmax(0, 1fr));
		gap: clamp(.65rem, 1.1cqi, 1rem);
	}

	.tools-grid li { min-width: 0; }

	.tools-grid :global(.tool-card), .recent-changes {
		border: 1px solid var(--edge);
		border-radius: clamp(.75rem, 1.6cqi, 1.4rem);
		background: linear-gradient(155deg, var(--surface), var(--card));
		box-shadow: var(--card-shadow);
		color: var(--ink);
	}

	.tools-grid :global(.tool-card) {
		display: flex;
		align-items: stretch;
		justify-content: stretch;
		width: 100%;
		height: 100%;
		padding: 0;
		text-align: start;
		line-height: inherit;
	}

	.tools-grid :global(.tool-card > span:first-child) { display: block; width: 100%; }
	.tools-grid :global(.tool-card:enabled:hover) { border-color: #3a87e7; background: var(--card); }
	:global(.tool-card:disabled) .tool-arrow { opacity: .48; }

	.tool-tile {
		display: grid;
		padding: clamp(.85rem, 1.5cqi, 1.35rem) clamp(.9rem, 2.4cqi, 2.15rem);
	}

	.tile-icon { display: flex; align-items: center; height: 1em; font-size: clamp(2.55rem, 6.35cqi, 5.45rem); }
	.tool-tile strong { margin-top: .18rem; font-size: var(--system-size-lg); line-height: 1.15; }
	.tool-description { margin-top: .3rem; font-size: var(--system-size-sm); font-weight: 400; color: var(--muted); }
	.tool-arrow {
		position: absolute;
		inset: clamp(1rem, 2.4cqi, 1.9rem) clamp(1rem, 2.4cqi, 1.9rem) auto auto;
		width: .53rem;
		height: .53rem;
		border-top: 2px solid currentColor;
		border-right: 2px solid currentColor;
		transform: rotate(45deg);
	}

	.recent-changes { margin-top: clamp(1rem, 2cqi, 1.7rem); padding: .65rem clamp(.9rem, 2.25cqi, 2rem); }
	.recent-changes header { display: flex; flex-wrap: wrap; align-items: center; justify-content: space-between; gap: .5rem; }
	.recent-changes h2 { font-size: var(--system-size-lg); }
	.recent-changes :global(.history) { background: none; color: var(--muted); }
	.recent-preview li { display: grid; grid-template-columns: minmax(0, 1fr) auto auto; gap: .6rem; padding: .5rem 0; border-top: 1px solid var(--edge); }
	.recent-preview time { color: var(--muted); }
	.recent-changes p {
		margin-top: .45rem;
		padding-block: 1rem 1.35rem;
		border-top: 1px solid var(--edge);
		color: var(--muted);
	}

	@container (max-width: 680px) {
		.tools-grid { grid-template-columns: repeat(2, minmax(0, 1fr)); }
	}

	@container (max-width: 375px) {
		.tools-grid { grid-template-columns: 1fr; }
	}
</style>
