<!--
═══════════════════════════════════════════════════════════════════════════════
FILE: src/lib/P3/compare/CompareDropdown.svelte
═══════════════════════════════════════════════════════════════════════════════

PURPOSE:
  Dropdown menu with all comparison options.
  - Comparison methods (Quick, Name, Size, Date, etc.)
  - Include/Exclude patterns
  - File type filters

USED BY:
  - src/lib/P3/compare/CompareButton.svelte

PATTERN:
  - Svelte 5 WITHOUT runes (traditional $: reactive)
  - DaisyUI form controls
  - z-index: 89

═══════════════════════════════════════════════════════════════════════════════
-->
<script lang="ts">
	import { tFallback as uiText } from '$lib/features/languages/i18n';
	import { untrack } from 'svelte';

	let { onstart, onclose }: { onstart?: () => void;
	onclose?: () => void; } = $props();
		import { compareOptions, updateOptions } from './store';

	// Bind to options store
	let options = $derived($compareOptions);

	// Local state for inputs
	let includePatterns = $state(untrack(() => options.includePatterns));
	let excludePatterns = $state(untrack(() => options.excludePatterns));

	// Update store when checkboxes change
	function updateOption(key: string, value: boolean) {
		updateOptions({ [key]: value });
	}

	function handleStart() {
		// Save pattern inputs
		updateOptions({
			includePatterns,
			excludePatterns
		});
		onstart?.();
	}

	function handleClose() {
		onclose?.();
	}
</script>

