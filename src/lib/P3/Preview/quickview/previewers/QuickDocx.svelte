<!--
════════════════════════════════════════════════════════════════════════════════
FILE: src/lib/P3/Preview/quickview/previewers/QuickDocx.svelte
USED BY: P3Preview.svelte
PURPOSE: Renders .docx/.docm files inline using docx-preview library.
TRIGGER: Mounted when kind === 'docx'; re-runs on path change.
FUNCTIONS: renderDoc (reads base64 bytes via Tauri, renders into container div)
CRITICAL:
  - docx-preview renders into a DOM node directly (not HTML string)
  - Must revoke no URLs; uses ArrayBuffer not object URLs
  - Large .docx files may be slow; no size guard here (parent already checked)
════════════════════════════════════════════════════════════════════════════════
-->
<script lang="ts">
	import { appNativeMessage } from "../../../../../system-v1-0/native-messages";
	import { invokeOp } from '$lib/tauri/invoke-op';

	let { path, fitWidth = false }: { path: string; fitWidth?: boolean } = $props();

	let container: HTMLDivElement | null = $state(null);
	let loading = $state(true);
	let error: string | null = $state(null);
	let viewportWidth = $state(0);
	let pageWidth = $state(0);

	/** Decode base64 string → ArrayBuffer */
	function base64ToArrayBuffer(b64: string): ArrayBuffer {
		const binary = atob(b64);
		const bytes = new Uint8Array(binary.length);
		for (let i = 0; i < binary.length; i++) bytes[i] = binary.charCodeAt(i);
		return bytes.buffer;
	}

	// 🔍 SEARCH: "docx render" - reads bytes from Tauri, passes ArrayBuffer to docx-preview
	async function renderDoc(path: string, target: HTMLDivElement, fit: boolean, signal: AbortSignal) {
		loading = true;
		error = null;
		target.replaceChildren();
		try {
			const b64 = await invokeOp<string>('read_file_bytes_base64', { path }, {
				opName: 'documents.readBytes', panel: 'P3', signal
			}).promise;
			const { renderAsync } = await import('docx-preview');
			signal.throwIfAborted();
			const staging = document.createElement('div');
			await renderAsync(base64ToArrayBuffer(b64), staging, undefined, {
				className: fit ? 'docx-preview-fit' : 'docx-preview',
				inWrapper: true,
				ignoreWidth: false,
				ignoreHeight: false,
				ignoreFonts: false,
				breakPages: true,
				renderHeaders: true,
				renderFooters: true,
				renderFootnotes: true,
				renderEndnotes: true,
				useBase64URL: true,
				renderAltChunks: !fit
			});
			if (!signal.aborted) target.replaceChildren(...staging.childNodes);
		} catch (e) {
			if (!signal.aborted) error = appNativeMessage(e, String(e));
		} finally {
			if (!signal.aborted) loading = false;
		}
	}

	$effect(() => {
		if (!path || !container) return;
		const controller = new AbortController();
		void renderDoc(path, container, fitWidth, controller.signal);
		return () => controller.abort();
	});
</script>

<div class="relative h-full min-h-0 w-full min-w-0 bg-white {fitWidth ? 'overflow-hidden' : 'overflow-auto'}"
	bind:clientWidth={viewportWidth}>
	{#if loading}
		<div class="absolute inset-0 flex items-center justify-center bg-base-100/80 z-10">
			<span class="loading loading-spinner loading-md"></span>
		</div>
	{/if}
	{#if error}
		<div class="p-4 text-error text-sm">{error}</div>
	{/if}
	<div bind:this={container} bind:clientWidth={pageWidth} inert={fitWidth}
		class={fitWidth ? 'docx-fit w-max origin-top-left' : 'docx-container p-2'}
		style:transform={fitWidth && pageWidth ? `scale(${viewportWidth / pageWidth})` : undefined}></div>
</div>

<style>
	.docx-container :global(.docx-preview) {
		font-family: inherit;
	}
	.docx-container :global(section.docx) {
		box-shadow: 0 0 8px rgba(0, 0, 0, 0.15);
		margin: 8px auto;
	}
	.docx-fit :global(.docx-preview-fit-wrapper) {
		display: block;
		padding: 0;
	}
	.docx-fit :global(.docx-preview-fit-wrapper > section) {
		margin: 0;
		box-shadow: none;
	}
	.docx-fit :global(.docx-preview-fit-wrapper > section ~ section) {
		display: none;
	}
</style>
