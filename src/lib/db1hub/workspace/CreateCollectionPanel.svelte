<!--
FILE: src/lib/db1hub/workspace/CreateCollectionPanel.svelte
PURPOSE: MongoDB "Create Collection" P2 workspace tab.
         Replaces SQL "New Table" designer for MongoDB connections.
         Collection name required; all other options optional.
         Live sample document + db.createCollection() command preview.
-->
<script lang="ts">
	import { tFallback as uiText } from '$lib/features/languages/i18n';
	// 🔍 SEARCH: "CreateCollectionPanel" | "mongodb create collection tab" | "mongo new collection"
	// CRITICAL for next agent:
	// 1) Collection name is the ONLY required field — everything else is optional
	// 2) commandPreview is fully $derived — never set it directly
	// 3) Fields are a shape hint only — not enforced unless validation is enabled
	// 4) safeInvoke returns null on error — show createError, do NOT close tab
	// 5) timeseries options only show when collectionType === 'timeseries'
	// 6) capped options only show when collectionType === 'capped'
	// 7) validation JSON Schema is built from fields where required=true or rules are set

	import { safeInvoke } from '../system/ipc';

	// ── Types ────────────────────────────────────────────────────────────

	type CollectionType = 'standard' | 'timeseries' | 'capped';
	type ValidationMode = 'off' | 'warn' | 'error';
	type TimeGranularity = 'seconds' | 'minutes' | 'hours';
	type FieldType = 'string' | 'number' | 'int' | 'long' | 'decimal' | 'bool' | 'date' | 'object' | 'array' | 'objectId' | 'mixed';

	interface CollectionField {
		id: string;
		name: string;
		type: FieldType;
		required: boolean;
		uniqueIndex: boolean;
		allowNull: boolean;
		minLength: string;
		maxLength: string;
		pattern: string;
		description: string;
		sampleValue: string;
	}

	// ── Props ────────────────────────────────────────────────────────────

	interface Props {
		dbId: string;
		dbLabel?: string;
		onClose: () => void;
		onCreated: (collectionName: string) => void;
	}
	let { dbId, dbLabel = 'MongoDB', onClose, onCreated }: Props = $props();

	// ── State ────────────────────────────────────────────────────────────

	let collectionName = $state('');
	let selectedTemplate = $state('flexible');
	let fields = $state<CollectionField[]>([
		mkField({ name: '_id', type: 'objectId', required: false, sampleValue: 'ObjectId()' }),
	]);
	let selectedFieldIdx = $state<number | null>(null);
	let collectionType = $state<CollectionType>('standard');
	let validationMode = $state<ValidationMode>('off');

	// Time series options
	let tsTimeField = $state('timestamp');
	let tsMetaField = $state('metadata');
	let tsGranularity = $state<TimeGranularity>('seconds');
	let tsExpireAfterSeconds = $state('');

	// Capped options
	let cappedSizeMb = $state('10');
	let cappedMaxDocs = $state('');

	let createError = $state('');
	let submitting = $state(false);

	// ── Helpers ─────────────────────────────────────────────────────────

	function mkField(overrides: Partial<CollectionField> = {}): CollectionField {
		return {
			id: crypto.randomUUID(),
			name: '',
			type: 'string',
			required: false,
			uniqueIndex: false,
			allowNull: true,
			minLength: '',
			maxLength: '',
			pattern: '',
			description: '',
			sampleValue: '',
			...overrides,
		};
	}

	// ── Templates ────────────────────────────────────────────────────────
	// 🔍 SEARCH: "collection templates" — defines starter field sets per template

	const TEMPLATES: Record<string, { label: string; fields: Partial<CollectionField>[] }> = $derived({
		flexible: {
			label: $uiText("ui.copy.flexible_collection" /* Flexible collection */, "Flexible collection"),
			fields: [],
		},
		customer: {
			label: $uiText("ui.copy.customer_records" /* Customer records */, "Customer records"),
			fields: [
				{ name: 'name',      type: 'string', required: true,  sampleValue: 'Jane Doe' },
				{ name: 'email',     type: 'string', required: false, sampleValue: 'jane@example.com' },
				{ name: 'phone',     type: 'string', required: false, sampleValue: '+1-555-0100' },
				{ name: 'createdAt', type: 'date',   required: false, sampleValue: '2026-04-29T12:00:00Z' },
			],
		},
		eventlog: {
			label: $uiText("ui.copy.event_logs" /* Event logs */, "Event logs"),
			fields: [
				{ name: 'type',      type: 'string', required: true,  sampleValue: 'user.login' },
				{ name: 'message',   type: 'string', required: false, sampleValue: 'User logged in' },
				{ name: 'level',     type: 'string', required: false, sampleValue: 'info' },
				{ name: 'createdAt', type: 'date',   required: false, sampleValue: '2026-04-29T12:00:00Z' },
				{ name: 'metadata',  type: 'object', required: false, sampleValue: '{}' },
			],
		},
		timeseries: {
			label: $uiText("ui.copy.time_series_events" /* Time series events */, "Time series events"),
			fields: [
				{ name: 'timestamp', type: 'date',   required: true,  sampleValue: '2026-04-29T12:00:00Z' },
				{ name: 'metadata',  type: 'object', required: false, sampleValue: '{}' },
				{ name: 'value',     type: 'number', required: false, sampleValue: '42.0' },
			],
		},
		audit: {
			label: $uiText("ui.copy.audit_history" /* Audit history */, "Audit history"),
			fields: [
				{ name: 'action',     type: 'string', required: true,  sampleValue: 'UPDATE' },
				{ name: 'userId',     type: 'string', required: true,  sampleValue: 'user_123' },
				{ name: 'entityId',   type: 'string', required: false, sampleValue: 'entity_456' },
				{ name: 'entityType', type: 'string', required: false, sampleValue: 'order' },
				{ name: 'timestamp',  type: 'date',   required: true,  sampleValue: '2026-04-29T12:00:00Z' },
				{ name: 'details',    type: 'object', required: false, sampleValue: '{}' },
			],
		},
		empty: {
			label: $uiText("ui.copy.empty_collection" /* Empty collection */, "Empty collection"),
			fields: [],
		},
	});

	const TEMPLATE_ORDER = ['flexible', 'customer', 'eventlog', 'timeseries', 'audit', 'empty'];

	function applyTemplate(tplKey: string) {
		selectedTemplate = tplKey;
		const tpl = TEMPLATES[tplKey];
		if (!tpl) return;
		const idField = mkField({ name: '_id', type: 'objectId', required: false, sampleValue: 'ObjectId()' });
		if (tpl.fields.length === 0) {
			fields = [idField];
		} else {
			fields = [idField, ...tpl.fields.map((f) => mkField(f))];
		}
		selectedFieldIdx = null;
		// Auto-set timeseries type for timeseries template
		if (tplKey === 'timeseries') collectionType = 'timeseries';
	}

	// ── Field grid actions ───────────────────────────────────────────────

	function addField() {
		const newField = mkField();
		fields = [...fields, newField];
		selectedFieldIdx = fields.length - 1;
	}

	function removeField(idx: number) {
		if (fields[idx]?.name === '_id') return; // guard: _id is always present
		fields = fields.filter((_, i) => i !== idx);
		if (selectedFieldIdx !== null) {
			if (selectedFieldIdx === idx) selectedFieldIdx = null;
			else if (selectedFieldIdx > idx) selectedFieldIdx -= 1;
		}
	}

	function patchField<K extends keyof CollectionField>(idx: number, key: K, value: CollectionField[K]) {
		fields = fields.map((f, i) => (i === idx ? { ...f, [key]: value } : f));
	}

	const selectedField = $derived(selectedFieldIdx !== null ? fields[selectedFieldIdx] ?? null : null);
	const hasSelection  = $derived(selectedField !== null && selectedFieldIdx !== null);

	// ── Derived: command preview ─────────────────────────────────────────
	// 🔍 SEARCH: "collection command preview" — builds db.createCollection() JS string

	const commandPreview = $derived(buildCommandPreview());

	function buildCommandPreview(): string {
		const name = collectionName.trim() || '<collectionName>';

		// Collect non-_id fields for schema
		const schemaFields = fields.filter((f) => f.name && f.name !== '_id');
		const hasValidation = validationMode !== 'off' && schemaFields.length > 0;

		const opts: string[] = [];

		// Time series
		if (collectionType === 'timeseries') {
			const tsOpts: string[] = [];
			tsOpts.push(`    timeField: "${tsTimeField}"`);
			if (tsMetaField.trim()) tsOpts.push(`    metaField: "${tsMetaField}"`);
			tsOpts.push(`    granularity: "${tsGranularity}"`);
			if (tsExpireAfterSeconds.trim()) tsOpts.push(`    expireAfterSeconds: ${tsExpireAfterSeconds}`);
			opts.push(`  timeseries: {\n${tsOpts.join(',\n')}\n  }`);
		}

		// Capped
		if (collectionType === 'capped') {
			opts.push(`  capped: true`);
			const sizeBytes = (parseFloat(cappedSizeMb) || 10) * 1024 * 1024;
			opts.push(`  size: ${Math.round(sizeBytes)}`);
			if (cappedMaxDocs.trim()) opts.push(`  max: ${cappedMaxDocs}`);
		}

		// Validation
		if (hasValidation) {
			const required = schemaFields.filter((f) => f.required).map((f) => `"${f.name}"`);
			const props = schemaFields.map((f) => {
				const rules: string[] = [`bsonType: "${bsonType(f.type)}"`];
				if (f.minLength) rules.push(`minLength: ${f.minLength}`);
				if (f.maxLength) rules.push(`maxLength: ${f.maxLength}`);
				if (f.pattern)   rules.push(`pattern: "${f.pattern}"`);
				return `        ${f.name}: { ${rules.join(', ')} }`;
			});
			const schema: string[] = [
				`      bsonType: "object"`,
				...(required.length > 0 ? [`      required: [${required.join(', ')}]`] : []),
				`      properties: {\n${props.join(',\n')}\n      }`,
			];
			opts.push(`  validator: {\n    $jsonSchema: {\n${schema.join(',\n')}\n    }\n  }`);
			opts.push(`  validationAction: "${validationMode}"`);
		}

		if (opts.length === 0) return `db.createCollection("${name}")`;
		return `db.createCollection("${name}", {\n${opts.join(',\n')}\n})`;
	}

	function bsonType(t: FieldType): string {
		const MAP: Record<FieldType, string> = {
			string:   'string',
			number:   'double',
			int:      'int',
			long:     'long',
			decimal:  'decimal',
			bool:     'bool',
			date:     'date',
			object:   'object',
			array:    'array',
			objectId: 'objectId',
			mixed:    'mixed',
		};
		return MAP[t] ?? 'string';
	}

	// ── Derived: sample document ─────────────────────────────────────────
	// 🔍 SEARCH: "collection sample document" — JSON preview of a document

	const sampleDocument = $derived(buildSampleDocument());

	function buildSampleDocument(): string {
		const nonIdFields = fields.filter((f) => f.name && f.name !== '_id');
		const entries: string[] = ['  "_id": "ObjectId()"'];
		for (const f of nonIdFields) {
			const sample = f.sampleValue || defaultSample(f.type);
			const val = needsQuotes(f.type) ? `"${sample}"` : sample;
			entries.push(`  "${f.name}": ${val}`);
		}
		return `{\n${entries.join(',\n')}\n}`;
	}

	function defaultSample(t: FieldType): string {
		const MAP: Record<FieldType, string> = {
			string:   'value',
			number:   '42',
			int:      '1',
			long:     '1000000',
			decimal:  '3.14',
			bool:     'true',
			date:     '2026-04-29T12:00:00Z',
			object:   '{}',
			array:    '[]',
			objectId: 'ObjectId()',
			mixed:    'null',
		};
		return MAP[t] ?? 'null';
	}

	function needsQuotes(t: FieldType): boolean {
		return ['string', 'date', 'objectId'].includes(t);
	}

	// ── Validate + Submit ─────────────────────────────────────────────────
	// 🔍 SEARCH: "create collection submit" — calls db_create_collection backend command

	function validate(): string | null {
		const name = collectionName.trim();
		if (!name) return $uiText("ui.copy.collection_name_is_required" /* Collection name is required. */, "Collection name is required.");
		if (!/^[a-zA-Z_][a-zA-Z0-9_.$-]*$/.test(name)) return $uiText("ui.copy.collection_name_contains_invalid_characters" /* Collection name contains invalid characters. */, "Collection name contains invalid characters.");
		if (name.startsWith('system.')) return $uiText("ui.copy.collection_names_starting_with_system_are_reserved" /* Collection names starting with "system." are reserved. */, "Collection names starting with \"system.\" are reserved.");
		return null;
	}

	async function submit() {
		if (submitting) return;
		createError = '';
		const err = validate();
		if (err) { createError = err; return; }

		submitting = true;
		try {
			const result = await safeInvoke<{ ok: boolean; error?: string }>(
				'db_create_collection',
				{
					connectionId: dbId,
					collectionName: collectionName.trim(),
					command: commandPreview,
				},
				() => ({ ok: false, error: 'Backend unavailable' }),
			);
			if (!result || !result.ok) {
				createError = result?.error ?? 'Failed to create collection.';
				return;
			}
			onCreated(collectionName.trim());
			onClose();
		} finally {
			submitting = false;
		}
	}

	const isDisabled = $derived(!!validate() || submitting);

	// ── Field type options ────────────────────────────────────────────────
	const FIELD_TYPES: { value: FieldType; label: string }[] = $derived([
		{ value: 'string',   label: $uiText("ui.copy.string" /* string */, "string") },
		{ value: 'number',   label: $uiText("ui.copy.number" /* number */, "number") },
		{ value: 'int',      label: $uiText("ui.copy.int" /* int */, "int") },
		{ value: 'long',     label: $uiText("ui.copy.long" /* long */, "long") },
		{ value: 'decimal',  label: $uiText("ui.copy.decimal128" /* decimal128 */, "decimal128") },
		{ value: 'bool',     label: $uiText("ui.copy.boolean" /* boolean */, "boolean") },
		{ value: 'date',     label: $uiText("ui.db1hub.date" /* date */, "date") },
		{ value: 'object',   label: $uiText("ui.copy.object" /* object */, "object") },
		{ value: 'array',    label: $uiText("ui.copy.array" /* array */, "array") },
		{ value: 'objectId', label: $uiText("ui.db1hub.objectid" /* objectId */, "objectId") },
		{ value: 'mixed',    label: $uiText("ui.copy.mixed" /* mixed */, "mixed") },
	]);
