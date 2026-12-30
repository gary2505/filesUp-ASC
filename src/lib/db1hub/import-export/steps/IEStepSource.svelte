<!--
FILE: src/lib/db1hub/import-export/steps/IEStepSource.svelte
PURPOSE: Step 2 — Source / target selector
         For export: pick schema, object (table/collection/key-pattern), row source.
         For import: pick target table or specify new table name.
         For transfer: also pick target connection.
         Adapts labels using driver capabilities (objectTermSingular, databaseTermSingular).
-->
<script lang="ts">
	import { tFallback as uiText } from '$lib/features/languages/i18n';
	// 🔍 SEARCH: "IEStepSource" | "import-export source step"
	// CRITICAL for next agent:
	// 1) Schema selector only shown if caps.supportsSchemas === true
	// 2) Redis: objectName is key pattern (e.g. user:*), not a table name
	// 3) 'transfer' direction must show target connection picker
	// 4) Row source options gated by caps.exportRowSources
	// 5) custom_query option shows a textarea for the query

	import type { ImportExportState, ExportRowSource, Db1DriverCapabilities } from '../import-export.types';

	interface Props {
		state: ImportExportState;
		caps: Db1DriverCapabilities;
		patch: (p: Partial<ImportExportState>) => void;
	}
	let { state, caps, patch }: Props = $props();

	const isExport   = $derived(state.direction === 'export' || state.direction === 'backup');
	const isImport   = $derived(state.direction === 'import' || state.direction === 'restore');
	const isTransfer = $derived(state.direction === 'transfer');
	const isRedis    = $derived(caps.adapterGroup === 'redis');

	const ROW_SOURCE_LABELS: Record<ExportRowSource, string> = {
		all_rows:       'All rows',
		current_filter: 'Current filter',
		custom_query:   'Custom query',
	};
</script>

