<script lang="ts">
	import { tFallback as uiText } from '$lib/features/languages/i18n';
	import IconButton from '$lib/ui/tpl/icon-btn.svelte';
	import { imageTrashBusy, imageTrashHistory } from './image-trash';

	let { id, disabled = false, redoDisabled = false, onundo, onredo }: {
		id: string;
		disabled?: boolean;
		redoDisabled?: boolean;
		onundo: () => void;
		onredo: () => void;
	} = $props();
	const undoLabel = $derived($uiText('preview.toolbar.undoImageDelete', 'Undo image delete'));
	const redoLabel = $derived($uiText('preview.toolbar.redoImageDelete', 'Redo image delete'));
	const actions = $derived([
		{ key: 'undo', label: undoLabel, summary: $imageTrashHistory.nextUndoSummary, enabled: $imageTrashHistory.canUndo, onclick: onundo },
		{ key: 'redo', label: redoLabel, summary: $imageTrashHistory.nextRedoSummary, enabled: $imageTrashHistory.canRedo && !redoDisabled, onclick: onredo }
	]);
</script>

{#each actions as action (action.key)}
	<IconButton id={`${id}-${action.key}-image-delete`} label={action.label}
		title={action.summary ? `${action.label} (${action.summary})` : action.label}
		disabled={disabled || $imageTrashBusy || !action.enabled} onclick={action.onclick}>
		<svg class="w-4 h-4" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true">
			<path d="M9 14 4 9l5-5M4 9h10a5 5 0 0 1 0 10h-3" transform={action.key === 'redo' ? 'translate(24 0) scale(-1 1)' : undefined} />
		</svg>
	</IconButton>
{/each}
