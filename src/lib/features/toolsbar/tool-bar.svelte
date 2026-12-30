<script lang="ts">
	import { tFallback as uiText } from '$lib/features/languages/i18n';
	// Kept for API compatibility — Tab1Layout passes tabType="explorer"
	let { tabType = 'explorer' }: { tabType?: string } = $props();
	// tabType accepted for API compatibility but not otherwise used
</script>

<div class="toolbar-panel h-full bg-base-200 border-l border-base-content/10 flex flex-col items-center justify-start pt-4">
	<span class="text-xs font-semibold text-base-content/50 [writing-mode:vertical-lr] tracking-widest select-none">{$uiText("preview.toolbar.tools", "Tools")}</span>
</div>
