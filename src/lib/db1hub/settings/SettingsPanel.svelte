<!--
FILE: src/lib/db1hub/settings/SettingsPanel.svelte
PURPOSE: DB1Hub settings — appearance, behavior, shortcut reference, export/clear data.
         All settings persist to localStorage under db1hub_settings key.
-->
<script lang="ts">
	import { tFallback as uiText } from '$lib/features/languages/i18n';
	// 🔍 SEARCH: DB1Hub settings panel — uses shared settings.store
	import { db1hubSettings, toggleSetting, updateSetting, type AIProvider } from '../stores/settings.store';
	import { resetSettings } from '$lib/features/settings/settings';

	let settings = $derived($db1hubSettings);

	const aiProviders: { value: AIProvider; label: string; defaultUrl: string; defaultModel: string }[] = [
		{ value: 'none',      label: 'None (stub)',        defaultUrl: '',                           defaultModel: '' },
		{ value: 'openai',    label: 'OpenAI',             defaultUrl: 'https://api.openai.com/v1',  defaultModel: 'gpt-4o' },
		{ value: 'anthropic', label: 'Anthropic',          defaultUrl: 'https://api.anthropic.com',  defaultModel: 'claude-3-5-sonnet-20241022' },
		{ value: 'ollama',    label: 'Ollama (local)',     defaultUrl: 'http://localhost:11434',      defaultModel: 'llama3.2' },
	];

	function onProviderChange(p: AIProvider) {
		const meta = aiProviders.find((x) => x.value === p);
		if (!meta) return;
		updateSetting('aiProvider', p);
		// Only overwrite url/model if they are still at their defaults or empty
		if (!settings.aiBaseUrl || aiProviders.some((x) => x.defaultUrl === settings.aiBaseUrl)) {
			updateSetting('aiBaseUrl', meta.defaultUrl);
		}
		if (!settings.aiModel || aiProviders.some((x) => x.defaultModel === settings.aiModel)) {
			updateSetting('aiModel', meta.defaultModel);
		}
	}

	function toggle(key: Parameters<typeof toggleSetting>[0]) {
		toggleSetting(key);
	}

	function clearAll() {
		void resetSettings().finally(() => location.reload());
	}
</script>

