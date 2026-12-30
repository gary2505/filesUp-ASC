<!--
FILE: src/lib/db1hub/import-export/steps/IEStepFormat.svelte
PURPOSE: Step 3 — Format selector + format-specific options
         Only shows formats from caps.exportFormats / caps.importFormats.
         Never shows Parquet for SQL Server, never SQL dump for Redis, etc.
-->
<script lang="ts">
	import { tFallback as uiText } from '$lib/features/languages/i18n';
	// 🔍 SEARCH: "IEStepFormat" | "import-export format selector"
	// CRITICAL for next agent:
	// 1) Format list comes from caps — never hardcode driver checks here
	// 2) CSV options (delimiter, encoding, headers, NULL) always shown for csv format
	// 3) JSON options (pretty, extendedJson) shown for json/extended_json
	// 4) Parquet options (compression) shown for parquet
	// 5) native_dump shows label text only (no options — handled by backend command)

	import type { ImportExportState, Db1DriverCapabilities, ExportFormat, ImportFormat } from '../import-export.types';

	interface Props {
		state: ImportExportState;
		caps: Db1DriverCapabilities;
		patch: (p: Partial<ImportExportState>) => void;
	}
	let { state, caps, patch }: Props = $props();

	const isExport = $derived(state.direction === 'export' || state.direction === 'backup' || state.direction === 'transfer');
	const formats = $derived(isExport ? caps.exportFormats : caps.importFormats);

	const formatLabels = $derived<Record<string, string>>({
		csv:           'CSV',
		json:          'JSON',
		jsonl:         'JSON Lines (JSONL)',
		extended_json: 'Extended JSON (MongoDB)',
		sql_insert:    'SQL INSERT statements',
		parquet:       'Parquet',
		xlsx:          'Excel (XLSX)',
		native_dump:   caps.nativeDumpLabel ?? 'Native Dump',
		redis_json:    'JSON (Redis key dump)',
		cassandra_csv: 'CSV (Cassandra COPY)',
	});

	function selectFormat(f: string) {
		patch({ format: f as ExportFormat });
	}
</script>

