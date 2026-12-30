<!--
FILE: src/lib/db1hub/connection-hub/mysql-connection-modal.svelte
USED BY: connection-hub/AddConnectionModal.svelte
PURPOSE: MySQL-specific connection dialog.
  Local mode:  localhost:3306 — username + password only.
  Remote mode: server address + username + password.
  Step 4 (after successful test): SHOW DATABASES → pick database, then Connect.
TRIGGER: Rendered by AddConnectionModal when selectedProviderId === 'mysql'
EVENT FLOW: UI → buildProfile → addConnection → keyring_set → ensureConnectionOpen
CRITICAL:
  1) Port 3306 hardcoded locally — only exposed in Advanced
  2) Database is optional at connect time; resolved via SHOW DATABASES after successful test
  3) safeInvoke only — never raw invoke
  4) Step flow: credentials → test → pick database → connect
====================================================================
-->
<script lang="ts">
	import { tFallback as uiText } from '$lib/features/languages/i18n';
	// 🔍 SEARCH: "mysql modal state" | "local remote mode" | "step flow"
	// CRITICAL for next agent:
	// 1) steps: 'credentials' → 'pick-database' (after successful test)
	// 2) Local always uses host='localhost', port=3306
	// 3) database is stored in advancedDatabase; picked via SHOW DATABASES after test
	import {
		addConnection,
		setActiveConnection,
		ensureConnectionOpen
	} from './connection-hub.service';
	import { safeInvoke } from '../system/ipc';
	import { slide } from 'svelte/transition';
	import { llog } from '$lib/system/logging/llog';

	type Mode = 'local' | 'remote';
	type TestStatus = 'idle' | 'testing' | 'ok' | 'fail';
	type Step = 'credentials' | 'pick-database';
	type SslMode = 'auto' | 'disabled' | 'required';

	interface Props {
		onClose: () => void;
	}

	let { onClose }: Props = $props();

	let mode = $state<Mode>('local');
	let step = $state<Step>('credentials');

	// Credentials step
	let serverAddress = $state('');
	let username = $state('root');
	let password = $state('');
	let displayName = $state('');
	let advancedOpen = $state(false);
	let advancedPort = $state(3306);
	let advancedDatabase = $state('');
	let advancedSsl = $state<SslMode>('auto');

	// Pick-database step
	let databases = $state<string[]>([]);
	let selectedDatabase = $state('');
	let dbLoadError = $state('');

	// Status
	let error = $state('');
	let testStatus = $state<TestStatus>('idle');
	let submitting = $state(false);

	// 🔍 SEARCH: "mysql dialog drag" - draggable dialog, same pattern as mssql modal
	let dialogOffsetX = $state(0);
	let dialogOffsetY = $state(0);
	let dragActive = $state(false);
	let dragStartPointerX = 0;
	let dragStartPointerY = 0;
	let dragStartOffsetX = 0;
	let dragStartOffsetY = 0;

	function onDialogHeaderPointerDown(e: PointerEvent) {
		if (e.button !== 0) return;
		const target = e.target as HTMLElement | null;
		if (target?.closest('button,input,select,textarea,a,label')) return;
		dragActive = true;
		dragStartPointerX = e.clientX;
		dragStartPointerY = e.clientY;
		dragStartOffsetX = dialogOffsetX;
		dragStartOffsetY = dialogOffsetY;
	}

	function onWindowPointerMove(e: PointerEvent) {
		if (!dragActive) return;
		dialogOffsetX = dragStartOffsetX + (e.clientX - dragStartPointerX);
		dialogOffsetY = dragStartOffsetY + (e.clientY - dragStartPointerY);
	}

	function onWindowPointerUp() {
		dragActive = false;
	}

	function onWindowKeydown(e: KeyboardEvent) {
		if (e.key === 'Escape') {
			e.preventDefault();
			onClose();
		}
	}

	function markDirty() {
		if (error) error = '';
		if (testStatus !== 'idle') testStatus = 'idle';
	}

	function switchMode(m: Mode) {
		mode = m;
		markDirty();
		if (step === 'pick-database') step = 'credentials';
	}

	function currentHost(): string {
		return mode === 'local' ? 'localhost' : serverAddress.trim();
	}

	function currentPort(): number {
		return advancedPort || 3306;
	}

	function validate(): string | null {
		if (mode === 'remote' && !serverAddress.trim()) return $uiText("ui.copy.server_address_is_required" /* Server address is required. */, "Server address is required.");
		if (!username.trim()) return $uiText("ui.copy.username_is_required" /* Username is required. */, "Username is required.");
		return null;
	}

	let isTestDisabled = $derived(!!validate() || testStatus === 'testing');
	let isConnectDisabled = $derived(submitting);

	// 🔍 SEARCH: "mysql build profile" - host + port + optional database; ssl from advancedSsl
	function buildProfile(database?: string) {
		const host = currentHost();
		const port = currentPort();
		const db = (database ?? advancedDatabase.trim()) || '';
		const name = displayName.trim() || (mode === 'local' ? `MySQL (localhost)` : host);
		return {
			label: name,
			driver: 'mysql',
			host,
			port,
			database: db,
			username: username.trim(),
			sslMode: advancedSsl,
		};
	}

	// 🔍 SEARCH: "mysql test connection" | "SHOW DATABASES"
	// CRITICAL for next agent:
	// 1) On success, invoke db_query('SHOW DATABASES') to populate the database picker
	// 2) Temp connection is used only for SHOW DATABASES then discarded — real connection uses selectedDatabase
	// 3) db_query errors → testStatus = 'fail', stay on credentials step
	async function testConnection() {
		const err = validate();
		if (err) { error = err; return; }
		error = '';
		testStatus = 'testing';

		const tempProfile = buildProfile();
		const tempConn = addConnection({ ...tempProfile, label: `__mysql_test_${Date.now()}` });

		try {
			await safeInvoke('keyring_set', { username: tempConn.id, secret: password }, () => undefined);

			const result = await safeInvoke<{ rows: string[][] } | null>(
				'db_query',
				{ connectionId: tempConn.id, sql: 'SHOW DATABASES' },
				() => null
			);

			if (!result) {
				testStatus = 'fail';
				return;
			}

			// Extract database names from rows (each row is [dbName])
			const dbList = (result.rows ?? [])
				.map((r) => r[0])
				.filter(Boolean)
				.filter((d) => !['information_schema', 'performance_schema', 'mysql', 'sys'].includes(d));

			databases = dbList.length > 0 ? dbList : (result.rows ?? []).map((r) => r[0]).filter(Boolean);
			selectedDatabase = databases[0] ?? '';
			dbLoadError = databases.length === 0 ? 'No databases found.' : '';
			testStatus = 'ok';
			step = 'pick-database';
		} catch {
			testStatus = 'fail';
		} finally {
			// Clean up temp connection
			await safeInvoke('db_disconnect', { connectionId: tempConn.id }, () => undefined);
		}
	}

	// 🔍 SEARCH: "mysql submit connect" - keyring_set + ensureConnectionOpen, same pattern as mssql
	// CRITICAL for next agent:
	// 1) selectedDatabase from picker used as final database
	// 2) onClose() fires before ensureConnectionOpen to dismiss dialog immediately
	// 3) password stored in OS keyring by connection id — never in plain store
	async function submit() {
		if (submitting) return;
		error = '';
		const db = step === 'pick-database' ? selectedDatabase : (advancedDatabase.trim());
		const created = addConnection(buildProfile(db));
		setActiveConnection(created.id);
		onClose();

		submitting = true;
		try {
			await safeInvoke('keyring_set', { username: created.id, secret: password }, () => undefined);
			await ensureConnectionOpen({ ...created, username: created.username ?? '' });
		} finally {
			submitting = false;
		}
	}

	function goBack() {
		step = 'credentials';
		testStatus = 'idle';
		error = '';
	}