<div class="settings-panel flex flex-col h-full overflow-hidden">
	<!-- Header -->
	<div class="flex items-center px-4 py-3 border-b border-base-300 bg-base-200 flex-shrink-0">
		<h2 class="text-sm font-semibold">{$uiText("ui.db1hub.db1hub_settings" /* DB1Hub Settings */, "DB1Hub Settings")}</h2>
	</div>

	<div class="flex-1 overflow-y-auto p-4 flex flex-col gap-6">

		<!-- Behavior -->
		<section>
			<p class="text-xs font-semibold uppercase opacity-50 mb-3">{$uiText("ui.db1hub.behavior" /* Behavior */, "Behavior")}</p>
			<div class="flex flex-col gap-3">

				<label class="flex items-center justify-between gap-4 cursor-pointer">
					<div>
						<p class="text-sm">{$uiText("ui.db1hub.query_history" /* Query History */, "Query History")}</p>
						<p class="text-xs opacity-50">{$uiText("ui.db1hub.save_executed_queries_to_history" /* Save executed queries to history */, "Save executed queries to history")}</p>
					</div>
					<input
						type="checkbox"
						class="toggle toggle-sm toggle-primary"
						checked={settings.queryHistoryEnabled}
						onchange={() => toggle('queryHistoryEnabled')}
					/>
				</label>

				<label class="flex items-center justify-between gap-4 cursor-pointer">
					<div>
						<p class="text-sm">{$uiText("ui.db1hub.auto_open_result_panel" /* Auto-open Result Panel */, "Auto-open Result Panel")}</p>
						<p class="text-xs opacity-50">{$uiText("ui.db1hub.open_p3_automatically_when_running_a_query" /* Open P3 automatically when running a query */, "Open P3 automatically when running a query")}</p>
					</div>
					<input
						type="checkbox"
						class="toggle toggle-sm toggle-primary"
						checked={settings.autoOpenP3OnRun}
						onchange={() => toggle('autoOpenP3OnRun')}
					/>
				</label>

				<label class="flex items-center justify-between gap-4 cursor-pointer">
					<div>
						<p class="text-sm">{$uiText("ui.db1hub.compact_mode" /* Compact Mode */, "Compact Mode")}</p>
						<p class="text-xs opacity-50">{$uiText("ui.db1hub.reduce_padding_and_font_sizes_in_panels" /* Reduce padding and font sizes in panels */, "Reduce padding and font sizes in panels")}</p>
					</div>
					<input
						type="checkbox"
						class="toggle toggle-sm toggle-primary"
						checked={settings.compactMode}
						onchange={() => toggle('compactMode')}
					/>
				</label>

			</div>
		</section>

		<!-- AI Provider -->
		<section>
			<p class="text-xs font-semibold uppercase opacity-50 mb-3">{$uiText("ui.db1hub.ai_provider" /* AI Provider */, "AI Provider")}</p>
			<div class="flex flex-col gap-3">

				<label class="flex flex-col gap-1">
					<span class="text-xs opacity-60">{$uiText("ui.db1hub.provider" /* Provider */, "Provider")}</span>
					<select
						class="select select-sm bg-base-200 border-base-300 w-full max-w-xs"
						value={settings.aiProvider}
						onchange={(e) => onProviderChange(e.currentTarget.value as AIProvider)}
					>
						{#each aiProviders as p}
							<option value={p.value}>{p.label}</option>
						{/each}
					</select>
				</label>

				{#if settings.aiProvider !== 'none'}
					<label class="flex flex-col gap-1">
						<span class="text-xs opacity-60">{$uiText("ui.db1hub.base_url" /* Base URL */, "Base URL")}</span>
						<input
							type="text"
							class="input input-sm bg-base-200 border-base-300 w-full max-w-xs font-mono text-xs"
							value={settings.aiBaseUrl}
							oninput={(e) => updateSetting('aiBaseUrl', e.currentTarget.value)}
							placeholder="https://..."
							autocomplete="off"
						/>
					</label>

					<label class="flex flex-col gap-1">
						<span class="text-xs opacity-60">{$uiText("ui.db1hub.model" /* Model */, "Model")}</span>
						<input
							type="text"
							class="input input-sm bg-base-200 border-base-300 w-full max-w-xs font-mono text-xs"
							value={settings.aiModel}
							oninput={(e) => updateSetting('aiModel', e.currentTarget.value)}
							placeholder={$uiText("ui.db1hub.e_g_gpt_4o" /* e.g. gpt-4o */, "e.g. gpt-4o")}
							autocomplete="off"
						/>
					</label>

					<p class="text-xs opacity-40">
						{$uiText("ui.db1hub.api_key_store_in_os_keyring_backend_integration_pendin" /* API key: store in OS keyring (backend integration pending). Do not paste keys here. */, "API key: store in OS keyring (backend integration pending). Do not paste keys here.")}
					</p>
				{/if}
			</div>
		</section>

		<!-- Keyboard Shortcuts reference -->
		<section>
			<p class="text-xs font-semibold uppercase opacity-50 mb-3">{$uiText("ui.db1hub.keyboard_shortcuts" /* Keyboard Shortcuts */, "Keyboard Shortcuts")}</p>
			<table class="table table-xs w-full">
				<tbody>
					{#each [
						['Ctrl + 1–8', 'Switch pack'],
						['Ctrl + Enter', 'Run query'],
						['Ctrl + /', 'Show shortcuts'],
						['Ctrl + Shift + A', 'Toggle AI Panel'],
						['Ctrl + Shift + F', 'Toggle Focus Mode'],
						['Double-click splitter', 'Collapse panel'],
						['Escape', 'Close overlay'],
					] as [key, desc]}
						<tr>
							<td class="font-mono text-xs text-primary whitespace-nowrap w-48">{key}</td>
							<td class="text-xs opacity-70">{desc}</td>
						</tr>
					{/each}
				</tbody>
			</table>
		</section>

		<!-- Danger zone -->
		<section>
			<p class="text-xs font-semibold uppercase text-error opacity-70 mb-3">{$uiText("ui.db1hub.danger_zone" /* Danger Zone */, "Danger Zone")}</p>
			<button
				class="btn btn-error btn-sm btn-outline"
				onclick={clearAll}
				title={$uiText("ui.db1hub.clears_all_db1hub_localstorage_data_and_reloads" /* Clears all DB1Hub localStorage data and reloads */, "Clears all DB1Hub localStorage data and reloads")}
			>
				{$uiText("ui.db1hub.reset_all_db1hub_data" /* Reset All DB1Hub Data */, "Reset All DB1Hub Data")}
			</button>
			<p class="text-xs opacity-40 mt-1">{$uiText("ui.db1hub.removes_all_connections_history_and_layout_state" /* Removes all connections, history, and layout state. */, "Removes all connections, history, and layout state.")}</p>
		</section>

	</div>
</div>