<div class="space-y-4 max-w-lg">
	<!-- Source header -->
	<p class="text-sm font-medium">{isImport ? $uiText("ui.p3.target" /* Target */, "Target") : $uiText("ui.copy.source" /* Source */, "Source")}</p>

	<!-- Schema picker (SQL drivers with schema support) -->
	{#if caps.supportsSchemas && (isExport || isTransfer)}
		<label class="form-control">
			<span class="label-text text-xs mb-1">{$uiText("ui.common.schema", "Schema")}</span>
			<input
				class="input input-sm input-bordered w-full"
				type="text"
				placeholder={$uiText("ui.db1hub.public" /* public */, "public")}
				value={state.schema ?? ''}
				oninput={(e) => patch({ schema: e.currentTarget.value || null })}
			/>
		</label>
	{/if}

	<!-- Object name / key pattern -->
	<label class="form-control">
		<span class="label-text text-xs mb-1">
			{isRedis ? $uiText("ui.copy.key_pattern" /* Key pattern */, "Key pattern") : isImport ? $uiText("ui.copy.target" /* Target {value1} */, "Target {value1}", { value1: (caps.objectTermSingular) }) : caps.objectTermSingular.charAt(0).toUpperCase() + caps.objectTermSingular.slice(1)}
		</span>
		<input
			class="input input-sm input-bordered w-full"
			type="text"
			placeholder={isRedis ? 'user:*' : isImport ? `my_${caps.objectTermSingular}` : caps.objectTermSingular}
			value={state.objectName}
			oninput={(e) => patch({ objectName: e.currentTarget.value })}
		/>
		{#if isRedis}
			<span class="text-[11px] opacity-50 mt-1">{$uiText("ui.db1hub.use_as_wildcard_e_g" /* Use * as wildcard, e.g. */, "Use * as wildcard, e.g.")} <code>user:*</code>, <code>session:*</code></span>
		{/if}
	</label>

	<!-- Redis data type filter -->
	{#if isRedis && (isExport || isTransfer)}
		<div class="form-control">
			<span class="label-text text-xs mb-1">{$uiText("ui.db1hub.data_types_to_include" /* Data types to include */, "Data types to include")}</span>
			<div class="flex flex-wrap gap-2">
				{#each ['string','hash','list','set','zset','stream'] as dt}
					<label class="flex items-center gap-1 cursor-pointer">
						<input
							type="checkbox"
							class="checkbox checkbox-xs"
							checked={state.redisDataTypes.includes(dt)}
							onchange={(e) => {
								const types = e.currentTarget.checked
									? [...state.redisDataTypes, dt]
									: state.redisDataTypes.filter((t) => t !== dt);
								patch({ redisDataTypes: types });
							}}
						/>
						<span class="text-xs">{dt}</span>
					</label>
				{/each}
			</div>
		</div>

		<label class="flex items-center gap-2 cursor-pointer">
			<input
				type="checkbox"
				class="checkbox checkbox-xs"
				checked={state.redisIncludeTtl}
				onchange={(e) => patch({ redisIncludeTtl: e.currentTarget.checked })}
			/>
			<span class="label-text text-xs">{$uiText("ui.db1hub.include_ttl_values" /* Include TTL values */, "Include TTL values")}</span>
		</label>
	{/if}

	<!-- Row source (export only, non-Redis) -->
	{#if isExport && !isRedis && caps.exportRowSources.length > 1}
		<div class="form-control">
			<span class="label-text text-xs mb-1">{$uiText("ui.db1hub.rows" /* Rows */, "Rows")}</span>
			<div class="flex flex-col gap-1">
				{#each caps.exportRowSources as src}
					<label class="flex items-center gap-2 cursor-pointer">
						<input
							type="radio"
							name="row-source"
							class="radio radio-sm"
							checked={state.rowSource === src}
							onchange={() => patch({ rowSource: src })}
						/>
						<span class="text-xs">{ROW_SOURCE_LABELS[src]}</span>
					</label>
				{/each}
			</div>
		</div>

		{#if state.rowSource === 'custom_query'}
			<label class="form-control">
				<span class="label-text text-xs mb-1">{$uiText("ui.db1hub.custom_query" /* Custom query */, "Custom query")}</span>
				<textarea
					class="textarea textarea-bordered w-full min-h-[80px] font-mono text-xs"
					placeholder="SELECT * FROM {state.objectName || 'table'} WHERE ..."
					value={state.customQuery}
					oninput={(e) => patch({ customQuery: e.currentTarget.value })}
				></textarea>
			</label>
		{/if}
	{/if}

	<!-- Transfer: target connection -->
	{#if isTransfer}
		<label class="form-control">
			<span class="label-text text-xs mb-1">{$uiText("ui.db1hub.target_connection" /* Target connection */, "Target connection")}</span>
			<input
				class="input input-sm input-bordered w-full"
				type="text"
				placeholder={$uiText("ui.db1hub.target_connection_id" /* Target connection ID */, "Target connection ID")}
				value={state.targetConnectionId ?? ''}
				oninput={(e) => patch({ targetConnectionId: e.currentTarget.value || null })}
			/>
			<span class="text-[11px] opacity-50 mt-1">{$uiText("ui.db1hub.connection_picker_coming_soon_paste_connection_id_for" /* Connection picker coming soon — paste connection ID for now. */, "Connection picker coming soon — paste connection ID for now.")}</span>
		</label>

		{#if caps.supportsSchemas}
			<label class="form-control">
				<span class="label-text text-xs mb-1">{$uiText("ui.db1hub.target_schema" /* Target schema */, "Target schema")}</span>
				<input
					class="input input-sm input-bordered w-full"
					type="text"
					placeholder={$uiText("ui.db1hub.public" /* public */, "public")}
					value={state.targetSchema ?? ''}
					oninput={(e) => patch({ targetSchema: e.currentTarget.value || null })}
				/>
			</label>
		{/if}

		<label class="form-control">
			<span class="label-text text-xs mb-1">{$uiText("ui.copy.target" /* Target {value1} */, "Target {value1}", { value1: (caps.objectTermSingular) })}</span>
			<input
				class="input input-sm input-bordered w-full"
				type="text"
				placeholder={state.objectName || caps.objectTermSingular}
				value={state.targetTable}
				oninput={(e) => patch({ targetTable: e.currentTarget.value })}
			/>
		</label>
	{/if}

	<!-- Import: target table + conflict mode -->
	{#if isImport && caps.importConflictModes.length > 0}
		<div class="form-control">
			<span class="label-text text-xs mb-1">{$uiText("ui.db1hub.conflict_handling" /* Conflict handling */, "Conflict handling")}</span>
			<select
				class="select select-sm select-bordered w-full"
				value={state.conflictMode}
				onchange={(e) => patch({ conflictMode: e.currentTarget.value as typeof state.conflictMode })}
			>
				{#each caps.importConflictModes as mode}
					<option value={mode}>{
						mode === 'append'        ? $uiText('ui.db1hub.append_rows' /* Append rows */, 'Append rows') :
						mode === 'replace_table' ? $uiText('ui.db1hub.replace_import_table' /* Replace table (DROP + CREATE) */, 'Replace table (DROP + CREATE)') :
						mode === 'skip_bad_rows' ? $uiText('ui.db1hub.skip_bad_rows' /* Skip bad rows */, 'Skip bad rows') :
						mode === 'upsert'        ? $uiText('ui.db1hub.upsert_rows' /* Upsert (INSERT OR UPDATE) */, 'Upsert (INSERT OR UPDATE)') : mode
					}</option>
				{/each}
			</select>
		</div>
	{/if}
</div>
