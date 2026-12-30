<!-- src/lib/components/viewers/QuickPreview.svelte -->
<script lang="ts">
	import { uiMessage } from '$lib/features/languages/i18n';
	import { tFallback as uiText } from '$lib/features/languages/i18n';
	import { onMount } from 'svelte';
	import { kindOf } from '$lib/P3/Preview/filetypes';
	import QuickImage from '$lib/P3/Preview/quickview/previewers/QuickImage.svelte';
	import { basenameOf } from '$lib/global-search-v1/path-utils';

	let { path }: { path: string } = $props();

	let content: string | null = $state(null);
	let isImage = $state(false);
	let isText = $state(false);
	let error: string | null = $state(null);
	let loading = $state(true);

	// Determine file type from extension
	function getFileType(filePath: string) {
		const ext = filePath.toLowerCase().split('.').pop() || '';

		const textExts = ['txt', 'md', 'json', 'js', 'ts', 'html', 'css', 'xml', 'yaml', 'yml', 'log'];

		if (kindOf(filePath) === 'image') return 'image';
		if (textExts.includes(ext)) return 'text';
		return 'unknown';
	}

	async function loadFile() {
		try {
			loading = true;
			error = null;

			const fileType = getFileType(path);

			if (fileType === 'image') {
				isImage = true;
				isText = false;
			} else if (fileType === 'text') {
				isImage = false;
				isText = true;

				// For Quick Look, show limited content
				content = `Quick preview of: ${path}\n\nFile type: ${getFileType(path)}\n\nPress Enter to open in full editor\nPress Escape to close`;
			} else {
				isImage = false;
				isText = false;
				content = `File: ${path}\nType: ${getFileType(path)}\n\nPreview not available for this file type`;
			}
		} catch (err) {
			error = err instanceof Error ? err.message : uiMessage("ui.copy.failed_to_load_file" /* Failed to load file */, "Failed to load file");
		} finally {
			loading = false;
		}
	}

	onMount(() => {
		loadFile();
	});

	$effect(() => {
		if (path) {
			loadFile();
		}
	});
</script>

<div class="w-full min-h-[200px] max-h-[60vh] flex flex-col">
	{#if loading}
		<div class="flex items-center justify-center h-32">
			<span class="loading loading-spinner loading-sm"></span>
			<span class="ml-2 text-sm">{$uiText("ui.components.loading_preview" /* Loading preview... */, "Loading preview...")}</span>
		</div>
	{:else if error}
		<div class="alert alert-warning alert-sm">
			<span class="text-sm">{$uiText("ui.copy.cannot_preview" /* Cannot preview: {value1} */, "Cannot preview: {value1}", { value1: (error) })}</span>
		</div>
	{:else if isImage}
		<QuickImage file={{ path, name: basenameOf(path) }} />
	{:else if isText}
		<div class="w-full">
			<pre
				class="text-xs bg-base-200 p-3 rounded max-h-[40vh] overflow-auto whitespace-pre-wrap font-mono border">{content}</pre>
		</div>
	{:else}
		<div class="flex items-center justify-center h-32 text-base-content/60">
			<div class="text-center">
				<div class="text-4xl mb-3">📄</div>
				<div class="font-medium">{path.split(/[/\\]/).pop()}</div>
				<div class="text-sm mt-1 opacity-70">{$uiText("ui.components.quick_preview_not_available" /* Quick preview not available */, "Quick preview not available")}</div>
				<div class="text-xs mt-2 opacity-50">{$uiText("ui.components.press_enter_to_open_in_editor" /* Press Enter to open in editor */, "Press Enter to open in editor")}</div>
			</div>
		</div>
	{/if}

	<!-- Quick action hints -->
	<div class="mt-3 pt-2 border-t border-base-300 text-xs opacity-60 text-center">
		<kbd class="kbd kbd-xs">Enter</kbd> {$uiText("ui.components.open" /* Open • */, "Open •")} <kbd class="kbd kbd-xs">Esc</kbd> {$uiText("ui.components.close" /* Close • */, "Close •")}
		<kbd class="kbd kbd-xs">Space</kbd> {$uiText("ui.components.quick_look" /* Quick Look */, "Quick Look")}
	</div>
</div>
