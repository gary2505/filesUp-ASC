<svelte:options runes={false} />

<script lang="ts">
	import { tFallback as uiText } from '$lib/features/languages/i18n';
	import Button from '$lib/ui/tpl/button.svelte';
	export let id: string;
	export let status = 'Ready';
	export let error = '';
	export let busy = false;
	export let onDismiss: () => void = () => {};
</script>

<div class="flex min-w-0 shrink items-center gap-1 font-sans" role="status" aria-live="polite" aria-atomic="true">
	<span
		class="inline-block min-w-16 truncate"
		class:text-error={!!error}
		class:text-info={!error && busy}
		class:text-success={!error && !busy}
		style={`max-width:${error ? 'min(28rem,35vw)' : '8rem'};`}
		title={error || status}
	>{error || status}</span>
	{#if error}
		<Button id={`${id}-dismiss`} class="btn-ghost btn-xs h-4 min-h-0 shrink-0 px-1" aria-label={$uiText("ui.office_v1_2.dismiss_document_message" /* Dismiss document message */, "Dismiss document message")} title={$uiText("ui.office_v1_2.dismiss_document_message" /* Dismiss document message */, "Dismiss document message")} onclick={onDismiss}>×</Button>
	{/if}
</div>
