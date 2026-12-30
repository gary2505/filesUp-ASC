<script lang="ts">
	import { tFallback as uiText } from '$lib/features/languages/i18n';
	import { tick } from 'svelte';
	import Button from '$lib/ui/tpl/button.svelte';
	import IconButton from '$lib/ui/tpl/icon-btn.svelte';
	import Input from '$lib/ui/tpl/input.svelte';
	import CloseIcon from '$lib/ui/icons/x.svelte';
	import PlayIcon from '$lib/ui/icons/play.svelte';
	import { executeTerminalCommand, stopTerminalCommand, terminal } from './terminal.store.svelte';
	import { p0Panels } from './p0-panels.svelte';

	let command = $state('');
	let outputEl: HTMLDivElement | undefined = $state();
	let form: HTMLFormElement | undefined = $state();

	function submit(event: SubmitEvent) {
		event.preventDefault();
		if (!command.trim() || terminal.running) return;
		void executeTerminalCommand(command);
		command = '';
	}

	$effect.pre(() => {
		const element = outputEl;
		if (!terminal.output || !element) return;
		if (element.scrollHeight - element.clientHeight - element.scrollTop < 32) {
			void tick().then(() => element.scrollTo({ top: element.scrollHeight }));
		}
	});

	$effect(() => {
		if (p0Panels.terminal) form?.querySelector('input')?.focus();
	});
</script>

{#if p0Panels.terminal}
	<section aria-label={$uiText("ui.sidepanel.terminal" /* Terminal */, "Terminal")} id="p0-terminal"
		class="flex max-h-[40vh] min-h-0 shrink-0 flex-col gap-1 border-t border-base-300 bg-base-200 px-2 py-1">
		<div class="flex items-center justify-end gap-1">
			{#if terminal.running}
				<IconButton id="p0-terminal-stop" label={$uiText("ui.sidepanel.stop_command" /* Stop command */, "Stop command")} danger disabled={terminal.stopping}
					onclick={() => void stopTerminalCommand()}>
					<svg class="icon-app-md" viewBox="0 0 24 24" fill="currentColor" aria-hidden="true">
						<rect x="6" y="6" width="12" height="12" rx="1" />
					</svg>
				</IconButton>
			{/if}
			<IconButton id="p0-terminal-close" label={$uiText("ui.sidepanel.close_terminal" /* Close terminal */, "Close terminal")} onclick={() => (p0Panels.terminal = false)}>
				<CloseIcon title="" />
			</IconButton>
		</div>
		<!-- svelte-ignore a11y_no_noninteractive_tabindex (Allow keyboard scrolling of command output.) -->
		<div bind:this={outputEl} role="region" aria-label={$uiText("ui.sidepanel.command_output" /* Command output */, "Command output")} tabindex="0"
			class="h-28 min-h-0 overflow-auto rounded bg-base-100 p-2 text-xs">
			<pre class="whitespace-pre-wrap break-all">{terminal.output}</pre>
		</div>
		<form bind:this={form} class="flex shrink-0 items-center gap-1" onsubmit={submit}>
			<div class="min-w-0 flex-1">
				<Input id="p0-terminal-command" bind:value={command} ariaLabel={$uiText("ui.sidepanel.command" /* Command */, "Command")} />
			</div>
			<Button id="p0-terminal-submit" type="submit" class="btn-ghost btn-sm btn-square"
				aria-label={$uiText("ui.sidepanel.run_command" /* Run command */, "Run command")} title={$uiText("ui.sidepanel.run_command" /* Run command */, "Run command")} disabled={!command.trim() || terminal.running}>
				<PlayIcon />
			</Button>
		</form>
	</section>
{/if}
