<script lang="ts">
	import { tFallback as uiText } from '$lib/features/languages/i18n';
	import IconButton from '$lib/ui/tpl/icon-btn.svelte';

	let { id, disabled = false, onclick }: {
		id: string;
		disabled?: boolean;
		onclick: () => void;
	} = $props();
</script>

<IconButton {id} label={$uiText('preview.toolbar.trashImage', 'Move image to Recycle Bin (Del)')} danger {disabled} {onclick}>
	<svg class="w-4 h-4" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true">
		<path d="M3 6h18M19 6l-1 14a2 2 0 0 1-2 2H8a2 2 0 0 1-2-2L5 6m4 0V4h6v2m-5 5v6m4-6v6" />
	</svg>
</IconButton>
