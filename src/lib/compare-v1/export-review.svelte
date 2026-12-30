<script lang="ts">
	import SaveRiskDialog from '$lib/office-v1-2/save-risk-dialog.svelte';
	import type { FileCompareStore } from './store.svelte';
	import { samePath } from './utils';
	import VisualCompare from './visual-compare.svelte';

	let { review }: { review: NonNullable<FileCompareStore['copyReview']> } = $props();
	let ready = $state(false);
	let open = $state(true);
	const destination = $derived(review.assessment.destination ?? '');
</script>

<SaveRiskDialog
	bind:open={() => open, (value) => { open = value; if (!value) review.respond(false); }}
	assessment={review.assessment}
	previewReady={ready}
	replacing={samePath(review.original, destination)}
	onconfirm={(accept) => review.respond(accept)}
>
	<VisualCompare
		left={review.original}
		right={review.preview}
		{destination}
		onready={(rendered) => ready = rendered}
	/>
</SaveRiskDialog>
