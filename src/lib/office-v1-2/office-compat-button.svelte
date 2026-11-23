<svelte:options runes={false} />

<script lang="ts">
	import Button from '$lib/ui/tpl/button.svelte';
	import Popup from '$lib/ui/tpl/popup.svelte';
	import type { Finding } from './office-types';

	/** Compatibility findings the office engine reported for the open document. */
	export let findings: Finding[] = [];
	/** Popup instance prefix; hosts with several bars pass their own to keep IDs unique. */
	export let id = 'office-compat';
	let open = false;
	let anchor: HTMLElement | null = null;
	// Risk findings (signed package, refused save) tint the icon so they stand out.
	$: hasRisk = findings.some((finding) => finding.kind === 'risk');
</script>

{#if findings.length}
	<span class="inline-flex" bind:this={anchor}>
		<Button
			id="{id}-button"
			class="btn-xs btn-ghost rounded-sm px-1.5 {hasRisk ? 'text-warning' : ''}"
			title="Document compatibility ({findings.length})"
			aria-label="Document compatibility ({findings.length})"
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
		title="Document compatibility ({findings.length})"
		description="Features the office engine could not fully map for native preview or editing."
		anchorEl={anchor}
		placement="above"
		width="440px"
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
