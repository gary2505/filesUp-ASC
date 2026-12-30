<!--
═══════════════════════════════════════════════════════════════════════════════
FILE: src/lib/features/pdf-workspace/components/pdf-command-bar.svelte
═══════════════════════════════════════════════════════════════════════════════

USED BY:
  - src/lib/features/pdf-workspace/pdf-workspace.svelte

PURPOSE:
  Minimal job-first command bar for PDF actions.
  Provides one input plus contextual action chips for common document jobs.

TRIGGER:
  - Mounted for PDF workspace previews

FUNCTIONS:
  - submitCommand
  - runChipAction

CRITICAL:
  - This is the future AI entry point for PDF jobs
  - Keep the surface small; avoid sidebar-chat UI inflation
  - Chips should stay contextual and easy to hide later
═══════════════════════════════════════════════════════════════════════════════
-->
<script lang="ts">
	import { tFallback as uiText } from '$lib/features/languages/i18n';
	import Button from '$lib/ui/tpl/button.svelte';

	interface Props {
		commandDraft?: { text: string };
		actionChips?: string[];
		onCommand?: (command: string) => void;
		pendingActionTitle?: string;
		pendingActionDescription?: string;
		pendingActionApplyLabel?: string;
		onApplyPendingAction?: () => void;
		onCancelPendingAction?: () => void;
		searchQuery?: string;
		searchMatchCount?: number;
		searchMatchPageCount?: number;
		activeSearchMatchIndex?: number;
		onSearchChange?: (query: string) => void;
		onSearchPrevious?: () => void;
		onSearchNext?: () => void;
	}

	let {
		commandDraft,
		actionChips = ['Organize', 'Highlight', 'Box', 'Ink', 'Underline', 'Strikeout', 'Note', 'Stamp', 'Signature', 'Merge', 'Insert', 'Sign', 'Extract', 'Convert', 'Compress'],
		onCommand,
		pendingActionTitle = '',
		pendingActionDescription = '',
		pendingActionApplyLabel = 'Apply',
		onApplyPendingAction,
		onCancelPendingAction,
		searchQuery = '',
		searchMatchCount = 0,
		searchMatchPageCount = 0,
		activeSearchMatchIndex = 0,
		onSearchChange,
		onSearchPrevious,
		onSearchNext
	}: Props = $props();

	let commandText = $state('');
	const id = $props.id();
	$effect(() => {
		commandText = commandDraft?.text ?? '';
	});

	function submitCommand(): void {
		const nextCommand = commandText.trim();
		if (!nextCommand) return;
		onCommand?.(nextCommand);
		commandText = '';
	}

	function runChipAction(chip: string): void {
		onCommand?.(chip);
	}
</script>

<div class="shrink-0 border-b border-base-300/70 bg-base-100">
	<div class="flex flex-wrap items-center gap-2 px-3 py-2">
		<input
			class="input input-sm input-bordered min-w-[220px] flex-1"
			bind:value={commandText}
			aria-label={$uiText("ui.pdf_workspace.pdf_command" /* PDF command */, "PDF command")}
			placeholder={$uiText("ui.pdf_workspace.ask_do" /* Ask / Do… */, "Ask / Do…")}
			onkeydown={(event) => {
				if (event.key !== 'Enter') return;
				event.preventDefault();
				submitCommand();
			}}
		/>
		{#if commandDraft && commandText.trim()}
			<Button id={`${id}-run`} class="btn-primary btn-sm" onclick={submitCommand}>{$uiText("ui.pdf_workspace.run" /* Run */, "Run")}</Button>
		{/if}

		<!-- 🔍 SEARCH: "pdf command bar search nav" - compact inline search controls for exact PDF text-hit navigation -->
		<!-- CRITICAL for next agent: keep this compact and command-bar-native; do not turn it into a second toolbar. -->
		<div class="flex min-w-[220px] items-center gap-1 rounded-md border border-base-300 bg-base-100 px-2 py-1">
			<input
				class="w-full min-w-0 bg-transparent text-sm outline-none"
				value={searchQuery}
				placeholder={$uiText("ui.pdf_workspace.search_in_pdf" /* Search in PDF… */, "Search in PDF…")}
				oninput={(event) => onSearchChange?.((event.currentTarget as HTMLInputElement).value)}
			/>
			{#if searchQuery}
				<button
					class="btn btn-ghost btn-xs px-1"
					onclick={() => onSearchPrevious?.()}
					title={$uiText("ui.pdf_workspace.previous_match" /* Previous match */, "Previous match")}
					aria-label={$uiText("ui.pdf_workspace.previous_match" /* Previous match */, "Previous match")}
					disabled={searchMatchCount === 0}
				>
					‹
				</button>
				<button
					class="btn btn-ghost btn-xs px-1"
					onclick={() => onSearchNext?.()}
					title={$uiText("ui.pdf_workspace.next_match" /* Next match */, "Next match")}
					aria-label={$uiText("ui.pdf_workspace.next_match" /* Next match */, "Next match")}
					disabled={searchMatchCount === 0}
				>
					›
				</button>
			{/if}
			{#if searchQuery}
				<button class="btn btn-ghost btn-xs px-1" onclick={() => onSearchChange?.('')} title={$uiText("cmfw.clear", "Clear search")} aria-label={$uiText("cmfw.clear", "Clear search")}>✕</button>
			{/if}
			<div
				class="min-w-[4.5rem] text-right text-[10px] font-mono opacity-60"
				title={$uiText("ui.copy.hits_across_pages" /* {value1} hits across {value2} pages */, "{value1} hits across {value2} pages", { value1: (searchMatchCount), value2: (searchMatchPageCount) })}
			>
				{#if searchQuery}
					{activeSearchMatchIndex}/{searchMatchCount} · {searchMatchPageCount}p
				{:else}
					{searchMatchCount}
				{/if}
			</div>
		</div>

		<div class="flex flex-wrap items-center gap-1">
			{#each actionChips as chip}
				<button class="btn btn-xs btn-outline" onclick={() => runChipAction(chip)}>{chip}</button>
			{/each}
		</div>
	</div>

	{#if pendingActionTitle}
		<!-- 🔍 SEARCH: "pdf pending action preview" - compact apply/cancel strip for destructive PDF actions triggered from the command workflow. -->
		<!-- CRITICAL for next agent: keep confirmations lightweight and in-context; do not introduce a modal wall for routine PDF jobs. -->
		<div class="flex flex-wrap items-center justify-between gap-2 border-t border-warning/30 bg-warning/10 px-3 py-2">
			<div class="min-w-0 flex-1 text-sm">
				<div class="font-medium text-warning-content">{pendingActionTitle}</div>
				{#if pendingActionDescription}
					<div class="text-xs opacity-70">{pendingActionDescription}</div>
				{/if}
			</div>
			<div class="flex items-center gap-1.5">
				<button class="btn btn-xs btn-warning" onclick={() => onApplyPendingAction?.()}>{pendingActionApplyLabel}</button>
				<button class="btn btn-xs btn-ghost" onclick={() => onCancelPendingAction?.()}>{$uiText("recent.cancel", "Cancel")}</button>
			</div>
		</div>
	{/if}
</div>
