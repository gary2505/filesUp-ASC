<script lang="ts">
	let { redo = false, size = 16 }: { redo?: boolean; size?: number } = $props();
</script>

<svg width={size} height={size} viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2" aria-hidden="true">
	<path transform={redo ? 'translate(24 0) scale(-1 1)' : undefined} d="M9 14 5 10l4-4m-4 4h8a6 6 0 1 1 0 12h-1" />
</svg>
