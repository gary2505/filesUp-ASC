<!-- ExampleZipDialog.svelte -->
<script lang="ts">
	import { uiMessage } from '$lib/features/languages/i18n';
	import { tFallback as uiText } from '$lib/features/languages/i18n';
	import ZipProgressPanel from './ZipProgressPanel.svelte';
	import { onMount } from 'svelte';

	let { open = $bindable(false), jobId = crypto.randomUUID(), sources = [] as string[], destZip = '', includeParent = true, ondone, oncanceled, onerror, onclose }: {
		open?: boolean;
		jobId?: string;
		sources?: string[];
		destZip?: string;
		includeParent?: boolean;
		ondone?: (detail: { destZip: string }) => void;
		oncanceled?: (detail: Record<string, never>) => void;
		onerror?: (detail: { message?: string | null }) => void;
		onclose?: (detail: Record<string, never>) => void;
	} = $props();

	let panelRef: any = $state(null);

	function handleDone(detail: { destZip: string }) {
		console.log('[ZIP Dialog] Done, closing');
		open = false;
		ondone?.(detail);
	}

	function handleCanceled() {
		console.log('[ZIP Dialog] Canceled, closing');
		open = false;
		oncanceled?.({});
	}

	function handleError(detail: { message?: string | null }) {
		console.error('[ZIP Dialog] Error:', detail?.message);
		alert(uiMessage("ui.copy.zip_error" /* ZIP Error: {value1} */, "ZIP Error: {value1}", { value1: (detail?.message || 'Unknown error') }));
		open = false;
		onerror?.(detail);
	}
</script>

{#if open}
	<dialog open class="modal">
		<div class="modal-box">
			<ZipProgressPanel
				bind:this={panelRef}
				{jobId}
				{sources}
				{destZip}
				{includeParent}
				autoStart={true}
				ondone={handleDone}
				oncanceled={handleCanceled}
				onerror={handleError}
			/>
			<div class="modal-action">
				<form method="dialog">
					<button class="btn">{$uiText("gs.close" /* Close */, "Close")}</button>
				</form>
			</div>
		</div>
		<form method="dialog" class="modal-backdrop">
			<button>{$uiText("ui.p2.close" /* close */, "close")}</button>
		</form>
	</dialog>
{/if}
