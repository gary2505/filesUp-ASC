<!--
FILE: src/lib/db1hub/workspace/CreateTriggerPanel.svelte
PURPOSE: Modal drawer for CREATE TRIGGER on a SQLite table.
         Simple form + SQL body editor + live SQL preview + templates.
-->
<script lang="ts">
	import { uiMessage } from '$lib/features/languages/i18n';
	import { tFallback as uiText } from '$lib/features/languages/i18n';
	// 🔍 SEARCH: "CreateTriggerPanel"
	// CRITICAL for next agent:
	// 1) All state is local — parent provides dbId + tableName + columns + onClose + onCreated
	// 2) safeInvoke('db_query') executes the CREATE TRIGGER SQL
	// 3) previewSQL is fully $derived — never set manually
	// 4) SQLite: INSTEAD OF only valid for views — not shown here (table context only)
	// 5) UPDATE OF columns only relevant when event === 'UPDATE'

	import { safeInvoke } from '../system/ipc';

	const TIMING_OPTIONS = ['AFTER', 'BEFORE'] as const;
	const EVENT_OPTIONS  = ['INSERT', 'UPDATE', 'DELETE'] as const;

	type Timing = (typeof TIMING_OPTIONS)[number];
	type TriggerEvent  = (typeof EVENT_OPTIONS)[number];

	interface Props {
		dbId: string;
		tableName: string;
		columns: string[];
		onClose: () => void;
		onCreated: () => void;
	}
	let { dbId, tableName, columns, onClose, onCreated }: Props = $props();

	// ── Form state ────────────────────────────────────────────────────────
	let triggerName  = $state('');
	let timing       = $state<Timing>('AFTER');
	let event        = $state<TriggerEvent>('INSERT');
	let updateOfOn   = $state(false);
	let updateCols   = $state<string[]>([]);
	let whenOn       = $state(false);
	let whenExpr     = $state('');
	let body         = $state('BEGIN\n  -- write SQL statements here\nEND');
	let creating     = $state(false);
	let errorMsg     = $state<string | null>(null);

	// ── Auto-clear on event change ─────────────────────────────────────
	$effect(() => { if (event !== 'UPDATE') { updateOfOn = false; updateCols = []; } });
	$effect(() => { if (!whenOn) whenExpr = ''; });

	// ── Auto-name ─────────────────────────────────────────────────────
	let autoName = $derived(`trg_${tableName}_${timing.toLowerCase()}_${event.toLowerCase()}`);
	let nameEdited = $state(false);
	$effect(() => { if (!nameEdited) triggerName = autoName; });

	// ── NEW/OLD reference hints ────────────────────────────────────────
	let refHint = $derived.by(() => {
		if (event === 'INSERT') return 'Available: NEW.*';
		if (event === 'DELETE') return 'Available: OLD.*';
		return 'Available: OLD.*, NEW.*';
	});

	// ── UPDATE OF columns toggle ───────────────────────────────────────
	function toggleUpdateCol(col: string) {
		updateCols = updateCols.includes(col)
			? updateCols.filter((c) => c !== col)
			: [...updateCols, col];
	}

	// ── Live SQL preview ──────────────────────────────────────────────
	// 🔍 SEARCH: "create trigger SQL preview"
	const SAFE_ID = /^[A-Za-z_][A-Za-z0-9_]*$/;
	const qs = (s: string) => SAFE_ID.test(s) ? s : `"${s.replace(/"/g, '""')}"`;

	let previewSQL = $derived.by(() => {
		if (!triggerName.trim()) return '';
		const name    = triggerName.trim();
		const ofPart  = (updateOfOn && updateCols.length > 0)
			? ` OF ${updateCols.map(qs).join(', ')}`
			: '';
		const whenPart = (whenOn && whenExpr.trim()) ? `\nWHEN ${whenExpr.trim()}` : '';
		const bodyStr  = body.trim() || 'BEGIN\n  -- empty body\nEND';
		return `CREATE TRIGGER ${qs(name)}\n${timing} ${event}${ofPart} ON ${qs(tableName)}${whenPart}\n${bodyStr};`;
	});

	let canCreate = $derived(
		triggerName.trim().length > 0 &&
		body.trim().length > 0 &&
		(!whenOn || whenExpr.trim().length > 0) &&
		(!updateOfOn || updateCols.length > 0)
	);

	// ── Templates ─────────────────────────────────────────────────────
	// 🔍 SEARCH: "trigger templates"
	interface Template { label: string; timing: Timing; event: TriggerEvent; body: string; }
	let TEMPLATES = $derived.by((): Template[] => [
		{
			label: 'Audit insert',
			timing: 'AFTER', event: 'INSERT',
			body: `BEGIN\n  INSERT INTO audit_log (table_name, action, created_at)\n  VALUES ('${tableName}', 'INSERT', datetime('now'));\nEND`,
		},
		{
			label: 'Audit update',
			timing: 'AFTER', event: 'UPDATE',
			body: `BEGIN\n  INSERT INTO audit_log (table_name, action, created_at)\n  VALUES ('${tableName}', 'UPDATE', datetime('now'));\nEND`,
		},
		{
			label: 'Audit delete',
			timing: 'AFTER', event: 'DELETE',
			body: `BEGIN\n  INSERT INTO audit_log (table_name, action, created_at)\n  VALUES ('${tableName}', 'DELETE', datetime('now'));\nEND`,
		},
		{
			label: 'Set updated_at',
			timing: 'AFTER', event: 'UPDATE',
			body: `BEGIN\n  UPDATE ${qs(tableName)}\n  SET updated_at = datetime('now')\n  WHERE id = NEW.id;\nEND`,
		},
		{
			label: 'Prevent delete',
			timing: 'BEFORE', event: 'DELETE',
			body: `BEGIN\n  SELECT RAISE(ABORT, 'Delete not allowed on ${tableName}');\nEND`,
		},
	]);

	let selectedTemplate = $state('');

	function applyTemplate(label: string) {
		const t = TEMPLATES.find((x) => x.label === label);
		if (!t) return;
		timing = t.timing;
		event  = t.event;
		body   = t.body;
		selectedTemplate = '';
	}

	// ── Execute ───────────────────────────────────────────────────────
	// 🔍 SEARCH: "create trigger execute"
	async function create() {
		if (!canCreate || creating) return;
		creating = true;
		errorMsg = null;
		const result = await safeInvoke<unknown | null>(
			'db_query',
			{ connectionId: dbId, sql: previewSQL },
			() => null
		);
		creating = false;
		if (result !== null) {
			onCreated();
			onClose();
		} else {
			errorMsg = uiMessage("ui.copy.failed_to_create_trigger_check_the_sql_preview_for_errors" /* Failed to create trigger — check the SQL preview for errors. */, "Failed to create trigger — check the SQL preview for errors.");
		}
	}

	// 🔍 SEARCH: "CreateTriggerPanel drag" — translate-based drag so initial centering is preserved
	let dragX = $state(0), dragY = $state(0);
	let _dragging = false, _sx = 0, _sy = 0, _sdx = 0, _sdy = 0;
	function dragStart(e: PointerEvent) {
		// 🔍 SEARCH: "trigger popup drag guard" — skip capture if the event came from a button (e.g. the X close button)
		if ((e.target as HTMLElement).closest('button')) return;
		_dragging = true; _sx = e.clientX; _sy = e.clientY; _sdx = dragX; _sdy = dragY;
		(e.currentTarget as HTMLElement).setPointerCapture(e.pointerId);
	}
	function dragMove(e: PointerEvent) {
		if (!_dragging) return;
		dragX = _sdx + (e.clientX - _sx);
		dragY = _sdy + (e.clientY - _sy);
	}
	function dragEnd() { _dragging = false; }

	// 🔍 SEARCH: "CreateTriggerPanel close guard" | "trigger popup x close" - keep modal close button independent from drag/backdrop handlers
	// CRITICAL for next agent:
	// 1) The header is draggable, so the X button must stop pointerdown before it bubbles into dragStart().
	// 2) The modal shell must stop click bubbling so inner clicks never reach the backdrop close guard.
	// 3) Do-not-break rule: backdrop click and Escape must still close the popup exactly as before.
	function stopEvent(event: Event): void {
		event.stopPropagation();
	}

	function stopPointerEvent(event: PointerEvent): void {
		event.stopPropagation();
	}
