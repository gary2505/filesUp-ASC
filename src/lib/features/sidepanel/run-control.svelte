<script lang="ts">
	import { tFallback as uiText } from '$lib/features/languages/i18n';
	import Popup from '$lib/ui/tpl/popup.svelte';
	import Button from '$lib/ui/tpl/button.svelte';
	import IconButton from '$lib/ui/tpl/icon-btn.svelte';
	import StarIcon from '$lib/ui/icons/star.svelte';
	import CloseIcon from '$lib/ui/icons/x.svelte';
	import PlayIcon from '$lib/ui/icons/play.svelte';
	import { executeTerminalCommand, terminal, terminalHistory } from './terminal.store.svelte';
	import { p0Panels } from './p0-panels.svelte';

	const id = $props.id();
	let historyOpen = $state(false);
	let anchor: HTMLElement | null = $state(null);

	function openTerminal() {
		historyOpen = false;
		p0Panels.terminal = true;
	}

	function handleRun(event: MouseEvent) {
		if (terminalHistory.entries.length) {
			anchor = event.currentTarget as HTMLElement;
			historyOpen = true;
		} else {
			openTerminal();
		}
	}

	function runFromHistory(command: string) {
		openTerminal();
		void executeTerminalCommand(command);
	}
</script>

<IconButton
	id={`${id}-run`}
	label={$uiText("ui.sidepanel.run_in_dev_mode" /* Run in dev mode */, "Run in dev mode")}
	class={p0Panels.terminal ? 'self-center btn-active' : 'self-center'}
	aria-haspopup="dialog"
	aria-expanded={historyOpen}
	onclick={handleRun}
>
	<PlayIcon />
</IconButton>

<Popup id={`${id}-run-history`} bind:open={historyOpen} title={$uiText("ui.sidepanel.command_history" /* Command history */, "Command history")} anchorEl={anchor}
	compact width="360px" maxHeight={440} preventHorizontalScroll>
	{#snippet headerActions()}
		<IconButton id={`${id}-open-terminal`} label={$uiText("ui.sidepanel.open_terminal" /* Open terminal */, "Open terminal")} data-popup-no-drag="true" onclick={openTerminal}>
			<svg class="icon-app-md" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.7" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true">
				<path d="m4 6 6 6-6 6m8 0h8" />
			</svg>
		</IconButton>
	{/snippet}
	<ul class="flex flex-col gap-0.5">
		{#each terminalHistory.entries as entry, index (entry.command)}
			<li class="flex min-w-0 items-center gap-1">
				<Button id={`${id}-command-${index}`} class="btn-ghost btn-sm min-w-0 flex-1 justify-start"
					title={entry.command} disabled={terminal.running} onclick={() => runFromHistory(entry.command)}>
					<span class="block truncate text-left font-mono">{entry.command}</span>
				</Button>
				<IconButton id={`${id}-favorite-${index}`} label={entry.favorite ? $uiText("ui.copy.remove_favorite" /* Remove favorite */, "Remove favorite") : $uiText("ui.copy.favorite" /* Favorite */, "Favorite")}
					aria-pressed={entry.favorite} class={entry.favorite ? 'text-warning' : ''}
					onclick={() => terminalHistory.toggleFavorite(entry.command)}>
					<StarIcon title="" filled={entry.favorite} />
				</IconButton>
				<IconButton id={`${id}-delete-${index}`} label={$uiText("ui.sidepanel.delete_command" /* Delete command */, "Delete command")} danger
					onclick={() => terminalHistory.remove(entry.command)}>
					<CloseIcon title="" />
				</IconButton>
			</li>
		{/each}
		<li class="border-t border-base-content/10 pt-1">
			<Button id={`${id}-delete-all`} class="btn-ghost btn-sm w-full justify-start text-error"
				disabled={!terminalHistory.entries.length} onclick={terminalHistory.clear}>
				{$uiText("ui.sidepanel.delete_all" /* Delete all */, "Delete all")}
			</Button>
		</li>
	</ul>
</Popup>
