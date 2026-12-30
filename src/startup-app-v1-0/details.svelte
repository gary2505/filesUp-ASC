<script lang="ts">
	import { _, locale } from 'svelte-i18n';
	import Button from '$lib/ui/tpl/button.svelte';
	import IconButton from '$lib/ui/tpl/icon-btn.svelte';
	import Scrollbar from '$lib/ui/tpl/scrollbar.svelte';
	import Select from '$lib/ui/tpl/select.svelte';
	import ClockIcon from '$lib/ui/icons/clock.svelte';
	import FolderIcon from '$lib/ui/icons/folder.svelte';
	import CloseIcon from '$lib/ui/icons/x.svelte';
	import ChevronDown from '$lib/ui/icons/chevron-down.svelte';
	import AppIcon from './app-icon.svelte';
	import { fileName, readOnlyReason, sources, type Entry } from './model';

	let {
		entry,
		busy,
		onclose,
		ontoggle,
		onreveal,
		onopensettings
	}: {
		entry: Entry;
		busy: boolean;
		onclose: () => void;
		ontoggle: (entry: Entry, enabled: boolean) => Promise<boolean>;
		onreveal: (path: string) => void;
		onopensettings: () => void;
	} = $props();
	const id = $props.id();
	const options = $derived([
		{ value: 'on', label: $_('system.at_sign_in' /* At sign-in */) },
		{ value: 'off', label: $_('system.disabled' /* Disabled */) }
	]);
	const startValue = $derived(entry.enabled === null ? '' : entry.enabled ? 'on' : 'off');
	const displayFile = $derived(entry.path ? fileName(entry.path) : $_('system.unknown' /* Unknown */));
</script>

