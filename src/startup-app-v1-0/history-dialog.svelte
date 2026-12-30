<script lang="ts">
	import { nativeSystemMessage } from '../system-v1-0/native-messages';
	import { _, locale } from 'svelte-i18n';
	import Button from '$lib/ui/tpl/button.svelte';
	import Popup from '$lib/ui/tpl/popup.svelte';

	import { startup } from './service';

	let { open = $bindable(false) }: { open: boolean } = $props();
	const id = $props.id();
	const labels = $derived({ added: $_('system.added' /* Added */), enabled: $_('system.enabled_at_sign_in' /* Enabled at sign-in */), disabled: $_('system.disabled_at_sign_in' /* Disabled at sign-in */) });
	const dateTime = $derived(new Intl.DateTimeFormat($locale ?? undefined, { dateStyle: 'medium', timeStyle: 'short' }));
	let request = $state<ReturnType<typeof startup.history>>();

	function load(): void {
		request = startup.history();
	}

	$effect(() => {
		if (open) load();
	});
</script>

<Popup closeLabel={$_('system.close' /* Close */)} titleClass="font-semibold system-dialog-title" bodyClass="system-ui" {id} bind:open title={$_('system.startup_history' /* Startup history */)} width="480px">
	{#if request}
		{#await request}
			<p role="status">{$_('system.loading_history' /* Loading history… */)}</p>
		{:then items}
			<ul class="divide-y divide-base-300">
				{#each items as item}
					<li class="grid gap-1 py-2">
						<strong class="break-words">{item.label}</strong>
						<div class="flex flex-wrap justify-between gap-x-3 system-text-sm text-base-content/75">
							<span>{labels[item.change]}</span>
							<time datetime={item.timestamp}>{dateTime.format(new Date(item.timestamp))}</time>
						</div>
					</li>
				{:else}
					<li class="text-base-content/75">{$_('system.changes_made_in_filesup_will_appear_here' /* Changes made in FilesUp will appear here. */)}</li>
				{/each}
			</ul>
		{:catch error}
			<p role="alert" class="mb-2 text-error">
				{nativeSystemMessage($_, error, $_('system.could_not_load_startup_history' /* Could not load startup history. */))}
			</p>
			<Button id={id + '-retry'} class="btn-outline btn-sm" onclick={load}>{$_('system.retry' /* Retry */)}</Button>
		{/await}
	{/if}
</Popup>