<div class="p-3 space-y-3 max-h-[80vh] overflow-y-auto">
	<!-- Header -->
	<div class="flex items-center justify-between">
		<h3 class="font-semibold text-sm">{$uiText("ui.p3.compare_options" /* Compare Options */, "Compare Options")}</h3>
		<button class="btn btn-xs btn-ghost btn-circle" aria-label={$uiText("gs.close" /* Close */, "Close")} onclick={handleClose}>
			<svg
				xmlns="http://www.w3.org/2000/svg"
				class="h-4 w-4"
				fill="none"
				viewBox="0 0 24 24"
				stroke="currentColor"
			>
				<path
					stroke-linecap="round"
					stroke-linejoin="round"
					stroke-width="2"
					d="M6 18L18 6M6 6l12 12"
				/>
			</svg>
		</button>
	</div>

	<!-- Comparison Methods -->
	<div class="space-y-1">
		<label class="label cursor-pointer justify-start gap-2 py-1">
			<input
				type="checkbox"
				class="checkbox checkbox-xs checkbox-primary"
				checked={options.quick}
				onchange={(e) => updateOption('quick', e.currentTarget.checked)}
			/>
			<span class="label-text text-xs">{$uiText("gs.mode.quick" /* Quick */, "Quick")}</span>
		</label>

		<label class="label cursor-pointer justify-start gap-2 py-1">
			<input
				type="checkbox"
				class="checkbox checkbox-xs checkbox-primary"
				checked={options.byName}
				onchange={(e) => updateOption('byName', e.currentTarget.checked)}
			/>
			<span class="label-text text-xs">{$uiText("ui.p3.compare_by_name" /* Compare by Name */, "Compare by Name")}</span>
		</label>

		<label class="label cursor-pointer justify-start gap-2 py-1">
			<input
				type="checkbox"
				class="checkbox checkbox-xs checkbox-primary"
				checked={options.bySize}
				onchange={(e) => updateOption('bySize', e.currentTarget.checked)}
			/>
			<span class="label-text text-xs">{$uiText("ui.p3.compare_by_size" /* Compare by Size */, "Compare by Size")}</span>
		</label>

		<label class="label cursor-pointer justify-start gap-2 py-1">
			<input
				type="checkbox"
				class="checkbox checkbox-xs checkbox-primary"
				checked={options.byDate}
				onchange={(e) => updateOption('byDate', e.currentTarget.checked)}
			/>
			<span class="label-text text-xs">{$uiText("ui.p3.compare_by_date" /* Compare by Date */, "Compare by Date")}</span>
		</label>

		<label class="label cursor-pointer justify-start gap-2 py-1">
			<input
				type="checkbox"
				class="checkbox checkbox-xs checkbox-primary"
				checked={options.matchCase}
				onchange={(e) => updateOption('matchCase', e.currentTarget.checked)}
			/>
			<span class="label-text text-xs">{$uiText("ui.p3.match_case_aa_aa_aa" /* Match Case [Aa|AA-aa] */, "Match Case [Aa|AA-aa]")}</span>
		</label>

		<label class="label cursor-pointer justify-start gap-2 py-1 group">
			<input
				type="checkbox"
				class="checkbox checkbox-xs checkbox-primary"
				checked={options.normalizeUnicode}
				onchange={(e) => updateOption('normalizeUnicode', e.currentTarget.checked)}
			/>
			<span class="label-text text-xs">{$uiText("ui.p3.normalize_unicode" /* Normalize Unicode */, "Normalize Unicode")}</span>
			<div
				class="tooltip tooltip-right"
				data-tip={$uiText("ui.p3.convert_paths_to_standard_unicode_form_nfc_before_comp" /* Convert paths to standard Unicode form (NFC) before comparing */, "Convert paths to standard Unicode form (NFC) before comparing")}
			>
				<svg
					xmlns="http://www.w3.org/2000/svg"
					class="h-3 w-3 opacity-50"
					fill="none"
					viewBox="0 0 24 24"
					stroke="currentColor"
				>
					<path
						stroke-linecap="round"
						stroke-linejoin="round"
						stroke-width="2"
						d="M13 16h-1v-4h-1m1-4h.01M21 12a9 9 0 11-18 0 9 9 0 0118 0z"
					/>
				</svg>
			</div>
		</label>

		<label class="label cursor-pointer justify-start gap-2 py-1 group">
			<input
				type="checkbox"
				class="checkbox checkbox-xs checkbox-primary"
				checked={options.ignoreTimezone}
				onchange={(e) => updateOption('ignoreTimezone', e.currentTarget.checked)}
			/>
			<span class="label-text text-xs">{$uiText("ui.p3.ignore_timezone_utc" /* Ignore timezone (UTC) */, "Ignore timezone (UTC)")}</span>
			<div
				class="tooltip tooltip-right"
				data-tip={$uiText("ui.p3.ignore_small_time_zone_differences_when_comparing_time" /* Ignore small time zone differences when comparing timestamps */, "Ignore small time zone differences when comparing timestamps")}
			>
				<svg
					xmlns="http://www.w3.org/2000/svg"
					class="h-3 w-3 opacity-50"
					fill="none"
					viewBox="0 0 24 24"
					stroke="currentColor"
				>
					<path
						stroke-linecap="round"
						stroke-linejoin="round"
						stroke-width="2"
						d="M13 16h-1v-4h-1m1-4h.01M21 12a9 9 0 11-18 0 9 9 0 0118 0z"
					/>
				</svg>
			</div>
		</label>
	</div>

	<div class="divider my-1"></div>

	<!-- Deep Scan Options -->
	<div class="space-y-1">
		<label class="label cursor-pointer justify-start gap-2 py-1">
			<input
				type="checkbox"
				class="checkbox checkbox-xs checkbox-primary"
				checked={options.fullScan}
				onchange={(e) => updateOption('fullScan', e.currentTarget.checked)}
			/>
			<span class="label-text text-xs">{$uiText("ui.p3.full_scan_slower" /* Full scan (slower) */, "Full scan (slower)")}</span>
		</label>

		<label class="label cursor-pointer justify-start gap-2 py-1">
			<input
				type="checkbox"
				class="checkbox checkbox-xs checkbox-primary"
				checked={options.verifyHash}
				onchange={(e) => updateOption('verifyHash', e.currentTarget.checked)}
			/>
			<span class="label-text text-xs">{$uiText("ui.p3.verify_content_hash" /* Verify content (hash) */, "Verify content (hash)")}</span>
		</label>
	</div>

	<div class="divider my-1"></div>

	<!-- Include Patterns -->
	<div class="space-y-1">
		<label class="label py-0" for="include-patterns">
			<span class="label-text text-xs font-medium">{$uiText("ui.p3.select_files_to_include" /* Select files to include: */, "Select files to include:")}</span>
			<div
				class="tooltip tooltip-left"
				data-tip={$uiText("ui.p3.only_compare_files_matching_these_patterns_comma_separ" /* Only compare files matching these patterns (comma-separated). Example: *.*, *.txt, *.docx */, "Only compare files matching these patterns (comma-separated). Example: *.*, *.txt, *.docx")}
			>
				<svg
					xmlns="http://www.w3.org/2000/svg"
					class="h-3 w-3 opacity-50"
					fill="none"
					viewBox="0 0 24 24"
					stroke="currentColor"
				>
					<path
						stroke-linecap="round"
						stroke-linejoin="round"
						stroke-width="2"
						d="M13 16h-1v-4h-1m1-4h.01M21 12a9 9 0 11-18 0 9 9 0 0118 0z"
					/>
				</svg>
			</div>
		</label>
		<input
			id="include-patterns"
			type="text"
			class="input input-xs input-bordered w-full"
			placeholder={$uiText("ui.p3.txt_docx" /* *.*, *.txt, *.docx */, "*.*, *.txt, *.docx")}
			bind:value={includePatterns}
		/>
	</div>

	<div class="divider my-1"></div>

	<!-- Exclude Options -->
	<div class="space-y-1">
		<span class="label-text text-xs font-medium">{$uiText("ui.p3.select_files_to_exclude" /* Select files to exclude: */, "Select files to exclude:")}</span>

		<label class="label cursor-pointer justify-start gap-2 py-1">
			<input
				type="checkbox"
				class="checkbox checkbox-xs checkbox-primary"
				checked={options.excludeBackup}
				onchange={(e) => updateOption('excludeBackup', e.currentTarget.checked)}
			/>
			<span class="label-text text-xs">{$uiText("ui.p3.backup_files_bak" /* Backup files (*.bak, *~) */, "Backup files (*.bak, *~)")}</span>
		</label>

		<label class="label cursor-pointer justify-start gap-2 py-1">
			<input
				type="checkbox"
				class="checkbox checkbox-xs checkbox-primary"
				checked={options.excludeOsMeta}
				onchange={(e) => updateOption('excludeOsMeta', e.currentTarget.checked)}
			/>
			<span class="label-text text-xs">{$uiText("ui.p3.os_metadata_thumbs_db_ds_store" /* OS metadata (Thumbs.db, .DS_Store) */, "OS metadata (Thumbs.db, .DS_Store)")}</span>
		</label>

		<label class="label cursor-pointer justify-start gap-2 py-1">
			<input
				type="checkbox"
				class="checkbox checkbox-xs checkbox-primary"
				checked={options.excludeVcs}
				onchange={(e) => updateOption('excludeVcs', e.currentTarget.checked)}
			/>
			<span class="label-text text-xs">{$uiText("ui.p3.version_control_git_svn" /* Version control (.git, .svn) */, "Version control (.git, .svn)")}</span>
		</label>

		<label class="label cursor-pointer justify-start gap-2 py-1">
			<input
				type="checkbox"
				class="checkbox checkbox-xs checkbox-primary"
				checked={options.hideBinary}
				onchange={(e) => updateOption('hideBinary', e.currentTarget.checked)}
			/>
			<span class="label-text text-xs">{$uiText("ui.p3.hide_binary_files" /* Hide binary files */, "Hide binary files")}</span>
		</label>

		<label class="label cursor-pointer justify-start gap-2 py-1">
			<input
				type="checkbox"
				class="checkbox checkbox-xs checkbox-primary"
				checked={options.hideMedia}
				onchange={(e) => updateOption('hideMedia', e.currentTarget.checked)}
			/>
			<span class="label-text text-xs">{$uiText("ui.p3.hide_media_files" /* Hide media files */, "Hide media files")}</span>
		</label>
	</div>

	<!-- Additional Exclude Patterns -->
	<div class="space-y-1">
		<label class="label py-0" for="exclude-patterns">
			<span class="label-text text-xs font-medium">{$uiText("ui.p3.additional_exclude_patterns" /* Additional exclude patterns: */, "Additional exclude patterns:")}</span>
			<div
				class="tooltip tooltip-left"
				data-tip={$uiText("ui.p3.ignore_files_matching_these_patterns_comma_separated_e" /* Ignore files matching these patterns (comma-separated). Example: *.fds, *.hhh */, "Ignore files matching these patterns (comma-separated). Example: *.fds, *.hhh")}
			>
				<svg
					xmlns="http://www.w3.org/2000/svg"
					class="h-3 w-3 opacity-50"
					fill="none"
					viewBox="0 0 24 24"
					stroke="currentColor"
				>
					<path
						stroke-linecap="round"
						stroke-linejoin="round"
						stroke-width="2"
						d="M13 16h-1v-4h-1m1-4h.01M21 12a9 9 0 11-18 0 9 9 0 0118 0z"
					/>
				</svg>
			</div>
		</label>
		<input
			id="exclude-patterns"
			type="text"
			class="input input-xs input-bordered w-full"
			placeholder={$uiText("ui.p3.fds_hhh" /* *.fds, *.hhh */, "*.fds, *.hhh")}
			bind:value={excludePatterns}
		/>
	</div>

	<div class="divider my-1"></div>

	<!-- Action Buttons -->
	<div class="flex gap-2">
		<button class="btn btn-xs btn-ghost flex-1" onclick={handleClose}> {$uiText("recent.cancel", "Cancel")} </button>
		<button class="btn btn-xs btn-primary flex-1" onclick={handleStart}> {$uiText("ui.p3.start_compare" /* Start Compare */, "Start Compare")} </button>
	</div>
</div>

<style>
	.divider {
		height: 1px;
		background: hsl(var(--bc) / 0.1);
	}
</style>
