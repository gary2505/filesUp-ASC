<script lang="ts">
	import { nativeSystemMessage } from '../system-v1-0/native-messages';
	import { _ } from 'svelte-i18n';
	import Button from '$lib/ui/tpl/button.svelte';
	import Input from '$lib/ui/tpl/input.svelte';
	import Popup from '$lib/ui/tpl/popup.svelte';
	import { pickFileByExtension } from '$lib/tauri/file-picker';
	import { fileName } from './model';

	let {
		open = $bindable(false),
		onadd
	}: {
		open: boolean;
		onadd: (path: string, name: string) => Promise<void>;
	} = $props();
	const id = $props.id();
	let name = $state('');
	let path = $state('');
	let error = $state('');
	let picking = $state(false);
	let saving = $state(false);
	let generation = 0;

	async function browse(): Promise<void> {
		const current = generation;
		picking = true;
		error = '';
		try {
			const picked = await pickFileByExtension('exe', path || null);
			if (!open || generation !== current || !picked) return;
			if (!name.trim() || name === fileName(path).replace(/\.exe$/i, '')) {
				name = fileName(picked)
					.replace(/\.exe$/i, '')
					.slice(0, 120);
			}
			path = picked;
		} catch (cause) {
			if (open && generation === current)
				error = nativeSystemMessage($_, cause, $_('system.could_not_choose_an_executable' /* Could not choose an executable. */));
		} finally {
			picking = false;
		}
	}

	async function add(event: SubmitEvent): Promise<void> {
		event.preventDefault();
		if (!path || !name.trim() || saving || picking) return;
		const current = generation;
		saving = true;
		error = '';
		try {
			await onadd(path, name.trim());
			if (generation === current) open = false;
		} catch (cause) {
			if (open && generation === current)
				error = nativeSystemMessage($_, cause, $_('system.could_not_add_the_startup_app' /* Could not add the startup app. */));
		} finally {
			saving = false;
		}
	}

	function clear(): void {
		generation += 1;
		name = '';
		path = '';
		error = '';
	}
</script>

<Popup closeLabel={$_('system.close' /* Close */)} titleClass="font-semibold system-dialog-title" bodyClass="system-ui"
	{id}
	bind:open
	title={$_('system.add_startup_app' /* Add startup app */)}
	description={$_('system.choose_an_app_to_start_when_you_sign_in' /* Choose an app to start when you sign in. */)}
	width="440px"
	closeOnOutside={!saving}
	onClose={clear}
>
	<form class="space-y-4" onsubmit={add}>
		<p class="system-text-sm text-base-content/75">
			{$_('system.choose_an_executable_to_start_automatically_for_your_windows_accou' /* Choose an executable to start automatically for your Windows account. */)}
		</p>
		<div class="space-y-1.5">
			<p class="system-text-sm font-semibold" id={id + '-file-label'}>{$_('system.app_file' /* App file */)}</p>
			<div
				class="flex min-w-0 items-center gap-2"
				role="group"
				aria-labelledby={id + '-file-label'}
			>
				<p class="min-w-0 flex-1 truncate system-text-sm" title={path}>
					{path || $_('system.no_executable_selected' /* No executable selected */)}
				</p>
				<Button
					id={id + '-browse'}
					class="btn-outline btn-sm"
					loading={picking}
					disabled={saving}
					data-popup-initial-focus="true"
					onclick={() => void browse()}>{$_('system.browse' /* Browse… */)}</Button
				>
			</div>
		</div>
		<div class="space-y-1.5">
			<label class="block system-text-sm font-semibold" for={id + '-name'}>{$_('system.app_name' /* App name */)}</label>
			<Input id={id + '-name'} bind:value={name} maxlength={120} disabled={saving} />
		</div>
		{#if error}<p class="system-text-sm text-error" role="alert">{error}</p>{/if}
		<div class="flex justify-end gap-2">
			<Button id={id + '-cancel'} class="btn-ghost" disabled={saving} onclick={() => (open = false)}
				>{$_('system.cancel' /* Cancel */)}</Button
			>
			<Button
				id={id + '-submit'}
				class="btn-primary"
				type="submit"
				loading={saving}
				disabled={!path || !name.trim() || picking}>{$_('system.add_app' /* Add app */)}</Button
			>
		</div>
	</form>
</Popup>
