<script lang="ts">
	import { tFallback as uiText } from '$lib/features/languages/i18n';
	import { quickLookPath, hideQuickLook, showQuickLook } from '$lib/stores/openDocs';
	import { kindOf } from '$lib/P3/Preview/filetypes';
	import { basename } from '$lib/shared/paths';
	import { onMount } from 'svelte';
	import SimplePreview from './SimplePreview.svelte';

	// Use SimplePreview for Quick Look
	const QuickPreview = SimplePreview;

	function onKey(e: KeyboardEvent) {
		if (e.key === 'Escape') hideQuickLook();
	}

	onMount(() => {
		let bin: any = null;
		const off = (e: Event) => onKey(e as KeyboardEvent);

		import('$lib/shared/eventRegistry').then(({ on, DisposableBin }) => {
			bin = new DisposableBin();
			bin.add(on(window, 'keydown', 'quickLook:keydown', off));
		});

		return () => {
			if (bin) bin.dispose();
		};
	});
</script>

{#if $quickLookPath}
	<div
		class="fixed inset-0 z-50 bg-base-300/50 backdrop-blur-sm flex items-center justify-center"
		onclick={() => hideQuickLook()}
		onkeydown={(e) => {
			if (e.key === 'Escape') {
				e.stopPropagation();
				hideQuickLook();
			}
		}}
		role="dialog"
		data-quick-view
		aria-modal="true"
		aria-label={$uiText("ui.components.quick_look_preview" /* Quick Look Preview */, "Quick Look Preview")}
		tabindex="-1"
	>
		<div
			class="max-w-[90vw] max-h-[85vh] bg-base-100 border border-base-300 shadow-xl rounded-lg overflow-hidden"
			onclick={(e) => e.stopPropagation()}
			onkeydown={(e) => { if (e.key !== 'Escape') e.stopPropagation(); }}
			role="button"
			tabindex="0"
		>
			<div
				class="flex items-center justify-between px-3 py-1.5 border-b border-base-300 bg-base-200"
			>
				<div class="text-sm truncate font-medium" title={$quickLookPath}>
					{$quickLookPath.split(/[/\\]/).pop()}
				</div>
				<button
					class="btn btn-xs btn-ghost"
					onclick={() => hideQuickLook()}
					aria-label={$uiText("ui.components.close_quick_look" /* Close Quick Look */, "Close Quick Look")}
				>
					✕
				</button>
			</div>
			<div class="p-3 overflow-auto max-h-[75vh]">
				{#if kindOf($quickLookPath) === 'image'}
					{#await import('$lib/P3/Preview/quickview/previewers/QuickImage.svelte') then { default: QuickImage }}
						<QuickImage file={{ path: $quickLookPath, name: basename($quickLookPath) }}
							onclose={hideQuickLook} onchange={(next) => showQuickLook(next.path)} />
					{/await}
				{:else}
					<QuickPreview path={$quickLookPath} />
				{/if}
			</div>
		</div>
	</div>
{/if}
