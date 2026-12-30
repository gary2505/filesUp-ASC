<script module lang="ts">
	import { conversionPresets } from '$lib/file-converter/converter-v1-0/formats';
	import type { HomeDocument } from '$lib/features/sidepanel/p0-panels.svelte';
	import type { SystemToolView } from '../../../system-v1-0/disk-usage-model';

	export type HomeAction = HomeDocument | keyof typeof conversionPresets | 'explorer' | 'compare' | 'dbhub' | 'agent' | { systemTool: SystemToolView };
</script>

<script lang="ts">
	import { onMount } from 'svelte';
	import { base } from '$app/paths';
	import { _ } from 'svelte-i18n';
	import Button from '$lib/ui/tpl/button.svelte';
	import Scrollbar from '$lib/ui/tpl/scrollbar.svelte';
	import { isWindowsStore } from '$lib/stores/platform-store';
	import HistoryArrows from '../../../system-v1-0/history-arrows.svelte';
	import WorkspaceIcon from './workspace-icon.svelte';

	interface Tile {
		label: string;
		icon: string;
		action: HomeAction;
		wide?: boolean;
		windowsOnly?: boolean;
	}

	interface Group {
		title: string;
		description: string;
		icon: string;
		action?: HomeAction;
		tiles: Tile[];
	}

	let { onaction, onsearch, onforward }: {
		onaction: (action: HomeAction) => void;
		onsearch: () => void;
		onforward?: () => void;
	} = $props();
	const id = $props.id();
	let heading: HTMLHeadingElement;
	onMount(() => heading.focus({ preventScroll: true }));

	const groups: Group[] = $derived([
		{
			title: $_('system.file_management' /* File Management */),
			description: $_('system.open_and_edit_various_file_types' /* Open and edit various file types */),
			icon: '📁',
			tiles: [
				{ label: $_('system.file_explorer' /* File Explorer */), icon: '📂', action: 'explorer' },
				{ label: 'PDF', icon: 'pdf', action: 'pdf' },
				{ label: 'DOCX', icon: 'docx', action: 'docx' },
				{ label: $_('system.compare_files' /* Compare Files */), icon: '⇄', action: 'compare' }
			]
		},
		{
			title: $_('system.pdf_management' /* PDF Management */),
			description: $_('system.edit_optimize_and_export_pdfs' /* Edit, optimize, and export PDFs */),
			icon: 'pdf',
			tiles: [
				{ label: $_('system.edit' /* Edit */), icon: '✎', action: 'pdf' },
				{ label: $_('system.compress' /* Compress */), icon: '⤢', action: 'compress' },
				{ label: $_('system.merge' /* Merge */), icon: '▱', action: 'merge' },
				{ label: $_('system.split' /* Split */), icon: '✂', action: 'split' },
				{ label: conversionPresets['pdf-formats'].label, icon: '📄', action: 'pdf-formats', wide: true }
			]
		},
		{
			title: $_('converter.home.title' /* Convert */),
			description: $_('converter.home.description' /* Change file formats quickly */),
			icon: '⟳',
			tiles: [
				{ label: conversionPresets['jpg-png'].label, icon: '🏞️', action: 'jpg-png' },
				{ label: conversionPresets['jpg-pdf'].label, icon: 'pdf', action: 'jpg-pdf' },
				{ label: $_('system.pdf_docx_png' /* PDF → DOCX / PNG */), icon: '📑', action: 'pdf-formats' },
				{ label: conversionPresets['docx-pdf'].label, icon: 'docx', action: 'docx-pdf' }
			]
		},
		{
			title: $_('system_tools' /* System Tools */),
			description: $_('system.manage_storage_and_startup_apps' /* Manage storage and startup apps */),
			icon: '🖥️',
			action: { systemTool: null },
			tiles: [
				{ label: $_('free_up_disk' /* Free Up Disk */), icon: '🧹', action: { systemTool: 'free-up-disk' }, windowsOnly: true },
				{ label: $_('browser_privacy' /* Browser Privacy */), icon: '🗑️', action: { systemTool: 'browser-privacy' }, windowsOnly: true },
				{ label: $_('system.startup_manager' /* Startup Manager */), icon: '⏻', action: { systemTool: 'startup-apps' } }
			]
		}
	]);

	const shortcuts = $derived([
		{ label: $_('system.database_viewer' /* Database Viewer */), description: $_('system.browse_and_manage_databases' /* Browse and manage databases */), icon: '🗄️', action: 'dbhub' },
		{ label: $_('system.image_viewer_editor' /* Image Viewer & Editor */), description: $_('system.view_and_edit_images' /* View and edit images */), icon: '🏞️', action: 'image' },
		{ label: $_('system.ai_assistant' /* AI Assistant */), description: $_('system.chat_analyze_and_automate_tasks' /* Chat, analyze, and automate tasks */), icon: '✦', action: 'agent' }
	] satisfies (Omit<Tile, 'action'> & { description: string; action: HomeAction })[]);