<Scrollbar {id} as="aside" ariaLabel={$_('system.startup_app_details' /* Startup app details */)} class="startup-card details">
	<div class="content">
		<div class="identity">
			<AppIcon {entry} large />
			<div class="min-w-0 flex-1">
				<h2>{entry.label}</h2>
				<p>{entry.publisher ?? $_('system.unknown_publisher' /* Unknown publisher */)}</p>
			</div>
			<IconButton id={id + '-close'} label={$_('system.close_app_details' /* Close app details */)} class="self-start" onclick={onclose}>
				<CloseIcon title="" size={20} />
			</IconButton>
		</div>

		{#if entry.description && entry.description !== entry.label}
			<p class="description">{entry.description}</p>
		{/if}

		<div class="notice" class:warning={entry.fileStatus === 'missing'}>
			<svg
				viewBox="0 0 24 24"
				fill="none"
				stroke="currentColor"
				stroke-width="1.8"
				aria-hidden="true"
			>
				<circle cx="12" cy="12" r="9" /><path d="M12 11v6m0-10v1" />
			</svg>
			<div>
				{#if entry.fileStatus === 'missing'}
					<strong>{$_('system.missing_file' /* Missing file */)}</strong>
					<p>{$_('system.the_operating_system_can_no_longer_find_the_file_at_its_startup_lo' /* The operating system can no longer find the file at its startup location. */)}</p>
				{:else if entry.fileStatus === 'unresolved'}
					<strong>{$_('system.check_the_startup_file' /* Check the startup file */)}</strong>
					<p>{$_('system.the_file_could_not_be_verified_see_technical_details_for_the_start' /* The file could not be verified. See technical details for the startup location. */)}</p>
				{:else if entry.enabled === null || !entry.canChange}
					<strong>{entry.enabled === null ? $_('system.sign_in_setting_unavailable' /* Sign-in setting unavailable */) : $_('system.read_only_setting' /* Read-only setting */)}</strong>
					<p>{$_(readOnlyReason(entry))}</p>
				{:else}
					<strong>{entry.enabled ? $_('system.if_you_turn_this_off' /* If you turn this off */) : $_('system.if_you_turn_this_on' /* If you turn this on */)}</strong>
					<p>
						{entry.enabled
							? $_('system.this_app_will_stop_starting_automatically_when_you_sign_in' /* This app will stop starting automatically when you sign in. */)
							: $_('system.this_app_will_start_automatically_when_you_sign_in' /* This app will start automatically when you sign in. */)}
					</p>
				{/if}
			</div>
		</div>

		<div class="sign-in">
			<div class="flex items-center gap-2 font-semibold">
				<ClockIcon title="" size={20} /> {$_('system.start_at_sign_in' /* Start at sign-in */)}
			</div>
			<Select
				id={id + '-sign-in'}
				items={options}
				value={startValue}
				ariaLabel={$_('system.start_at_sign_in' /* Start at sign-in */)}
				placeholder={$_('system.unavailable' /* Unavailable */)}
				disabled={busy || entry.enabled === null || !entry.canChange}
				onchange={(value) => ontoggle(entry, value === 'on')}
			/>
			{#if entry.requiresAdministrator}
				<p class="col-span-full system-text-sm text-base-content/70">{$_('system.this_setting_applies_to_all_users_and_requires_windows_administrat' /* This setting applies to all users and requires Windows administrator approval. */)}</p>
			{/if}
		</div>
		{#if entry.key.source !== 'user-package' && (entry.enabled === null || !entry.canChange)}
			<Button id={id + '-windows-settings'} class="btn-ghost btn-sm reveal mt-2 px-0" onclick={onopensettings}>
				{$_('system.open_windows_startup_apps' /* Open Windows Startup Apps */)}
			</Button>
		{/if}

		<dl class="facts">
			<dt>{$_('system.startup_source' /* Startup source */)}</dt>
			<dd>{$_(sources[entry.key.source])}</dd>
			{#if entry.measurement}
				<dt>{$_('system.windows_measurement' /* Windows measurement */)}</dt>
				<dd>
					{$_('system.value1_ms_cpu' /* {value1} ms CPU */, { values: { value1: (entry.measurement.cpuUs / 1000).toLocaleString($locale ?? undefined, { maximumFractionDigits: 1 }) } })}
					<br />
					{$_('system.value1_kib_disk_i_o' /* {value1} KiB disk I/O */, { values: { value1: (entry.measurement.diskBytes / 1024).toLocaleString($locale ?? undefined, {
						maximumFractionDigits: 1
					}) } })}
				</dd>
			{/if}
			<dt>{$_('system.file' /* File */)}</dt>
			<dd class="min-w-0">
				<span class="block break-all">{displayFile}</span>
				{#if entry.path && entry.fileStatus === 'available'}
					{@const path = entry.path}
					<Button
						id={id + '-reveal'}
						class="btn-ghost btn-sm reveal"
						onclick={() => onreveal(path)}
					>
						<FolderIcon title="" size={20} /> {$_('system.open_file_location' /* Open file location */)}
					</Button>
				{/if}
			</dd>
		</dl>

		<details>
			<summary><ChevronDown title="" size={16} /> {$_('system.technical_details' /* Technical details */)}</summary>
			<dl class="technical">
				<dt>{$_('system.entry_name' /* Entry name */)}</dt>
				<dd>{entry.key.name || $_('system.default' /* (Default) */)}</dd>
				<dt>{$_('system.startup_location' /* Startup location */)}</dt>
				<dd>{entry.location}</dd>
				{#if entry.command}
					<dt>{$_('system.command_line' /* Command line */)}</dt>
					<dd>{entry.command}</dd>
				{/if}
				{#if entry.path}
					<dt>{$_('system.file_path' /* File path */)}</dt>
					<dd>{entry.path}</dd>
				{/if}
			</dl>
		</details>
	</div>
</Scrollbar>

<style>
	.content {
		padding: clamp(0.9rem, 1.8vw, 1.6rem);
	}
	.identity {
		display: flex;
		gap: 0.85rem;
		align-items: center;
	}
	h2 {
		font-size: var(--system-size-lg);
		font-weight: 750;
		overflow-wrap: anywhere;
	}
	.identity p {
		color: var(--startup-muted);
		overflow-wrap: anywhere;
	}
	.description {
		margin-top: 1rem;
	}
	.notice {
		display: flex;
		align-items: flex-start;
		gap: 0.7rem;
		margin: 1.2rem 0;
		padding: 0.75rem 0.9rem;
		border: 1px solid var(--startup-selected);
		border-radius: 0.55rem;
		background: var(--startup-tint);
	}
	.notice.warning {
		border-color: var(--startup-warning);
	}
	.notice svg {
		color: var(--startup-accent);
		width: 1.35rem;
		flex: none;
	}
	.notice.warning svg {
		color: var(--startup-warning);
	}
	.notice strong {
		font-weight: 700;
	}
	.notice p {
		margin-top: 0.15rem;
	}
	.sign-in,
	.facts {
		display: grid;
		grid-template-columns: minmax(8.4rem, 2fr) minmax(0, 3fr);
		gap: 0.8rem;
		align-items: center;
	}
	.facts {
		margin-top: 1.35rem;
		padding: 1.15rem 0;
		border-top: 1px solid var(--startup-border);
		align-items: start;
	}
	dt {
		font-weight: 650;
	}
	.facts :global(.reveal) {
		margin-top: 0.2rem;
		padding-inline: 0;
		color: var(--startup-accent);
	}
	details {
		border-top: 1px solid var(--startup-border);
	}
	summary {
		display: flex;
		align-items: center;
		gap: 0.6rem;
		padding-block: 1rem 0.4rem;
		list-style: none;
		cursor: pointer;
		font-weight: 650;
	}
	summary::-webkit-details-marker {
		display: none;
	}
	details[open] summary :global(svg) {
		transform: rotate(180deg);
	}
	.technical {
		font-size: var(--system-size-sm);
		overflow-wrap: anywhere;
	}
	.technical dt {
		margin-top: 0.65rem;
	}
	.technical dd {
		color: var(--startup-muted);
		user-select: text;
	}
</style>
