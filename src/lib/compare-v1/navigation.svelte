<!-- src/lib/compare-v1/navigation.svelte
     Moving between the differences of the comparison and the position among them.
     SEARCH: "file compare navigation" -->
<script lang="ts">
	import { _ } from '$lib/features/languages/i18n';
	import ArrowDownIcon from '$lib/ui/icons/arrow-down.svelte';
	import ArrowUpIcon from '$lib/ui/icons/arrow-up.svelte';
	import IconButton from '$lib/ui/tpl/icon-btn.svelte';
	import { useComparison } from './store.svelte';

	const fileCompare = useComparison();

	let count = $derived(fileCompare.hunkCount);
	let current = $derived(fileCompare.current);
	let none = $derived(count === 0);
</script>

<div class="fc-nav" role="group" aria-label={$_('diff.nav.group')}>
	<!-- Search label: Previous diff -->
	<IconButton
		id="fc-nav-prev"
		label={$_('diff.nav.previous')}
		disabled={none}
		onclick={() => fileCompare.prev()}
	>
		<ArrowUpIcon title="" />
	</IconButton>
	<span class="fc-nav-position" aria-live="polite">
		<!-- Search label: Diff {current} of {total} -->
		{none
			? $_('diff.nav.none')
			: $_('diff.nav.position', { values: { current: current + 1, total: count } })}
	</span>
	<!-- Search label: Next diff -->
	<IconButton
		id="fc-nav-next"
		label={$_('diff.nav.next')}
		disabled={none}
		onclick={() => fileCompare.next()}
	>
		<ArrowDownIcon title="" />
	</IconButton>
</div>

<style>
	.fc-nav {
		display: flex;
		align-items: center;
		gap: 0.25rem;
	}
	.fc-nav-position {
		min-width: 6ch;
		text-align: center;
		white-space: nowrap;
	}
</style>