</script>

<!-- 🔍 SEARCH: "create collection panel root" -->
<div class="flex flex-col h-full overflow-hidden bg-base-100">

	<!-- ── Header ──────────────────────────────────────────────────────── -->
	<div class="flex items-center justify-between px-5 py-3 border-b border-base-300 shrink-0">
		<div>
			<h2 class="text-sm font-semibold">{$uiText("ui.db1hub.create_collection" /* Create Collection */, "Create Collection")}</h2>
			<p class="text-xs opacity-50 mt-0.5">{dbLabel}</p>
		</div>
		<span class="text-xs opacity-40">{$uiText("ui.db1hub.mongodb" /* MongoDB */, "MongoDB")}</span>
	</div>

	<!-- ── Scrollable body ──────────────────────────────────────────────── -->
	<div class="flex-1 overflow-y-auto px-5 py-4 space-y-4">

		<!-- ── Identity panel ──────────────────────────────────────────── -->
		<div class="border border-base-300 rounded-lg p-4 space-y-3">
			<div class="grid grid-cols-2 gap-3">
				<label class="form-control">
					<span class="label-text text-xs mb-1">{$uiText("ui.db1hub.collection_name" /* Collection name */, "Collection name")} <span class="text-error">*</span></span>
					<input
						class="input input-sm input-bordered w-full"
						type="text"
						placeholder={$uiText("ui.db1hub.customers" /* customers */, "customers")}
						bind:value={collectionName}
						oninput={() => { if (createError) createError = ''; }}
					/>
				</label>

				<label class="form-control">
					<span class="label-text text-xs mb-1">{$uiText("ui.common.template", "Template")}</span>
					<select
						class="select select-sm select-bordered w-full"
						value={selectedTemplate}
						onchange={(e) => applyTemplate(e.currentTarget.value)}
					>
						{#each TEMPLATE_ORDER as key}
							<option value={key}>{TEMPLATES[key].label}</option>
						{/each}
					</select>
				</label>
			</div>

			{#if createError}
				<p class="text-error text-xs">{createError}</p>
			{/if}

			<p class="text-xs opacity-40">{$uiText("ui.db1hub.fields_are_optional_unless_validation_is_enabled" /* Fields are optional unless validation is enabled. */, "Fields are optional unless validation is enabled.")}</p>
		</div>

		<!-- ── Fields / Shape + Field Details ─────────────────────────── -->
		<div class="grid grid-cols-[1fr_260px] gap-3">

			<!-- Left: field grid -->
			<div class="border border-base-300 rounded-lg overflow-hidden">
				<div class="bg-base-200 px-3 py-2 flex items-center justify-between">
					<span class="text-xs font-medium">{$uiText("ui.db1hub.fields_shape" /* Fields / Shape */, "Fields / Shape")}</span>
					<button
						type="button"
						class="btn btn-ghost btn-xs text-xs"
						onclick={addField}
					>
						{$uiText("ui.db1hub.field_2" /* + Field */, "+ Field")}
					</button>
				</div>

				<div class="overflow-x-auto">
					<table class="table table-xs w-full">
						<thead>
							<tr class="bg-base-100">
								<th class="text-xs font-medium w-6">#</th>
								<th class="text-xs font-medium">{$uiText("ui.db1hub.field" /* Field */, "Field")}</th>
								<th class="text-xs font-medium">{$uiText("sortGroup.type", "Type")}</th>
								<th class="text-xs font-medium w-16">{$uiText("ui.common.required", "Required")}</th>
								<th class="w-8"></th>
							</tr>
						</thead>
						<tbody>
							{#each fields as field, i}
								<tr
									class="cursor-pointer"
									class:bg-primary={selectedFieldIdx === i}
									class:text-primary-content={selectedFieldIdx === i}
									onclick={() => selectedFieldIdx = i}
								>
									<td class="opacity-40 text-xs">{i + 1}</td>
									<td>
										{#if field.name === '_id'}
											<span class="font-mono text-xs opacity-60">{$uiText("ui.db1hub.id" /* _id */, "_id")}</span>
										{:else}
											<input
												class="input input-xs input-ghost w-full font-mono"
												class:input-bordered={selectedFieldIdx !== i}
												type="text"
												placeholder={$uiText("ui.db1hub.fieldname" /* fieldName */, "fieldName")}
												value={field.name}
												oninput={(e) => patchField(i, 'name', e.currentTarget.value)}
												onclick={(e) => e.stopPropagation()}
											/>
										{/if}
									</td>
									<td>
										{#if field.name === '_id'}
											<span class="font-mono text-xs opacity-50">{$uiText("ui.db1hub.objectid" /* objectId */, "objectId")}</span>
										{:else}
											<select
												class="select select-xs select-ghost w-full font-mono"
												class:select-bordered={selectedFieldIdx !== i}
												value={field.type}
												onchange={(e) => patchField(i, 'type', e.currentTarget.value as FieldType)}
												onclick={(e) => e.stopPropagation()}
											>
												{#each FIELD_TYPES as ft}
													<option value={ft.value}>{ft.label}</option>
												{/each}
											</select>
										{/if}
									</td>
									<td class="text-center">
										{#if field.name === '_id'}
											<span class="text-xs opacity-40">{$uiText("gs.menu.results.auto" /* Auto */, "Auto")}</span>
										{:else}
											<input
												type="checkbox"
												class="checkbox checkbox-xs"
												checked={field.required}
												onchange={(e) => patchField(i, 'required', e.currentTarget.checked)}
												onclick={(e) => e.stopPropagation()}
											/>
										{/if}
									</td>
									<td>
										{#if field.name !== '_id'}
											<button
												type="button"
												class="btn btn-ghost btn-xs opacity-30 hover:opacity-100 hover:text-error"
												onclick={(e) => { e.stopPropagation(); removeField(i); }}
												aria-label={$uiText("ui.db1hub.remove_field" /* Remove field */, "Remove field")}
											>✕</button>
										{/if}
									</td>
								</tr>
							{/each}
						</tbody>
					</table>
				</div>
			</div>

			<!-- Right: field details -->
			<div class="border border-base-300 rounded-lg overflow-hidden">
				<div class="bg-base-200 px-3 py-2">
					<span class="text-xs font-medium">{$uiText("ui.db1hub.field_details" /* Field Details */, "Field Details")}</span>
				</div>

				{#if hasSelection && selectedField && selectedFieldIdx !== null && selectedField.name !== '_id'}
					<div class="p-3 space-y-3">
						<label class="form-control">
							<span class="label-text text-xs mb-1">{$uiText("sortGroup.name", "Name")}</span>
							<input
								class="input input-sm input-bordered w-full font-mono"
								type="text"
								value={selectedField.name}
								oninput={(e) => patchField(selectedFieldIdx!, 'name', e.currentTarget.value)}
							/>
						</label>

						<label class="form-control">
							<span class="label-text text-xs mb-1">{$uiText("sortGroup.type", "Type")}</span>
							<select
								class="select select-sm select-bordered w-full"
								value={selectedField.type}
								onchange={(e) => patchField(selectedFieldIdx!, 'type', e.currentTarget.value as FieldType)}
							>
								{#each FIELD_TYPES as ft}
									<option value={ft.value}>{ft.label}</option>
								{/each}
							</select>
						</label>

						<div class="space-y-1.5">
							<label class="flex items-center gap-2 cursor-pointer">
								<input
									type="checkbox"
									class="checkbox checkbox-xs"
									checked={selectedField.required}
									onchange={(e) => patchField(selectedFieldIdx!, 'required', e.currentTarget.checked)}
								/>
								<span class="label-text text-xs">{$uiText("ui.common.required", "Required")}</span>
							</label>
							<label class="flex items-center gap-2 cursor-pointer">
								<input
									type="checkbox"
									class="checkbox checkbox-xs"
									checked={selectedField.uniqueIndex}
									onchange={(e) => patchField(selectedFieldIdx!, 'uniqueIndex', e.currentTarget.checked)}
								/>
								<span class="label-text text-xs">{$uiText("ui.db1hub.unique_index" /* Unique index */, "Unique index")}</span>
							</label>
							<label class="flex items-center gap-2 cursor-pointer">
								<input
									type="checkbox"
									class="checkbox checkbox-xs"
									checked={selectedField.allowNull}
									onchange={(e) => patchField(selectedFieldIdx!, 'allowNull', e.currentTarget.checked)}
								/>
								<span class="label-text text-xs">{$uiText("ui.db1hub.allow_null" /* Allow null */, "Allow null")}</span>
							</label>
						</div>

						{#if selectedField.type === 'string'}
							<div class="grid grid-cols-2 gap-2">
								<label class="form-control">
									<span class="label-text text-xs mb-1">{$uiText("ui.db1hub.min_length" /* Min length */, "Min length")}</span>
									<input
										class="input input-xs input-bordered w-full"
										type="number"
										min="0"
										value={selectedField.minLength}
										oninput={(e) => patchField(selectedFieldIdx!, 'minLength', e.currentTarget.value)}
										placeholder="—"
									/>
								</label>
								<label class="form-control">
									<span class="label-text text-xs mb-1">{$uiText("ui.db1hub.max_length" /* Max length */, "Max length")}</span>
									<input
										class="input input-xs input-bordered w-full"
										type="number"
										min="0"
										value={selectedField.maxLength}
										oninput={(e) => patchField(selectedFieldIdx!, 'maxLength', e.currentTarget.value)}
										placeholder="—"
									/>
								</label>
							</div>
							<label class="form-control">
								<span class="label-text text-xs mb-1">{$uiText("ui.db1hub.pattern_regex" /* Pattern (regex) */, "Pattern (regex)")}</span>
								<input
									class="input input-xs input-bordered w-full font-mono"
									type="text"
									value={selectedField.pattern}
									oninput={(e) => patchField(selectedFieldIdx!, 'pattern', e.currentTarget.value)}
									placeholder="^[a-z]+$"
								/>
							</label>
						{/if}

						<label class="form-control">
							<span class="label-text text-xs mb-1">{$uiText("ui.db1hub.description" /* Description */, "Description")}</span>
							<input
								class="input input-xs input-bordered w-full"
								type="text"
								value={selectedField.description}
								oninput={(e) => patchField(selectedFieldIdx!, 'description', e.currentTarget.value)}
								placeholder={$uiText("ui.db1hub.optional_note" /* Optional note */, "Optional note")}
							/>
						</label>
					</div>
				{:else if hasSelection && selectedField?.name === '_id'}
					<div class="p-3 text-xs opacity-50">{$uiText("ui.db1hub.id_is_managed_automatically_by_mongodb" /* _id is managed automatically by MongoDB. */, "_id is managed automatically by MongoDB.")}</div>
				{:else}
					<div class="p-3 text-xs opacity-40">{$uiText("ui.db1hub.select_a_field_to_edit_its_details" /* Select a field to edit its details. */, "Select a field to edit its details.")}</div>
				{/if}
			</div>
		</div>

		<!-- ── Collection Options ──────────────────────────────────────── -->
		<div class="border border-base-300 rounded-lg p-4 space-y-3">
			<p class="text-xs font-medium">{$uiText("ui.db1hub.collection_options" /* Collection Options */, "Collection Options")}</p>

			<!-- Type selector -->
			<div class="flex flex-col gap-1.5">
				<span class="text-xs opacity-60">{$uiText("sortGroup.type", "Type")}</span>
				<div class="flex gap-4 text-sm">
					{#each [['standard','Standard collection'],['timeseries','Time series collection'],['capped','Capped collection']] as [val, lbl]}
						<label class="flex items-center gap-2 cursor-pointer">
							<input
								type="radio"
								class="radio radio-xs"
								name="collection-type"
								value={val}
								checked={collectionType === val}
								onchange={() => { collectionType = val as CollectionType; }}
							/>
							<span class="text-xs">{lbl}</span>
						</label>
					{/each}
				</div>
			</div>

			<!-- Time series sub-options -->
			{#if collectionType === 'timeseries'}
				<div class="border border-base-300 rounded-md p-3 space-y-3 bg-base-50">
					<div class="grid grid-cols-2 gap-3">
						<label class="form-control">
							<span class="label-text text-xs mb-1">{$uiText("ui.db1hub.time_field" /* Time field */, "Time field")} <span class="text-error">*</span></span>
							<input class="input input-sm input-bordered w-full" type="text" bind:value={tsTimeField} placeholder={$uiText("ui.db1hub.timestamp" /* timestamp */, "timestamp")} />
						</label>
						<label class="form-control">
							<span class="label-text text-xs mb-1">{$uiText("ui.db1hub.metadata_field" /* Metadata field */, "Metadata field")}</span>
							<input class="input input-sm input-bordered w-full" type="text" bind:value={tsMetaField} placeholder={$uiText("ui.db1hub.metadata" /* metadata */, "metadata")} />
						</label>
						<label class="form-control">
							<span class="label-text text-xs mb-1">{$uiText("ui.db1hub.granularity" /* Granularity */, "Granularity")}</span>
							<select class="select select-sm select-bordered w-full" bind:value={tsGranularity}>
								<option value="seconds">{$uiText("ui.db1hub.seconds" /* Seconds */, "Seconds")}</option>
								<option value="minutes">{$uiText("ui.db1hub.minutes" /* Minutes */, "Minutes")}</option>
								<option value="hours">{$uiText("gs.recent.customHours", "Hours")}</option>
							</select>
						</label>
						<label class="form-control">
							<span class="label-text text-xs mb-1">{$uiText("ui.db1hub.expire_after_sec" /* Expire after (sec) */, "Expire after (sec)")}</span>
							<input class="input input-sm input-bordered w-full" type="number" min="0" bind:value={tsExpireAfterSeconds} placeholder={$uiText("ui.db1hub.optional" /* optional */, "optional")} />
						</label>
					</div>
				</div>
			{/if}

			<!-- Capped sub-options -->
			{#if collectionType === 'capped'}
				<div class="border border-base-300 rounded-md p-3 space-y-3 bg-base-50">
					<div class="grid grid-cols-2 gap-3">
						<label class="form-control">
							<span class="label-text text-xs mb-1">{$uiText("ui.db1hub.max_size_mb" /* Max size (MB) */, "Max size (MB)")} <span class="text-error">*</span></span>
							<input class="input input-sm input-bordered w-full" type="number" min="1" bind:value={cappedSizeMb} placeholder="10" />
						</label>
						<label class="form-control">
							<span class="label-text text-xs mb-1">{$uiText("ui.db1hub.max_documents" /* Max documents */, "Max documents")}</span>
							<input class="input input-sm input-bordered w-full" type="number" min="1" bind:value={cappedMaxDocs} placeholder={$uiText("ui.db1hub.optional" /* optional */, "optional")} />
						</label>
					</div>
				</div>
			{/if}

			<!-- Validation -->
			<div class="flex items-center gap-3">
				<span class="text-xs opacity-60">{$uiText("ui.db1hub.validation" /* Validation */, "Validation")}</span>
				<select class="select select-sm select-bordered" bind:value={validationMode}>
					<option value="off">{$uiText("diff.common.off", "Off")}</option>
					<option value="warn">{$uiText("ui.db1hub.warn_only" /* Warn only */, "Warn only")}</option>
					<option value="error">{$uiText("ui.db1hub.block_invalid_documents" /* Block invalid documents */, "Block invalid documents")}</option>
				</select>
				{#if validationMode !== 'off'}
					<span class="text-xs opacity-50">{$uiText("ui.db1hub.applies_to_fields_with_required_pattern_rules_above" /* Applies to fields with Required / pattern rules above */, "Applies to fields with Required / pattern rules above")}</span>
				{/if}
			</div>
		</div>

		<!-- ── Preview panel ───────────────────────────────────────────── -->
		<div class="grid grid-cols-2 gap-3">
			<!-- Sample document -->
			<div class="border border-base-300 rounded-lg overflow-hidden">
				<div class="bg-base-200 px-3 py-2">
					<span class="text-xs font-medium">{$uiText("ui.db1hub.sample_document" /* Sample Document */, "Sample Document")}</span>
				</div>
				<pre class="p-3 text-xs font-mono bg-base-100 overflow-x-auto text-base-content whitespace-pre-wrap">{sampleDocument}</pre>
			</div>

			<!-- Command preview -->
			<div class="border border-base-300 rounded-lg overflow-hidden">
				<div class="bg-base-200 px-3 py-2">
					<span class="text-xs font-medium">{$uiText("ui.db1hub.command_preview" /* Command Preview */, "Command Preview")}</span>
				</div>
				<pre class="p-3 text-xs font-mono bg-base-100 overflow-x-auto text-base-content whitespace-pre-wrap">{commandPreview}</pre>
			</div>
		</div>

	</div>

	<!-- ── Footer ──────────────────────────────────────────────────────── -->
	<div class="shrink-0 border-t border-base-300 px-5 py-3 flex items-center justify-between">
		<p class="text-xs opacity-40">
			{$uiText("ui.db1hub.only_collection_name_is_required_all_other_options_are" /* Only collection name is required. All other options are optional. */, "Only collection name is required. All other options are optional.")}
		</p>
		<div class="flex gap-2">
			<button type="button" class="btn btn-ghost btn-sm" onclick={onClose}>{$uiText("recent.cancel", "Cancel")}</button>
			<button
				type="button"
				class="btn btn-primary btn-sm"
				disabled={isDisabled}
				onclick={submit}
			>
				{#if submitting}
					<span class="loading loading-spinner loading-xs"></span> {$uiText("ui.db1hub.creating" /* Creating… */, "Creating…")}
				{:else}
					{$uiText("ui.db1hub.create_collection" /* Create Collection */, "Create Collection")}
				{/if}
			</button>
		</div>
	</div>
</div>
