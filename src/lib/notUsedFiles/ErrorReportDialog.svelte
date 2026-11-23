<svelte:options runes={false} />

<script lang="ts">
	import { onDestroy } from 'svelte';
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
			return { ok: false, message: 'Privacy settings changed. Review a new report.' };
		const result = await writeBundle(snapshot.json);
		return {
			ok: result.ok,
			message: result.ok
				? result.error
					? 'Report saved; cleanup of older local reports failed.'
					: 'Report saved in application data.'
				: 'Local save failed. Copy or download the full report.'
		};
	}
	async function includeNative(snapshot: ReportSnapshot) {
		const { invoke } = await import('@tauri-apps/api/core');
		const tail = await createTauriDiagnostics(invoke).nativeTail(true);
		if (!tail) throw new Error('Native evidence unavailable');
		return bugReporter.reviewNative(snapshot, tail);
	}
</script>

<ReportDialog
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
