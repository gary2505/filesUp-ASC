<script lang="ts">
	import { _ } from 'svelte-i18n';
	import IconButton from '$lib/ui/tpl/icon-btn.svelte';
	import CloseIcon from '$lib/ui/icons/x.svelte';

	let { id, label, class: className = '', onclick }: {
		id?: string;
		label?: string;
		class?: string;
		onclick: () => void;
	} = $props();
	const instanceId = $props.id();
	const closeLabel = $derived($_('common.close'));
</script>

<IconButton
	id={id ?? `${instanceId}-close`}
	class={`shrink-0 !h-6 !min-h-6 !w-6 ${className}`}
	label={label ?? closeLabel}
	title={closeLabel}
	onclick={(event) => {
		event.stopPropagation();
		onclick();
	}}
	onkeydown={(event) => {
		if (event.key === 'Enter' || event.key === ' ') event.stopPropagation();
	}}
>
	<CloseIcon title="" />
</IconButton>
