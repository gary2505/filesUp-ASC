<!--
FILE: src/lib/P2/this-PC.svelte
PURPOSE: "This PC" special view for the P2 panel — Device and Drives overview with
	per-drive capacity bar and free-space text. Opened by clicking the "This PC"
	title in P1 (MyPCPanel); ✕ close returns P2 to the previous FILES view.
TRIGGER: Rendered by Tab1Layout when p2Mode store === 'THISPC'
EVENT FLOW: mount → getDrives (fs.wrapped) → get_disk_free_space per drive → cards render;
	card click → onOpenDrive (Tab1Layout switches back to FILES and navigates);
	✕ click → onClose (p2Mode back to FILES, FolderTreePanel restored at previous path)
-->
<script lang="ts">
	import { onMount } from 'svelte';
	import { invoke } from '@tauri-apps/api/core';
	import { getDrives } from '$lib/shared/fs.wrapped';
	import { formatBytes } from '$lib/shared/format';
	import { isTauriContext } from '$lib/shared/platform';
	import { createDebugLogger } from '$lib/system/logging/unified-logger';
	import { currentTheme } from '$lib/features/settings/settings-store';
	// Glowing green hard-drive illustration (theme-aware: light bg → white backdrop)
	import DriverIcon from '$lib/P2/DriverIcon.svelte';

	const log = createDebugLogger('ThisPCView');
	const SCOPE = 'ui' as const;

	// DaisyUI dark themes from the theme switcher — same set as paletteForTheme (syntax-colors.ts)
	const DARK_THEMES = new Set(['dark', 'synthwave', 'halloween', 'luxury', 'night', 'coffee']);

	let {
		onClose,
		onOpenDrive,
		fontSize = 26
	}: {
		/** ✕ / history-back: restore previous P2 FILES view */
		onClose: () => void;
		/** Open a drive: parent switches P2 back to FILES at this path */
		onOpenDrive: (path: string, name: string) => void;
		/** Indicator percent-text size (SVG units, scales with the capsule) */
		fontSize?: number;
	} = $props();

	// Driver icon + indicator backgrounds follow the app theme: light → white, dark → dark
	let dark = $state(false);
	currentTheme.subscribe((t) => (dark = DARK_THEMES.has(t ?? 'light')));

	interface DriveCard {
		name: string;
		path: string;
		free_bytes?: number;
		total_bytes?: number;
	}

	interface DiskSpaceInfo {
		free_bytes: number;
		total_bytes: number;
		mount_point: string;
	}

	let drives = $state<DriveCard[]>([]);
	let loading = $state(true);

	/** Drive label like "Local Disk (C:)" — keeps name from backend, falls back to letter */
	function displayName(d: DriveCard): string {
		const letter = d.path.match(/^([A-Za-z]:)/)?.[1];
		const name = d.name?.trim();
		if (!name) return letter || d.path;
		return letter && !name.includes('(') ? `${name} (${letter})` : name;
	}

	function usedPercent(d: DriveCard): number {
		if (!d.total_bytes) return 0;
		return ((d.total_bytes - (d.free_bytes ?? 0)) / d.total_bytes) * 100;
	}

	onMount(async () => {
		try {
			const list = await getDrives();
			drives = list.map((d) => ({ name: d.name, path: d.path }));
		} catch (err) {
			log.warn(SCOPE, 'drives.list', 'getDrives failed', { error: err });
		} finally {
			loading = false;
		}

		// Fill capacity info per drive (parallel, best-effort)
		if (isTauriContext()) {
			void Promise.all(
				drives.map(async (d) => {
					try {
						const info = await invoke<DiskSpaceInfo>('get_disk_free_space', { path: d.path });
						d.free_bytes = info.free_bytes;
						d.total_bytes = info.total_bytes;
					} catch (err) {
						log.warn(SCOPE, 'drives.space', 'get_disk_free_space failed', {
							path: d.path,
							error: err
						});
					}
				})
			);
		}
	});
</script>

