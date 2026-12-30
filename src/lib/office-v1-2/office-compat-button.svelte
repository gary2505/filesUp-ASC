<svelte:options runes={false} />

<script lang="ts">
	import { tFallback as uiText } from '$lib/features/languages/i18n';
	import Button from '$lib/ui/tpl/button.svelte';
	import Popup from '$lib/ui/tpl/popup.svelte';
	import type { Finding } from './office-types';

	/** Compatibility findings the office engine reported for the open document. */
	export let findings: Finding[] = [];
	export let originalFindingCount: number;
	// Search label: Document compatibility (original: {original} current: {current})
	$: title = $uiText('office.compatibilityCounts', 'Document compatibility (original: {original} current: {current})', {
		original: originalFindingCount,
		current: findings.length
	});
	/** Popup instance prefix; hosts with several bars pass their own to keep IDs unique. */
	export let id = 'office-compat';
	let open = false;
	let anchor: HTMLElement | null = null;
	// Risk findings (signed package, refused save) tint the icon so they stand out.
	$: hasRisk = findings.some((finding) => finding.kind === 'risk');
</script>

{#if originalFindingCount || findings.length}
	<span class="inline-flex" bind:this={anchor}>
		<Button
			id="{id}-button"
			class="btn-xs btn-ghost rounded-sm px-1.5 {hasRisk ? 'text-warning' : ''}"
			title={title}
			aria-label={title}
			aria-haspopup="dialog"
			onclick={() => (open = true)}
		>
			<svg
				class="w-3.5 h-3.5"
				viewBox="0 0 24 24"
				fill="none"
				stroke="currentColor"
				stroke-width="2"
			>
				<path d="M10.29 3.86 1.82 18a2 2 0 0 0 1.71 3h16.94a2 2 0 0 0 1.71-3L13.71 3.86a2 2 0 0 0-3.42 0z" />
				<line x1="12" y1="9" x2="12" y2="13" />
				<line x1="12" y1="17" x2="12.01" y2="17" />
			</svg>
		</Button>
	</span>

	<Popup
		id={id}
		bind:open
		title={title}
		description={$uiText("ui.office_v1_2.features_the_office_engine_could_not_fully_map_for_nat" /* Features the office engine could not fully map for native preview or editing. */, "Features the office engine could not fully map for native preview or editing.")}
		anchorEl={anchor}
		placement="above"
		width="540px"
		maxHeight={360}
		compact
	>
		<ul class="space-y-2">
			{#each findings as finding}
				<li>
					<div
						class="font-mono text-xs break-all"
						class:text-error={finding.kind === 'risk'}
						class:text-warning={finding.kind === 'known-loss'}
					>
						{finding.code}{finding.part ? ` — ${finding.part}` : ''}
					</div>
					<div class="text-xs text-base-content/70">{finding.message}</div>
				</li>
			{/each}
		</ul>
	</Popup>
{/if}
