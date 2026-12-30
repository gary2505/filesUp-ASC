<svelte:options runes={false} />

<script lang="ts">
	import { tFallback as uiText } from '$lib/features/languages/i18n';
	import OfficePreview from '$lib/office-v1-2/office-preview.svelte';
	import Input from '$lib/ui/tpl/input.svelte';
	import Button from '$lib/ui/tpl/button.svelte';
	let path = '';
	let opened = '';
</script>

<main class="flex h-screen flex-col bg-base-100">
	<div class="flex gap-2 p-3">
		<Input
			id="office-poc-path"
			bind:value={path}
			ariaLabel={$uiText("ui.routes.document_path" /* Document path */, "Document path")}
			placeholder={$uiText("ui.routes.absolute_docx_odt_or_doc_path" /* Absolute DOCX, ODT or DOC path */, "Absolute DOCX, ODT or DOC path")}
		/>
		<Button id="office-poc-open" disabled={!path.trim()} onclick={() => (opened = path.trim())}
			>{$uiText("preview.toolbar.open", "Open")}</Button
		>
	</div>
	<div class="min-h-0 flex-1">
		{#if opened}<OfficePreview path={opened} />{/if}
	</div>
</main>
