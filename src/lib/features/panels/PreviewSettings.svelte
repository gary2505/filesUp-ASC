<!-- src/lib/components/panels/PreviewSettings.svelte -->
<script lang="ts">
	import { get } from 'svelte/store';
	import { previewSettings } from '$lib/features/settings/settings-preview';
	import {
		syntaxColors,
		syntaxPresets,
		syntaxSettings,
		type SyntaxColor,
		type SyntaxPalette
	} from '$lib/P3/Preview/codemirror/syntax-colors';

	let s: any = $state(undefined);
	const unsub = previewSettings.subscribe((v) => (s = structuredClone(v)));

	// persist on blur/change
	function save() {
		previewSettings.set(s);
	}

	// ——— Syntax color overrides (CodeMirror editor) ———
	// Effective color = preset + override; reset DELETES the override key so the
	// preset supplies the color again. Both palettes share one override set.
	// The palette itself follows the app theme (settings-preview.ts), so read it live.
	function effectiveColor(key: SyntaxColor): string {
		const palette: SyntaxPalette = get(syntaxSettings).editorSyntaxPalette;
		return s.code.syntaxColors?.[key] ?? syntaxPresets[palette][key];
	}
	function hasOverride(key: SyntaxColor): boolean {
		return Boolean(s.code.syntaxColors?.[key]);
	}
	function setColor(key: SyntaxColor, color: string) {
		s.code.syntaxColors = { ...s.code.syntaxColors, [key]: color };
		save();
	}
	function resetColor(key: SyntaxColor) {
		const next = { ...s.code.syntaxColors };
		delete next[key];
		s.code.syntaxColors = next;
		save();
	}
	function resetAllColors() {
		s.code.syntaxColors = {};
		save();
	}
</script>

<div class="space-y-4">
	<div class="form-control">
		<label class="label" for="text-limit">
			<span class="label-text">Preview Size Limits (MB)</span>
		</label>
		<div class="grid grid-cols-2 gap-4">
			<div>
				<label class="label" for="text-limit">
					<span class="label-text-alt">Text files</span>
				</label>
				<input
					id="text-limit"
					type="number"
					min="1"
					max="100"
					bind:value={s.limitsMB.text}
					onchange={save}
					class="input input-sm input-bordered w-full"
				/>
			</div>
			<div>
				<label class="label" for="image-limit">
					<span class="label-text-alt">Images</span>
				</label>
				<input
					id="image-limit"
					type="number"
					min="1"
					max="500"
					bind:value={s.limitsMB.image}
					onchange={save}
					class="input input-sm input-bordered w-full"
				/>
			</div>
			<div>
				<label class="label" for="video-limit">
					<span class="label-text-alt">Videos</span>
				</label>
				<input
					id="video-limit"
					type="number"
					min="1"
					max="1000"
					bind:value={s.limitsMB.video}
					onchange={save}
					class="input input-sm input-bordered w-full"
				/>
			</div>
			<div>
				<label class="label" for="audio-limit">
					<span class="label-text-alt">Audio</span>
				</label>
				<input
					id="audio-limit"
					type="number"
					min="1"
					max="1000"
					bind:value={s.limitsMB.audio}
					onchange={save}
					class="input input-sm input-bordered w-full"
				/>
			</div>
		</div>
	</div>

	<div class="form-control">
		<label class="label" for="external-limit">
			<span class="label-text">Auto-offer external for files larger than (MB, 0 = disabled)</span>
		</label>
		<input
			id="external-limit"
			type="number"
			min="0"
			max="5000"
			bind:value={s.openExternallyIfBiggerMB}
			onchange={save}
			class="input input-sm input-bordered w-32"
		/>
	</div>

	<div class="form-control">
		<div class="cursor-pointer label">
			<span class="label-text">PDF Preview Options</span>
		</div>
		<div class="flex items-center gap-2">
			<input
				id="pdf-iframe"
				type="checkbox"
				bind:checked={s.pdf.openInIframe}
				onchange={save}
				class="checkbox checkbox-sm"
			/>
			<label for="pdf-iframe" class="text-sm cursor-pointer"
				>Open PDFs inside preview panel (iframe)</label
			>
		</div>
	</div>

	<div class="form-control">
		<div class="cursor-pointer label">
			<span class="label-text">Code Editor Options</span>
		</div>
		<div class="flex items-center gap-2">
			<input
				id="code-editor"
				type="checkbox"
				bind:checked={s.code.useCodeEditor}
				onchange={save}
				class="checkbox checkbox-sm"
			/>
			<label for="code-editor" class="text-sm cursor-pointer"
				>Use CodeMirror editor for syntax highlighting</label
			>
		</div>
		<div class="flex items-center gap-2">
			<input
				id="code-editor-wrap"
				type="checkbox"
				bind:checked={s.code.wordWrap}
				onchange={save}
				class="checkbox checkbox-sm"
			/>
		<label for="code-editor-wrap" class="text-sm cursor-pointer">
			Word wrap <span class="kbd kbd-sm">Alt</span> + <span class="kbd kbd-sm">Z</span>
		</label>
		</div>
		<p class="text-xs opacity-60 mt-1">Syntax palette follows the app theme.</p>
		<fieldset class="fieldset mt-2">
			<legend class="text-sm font-medium">Custom colors</legend>
			<div class="grid grid-cols-2 gap-x-4 gap-y-1">
				{#each syntaxColors as key (key)}
					<div class="flex items-center gap-2">
						<input
							type="color"
							value={effectiveColor(key)}
							oninput={(e) => setColor(key, e.currentTarget.value)}
							class="w-7 h-7 p-0 border border-base-300 rounded cursor-pointer bg-transparent"
							aria-label={`color ${key}`}
						/>
						<span class="text-xs flex-1 capitalize">{key}</span>
						<button
							type="button"
							class="btn btn-ghost btn-xs"
							disabled={!hasOverride(key)}
							onclick={() => resetColor(key)}
							title="Reset to palette color"
						>
							↺
						</button>
					</div>
				{/each}
			</div>
			<button type="button" class="btn btn-ghost btn-xs mt-1 self-start" onclick={resetAllColors}>
				Reset all colors
			</button>
		</fieldset>
	</div>

	<div class="form-control">
		<div class="cursor-pointer label">
			<span class="label-text">Markdown Options</span>
		</div>
		<div class="flex items-center gap-2">
			<input
				id="markdown-worker"
				type="checkbox"
				bind:checked={s.markdown.renderInWorker}
				onchange={save}
				class="checkbox checkbox-sm"
			/>
			<label for="markdown-worker" class="text-sm cursor-pointer"
				>Render large markdown files in background worker</label
			>
		</div>
	</div>

	<div class="text-xs opacity-60 pt-2">
		<div>Current settings:</div>
		<pre class="text-xs">{JSON.stringify(s, null, 2)}</pre>
	</div>
</div>
