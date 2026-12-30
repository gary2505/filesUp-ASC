<script lang="ts">
	import ArrowBtn from '$lib/ui/tpl/arrow-btn.svelte';

	let copied = $state(0);
	let percent = $state<number | null>(null);
	let timer: ReturnType<typeof setInterval> | null = null;

	function copyRight(): void {
		if (percent !== null) return;
		percent = 0;
		timer = setInterval(() => {
			percent = (percent ?? 0) + 25;
			if (percent < 100) return;
			if (timer !== null) clearInterval(timer);
			timer = null;
			setTimeout(() => {
				percent = null;
				copied += 1;
			}, 400);
		}, 200);
	}
</script>

<div id="ex-arrow-btn-controls" class="flex flex-col items-center gap-1">
	<ArrowBtn
		id="ex-arrow-btn-right"
		label="Copy to right"
		direction="right"
		{percent}
		disabled={percent !== null}
		onclick={copyRight}
	/>
	<ArrowBtn
		id="ex-arrow-btn-left"
		label="Copy to left"
		direction="left"
		disabled
		onclick={() => {}}
	/>
</div>
<p id="ex-arrow-btn-status" class="mt-2" aria-live="polite">Copied to the right: {copied}</p>
