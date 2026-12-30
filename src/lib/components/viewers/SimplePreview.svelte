<!-- src/lib/components/viewers/SimplePreview.svelte -->
<script lang="ts">
	import { uiMessage } from '$lib/features/languages/i18n';
	import { tFallback as uiText } from '$lib/features/languages/i18n';
	import { onMount } from 'svelte';
	import { invoke } from '@tauri-apps/api/core';
	import { createDebugLogger } from '$lib/system/logging/unified-logger';

	const log = createDebugLogger('SimplePreview');
	const SCOPE = 'ui' as const;

	let { path }: { path: string } = $props();

	let text: string | null = $state(null);
	let isImage = $state(false);
	let loading = $state(true);
	let error: string | null = $state(null);

	function isLikelyImage(p: string) {
		return /(\.png|\.jpe?g|\.gif|\.webp|\.bmp|\.ico|\.svg)$/i.test(p);
	}

	function isLikelyText(p: string) {
		return /(\.txt|\.md|\.json|\.js|\.ts|\.html|\.css|\.xml|\.yaml|\.yml|\.log|\.csv|\.ini|\.cfg)$/i.test(
			p
		);
	}

	onMount(async () => {
		try {
			loading = true;
			error = null;

			if (isLikelyImage(path)) {
				isImage = true;
				loading = false;
				return;
			}

			if (isLikelyText(path)) {
				// Try to read file content using Tauri
				try {
					const bytes: number[] = await invoke('read_file_head', {
						path,
						maxBytes: 256 * 1024 // 256KB limit
					});

					const bin = new Uint8Array(bytes);
					text = new TextDecoder('utf-8', { fatal: false }).decode(bin);
				} catch (e) {
					log.error(SCOPE, 'file.read', 'Failed to read file', { error: String(e) });
					error = uiMessage("ui.copy.failed_to_read_file_content" /* Failed to read file content */, "Failed to read file content");
				}
			} else {
				text = `File: ${path}\n\nThis file type is not supported for preview.\nSupported types:\n- Images: .png, .jpg, .gif, .webp, .bmp, .ico, .svg\n- Text files: .txt, .md, .json, .js, .ts, .html, .css, .xml, .yaml, .yml, .log`;
			}
		} catch (e) {
			log.error(SCOPE, 'preview.error', 'Preview error', { error: String(e) });
			error = e instanceof Error ? e.message : uiMessage("ui.copy.unknown_error" /* Unknown error */, "Unknown error");
		} finally {
			loading = false;
		}
	});

	$effect(() => {
		if (path) {
			// Reset state when path changes
			text = null;
			isImage = false;
			loading = true;
			error = null;

			// Re-run the mount logic
			if (isLikelyImage(path)) {
				isImage = true;
				loading = false;
			} else {
				// Will be handled by reactive statement or re-mount
			}
		}
	});
</script>

<div class="simple-preview w-full h-full flex flex-col">
	{#if loading}
		<div class="flex items-center justify-center h-32">
			<span class="loading loading-spinner loading-md"></span>
			<span class="ml-2">{$uiText("ui.components.loading_preview" /* Loading preview... */, "Loading preview...")}</span>
		</div>
	{:else if error}
		<div class="alert alert-warning">
			<span class="text-sm">{$uiText("ui.copy.preview_error" /* Preview error: {value1} */, "Preview error: {value1}", { value1: (error) })}</span>
		</div>
	{:else if isImage}
		<div class="flex items-center justify-center h-full p-4">
			<img
				src={`file://${path}`}
				alt={path}
				class="max-w-full max-h-[70vh] object-contain rounded shadow"
				onerror={() => (error = 'Failed to load image')}
			/>
		</div>
	{:else if text}
		<div class="flex-1 overflow-auto p-4">
			<pre class="text-xs whitespace-pre-wrap font-mono bg-base-200 p-3 rounded border">{text}</pre>
		</div>
	{:else}
		<div class="flex items-center justify-center h-32 text-base-content/60">
			<div class="text-center">
				<div class="text-4xl mb-2">📄</div>
				<div class="text-sm opacity-60">{$uiText("ui.components.no_preview_available" /* No preview available */, "No preview available")}</div>
				<div class="text-xs mt-1 opacity-40">{path}</div>
			</div>
		</div>
	{/if}
</div>

<style>
	.simple-preview {
		min-height: 200px;
	}

	/* Ensure images scale properly */
	.simple-preview img {
		max-width: 100%;
		height: auto;
	}
</style>
