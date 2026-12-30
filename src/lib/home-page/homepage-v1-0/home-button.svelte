<script lang="ts">
	import { tFallback as uiText } from '$lib/features/languages/i18n';
	import IconButton from '$lib/ui/tpl/icon-btn.svelte';
	import { p0Panels } from '$lib/features/sidepanel/p0-panels.svelte';

	const id = $props.id();
</script>

<IconButton {id} label={$uiText("system.home", "Home")}
	class="self-center aria-pressed:bg-primary/20 aria-pressed:text-primary"
	aria-pressed={p0Panels.home === 'home'}
	onclick={() => (p0Panels.home = p0Panels.home === 'home' ? null : 'home')}
>
	<svg viewBox="0 0 24 24" fill="none" stroke="currentColor"
		stroke-width="1.8" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true">
		<path d="m3 10 9-7 9 7M5 9v11h5v-6h4v6h5V9" />
	</svg>
</IconButton>
