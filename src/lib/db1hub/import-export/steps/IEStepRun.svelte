<!--
FILE: src/lib/db1hub/import-export/steps/IEStepRun.svelte
PURPOSE: Step 7 — Progress bar, row counter, error count, cancel button.
         Shows live progress during export/import/transfer.
         Displays final summary on completion or error.
-->
<script lang="ts">
	import { tFallback as uiText } from '$lib/features/languages/i18n';
	// 🔍 SEARCH: "IEStepRun" | "import-export run progress step"
	// CRITICAL for next agent:
	// 1) state.running toggled by backend command execution (in future: safeInvoke stream)
	// 2) state.progress is 0–100 (percent)
	// 3) Cancel sets state.cancelRequested = true; backend checks flag
	// 4) On completion: state.completedAt is set, state.running = false
	// 5) On error: state.runError is set, state.running = false

	import type { ImportExportState, Db1DriverCapabilities } from '../import-export.types';

	interface Props {
		state: ImportExportState;
		caps: Db1DriverCapabilities;
		patch: (p: Partial<ImportExportState>) => void;
	}
	let { state, caps, patch }: Props = $props();

	const isComplete = $derived(!!state.completedAt && !state.running);
	const isFailed   = $derived(!!state.runError);

	const dirLabel = $derived(
		state.direction === 'export'   ? 'Exporting' :
		state.direction === 'import'   ? 'Importing' :
		state.direction === 'transfer' ? 'Transferring' :
		state.direction === 'backup'   ? 'Backing up' : 'Restoring'
	);

	const doneLabel = $derived(
		state.direction === 'export'   ? 'Export complete' :
		state.direction === 'import'   ? 'Import complete' :
		state.direction === 'transfer' ? 'Transfer complete' :
		state.direction === 'backup'   ? 'Backup complete' : 'Restore complete'
	);

	function cancel() {
		patch({ cancelRequested: true });
	}
</script>

<div class="space-y-4 max-w-lg">

	{#if isFailed}
		<!-- Error state -->
		<div class="alert alert-error">
			<div>
				<p class="font-medium text-sm">{$uiText("cmsec.split.failed", "Operation failed")}</p>
				<p class="text-xs mt-1 opacity-80">{state.runError}</p>
			</div>
		</div>

	{:else if isComplete}
		<!-- Success state -->
		<div class="alert alert-success">
			<span class="text-sm font-medium">{doneLabel}</span>
		</div>
		<div class="flex gap-6 text-xs">
			<div>
				<span class="opacity-50">{$uiText("ui.db1hub.rows_processed" /* Rows processed */, "Rows processed")}</span>
				<div class="font-mono font-medium">{state.rowsProcessed.toLocaleString()}</div>
			</div>
			{#if state.errorCount > 0}
				<div>
					<span class="opacity-50">{$uiText("ui.db1hub.errors_skipped" /* Errors / skipped */, "Errors / skipped")}</span>
					<div class="font-mono text-warning">{state.errorCount}</div>
				</div>
			{/if}
			<div>
				<span class="opacity-50">{$uiText("ui.db1hub.completed_at" /* Completed at */, "Completed at")}</span>
				<div class="font-mono">{state.completedAt ? new Date(state.completedAt).toLocaleTimeString() : '—'}</div>
			</div>
		</div>

	{:else if state.running}
		<!-- Running state -->
		<div class="space-y-3">
			<p class="text-sm font-medium">{dirLabel} <span class="font-mono">{state.objectName}</span>…</p>

			<!-- Progress bar -->
			<div class="w-full bg-base-300 rounded-full h-3 overflow-hidden">
				<div
					class="bg-primary h-3 rounded-full transition-all duration-300"
					style="width: {state.progress}%"
				></div>
			</div>
			<p class="text-xs text-center opacity-60">{state.progress}%</p>

			<!-- Counters -->
			<div class="flex gap-6 text-xs">
				<div>
					<span class="opacity-50">{state.direction === 'import' ? $uiText("ui.copy.rows_imported" /* Rows imported */, "Rows imported") : $uiText("ui.db1hub.rows_processed" /* Rows processed */, "Rows processed")}</span>
					<div class="font-mono">{state.rowsProcessed.toLocaleString()}</div>
				</div>
				{#if state.errorCount > 0}
					<div>
						<span class="opacity-50">{$uiText("ui.common.errors", "Errors")}</span>
						<div class="font-mono text-error">{state.errorCount}</div>
					</div>
				{/if}
			</div>

			<!-- Cancel -->
			<button
				type="button"
				class="btn btn-outline btn-sm btn-error"
				disabled={state.cancelRequested}
				onclick={cancel}
			>
				{state.cancelRequested ? $uiText("ui.copy.cancelling" /* Cancelling… */, "Cancelling…") : $uiText("common.cancel" /* Cancel */, "Cancel")}
			</button>
		</div>

	{:else}
		<!-- Not yet started — waiting for "Start" click in parent footer -->
		<div class="flex flex-col items-center gap-3 py-8 opacity-50">
			<span class="text-3xl">▷</span>
			<p class="text-sm">{$uiText("ui.db1hub.ready_to_run_click" /* Ready to run. Click */, "Ready to run. Click")} <strong>{$uiText("ui.copy.start_2" /* Start {value1} */, "Start {value1}", { value1: (state.direction.charAt(0).toUpperCase() + state.direction.slice(1)) })}</strong> {$uiText("ui.db1hub.to_begin" /* to begin. */, "to begin.")}</p>
		</div>
	{/if}

</div>
