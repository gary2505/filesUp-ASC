<script lang="ts">
	import { tFallback as uiText } from '$lib/features/languages/i18n';
	import Button from '$lib/ui/tpl/button.svelte';
	import type { OpenedDocument } from './office-types';

	let { readOnly, review }: {
		readOnly: NonNullable<OpenedDocument['readOnly']>;
		review?: () => void;
	} = $props();
</script>

<div role="status" class="flex items-center gap-1">
	{#if readOnly === 'libreOffice'}
		<!-- Search label: Open in LibreOffice — view only -->
		<Button id="office-lock-status" class="btn-xs btn-warning rounded-sm" aria-disabled="true">
			{$uiText('office.lock.libreOffice', 'Open in LibreOffice — view only')}
		</Button>
	{:else}
		<Button id="office-lock-status" class="btn-xs btn-warning rounded-sm" aria-disabled="true"
			title={$uiText('office.lock.unavailable', 'You can view it, but editing is unavailable because the file may be locked or inaccessible.')}>
			{$uiText('office.lock.possible', 'File may be in use')}
		</Button>
	{/if}
	{#if review}
		<Button id="office-review-lock" class="btn-xs" onclick={review}>{$uiText('office.lock.review', 'Review stale lock')}</Button>
	{/if}
</div>
