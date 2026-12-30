<!--
FILE: src/lib/db1hub/import-export/steps/IEStepDirection.svelte
PURPOSE: Step 1 — Direction selector (export/import/transfer/backup/restore)
         Shows only directions supported by the driver capabilities.
-->
<script lang="ts">
	import { tFallback as uiText } from '$lib/features/languages/i18n';
	import type { ImportExportState, ImportExportDirection, Db1DriverCapabilities } from '../import-export.types';

	interface Props {
		state: ImportExportState;
		caps: Db1DriverCapabilities;
		patch: (p: Partial<ImportExportState>) => void;
	}
	let { state, caps, patch }: Props = $props();

	const directionMeta = $derived<Record<ImportExportDirection, { label: string; desc: string; icon: string }>>(({
		export:   { label: $uiText("ui.copy.export_data" /* Export data */, "Export data"),              icon: '↑', desc: $uiText("ui.copy.export_to_a_file" /* Export {value1} to a file */, "Export {value1} to a file", { value1: (caps.objectTermPlural) }) },
		import:   { label: $uiText("ui.copy.import_data" /* Import data */, "Import data"),              icon: '↓', desc: $uiText("ui.copy.import_a_file_into" /* Import a file into {value1} */, "Import a file into {value1}", { value1: (caps.databaseTermSingular) }) },
		transfer: { label: $uiText("ui.copy.transfer_to_connection" /* Transfer to connection */, "Transfer to connection"),   icon: '⇄', desc: $uiText("ui.copy.copy_to_another_connection" /* Copy {value1} to another connection */, "Copy {value1} to another connection", { value1: (caps.objectTermSingular) }) },
		backup:   { label: $uiText("ui.copy.backup_export_database" /* Backup / export database */, "Backup / export database"), icon: '💾', desc: $uiText("ui.copy.full_backup_native_dump" /* Full {value1} backup (native dump) */, "Full {value1} backup (native dump)", { value1: (caps.databaseTermSingular) }) },
		restore:  { label: $uiText("ui.copy.restore_import_dump" /* Restore / import dump */, "Restore / import dump"),    icon: '♻', desc: $uiText("ui.copy.restore_from_a_native_dump_file" /* Restore from a native dump file */, "Restore from a native dump file") },
	}));

	function select(d: ImportExportDirection) {
		patch({ direction: d });
	}
</script>

<div class="space-y-3 max-w-lg">
	<p class="text-sm font-medium">{$uiText("ui.db1hub.what_do_you_want_to_do" /* What do you want to do? */, "What do you want to do?")}</p>

	<div class="flex flex-col gap-2">
		{#each caps.supportedDirections as dir}
			{@const meta = directionMeta[dir]}
			<button
				type="button"
				class="flex items-center gap-3 px-4 py-3 rounded-lg border text-left transition-colors"
				class:border-primary={state.direction === dir}
				class:bg-primary={state.direction === dir}
				class:text-primary-content={state.direction === dir}
				class:border-base-300={state.direction !== dir}
				class:hover:bg-base-200={state.direction !== dir}
				onclick={() => select(dir)}
			>
				<span class="text-xl w-7 shrink-0 text-center">{meta.icon}</span>
				<div>
					<div class="text-sm font-medium">{meta.label}</div>
					<div class="text-xs opacity-70">{meta.desc}</div>
				</div>
			</button>
		{/each}
	</div>

	<!-- Driver warnings (always visible) -->
	{#if caps.warnings.length > 0}
		<div class="flex flex-col gap-1 mt-2">
			{#each caps.warnings as w}
				<div class="alert alert-warning py-2 text-xs">{w}</div>
			{/each}
		</div>
	{/if}
</div>