</script>

<Scrollbar {id} as="main" ariaLabel={$_('system.filesup_home' /* FilesUp home */)} class="h-full">
	<div class="dashboard">
		<header class="hero">
			<div class="brand">
				{#if onforward}<HistoryArrows onhomepageforward={onforward} />{/if}
				<img class="brand-icon" src={`${base}/filesUp-cube-icon.png`} alt="" />
				<div>
					<h1 bind:this={heading} tabindex="-1">FilesUp</h1>
					<p>{$_('system.all_in_one_file_workspace' /* All-in-one file workspace */)}</p>
				</div>
			</div>
			<Button id={`${id}-search`} class="home-search btn-ghost" aria-keyshortcuts="Control+F" onclick={onsearch}>
				<svg class="h-5 w-5 shrink-0" viewBox="0 0 24 24" fill="none" stroke="currentColor"
					stroke-width="1.8" stroke-linecap="round" aria-hidden="true">
					<circle cx="10.5" cy="10.5" r="6.5" />
					<path d="m16 16 4.5 4.5" />
				</svg>
				<span>{$_('system.search_files_text_or_content' /* Search files, text, or content… */)}</span>
				<kbd class="kbd kbd-sm ml-auto hidden shrink-0 sm:inline-flex">Ctrl + F</kbd>
			</Button>
		</header>

		<div class="group-grid">
			{#each groups as group, index (group.icon)}
				{@const action = group.action}
				<section class="card group-card" aria-labelledby={`${id}-group-${index}`}>
					<header class="group-header">
						<span class="group-icon"><WorkspaceIcon name={group.icon} /></span>
						<div>
							<h2 id={`${id}-group-${index}`}>
								{#if action}
									<Button id={`${id}-group-heading-${index}`} class="group-heading-button btn-ghost"
										aria-describedby={`${id}-group-description-${index}`} onclick={() => onaction(action)}>{group.title}</Button>
								{:else}
									{group.title}
								{/if}
							</h2>
							<p id={`${id}-group-description-${index}`}>{group.description}</p>
						</div>
					</header>
					<ul class="tiles" style:--tile-count={group.tiles.filter(({ wide }) => !wide).length}>
						{#each group.tiles as tile, tileIndex (typeof tile.action === 'string' ? tile.action : tile.action.systemTool)}
							{@const unavailable = tile.windowsOnly && !$isWindowsStore}
							<li class:wide={tile.wide}>
								<Button id={`${id}-tile-${index}-${tileIndex}`} class="home-tile btn-ghost"
									disabled={unavailable} title={unavailable ? $_('system.available_on_windows' /* Available on Windows */) : undefined}
									onclick={() => onaction(tile.action)}>
									<span class="tile-icon"><WorkspaceIcon name={tile.icon} /></span>
									<span>{tile.label}</span>
								</Button>
							</li>
						{/each}
					</ul>
				</section>
			{/each}
		</div>

		<div class="shortcut-grid">
			{#each shortcuts as shortcut (shortcut.action)}
				<Button id={`${id}-${shortcut.action}`} class="home-shortcut btn-ghost" onclick={() => onaction(shortcut.action)}>
					<span class="shortcut-icon"><WorkspaceIcon name={shortcut.icon} /></span>
					<span class="shortcut-copy"><strong>{shortcut.label}</strong><span>{shortcut.description}</span></span>
					<span class="shortcut-arrow" aria-hidden="true">›</span>
				</Button>
			{/each}
		</div>
	</div>
</Scrollbar>

<style>
	.dashboard {
		--surface: oklch(var(--b1));
		--ink: oklch(var(--bc));
		--muted: oklch(var(--bc) / 0.78);
		--outline: color-mix(in srgb, var(--surface) 63%, #6c9cda);
		--shadow: #28579223;
		container-type: inline-size;
		position: relative;
		isolation: isolate;
		overflow: hidden;
		min-height: 100%;
		padding: clamp(0.8rem, 2vw, 1.55rem);
		color: var(--ink);
		background:
			radial-gradient(ellipse at 88% 0%, #36acf160, transparent 40%),
			linear-gradient(155deg, color-mix(in srgb, var(--surface) 87%, #a7cff5),
				color-mix(in srgb, var(--surface) 73%, #9dcaf1));
	}

	.dashboard::before {
		content: '';
		position: absolute;
		z-index: -1;
		top: -3.7rem;
		right: -8rem;
		width: min(74%, 55rem);
		height: 13rem;
		border-radius: 56% 30% 62% 18%;
		transform: rotate(-21deg);
		background: repeating-linear-gradient(163deg, #00a9f4 0%, #0074e9 12%, #0050d3 15%, #5bd0ff 18%, #0085f1 22%);
		mask-image: linear-gradient(92deg, transparent 8%, #000 76%);
		pointer-events: none;
	}

	.hero {
		display: flex;
		align-items: center;
		gap: clamp(1rem, 4vw, 4rem);
		min-height: clamp(5rem, 9vw, 8rem);
		margin-bottom: clamp(0.75rem, 1.7vw, 1.35rem);
		padding: 0.25rem clamp(0rem, 2vw, 1.75rem);
	}

	.brand { display: flex; align-items: center; gap: 0.85rem; flex: none; }
	.brand-icon { width: clamp(3.2rem, 6vw, 5.1rem); filter: drop-shadow(0 4px 5px #24407824); }
	.brand h1 { font-size: clamp(2rem, 3.7vw, 3rem); font-weight: 800; letter-spacing: -0.055em; line-height: 1.06; }
	.brand p { margin-top: 0.2rem; color: var(--muted); font-size: clamp(0.88rem, 1.45vw, 1.18rem); }

	.dashboard :global(.home-search) {
		flex: 1;
		min-width: 0;
		min-height: 2.65rem;
		height: auto;
		justify-content: flex-start;
		padding: 0.48rem 0.8rem;
		border: 1px solid #5f9deb9e;
		border-radius: 0.8rem;
		background: color-mix(in srgb, var(--surface) 80%, transparent);
		box-shadow: inset 0 0 0 1px #ffffff38;
		color: var(--muted);
		text-align: start;
		font-size: clamp(0.85rem, 1.35vw, 1.12rem);
	}

	.dashboard :global(.home-search > span) { width: 100%; justify-content: flex-start; gap: 0.65rem; }

	.group-grid, .shortcut-grid { display: grid; gap: clamp(0.65rem, 1.05vw, 1rem); }
	.group-grid { grid-template-columns: repeat(2, minmax(0, 1fr)); }
	.shortcut-grid { grid-template-columns: repeat(3, minmax(0, 1fr)); margin-top: clamp(0.75rem, 1.15vw, 1rem); }

	.group-card {
		--accent: #1678ea;
		display: flex;
		padding: clamp(0.6rem, 1.25vw, 1.1rem) clamp(0.65rem, 1.35vw, 1.2rem);
		border: 1px solid var(--outline);
		border-radius: 1.1rem;
		background: linear-gradient(145deg, color-mix(in srgb, var(--surface) 91%, #c3ddfc),
			color-mix(in srgb, var(--surface) 83%, #a9d0f5));
		box-shadow: inset 0 1px 0 #ffffff5c, 0 2px 5px var(--shadow);
	}

	.group-card:nth-child(2) { --accent: #8553ed; }
	.group-card:nth-child(3) { --accent: #38a825; }
	.group-header { position: relative; display: flex; align-items: center; gap: clamp(0.55rem, 1.4vw, 1.05rem); margin-bottom: clamp(0.6rem, 1.25vw, 0.9rem); }
	.group-header h2 { font-size: clamp(1.2rem, 2vw, 1.8rem); letter-spacing: -0.035em; font-weight: 800; line-height: 1.15; }
	.group-header p { margin-top: 0.15rem; font-size: clamp(0.78rem, 1.15vw, 1rem); color: var(--muted); }
	.group-header :global(.group-heading-button) {
		position: static;
		min-height: 0;
		height: auto;
		padding: 0;
		border: 0;
		background: transparent;
		box-shadow: none;
		color: inherit;
		font: inherit;
		letter-spacing: inherit;
		text-decoration: none;
	}
	.group-header :global(.group-heading-button::after) { position: absolute; inset: 0; content: ''; }
	.group-icon, .tile-icon, .shortcut-icon { display: grid; place-items: center; flex: none; color: var(--accent, #8553ed); }
	.group-icon { width: 1.2em; font-size: clamp(1.95rem, 3.7vw, 3.35rem); }
	.tile-icon { font-size: clamp(1.55rem, 2.8vw, 2.55rem); }
	.shortcut-icon { font-size: clamp(1.75rem, 3.15vw, 2.65rem); }

	.tiles { display: grid; flex: 1; grid-template-columns: repeat(var(--tile-count), minmax(0, 1fr)); gap: clamp(0.35rem, 0.9vw, 0.7rem); }
	.wide { grid-column: 1 / -1; }

	.dashboard :global(.home-tile), .dashboard :global(.home-shortcut) {
		width: 100%;
		height: 100%;
		padding: 0.5rem 0.3rem;
		border: 1px solid var(--outline);
		border-radius: 0.85rem;
		background: linear-gradient(155deg, color-mix(in srgb, var(--surface) 96%, #c5dffa),
			color-mix(in srgb, var(--surface) 83%, #bfdcfa));
		color: var(--ink);
		font-size: clamp(0.72rem, 1.2vw, 1rem);
		line-height: 1.18;
		box-shadow: inset 0 1px 0 #ffffff50, 0 2px 4px var(--shadow);
	}

	.dashboard :global(.home-tile) { min-height: clamp(3.8rem, 6.65vw, 6.46rem); }
	.dashboard :global(.home-tile > span) { flex-direction: column; gap: 0.42rem; }
	.dashboard .wide :global(.home-tile) { min-height: 2.52rem; }
	.dashboard .wide :global(.home-tile > span) { flex-direction: row; gap: 0.7rem; }
	.wide .tile-icon { font-size: 1.33rem; }
	.dashboard :global(.home-tile:disabled) { color: var(--muted); opacity: 0.64; }
	.dashboard :global(.home-tile:not(:disabled):hover),
	.dashboard :global(.home-search:hover), .dashboard :global(.home-shortcut:hover) {
		border-color: #448eefaa;
		background: color-mix(in srgb, var(--surface) 82%, #80b9f5);
	}

	.dashboard :global(.home-shortcut) { justify-content: flex-start; padding: 0.64rem clamp(0.5rem, 1.25vw, 1rem); text-align: start; }
	.dashboard :global(.home-shortcut > span) { width: 100%; justify-content: flex-start; gap: 0.65rem; }
	.shortcut-copy { display: grid; gap: 0.2rem; flex: 1; }
	.shortcut-copy strong { font-size: clamp(0.86rem, 1.55vw, 1.38rem); font-weight: 800; letter-spacing: -0.025em; }
	.shortcut-copy > span { color: var(--muted); font-size: clamp(0.72rem, 1.06vw, 0.95rem); }
	.shortcut-arrow { color: var(--muted); font-size: 1.65rem; }

	@container (max-width: 51rem) {
		.group-grid { grid-template-columns: minmax(0, 1fr); }
	}

	@container (max-width: 36rem) {
		.hero { align-items: stretch; flex-direction: column; gap: 0.7rem; }
		.shortcut-grid { grid-template-columns: minmax(0, 1fr); }
	}

	@container (max-width: 25rem) {
		.tiles { grid-template-columns: repeat(2, minmax(0, 1fr)); }
	}
</style>