</script>

<svelte:window
	onkeydown={onWindowKeydown}
	onpointermove={onWindowPointerMove}
	onpointerup={onWindowPointerUp}
/>

<div
	class="fixed inset-0 z-75 bg-black/50 flex items-center justify-center"
	role="dialog"
	aria-modal="true"
	aria-label={$uiText("ui.db1hub.connect_to_mysql" /* Connect to MySQL */, "Connect to MySQL")}
>
	<div
		class="absolute inset-0"
		role="button"
		tabindex="-1"
		onclick={onClose}
		onkeydown={(e) => e.key === 'Escape' && onClose()}
	></div>

	<div
		class="relative self-start mt-[10vh] bg-base-100 rounded-xl shadow-2xl w-[440px] max-w-[95vw] p-5 max-h-[88vh] overflow-y-auto"
		style={`transform: translate(${dialogOffsetX}px, ${dialogOffsetY}px);`}
	>
		<!-- Header — draggable -->
		<div class="flex items-start justify-between mb-4 select-none">
			<button
				type="button"
				class="flex-1 text-left bg-transparent border-0 p-0"
				class:cursor-grabbing={dragActive}
				class:cursor-move={!dragActive}
				onpointerdown={onDialogHeaderPointerDown}
				aria-label={$uiText("ui.db1hub.drag_connect_dialog" /* Drag connect dialog */, "Drag connect dialog")}
			>
				<div class="flex items-center gap-2 mb-0.5">
					<span class="text-lg" aria-hidden="true">🐬</span>
					<h2 class="text-base font-semibold">{$uiText("ui.db1hub.connect_to_mysql" /* Connect to MySQL */, "Connect to MySQL")}</h2>
				</div>
			</button>
			<button class="btn btn-ghost btn-xs shrink-0 mt-0.5" type="button" onclick={onClose} aria-label={$uiText("gs.close" /* Close */, "Close")}>✕</button>
		</div>

		{#if step === 'credentials'}
			<!-- Step 1: Mode toggle + credentials -->

			<!-- Local / Remote toggle -->
			<!-- 🔍 SEARCH: "mysql mode toggle" - switches form between local and remote -->
			<div class="grid grid-cols-2 rounded-lg bg-base-200 p-1 mb-5 gap-1">
				<button
					type="button"
					class={`rounded-md px-3 py-2 text-sm font-medium transition-colors ${mode === 'local' ? 'bg-base-100 shadow-sm text-base-content' : 'text-base-content/50'}`}
					onclick={() => switchMode('local')}
				>
					{$uiText("ui.db1hub.this_computer" /* This computer */, "This computer")}
				</button>
				<button
					type="button"
					class={`rounded-md px-3 py-2 text-sm font-medium transition-colors ${mode === 'remote' ? 'bg-base-100 shadow-sm text-base-content' : 'text-base-content/50'}`}
					onclick={() => switchMode('remote')}
				>
					{$uiText("ui.db1hub.remote_server" /* Remote server */, "Remote server")}
				</button>
			</div>

			<form onsubmit={(e) => { e.preventDefault(); void testConnection(); }} class="flex flex-col gap-4">

				<!-- 🔍 SEARCH: "mysql credential fields" - remote adds server address; local hides it -->
				<div class="space-y-3">
					{#if mode === 'remote'}
						<label class="form-control">
							<span class="label-text text-xs mb-1">{$uiText("ui.db1hub.server_address" /* Server address */, "Server address")}</span>
							<input
								class="input input-sm input-bordered w-full"
								type="text"
								bind:value={serverAddress}
								oninput={markDirty}
								placeholder={$uiText("ui.db1hub.192_168_1_50_or_mysql_company_com" /* 192.168.1.50 or mysql.company.com */, "192.168.1.50 or mysql.company.com")}
								autocomplete="off"
							/>
						</label>
					{/if}

					<label class="form-control">
						<span class="label-text text-xs mb-1">{$uiText("ui.common.username", "Username")}</span>
						<input
							class="input input-sm input-bordered w-full"
							type="text"
							bind:value={username}
							oninput={markDirty}
							placeholder={$uiText("ui.db1hub.root" /* root */, "root")}
							autocomplete="username"
						/>
					</label>

					<label class="form-control">
						<span class="label-text text-xs mb-1">{$uiText("ui.common.password", "Password")}</span>
						<input
							class="input input-sm input-bordered w-full"
							type="password"
							bind:value={password}
							oninput={markDirty}
							placeholder="••••••••"
							autocomplete="current-password"
						/>
					</label>
				</div>

				<!-- Connection hint -->
				<div class="flex items-center gap-2 px-3 py-2 rounded-lg bg-base-200 text-xs text-base-content/60">
					<svg class="w-3.5 h-3.5 shrink-0" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2" aria-hidden="true">
						<circle cx="12" cy="12" r="10"/><path d="M12 8v4m0 4h.01"/>
					</svg>
					<span>{mode === 'local' ? $uiText("ui.copy.uses_localhost_3306" /* Uses localhost:3306 */, "Uses localhost:3306") : $uiText("ui.copy.uses_default_mysql_port_3306" /* Uses default MySQL port 3306 */, "Uses default MySQL port 3306")}</span>
				</div>

				<!-- Display name -->
				<label class="form-control">
					<span class="label-text text-xs mb-1">{$uiText("ui.common.display_name", "Display name")} <span class="opacity-40">{$uiText("ui.common.optional", "(optional)")}</span></span>
					<input
						class="input input-sm input-bordered w-full"
						type="text"
						bind:value={displayName}
						oninput={markDirty}
						placeholder={mode === 'local' ? $uiText("ui.copy.mysql_localhost" /* MySQL (localhost) */, "MySQL (localhost)") : (serverAddress || $uiText("ui.copy.mysql" /* MySQL */, "MySQL"))}
					/>
				</label>

				<!-- Advanced options -->
				<!-- 🔍 SEARCH: "mysql advanced options" - port / database / ssl, collapsed by default -->
				<div class="border border-base-300 rounded-lg overflow-hidden">
					<button
						type="button"
						class="w-full flex items-center justify-between px-3 py-2 text-xs font-medium hover:bg-base-200 transition-colors"
						onclick={() => (advancedOpen = !advancedOpen)}
					>
						<span>{$uiText("ui.common.advanced_options", "Advanced options")}</span>
						<span class="opacity-50 text-[10px]">{advancedOpen ? '▴' : '▾'}</span>
					</button>
					{#if advancedOpen}
						<div class="px-3 pb-3 pt-3 border-t border-base-300 space-y-3" transition:slide={{ duration: 150 }}>
							<div class="grid grid-cols-2 gap-3">
								<label class="form-control">
									<span class="label-text text-xs mb-1">{$uiText("ui.common.port", "Port")}</span>
									<input
										class="input input-sm input-bordered w-full"
										type="number"
										min="1"
										max="65535"
										bind:value={advancedPort}
										oninput={markDirty}
									/>
								</label>
								<label class="form-control">
									<span class="label-text text-xs mb-1">{$uiText("p0.label.database", "Database")} <span class="opacity-40">{$uiText("ui.common.optional", "(optional)")}</span></span>
									<input
										class="input input-sm input-bordered w-full"
										type="text"
										bind:value={advancedDatabase}
										oninput={markDirty}
										placeholder={$uiText("ui.db1hub.skip_to_pick_after_test" /* Skip to pick after test */, "Skip to pick after test")}
									/>
								</label>
							</div>
							<label class="form-control">
								<span class="label-text text-xs mb-1">SSL</span>
								<select
									class="select select-sm select-bordered w-full"
									bind:value={advancedSsl}
									onchange={markDirty}
								>
									<option value="auto">{$uiText("gs.menu.results.auto" /* Auto */, "Auto")}</option>
									<option value="disabled">{$uiText("system.disabled", "Disabled")}</option>
									<option value="required">{$uiText("ui.common.required", "Required")}</option>
								</select>
							</label>
						</div>
					{/if}
				</div>

				<!-- Error / test feedback -->
				{#if error}
					<p class="text-error text-xs">{error}</p>
				{:else if testStatus === 'fail'}
					<p class="text-error text-xs">
						{$uiText("ui.db1hub.could_not_connect_check_credentials" /* ✗ Could not connect. Check credentials. */, "✗ Could not connect. Check credentials.")}
						{#if !advancedOpen}
							<button
								type="button"
								class="underline ml-1 hover:no-underline"
								onclick={() => (advancedOpen = true)}
							>{$uiText("ui.common.advanced_options", "Advanced options")}</button>
						{/if}
					</p>
				{/if}

				<!-- Footer -->
				<div class="flex items-center justify-between mt-1 gap-2">
					<button
						type="submit"
						class="btn btn-outline btn-sm"
						disabled={isTestDisabled}
					>
						{#if testStatus === 'testing'}
							<span class="loading loading-spinner loading-xs"></span> {$uiText("ui.common.testing" /* Testing… */, "Testing…")}
						{:else}
							{$uiText("ui.copy.test_pick_database" /* Test & pick database */, "Test & pick database")}
						{/if}
					</button>

					<div class="flex gap-2">
						<button type="button" class="btn btn-ghost btn-sm" onclick={onClose}>{$uiText("recent.cancel", "Cancel")}</button>
						<button
							type="button"
							class="btn btn-primary btn-sm"
							disabled={isConnectDisabled || !!validate()}
							onclick={submit}
						>
							{$uiText("ui.common.connect", "Connect")}
						</button>
					</div>
				</div>
			</form>

		{:else}
			<!-- Step 2: Pick database -->
			<!-- 🔍 SEARCH: "mysql pick database" - populated via SHOW DATABASES after successful test -->
			<!-- CRITICAL for next agent: databases list comes from testConnection(); selectedDatabase drives buildProfile() -->

			<div class="mb-4 flex items-center gap-2">
				<button type="button" class="btn btn-ghost btn-xs" onclick={goBack} aria-label={$uiText("ui.db1hub.back_to_credentials" /* Back to credentials */, "Back to credentials")}>{$uiText("ui.common.back_arrow", "← Back")}</button>
				<p class="text-xs text-base-content/50">{$uiText("ui.db1hub.connected_to" /* Connected to */, "Connected to")} <span class="font-mono text-base-content/70">{currentHost()}:{currentPort()}</span></p>
			</div>

			<div class="flex flex-col gap-4">
				<div>
					<p class="text-sm font-medium mb-3">{$uiText("ui.db1hub.choose_database" /* Choose database */, "Choose database")}</p>

					{#if dbLoadError}
						<p class="text-error text-xs">{dbLoadError}</p>
					{:else}
						<div class="space-y-1.5 max-h-56 overflow-y-auto pr-1">
							{#each databases as db (db)}
								<button
									type="button"
									class={`w-full rounded-lg border px-3 py-2.5 text-left text-sm transition-colors ${selectedDatabase === db ? 'border-primary bg-primary/5 font-medium' : 'border-base-300 hover:bg-base-200'}`}
									onclick={() => (selectedDatabase = db)}
								>
									<div class="flex items-center gap-2">
										<div class={`w-3.5 h-3.5 rounded-full border-2 flex items-center justify-center shrink-0 ${selectedDatabase === db ? 'border-primary' : 'border-base-content/30'}`}>
											{#if selectedDatabase === db}
												<div class="w-1.5 h-1.5 rounded-full bg-primary"></div>
											{/if}
										</div>
										<span class="font-mono">{db}</span>
									</div>
								</button>
							{/each}
						</div>

						{#if databases.length === 0}
							<div class="text-xs text-base-content/50 px-1">{$uiText("ui.db1hub.no_user_databases_found_you_can_connect_without_select" /* No user databases found. You can connect without selecting one. */, "No user databases found. You can connect without selecting one.")}</div>
						{/if}
					{/if}
				</div>

				{#if error}
					<p class="text-error text-xs">{error}</p>
				{/if}

				<div class="flex items-center justify-between gap-2">
					<button type="button" class="btn btn-ghost btn-sm" onclick={goBack}>{$uiText("ui.common.back_arrow", "← Back")}</button>
					<div class="flex gap-2">
						<button type="button" class="btn btn-ghost btn-sm" onclick={onClose}>{$uiText("recent.cancel", "Cancel")}</button>
						<button
							type="button"
							class="btn btn-primary btn-sm"
							disabled={submitting}
							onclick={submit}
						>
							{submitting ? $uiText("ui.db1hub.connecting" /* Connecting… */, "Connecting…") : $uiText("ui.common.connect" /* Connect */, "Connect")}
						</button>
					</div>
				</div>
			</div>
		{/if}
	</div>
</div>