<div class="thispc-view flex flex-col h-full bg-base-100">
	<!-- Header: title + ✕ close (P2 history back) -->
	<div class="flex items-center justify-between px-4 py-3 border-b border-base-300">
		<div class="flex items-center gap-2 min-w-0">
			<DriverIcon width={24} height={24} idSuffix="hdr" class="thispc-header-icon" />
			<h3 class="text-lg font-semibold truncate">This PC</h3>
		</div>
		<button
			type="button"
			class="btn btn-ghost btn-sm btn-circle thispc-close-btn shrink-0"
			onclick={onClose}
			aria-label="Close This PC and return to previous folder"
			title="Close (back to previous folder)"
		>
			<svg class="w-4 h-4 thispc-close-icon" viewBox="0 0 20 20" fill="currentColor">
				<path
					fill-rule="evenodd"
					d="M4.293 4.293a1 1 0 011.414 0L10 8.586l4.293-4.293a1 1 0 111.414 1.414L11.414 10l4.293 4.293a1 1 0 01-1.414 1.414L10 11.414l-4.293 4.293a1 1 0 01-1.414-1.414L8.586 10 4.293 5.707a1 1 0 010-1.414z"
					clip-rule="evenodd"
				/>
			</svg>
		</button>
	</div>

	<!-- Drive rows: driver.svg icon + inline indicator-neo-green.svg capacity capsule -->
	<div class="flex-1 overflow-y-auto p-4">
		{#if loading}
			<div class="flex items-center justify-center h-24">
				<div class="loading loading-spinner loading-md text-primary"></div>
			</div>
		{:else if drives.length === 0}
			<div class="p-4 text-center text-base-content/50 text-sm">No drive detected</div>
		{:else}
			<div class="drive-rows">
				{#each drives as d, i (d.path)}
					{@const pct = Math.min(100, usedPercent(d))}
					{@const fillW = (394 * pct) / 100}
					{@const fillEnd = 11 + fillW}
					{@const textInside = pct >= 18}
						<button
							type="button"
							class="drive-card"
							onclick={() => {
								// Drag-selecting the free-of text must not open the drive
								if (window.getSelection()?.toString()) return;
								onOpenDrive(d.path, displayName(d));
							}}
							title="Open {displayName(d)}"
						>
						<DriverIcon width={40} height={39} idSuffix={i} class="drive-card-img" />
						<div class="drive-card-body">
							<div class="drive-card-title">
								<span class="drive-card-name">{displayName(d)}</span>
								<span class="drive-card-space">
									{#if d.total_bytes}
										{formatBytes(d.free_bytes ?? 0)} free of {formatBytes(d.total_bytes)}
									{:else}
										Space unavailable
									{/if}
								</span>
							</div>
							<!-- indicator-neo-green.svg inlined; fill width/% driven by used space.
							     Gradient/clip IDs suffixed with row index (SVG defs are document-global).
							     Backdrop follows the theme: dark greens ↔ whites. -->
							<svg
								class="drive-card-indicator"
								viewBox="0 0 418 63"
								role="img"
								aria-label="Drive capacity: {Math.round(pct)}% used"
							>
								<defs>
									<linearGradient id="neog-bg-{i}" x1="0" y1="0" x2="0" y2="1">
										{#if dark}
											<stop stop-color="#030e09" />
											<stop offset=".7" stop-color="#06160d" />
											<stop offset="1" stop-color="#02100a" />
										{:else}
											<stop stop-color="#ffffff" />
											<stop offset=".7" stop-color="#f4f8f4" />
											<stop offset="1" stop-color="#eaefea" />
										{/if}
									</linearGradient>
									<linearGradient id="neog-fill-{i}" x1="0" y1="0" x2="1" y2=".28">
										<stop stop-color="#b8ff16" />
										<stop offset=".30" stop-color="#96ff18" />
										<stop offset=".65" stop-color="#50fb24" />
										<stop offset="1" stop-color="#0df226" />
									</linearGradient>
									<linearGradient id="neog-vl-{i}" x1="0" y1="0" x2="0" y2="1">
										<stop stop-color="#ffffff" stop-opacity=".65" />
										<stop offset=".18" stop-color="#ffffff" stop-opacity=".18" />
										<stop offset=".52" stop-color="#fff" stop-opacity="0" />
										<stop offset="1" stop-color="#005400" stop-opacity=".17" />
									</linearGradient>
									<linearGradient id="neog-rim-{i}" x1="0" y1="0" x2="1" y2="0">
										<stop stop-color="#baff00" />
										<stop offset=".54" stop-color="#35ff06" />
										<stop offset="1" stop-color="#20db42" />
									</linearGradient>
									<filter id="neog-glow-{i}" x="-12%" y="-100%" width="124%" height="300%">
										<feGaussianBlur stdDeviation="3" />
									</filter>
									<clipPath id="neog-capsule-{i}"><rect x="11" y="18" width="394" height="34" rx="17"/></clipPath>
								</defs>

								<rect width="418" height="63" fill="url(#neog-bg-{i})" />
								<!-- The thin green rail continues beyond the filled end. -->
								<path d="M27 15 H418 M27 56 H418" stroke="#19c50c" stroke-opacity=".48" stroke-width="1.5" />
								<!-- Outer neon halo and dark outline. -->
								<rect x="7" y="16" width="399" height="39" rx="19.5" fill="none" stroke="#56ff06" stroke-width="3" opacity=".55" filter="url(#neog-glow-{i})" />
								<rect x="7" y="16" width="399" height="39" rx="19.5" fill={dark ? '#061307' : '#ffffff'} stroke="url(#neog-rim-{i})" stroke-width="1.8" />
								<rect x="9" y="17.5" width="397" height="36" rx="18" fill="none" stroke="#7aff06" stroke-opacity=".32" />

								{#if pct > 0}
									<rect x="11" y="18" width={fillW} height="34" rx="17" fill="url(#neog-fill-{i})" />
									<g clip-path="url(#neog-capsule-{i})">
										<rect x="11" y="18" width={fillW} height="34" rx="17" fill="url(#neog-vl-{i})" />
										{#if fillW > 48}
											<path d="M28 19 H{fillEnd - 16}" fill="none" stroke="#edfff3" stroke-opacity=".55" stroke-width="1.4" />
										{/if}
									</g>
								{/if}

								{#if d.total_bytes}
									{#if textInside}
										<text x={Math.max(fillEnd - 10, 58)} y="35" text-anchor="end" dominant-baseline="middle"
											font-family="Arial, Helvetica, sans-serif" font-weight="700" fill="#0b4108"
											font-size={fontSize}>{Math.round(pct)}%</text>
									{:else}
										<text x={Math.min(fillEnd + 12, 400)} y="35" text-anchor="start" dominant-baseline="middle"
											font-family="Arial, Helvetica, sans-serif" font-weight="700" fill={dark ? '#b8ff16' : '#3f7a10'}
											font-size={fontSize}>{Math.round(pct)}%</text>
									{/if}
								{/if}
							</svg>
						</div>
					</button>
				{/each}
			</div>
		{/if}
	</div>
</div>

<style>
	/* Class lands on DriverIcon's root svg via the class prop — needs :global to survive pruning */
	:global(.thispc-header-icon) {
		border-radius: 6px;
	}

	/* ✕ close: no grey ghost bg on hover — turns green with a spin animation instead */
	.thispc-close-btn,
	.thispc-close-btn:hover,
	.thispc-close-btn:focus-visible {
		background: transparent;
		border-color: transparent;
		color: hsl(var(--bc) / 0.7);
		transition: color 0.2s ease;
	}

	.thispc-close-btn:hover {
		color: hsl(var(--su));
	}

	.thispc-close-icon {
		display: block;
	}

	.thispc-close-btn:hover .thispc-close-icon {
		animation: thispc-close-spin 0.4s ease;
	}

	@keyframes thispc-close-spin {
		from {
			transform: rotate(0deg) scale(1);
		}
		50% {
			transform: rotate(180deg) scale(1.3);
		}
		to {
			transform: rotate(360deg) scale(1);
		}
	}

	/* Full-width drive rows (icon | name+indicator | free-space), like the mockup */
	.drive-rows {
		display: flex;
		flex-direction: column;
		gap: 12px;
		max-width: 720px;
	}

	.drive-card {
		display: flex;
		align-items: center;
		gap: 14px;
		padding: 12px 16px;
		background: hsl(var(--b2));
		border: 1px solid hsl(var(--b3));
		border-radius: 12px;
		cursor: pointer;
		text-align: left;
		transition:
			border-color 0.15s ease,
			background 0.15s ease;
	}

	.drive-card:hover {
		background: hsl(var(--b3) / 0.6);
		border-color: hsl(var(--p) / 0.5);
	}

	.drive-card :global(.drive-card-img) {
		flex-shrink: 0;
		border-radius: 8px;
	}

	.drive-card-body {
		flex: 1 1 auto;
		min-width: 0;
		display: flex;
		flex-direction: column;
		gap: 6px;
	}

	/* Name + free-of text on one baseline: "Local Disk (C:) 100 GB free of 500 GB" */
	.drive-card-title {
		display: flex;
		align-items: baseline;
		gap: 10px;
		min-width: 0;
	}

	.drive-card-name {
		font-size: 0.9rem;
		font-weight: 600;
		color: hsl(var(--bc) / 0.9);
		overflow: hidden;
		text-overflow: ellipsis;
		white-space: nowrap;
	}

	/* indicator-neo-green capsule — 35% of row width keeps it compact (418:63 aspect) */
	.drive-card-indicator {
		display: block;
		width: 35%;
		height: auto;
		border-radius: 8px;
	}

	/* Selectable inside the card button */
	.drive-card-space {
		font-size: 0.75rem;
		color: hsl(var(--bc) / 0.6);
		white-space: nowrap;
		user-select: text;
		-webkit-user-select: text;
		cursor: text;
	}
</style>
