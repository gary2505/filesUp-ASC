<svelte:options runes={false} />

<script lang="ts">
	import { uiMessage } from '$lib/features/languages/i18n';
	import { tFallback as uiText } from '$lib/features/languages/i18n';
	import Popup from '$lib/ui/tpl/popup.svelte';
	import Button from '$lib/ui/tpl/button.svelte';
	import CheckboxGroup from '$lib/ui/tpl/checkbox-group.svelte';
	import type { SaveAssessment } from './office-types';
	export let open = false;
	export let assessment: SaveAssessment | null = null;
	export let saving = false;
	export let previewReady = true;
	export let replacing = false;
	export let onconfirm: (acceptKnownLosses: boolean) => void;
	let acceptance: Partial<Record<'losses', boolean>> = {};
	const acceptanceItems = [
		{ id: 'losses' as const, label: uiMessage("ui.copy.i_accept_the_compatibility_changes_in_this_copy" /* I accept the compatibility changes in this copy. */, "I accept the compatibility changes in this copy.") }
	];
	let showDetails = false;
	$: if (!open || assessment?.assessmentId) {
		acceptance = {};
		showDetails = false;
	}
	$: hasLosses = assessment?.findings.some((finding) => finding.kind === 'known-loss') ?? false;
	$: summaryFindings =
		assessment?.findings.filter(
			(finding) => finding.kind !== 'known-loss' || finding.code === 'semantic-regeneration' || finding.code === 'document-conversion'
		) ?? [];
	$: lossDetails =
		assessment?.findings.filter(
			(finding) => finding.kind === 'known-loss' && finding.code !== 'semantic-regeneration' && finding.code !== 'document-conversion'
		) ?? [];
</script>

<Popup
	id="office-save-review"
	bind:open
	title={$uiText("ui.office_v1_2.review_document_export" /* Review document export */, "Review document export")}
	width={$$slots.default ? "min(1360px, 96vw)" : "560px"}
	description={replacing ? $uiText("diff.review.overwrite", "Review the changes before replacing the original document.") : $uiText("ui.office_v1_2.review_preservation_and_compatibility_before_saving_a", "Review preservation and compatibility before saving a copy.")}
>
	{#if assessment}
		<p class="mb-3 break-all text-sm">{assessment.destination}</p>
		{#if $$slots.default}
			<div class="mb-3 flex h-[55vh] min-h-0">
				<slot />
			</div>
		{/if}
		{#if summaryFindings.length}
			<ul class="space-y-2 text-sm">
				{#each summaryFindings as finding}
					<li
						class:text-error={finding.kind === 'risk'}
						class:text-warning={finding.kind === 'known-loss'}
					>
						{finding.message}
					</li>
				{/each}
			</ul>
		{/if}
		{#if hasLosses}
			<Button
				id="office-export-details"
				class="btn-link btn-sm px-0"
				aria-expanded={showDetails}
				aria-controls="office-export-loss-details"
				onclick={() => (showDetails = !showDetails)}
				>{showDetails ? $uiText("ui.copy.hide_details" /* Hide details */, "Hide details") : $uiText("ui.copy.details" /* Details */, "Details")}</Button
			>
			<div id="office-export-loss-details" hidden={!showDetails}>
				{#if lossDetails.length}
					<ul class="max-h-48 list-disc space-y-2 overflow-y-auto break-words pl-5 text-sm">
						{#each lossDetails as finding}
							<li>
								{finding.message}
								{#if finding.part}
									<span class="block text-xs opacity-70">
										{finding.part === 'word/document.xml' || finding.part === 'content.xml'
											? $uiText("ui.copy.main_document" /* Main document */, "Main document")
											: finding.part}
									</span>
								{/if}
							</li>
						{/each}
					</ul>
				{:else}
					<p class="text-sm">{$uiText("ui.office_v1_2.the_compatibility_check_found_no_specific_items_to_lis" /* The compatibility check found no specific items to list. */, "The compatibility check found no specific items to list.")}</p>
				{/if}
				<p class="mt-2 text-sm">{$uiText("ui.office_v1_2.other_differences_in_appearance_or_formatting_may_stil" /* Other differences in appearance or formatting may still occur. */, "Other differences in appearance or formatting may still occur.")}</p>
			</div>
			<div class="mt-4">
				<CheckboxGroup
					id="office-copy-acceptance"
					legend="Confirm compatibility losses"
					items={acceptanceItems}
					bind:value={acceptance}
				/>
			</div>
		{/if}
		<div class="mt-5 flex justify-end gap-2">
			<Button id="office-export-cancel" disabled={saving} onclick={() => (open = false)}
				>{$uiText("recent.cancel", "Cancel")}</Button
			>
			<Button
				id="office-export-confirm"
				class="btn-primary"
				loading={saving}
				disabled={!previewReady || !assessment.canSave || (hasLosses && !acceptance.losses)}
				onclick={() => onconfirm(!!acceptance.losses)}>{replacing ? $uiText("diff.review.replace", "Replace original") : $uiText("ui.office_v1_2.save_copy" /* Save copy */, "Save copy")}</Button
			>
		</div>
	{/if}
</Popup>
