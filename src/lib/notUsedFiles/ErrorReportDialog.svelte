<svelte:options runes={false} />

<script lang="ts">
	import { tFallback } from '$lib/features/languages/i18n';
	import { onDestroy } from 'svelte';
	import { invoke } from '@tauri-apps/api/core';
	import ReportDialog from '../../../crash-reporting/adapters/svelte/ReportDialog.svelte';
	import { bugReporter, type ReportSnapshot } from '$lib/system/bug/bug-reporter';
	import { getDiagnosticPolicy, onDiagnosticPolicyChange } from '$lib/system/bug/diagnostic-policy';
	import { recoveryShell } from '$lib/system/bug/recovery-state';
	import { createTauriDiagnostics } from '../../../crash-reporting/adapters/tauri';
	import { writeBundle } from '$taskflow/runtime/write-bundle';
	export let open = false;
	export let errorSummary = '';
	export let errorDetails = '';
	let policy = getDiagnosticPolicy();
	let policyVersion = 0;
	const unsubscribe = onDiagnosticPolicyChange((next) => {
		policy = next;
		policyVersion++;
	});
	onDestroy(unsubscribe);
	function capture() {
		return bugReporter.capture(new Error(errorDetails || errorSummary));
	}
	async function save(snapshot: ReportSnapshot) {
		if (!bugReporter.isCurrent(snapshot) || !policy.allowReport)
			return { ok: false, message: $tFallback("ui.recovery.report.privacy_settings_changed_review_a_new_report" /* Privacy settings changed. Review a new report. */, "Privacy settings changed. Review a new report.") };
		const result = await writeBundle(snapshot.json);
		return {
			ok: result.ok,
			message: result.ok
				? result.error
					? $tFallback("ui.recovery.report.report_saved_cleanup_of_older_local_reports_failed" /* Report saved; cleanup of older local reports failed. */, "Report saved; cleanup of older local reports failed.")
					: $tFallback("ui.recovery.report.report_saved_in_application_data" /* Report saved in application data. */, "Report saved in application data.")
				: $tFallback("ui.recovery.report.local_save_failed_copy_or_download_the_full_report" /* Local save failed. Copy or download the full report. */, "Local save failed. Copy or download the full report.")
		};
	}
	async function includeNative(snapshot: ReportSnapshot) {
		const tail = await createTauriDiagnostics(invoke).nativeTail(true);
		if (!tail) throw new Error('Native evidence unavailable');
		return bugReporter.reviewNative(snapshot, tail);
	}
</script>

<ReportDialog
	translate={$tFallback}
	bind:open
	{capture}
	review={bugReporter.review}
	isCurrent={bugReporter.isCurrent}
	{save}
	{includeNative}
	allowComments={policy.allowDiagnostics}
	allowNative={policy.allowNative}
	allowReport={policy.allowReport}
	{policyVersion}
	canReturnFocus={() => !recoveryShell()?.isFatal()}
	recipient="filesupSupport@gmail.com"
/>