<div class="space-y-4 max-w-lg">
	<p class="text-sm font-medium">{$uiText("ui.db1hub.format" /* Format */, "Format")}</p>

	<!-- Format buttons -->
	<div class="flex flex-wrap gap-2">
		{#each formats as f}
			<button
				type="button"
				class="btn btn-sm"
				class:btn-primary={state.format === f}
				class:btn-outline={state.format !== f}
				onclick={() => selectFormat(f)}
			>
				{formatLabels[f] ?? f}
			</button>
		{/each}
	</div>

	<!-- CSV options -->
	{#if state.format === 'csv' || state.format === 'cassandra_csv'}
		<div class="border border-base-300 rounded-lg p-3 space-y-3">
			<p class="text-xs font-medium opacity-70">{$uiText("ui.db1hub.csv_options" /* CSV options */, "CSV options")}</p>

			{#if isExport}
				<label class="flex items-center gap-2 cursor-pointer">
					<input
						type="checkbox"
						class="checkbox checkbox-xs"
						checked={state.csvOptions.includeHeaders}
						onchange={(e) => patch({ csvOptions: { ...state.csvOptions, includeHeaders: e.currentTarget.checked } })}
					/>
					<span class="label-text text-xs">{$uiText("ui.db1hub.include_header_row" /* Include header row */, "Include header row")}</span>
				</label>
			{/if}

			<div class="grid grid-cols-2 gap-3">
				<label class="form-control">
					<span class="label-text text-xs mb-1">{$uiText("ui.db1hub.delimiter" /* Delimiter */, "Delimiter")}</span>
					<input
						class="input input-sm input-bordered w-full font-mono"
						type="text"
						maxlength="3"
						value={state.csvOptions.delimiter}
						oninput={(e) => patch({ csvOptions: { ...state.csvOptions, delimiter: e.currentTarget.value } })}
					/>
				</label>

				<label class="form-control">
					<span class="label-text text-xs mb-1">{$uiText("ui.db1hub.encoding" /* Encoding */, "Encoding")}</span>
					<select
						class="select select-sm select-bordered w-full"
						value={state.csvOptions.encoding}
						onchange={(e) => patch({ csvOptions: { ...state.csvOptions, encoding: e.currentTarget.value } })}
					>
						<option>UTF-8</option>
						<option>UTF-16</option>
						<option>ISO-8859-1</option>
						<option>Windows-1252</option>
					</select>
				</label>

				<label class="form-control">
					<span class="label-text text-xs mb-1">{$uiText("ui.db1hub.null_value" /* NULL value */, "NULL value")}</span>
					<input
						class="input input-sm input-bordered w-full"
						type="text"
						placeholder={$uiText("ui.db1hub.empty" /* (empty) */, "(empty)")}
						value={state.csvOptions.nullValue}
						oninput={(e) => patch({ csvOptions: { ...state.csvOptions, nullValue: e.currentTarget.value } })}
					/>
				</label>
			</div>

			<!-- Cassandra PK warning -->
			{#if state.format === 'cassandra_csv' && !isExport}
				<div class="alert alert-warning py-2 text-xs">
					{$uiText("ui.db1hub.import_requires_primary_key_values_in_all_rows_for_ver" /* Import requires primary-key values in all rows. For very large datasets, use a bulk loader instead. */, "Import requires primary-key values in all rows. For very large datasets, use a bulk loader instead.")}
				</div>
			{/if}
		</div>
	{/if}

	<!-- JSON options -->
	{#if state.format === 'json' || state.format === 'jsonl' || state.format === 'extended_json'}
		<div class="border border-base-300 rounded-lg p-3 space-y-3">
			<p class="text-xs font-medium opacity-70">{$uiText("ui.db1hub.json_options" /* JSON options */, "JSON options")}</p>

			{#if isExport && state.format === 'json'}
				<label class="flex items-center gap-2 cursor-pointer">
					<input
						type="checkbox"
						class="checkbox checkbox-xs"
						checked={state.jsonOptions.pretty}
						onchange={(e) => patch({ jsonOptions: { ...state.jsonOptions, pretty: e.currentTarget.checked } })}
					/>
					<span class="label-text text-xs">{$uiText("ui.db1hub.pretty_print_indented" /* Pretty print (indented) */, "Pretty print (indented)")}</span>
				</label>
			{/if}

			{#if caps.adapterGroup === 'mongodb'}
				<label class="flex items-center gap-2 cursor-pointer">
					<input
						type="checkbox"
						class="checkbox checkbox-xs"
						checked={state.jsonOptions.extendedJson}
						onchange={(e) => patch({ jsonOptions: { ...state.jsonOptions, extendedJson: e.currentTarget.checked } })}
					/>
					<span class="label-text text-xs">{$uiText("ui.db1hub.use_extended_json_preserves_bson_types" /* Use Extended JSON (preserves BSON types) */, "Use Extended JSON (preserves BSON types)")}</span>
				</label>

				{#if !state.jsonOptions.extendedJson && isExport}
					<div class="alert alert-info py-2 text-xs">
						{$uiText("ui.db1hub.relaxed_json_is_suitable_for_reading_for_backups_exten" /* Relaxed JSON is suitable for reading. For backups, Extended JSON preserves types like ObjectId and Decimal128. */, "Relaxed JSON is suitable for reading. For backups, Extended JSON preserves types like ObjectId and Decimal128.")}
					</div>
				{/if}
			{/if}

		</div>
	{/if}

	<!-- MongoDB CSV warning (shown when csv is selected for mongodb) -->
	{#if caps.adapterGroup === 'mongodb' && state.format === 'csv'}
		<div class="alert alert-warning py-2 text-xs">
			{$uiText("ui.db1hub.csv_export_may_lose_type_information_and_is_not_suitab" /* CSV export may lose type information and is not suitable for backups. Use JSON or Extended JSON instead. */, "CSV export may lose type information and is not suitable for backups. Use JSON or Extended JSON instead.")}
		</div>
	{/if}

	<!-- Parquet options -->
	{#if state.format === 'parquet'}
		<div class="border border-base-300 rounded-lg p-3 space-y-3">
			<p class="text-xs font-medium opacity-70">{$uiText("ui.db1hub.parquet_options" /* Parquet options */, "Parquet options")}</p>
			<label class="form-control">
				<span class="label-text text-xs mb-1">{$uiText("ui.db1hub.compression" /* Compression */, "Compression")}</span>
				<select
					class="select select-sm select-bordered w-full"
					value={state.parquetOptions.compression}
					onchange={(e) => patch({ parquetOptions: { ...state.parquetOptions, compression: e.currentTarget.value as typeof state.parquetOptions.compression } })}
				>
					<option value="snappy">{$uiText("ui.db1hub.snappy_recommended" /* Snappy (recommended) */, "Snappy (recommended)")}</option>
					<option value="gzip">{$uiText("ui.db1hub.gzip" /* Gzip */, "Gzip")}</option>
					<option value="zstd">{$uiText("ui.db1hub.zstandard" /* Zstandard */, "Zstandard")}</option>
					<option value="none">{$uiText("system.none", "None")}</option>
				</select>
			</label>
		</div>
	{/if}

	<!-- Native dump info -->
	{#if state.format === 'native_dump'}
		<div class="alert alert-info py-2 text-xs">
			{$uiText("ui.db1hub.uses" /* Uses */, "Uses")} <strong>{caps.nativeDumpLabel ?? $uiText("ui.copy.native_dump_tool" /* native dump tool */, "native dump tool")}</strong> {$uiText("ui.db1hub.runs_locally_ensure_the_required_cli_tool_is_installed" /* — runs locally. Ensure the required CLI tool is installed and available in PATH. */, "— runs locally. Ensure the required CLI tool is installed and available in PATH.")}
		</div>
	{/if}

	<!-- Redis JSON info -->
	{#if state.format === 'redis_json'}
		<div class="alert alert-info py-2 text-xs">
			{$uiText("ui.db1hub.exports_matching_keys_as_a_json_array_each_entry_inclu" /* Exports matching keys as a JSON array. Each entry includes key name, type, TTL, and value. */, "Exports matching keys as a JSON array. Each entry includes key name, type, TTL, and value.")}
		</div>
	{/if}
</div>
