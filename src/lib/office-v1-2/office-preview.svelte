<svelte:options runes={false} />

<script lang="ts">
	import { tFallback as uiText } from '$lib/features/languages/i18n';
	import { onMount, onDestroy } from 'svelte';
	import OfficeEditor from './office-editor.svelte';
	import {
		acquireOfficeWorkspace,
		releaseOfficeWorkspace,
		type OfficeWorkspace
	} from './office-workspace';
	import type { OfficeStatusBarState, OfficeToolbarActions } from './office-types';
	export let path: string;
	/** Supplied by hosts whose navbar owns the action buttons (P3 preview toolbar). */
	export let exposeToolbar = false;
	export let sectionsOpen = false;
	/** Live office actions bound up to the host navbar while the editor runs. */
	export let toolbarActions: OfficeToolbarActions | null = null;
	/** Live status/page/zoom state bound up to the host bottom status bar. */
	export let statusBar: OfficeStatusBarState | null = null;
	let mounted = false;
	let requested = '';
	let generation = 0;
	let workspace: OfficeWorkspace | null = null;
	let error = '';
	async function load(next: string): Promise<void> {
		const request = ++generation;
		if (workspace) releaseOfficeWorkspace(workspace);
		workspace = null;
		error = '';
		try {
			const result = await acquireOfficeWorkspace(next);
			if (!mounted || request !== generation) {
				releaseOfficeWorkspace(result);
				return;
			}
			workspace = result;
		} catch (e) {
			if (request === generation) error = e instanceof Error ? e.message : String(e);
		}
	}
	$: if (mounted && path && path !== requested) {
		requested = path;
		void load(path);
	}
	onMount(() => {
		mounted = true;
	});
	onDestroy(() => {
		mounted = false;
		generation++;
		if (workspace) releaseOfficeWorkspace(workspace);
	});
</script>

<div class="h-full min-h-0 w-full bg-base-100">
	{#if workspace}
		{#key workspace}<OfficeEditor {workspace} {exposeToolbar} {sectionsOpen} bind:toolbarActions bind:statusBar />{/key}
	{:else if error}
		<p role="alert" class="p-5 text-sm text-error">{error}</p>
	{:else}
		<div role="status" class="flex h-full items-center justify-center gap-3 text-sm">
			<span class="loading loading-spinner loading-sm"></span>{$uiText("ui.office_v1_2.opening_document" /* Opening document… */, "Opening document…")}
		</div>
	{/if}
</div>