</script>

<!-- 🔍 SEARCH: "CreateTriggerPanel backdrop" -->
<svelte:window onkeydown={(e) => { if (e.key === 'Escape') onClose(); }} />
<!-- svelte-ignore a11y_click_events_have_key_events -->
<!-- svelte-ignore a11y_no_static_element_interactions -->
<div
	class="fixed inset-0 z-50 flex items-center justify-center bg-black/40 backdrop-blur-sm"
	onclick={(e) => { if (e.target === e.currentTarget) onClose(); }}
>
	<div
		class="relative bg-base-100 border border-base-300 rounded-xl shadow-2xl w-full max-w-2xl max-h-[96vh] flex flex-col overflow-hidden"
		style="transform:translate({dragX}px,{dragY}px)"
		onclick={stopEvent}
		role="dialog"
		tabindex="-1"
		aria-modal="true"
		aria-label={$uiText("ui.db1hub.create_trigger_2" /* Create Trigger */, "Create Trigger")}
	>
		<!-- ── Header ────────────────────────────────────────────────── -->
		<!-- svelte-ignore a11y_no_static_element_interactions -->
		<div
			class="flex items-start justify-between px-5 pt-4 pb-2 border-b border-base-300 shrink-0 cursor-move select-none"
			onpointerdown={dragStart}
			onpointermove={dragMove}
			onpointerup={dragEnd}
		>
			<div>
				<h2 class="text-sm font-semibold">{$uiText("ui.db1hub.create_trigger_2" /* Create Trigger */, "Create Trigger")}</h2>
				<div class="flex items-center gap-2 mt-0.5 text-xs opacity-50">
					<span>{$uiText("ui.db1hub.table" /* Table: */, "Table:")} <span class="font-mono">{tableName}</span></span>
					<span>·</span>
					<span>{$uiText("ui.db1hub.sqlite" /* SQLite */, "SQLite")}</span>
				</div>
			</div>
			<button class="btn btn-ghost btn-xs px-1" type="button" onpointerdown={stopPointerEvent} onclick={(e) => { e.stopPropagation(); onClose(); }} aria-label={$uiText("gs.close" /* Close */, "Close")}>
				<svg class="w-4 h-4" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2.5" aria-hidden="true"><path d="M18 6L6 18M6 6l12 12"/></svg>
			</button>
		</div>

		<!-- ── Scrollable body ──────────────────────────────────────── -->
		<div class="flex-1 overflow-y-auto px-5 py-4 space-y-5">

			<!-- ── Trigger name ───────────────────────────────────── -->
			<div class="space-y-1.5">
				<label class="text-xs font-medium" for="trg-name">{$uiText("ui.db1hub.trigger_name" /* Trigger name */, "Trigger name")}</label>
				<input
					id="trg-name"
					class="input input-sm input-bordered w-full font-mono text-xs"
					type="text"
					bind:value={triggerName}
					oninput={() => (nameEdited = triggerName !== autoName)}
				/>
				{#if nameEdited && autoName && triggerName !== autoName}
					<button
						class="text-xs text-primary hover:underline"
						onclick={() => { nameEdited = false; triggerName = autoName; }}
					>{$uiText("ui.copy.reset_to_auto_name" /* ↩ Reset to auto-name: {value1} */, "↩ Reset to auto-name: {value1}", { value1: (autoName) })}</button>
				{/if}
			</div>

			<!-- ── Timing + Event ─────────────────────────────────── -->
			<div class="space-y-2">
				<div class="text-xs font-medium">{$uiText("ui.db1hub.when_should_it_run" /* When should it run? */, "When should it run?")}</div>
				<div class="flex items-center gap-4 flex-wrap">
					<div class="flex items-center gap-2">
						<span class="text-xs opacity-60">{$uiText("ui.db1hub.timing" /* Timing */, "Timing")}</span>
						{#each TIMING_OPTIONS as t}
							<label class="flex items-center gap-1 text-xs cursor-pointer">
								<input
									type="radio"
									class="radio radio-xs"
									name="trg-timing"
									checked={timing === t}
									onchange={() => (timing = t)}
								/>
								{t}
							</label>
						{/each}
					</div>
					<div class="flex items-center gap-2">
						<span class="text-xs opacity-60">{$uiText("ui.db1hub.event" /* Event */, "Event")}</span>
						{#each EVENT_OPTIONS as ev}
							<label class="flex items-center gap-1 text-xs cursor-pointer">
								<input
									type="radio"
									class="radio radio-xs"
									name="trg-event"
									checked={event === ev}
									onchange={() => (event = ev)}
								/>
								{ev}
							</label>
						{/each}
					</div>
				</div>
			</div>

			<!-- ── UPDATE OF specific columns ────────────────────── -->
			{#if event === 'UPDATE'}
				<div class="space-y-1.5">
					<label class="flex items-center gap-2 text-xs cursor-pointer">
						<input type="checkbox" class="checkbox checkbox-xs" bind:checked={updateOfOn} />
						{$uiText("ui.db1hub.only_run_when_specific_columns_are_updated" /* Only run when specific columns are updated */, "Only run when specific columns are updated")}
					</label>
					{#if updateOfOn}
						<div class="pl-5 flex flex-wrap gap-2">
							{#each columns as col}
								<label class="flex items-center gap-1 text-xs cursor-pointer badge badge-ghost px-2 py-1 {updateCols.includes(col) ? 'badge-primary' : ''}">
									<input
										type="checkbox"
										class="hidden"
										checked={updateCols.includes(col)}
										onchange={() => toggleUpdateCol(col)}
									/>
									{col}
								</label>
							{/each}
						</div>
						{#if updateCols.length === 0}
							<p class="text-xs text-warning pl-5">{$uiText("ui.db1hub.select_at_least_one_column" /* Select at least one column. */, "Select at least one column.")}</p>
						{/if}
					{/if}
				</div>
			{/if}

			<!-- ── WHEN condition ─────────────────────────────────── -->
			<div class="space-y-1.5">
				<label class="flex items-center gap-2 text-xs cursor-pointer">
					<input type="checkbox" class="checkbox checkbox-xs" bind:checked={whenOn} />
					{$uiText("ui.db1hub.add_when_condition" /* Add WHEN condition */, "Add WHEN condition")}
				</label>
				{#if whenOn}
					<input
						class="input input-sm input-bordered w-full font-mono text-xs"
						type="text"
						placeholder={$uiText("ui.db1hub.e_g_new_email_is_not_null" /* e.g. NEW.email IS NOT NULL */, "e.g. NEW.email IS NOT NULL")}
						bind:value={whenExpr}
						aria-label={$uiText("ui.db1hub.when_condition" /* WHEN condition */, "WHEN condition")}
					/>
					{#if !whenExpr.trim()}
						<p class="text-xs text-warning">{$uiText("ui.db1hub.enter_a_when_condition" /* Enter a WHEN condition. */, "Enter a WHEN condition.")}</p>
					{/if}
					<p class="text-xs opacity-40">{refHint}</p>
				{/if}
			</div>

			<!-- ── Template picker ────────────────────────────────── -->
			<div class="flex items-center gap-2">
				<span class="text-xs opacity-60 shrink-0">{$uiText("ui.db1hub.template" /* Template: */, "Template:")}</span>
				<select
					class="select select-sm select-bordered text-xs flex-1 max-w-xs"
					bind:value={selectedTemplate}
					onchange={() => { if (selectedTemplate) applyTemplate(selectedTemplate); }}
				>
					<option value="">{$uiText("ui.db1hub.choose_template" /* Choose template… */, "Choose template…")}</option>
					{#each TEMPLATES as t}
						<option value={t.label}>{t.label}</option>
					{/each}
				</select>
			</div>

			<!-- ── Trigger body ───────────────────────────────────── -->
			<div class="space-y-1.5">
				<div class="flex items-center justify-between">
					<div class="text-xs font-medium">{$uiText("ui.db1hub.trigger_body" /* Trigger body */, "Trigger body")}</div>
					<span class="text-xs opacity-40">{refHint}</span>
				</div>
				<textarea
					class="textarea textarea-bordered w-full font-mono text-xs leading-relaxed resize-none"
					rows="7"
					spellcheck="false"
					bind:value={body}
					aria-label={$uiText("ui.db1hub.trigger_body_sql" /* Trigger body SQL */, "Trigger body SQL")}
				></textarea>
			</div>

			<!-- ── SQL Preview ────────────────────────────────────── -->
			<div class="space-y-1.5">
				<div class="text-xs font-medium">{$uiText("ui.common.sql_preview", "SQL Preview")}</div>
				{#if previewSQL}
					<pre class="bg-base-200 rounded-lg p-3 font-mono text-xs whitespace-pre-wrap text-base-content/80 leading-relaxed">{previewSQL}</pre>
				{:else}
					<div class="bg-base-200 rounded-lg p-3 text-xs opacity-30 italic">{$uiText("ui.db1hub.fill_in_the_trigger_name_to_see_sql" /* Fill in the trigger name to see SQL… */, "Fill in the trigger name to see SQL…")}</div>
				{/if}
			</div>

			{#if errorMsg}
				<div class="alert alert-error text-xs py-2">{errorMsg}</div>
			{/if}
		</div>

		<!-- ── Footer ───────────────────────────────────────────────── -->
		<div class="flex items-center justify-end gap-2 px-5 py-3 border-t border-base-300 shrink-0 bg-base-200">
			<button class="btn btn-ghost btn-sm" onclick={onClose}>{$uiText("recent.cancel", "Cancel")}</button>
			<button
				class="btn btn-primary btn-sm gap-1"
				onclick={create}
				disabled={!canCreate || creating}
				title={canCreate ? $uiText("ui.db1hub.create_trigger_2" /* Create Trigger */, "Create Trigger") : $uiText("ui.copy.fill_in_required_fields" /* Fill in required fields */, "Fill in required fields")}
			>
				{#if creating}
					<span class="loading loading-spinner loading-xs"></span> {$uiText("ui.db1hub.creating" /* Creating… */, "Creating…")}
				{:else}
					{$uiText("ui.db1hub.create_trigger_2" /* Create Trigger */, "Create Trigger")}
				{/if}
			</button>
		</div>
	</div>
</div>
