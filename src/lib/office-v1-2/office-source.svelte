<svelte:options runes={false} />

<script lang="ts">
	import { tFallback as uiText } from '$lib/features/languages/i18n';
	import { onDestroy, onMount } from 'svelte';
	import Button from '$lib/ui/tpl/button.svelte';
	import CodeEditor from '$lib/P3/Preview/code-editor.svelte';
	import type { OfficeWorkspace } from './office-workspace';
	import type { Revision } from './office-types';
	export let workspace: OfficeWorkspace;
	export let revision: Revision;
	export let epoch: number;
	export let count: number;
	export let zoom = 1;
	export let onSave: () => void = () => {};
	let active = false;
	let requested = '';
	let generation = 0;
	let text = '';
	let error = '';
	let loading = false;
	async function load(key: string) {
		const request = ++generation;
		const client = workspace.client;
		const current = () => active && request === generation && key === `${epoch}:${revision}` && client === workspace.client;
		loading = true; error = ''; text = '';
		try {
			const paragraphs = await client.readParagraphs(count, current);
			if (current()) text = paragraphs.map((paragraph) => paragraph.text).join('\n\n');
		} catch (failure) {
			if (current()) error = failure instanceof Error ? failure.message : String(failure);
		} finally { if (current()) loading = false; }
	}
	$: if (active && requested !== `${epoch}:${revision}`) { requested = `${epoch}:${revision}`; void load(requested); }
	onMount(() => { active = true; });
	onDestroy(() => { active = false; generation++; });
</script>

<div class="flex min-h-0 min-w-0 flex-1 flex-col" role="region" aria-label={$uiText("ui.office_v1_2.document_source_text" /* Document source text */, "Document source text")} aria-busy={loading}>
	{#if loading}<p class="border-b border-base-300 px-3 py-2 text-xs text-base-content/60" role="status">{$uiText("ui.office_v1_2.extracting_document_text" /* Extracting document text… */, "Extracting document text…")}</p>{/if}
	{#if error}
		<div class="flex items-center gap-3 border-b border-base-300 p-3">
			<p class="min-w-0 flex-1 text-sm text-error" role="alert">{$uiText("ui.copy.failed_to_extract_text" /* Failed to extract text: {value1} */, "Failed to extract text: {value1}", { value1: (error) })}</p>
			<Button id="office-source-retry" onclick={() => { requested = ''; }}>{$uiText("gs.ignore.retry", "Retry")}</Button>
		</div>
	{/if}
	<div class="min-h-0 flex-1"><CodeEditor content={text} readOnly fileExtension="txt" fontSize={Math.round(14 * zoom)} {onSave} /></div>
</div>
