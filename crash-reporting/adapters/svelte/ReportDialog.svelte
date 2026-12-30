<svelte:options runes={false} />

<script lang="ts">
	import { tick } from 'svelte';
	import { createReportActions, type ReportSnapshot, type ActionResult } from '../../core';
	export let open = false;
	export let capture: () => ReportSnapshot;
	export let review: (snapshot: ReportSnapshot, comment: string) => ReportSnapshot;
	export let isCurrent: (snapshot: ReportSnapshot) => boolean;
	export let save: (snapshot: ReportSnapshot) => Promise<ActionResult>;
	export let includeNative: ((snapshot: ReportSnapshot) => Promise<ReportSnapshot>) | undefined =
		undefined;
	export let allowComments = false;
	export let allowNative = false;
	export let allowReport = true;
	export let policyVersion = 0;
	export let canReturnFocus: () => boolean = () => true;
	export let recipient = '';
	export let translate: (key: string, fallback: string) => string = (_key, fallback) => fallback;
	let snapshot: ReportSnapshot | null = null;
	let comment = '';
	let reviewed = false;
	let status = '';
	let busy = false;
	let wasOpen = false;
	let generation = 0;
	let dialog: HTMLDivElement;
	let previousFocus: HTMLElement | null = null;
	const actions = createReportActions(
		{
			copy: (json) => navigator.clipboard.writeText(json),
			download: (filename, json) => {
				const url = URL.createObjectURL(
					new Blob([json], { type: 'application/json;charset=utf-8' })
				);
				const link = document.createElement('a');
				try {
					link.href = url;
					link.download = filename;
					document.body.appendChild(link);
					link.click();
				} finally {
					link.remove();
					setTimeout(() => URL.revokeObjectURL(url), 1000);
				}
			},
			openDraft: (url) => {
				if (window.open(url, '_blank', 'noopener,noreferrer') === null) {
					throw new Error('Email handler unavailable or opening cannot be confirmed');
				}
			}
		},
		isCurrent,
		(key, fallback) => translate(key, fallback)
	);
	$: if (open && !wasOpen) begin();
	$: if (!open && wasOpen) finish();
	$: canExport = !!snapshot && reviewed && allowReport && isCurrent(snapshot);
	$: if (policyVersion && snapshot && !isCurrent(snapshot)) {
		snapshot = null;
		reviewed = false;
		status = translate("ui.recovery.report.privacy_settings_changed_close_and_reopen_to_capture_a_new" /* Privacy settings changed. Close and reopen to capture a new report. */, "Privacy settings changed. Close and reopen to capture a new report.");
	}
	async function begin() {
		wasOpen = true;
		generation++;
		previousFocus = document.activeElement instanceof HTMLElement ? document.activeElement : null;
		try {
			snapshot = capture();
			status = translate("ui.recovery.report.review_the_minimized_report_before_copying_saving_or_sharing" /* Review the minimized report before copying, saving or sharing. */, "Review the minimized report before copying, saving or sharing.");
		} catch {
			status = translate("ui.recovery.report.report_capture_is_unavailable_dismiss_this_dialog_or_reload_the" /* Report capture is unavailable. Dismiss this dialog or reload the application. */, "Report capture is unavailable. Dismiss this dialog or reload the application.");
		}
		await tick();
		if (open) dialog?.focus();
	}
	function finish() {
		generation++;
		wasOpen = false;
		snapshot = null;
		comment = '';
		reviewed = false;
		status = '';
		busy = false;
		if (canReturnFocus() && previousFocus?.isConnected && !previousFocus.closest('[inert]'))
			previousFocus.focus();
		previousFocus = null;
	}
	function reviewReport() {
		if (!snapshot || !allowReport) return;
		try {
			snapshot = review(snapshot, comment);
			reviewed = true;
			status = translate("ui.recovery.report.review_complete_the_preview_is_the_full_report_used_by" /* Review complete. The preview is the full report used by every action. */, "Review complete. The preview is the full report used by every action.");
		} catch {
			status =
				translate("ui.recovery.report.review_failed_close_and_reopen_to_capture_a_report_under" /* Review failed. Close and reopen to capture a report under the current privacy settings. */, "Review failed. Close and reopen to capture a report under the current privacy settings.");
		}
	}
	async function run(kind: 'copy' | 'download' | 'email' | 'save') {
		if (!snapshot || !canExport || busy) return;
		busy = true;
		try {
			const result =
				kind === 'save'
					? await save(snapshot)
					: kind === 'email'
						? await actions.openDraft(snapshot, recipient)
						: await actions[kind](snapshot);
			status = result.message;
		} catch {
			status = translate("ui.recovery.report.action_failed_the_full_report_is_still_available_in_its" /* Action failed. The full report is still available in its preview. */, "Action failed. The full report is still available in its preview.");
		} finally {
			busy = false;
		}
	}
	async function nativeReview() {
		if (!snapshot || !includeNative || !allowNative || busy) return;
		busy = true;
		const currentGeneration = generation;
		try {
			const updated = await includeNative(snapshot);
			if (generation !== currentGeneration || !open) return;
			snapshot = updated;
			reviewed = false;
			status = translate("ui.recovery.report.native_evidence_added_review_the_changed_report_before_exporting" /* Native evidence added. Review the changed report before exporting. */, "Native evidence added. Review the changed report before exporting.");
		} catch {
			if (generation === currentGeneration)
				status = translate("ui.recovery.report.native_evidence_is_unavailable_the_existing_report_remains_available" /* Native evidence is unavailable. The existing report remains available. */, "Native evidence is unavailable. The existing report remains available.");
		} finally {
			if (generation === currentGeneration) busy = false;
		}
	}
	function keydown(event: KeyboardEvent) {
		if (event.key === 'Escape') {
			event.preventDefault();
			open = false;
			return;
		}
		if (event.key !== 'Tab') return;
		const controls = [
			...dialog.querySelectorAll<HTMLElement>(
				'button:not(:disabled),textarea:not(:disabled),summary,[tabindex="0"]'
			)
		];
		if (!controls.length) {
			event.preventDefault();
			dialog.focus();
			return;
		}
		const first = controls[0],
			last = controls[controls.length - 1];
		if (event.shiftKey && (document.activeElement === first || document.activeElement === dialog)) {
			event.preventDefault();
			last.focus();
		} else if (
			!event.shiftKey &&
			(document.activeElement === last || document.activeElement === dialog)
		) {
			event.preventDefault();
			first.focus();
		}
	}
</script>

{#if open}
	<div
		class="fixed inset-0 bg-black/40 flex items-center justify-center p-3 z-[100]"
		role="presentation"
	>
		<div
			class="modal-box bg-base-100 w-[44rem] max-w-full max-h-[90vh] overflow-y-auto"
			role="alertdialog"
			aria-modal="true"
			aria-labelledby="runtime-report-title"
			aria-describedby="runtime-report-privacy"
			tabindex="-1"
			bind:this={dialog}
			on:keydown={keydown}
		>
			<h2 id="runtime-report-title" class="font-bold text-lg">{translate("ui.recovery.report.review_error_report" /* Review error report */, "Review error report")}</h2>
			<p id="runtime-report-privacy" class="my-3 text-sm">
				{translate("ui.recovery.report.privacy_settings_control_captured_evidence_local_reports_use_bounded_application" /* Privacy settings control captured evidence. Local reports use bounded application-data storage. Copy, download and email require your action. Avoid private information in comments. */, "Privacy settings control captured evidence. Local reports use bounded application-data storage. Copy, download and email require your action. Avoid private information in comments.")}
			</p>
			{#if !allowReport}<p class="alert">
					{translate("ui.recovery.report.reports_are_disabled_in_privacy_diagnostics_settings" /* Reports are disabled in Privacy & Diagnostics settings. */, "Reports are disabled in Privacy & Diagnostics settings.")}
				</p>{/if}
			<label class="label" for="runtime-report-comment">{translate("ui.recovery.report.optional_comment" /* Optional comment */, "Optional comment")}</label>
			<textarea
				id="runtime-report-comment"
				class="textarea textarea-bordered w-full"
				maxlength="1024"
				disabled={!allowComments}
				bind:value={comment}
				on:input={() => {
					reviewed = false;
					status = translate("ui.recovery.report.comment_changed_review_the_report_again" /* Comment changed. Review the report again. */, "Comment changed. Review the report again.");
				}}
			></textarea>
			{#if !allowComments}<p class="text-sm opacity-70">
					{translate("ui.recovery.report.comments_are_omitted_by_the_current_privacy_policy" /* Comments are omitted by the current privacy policy. */, "Comments are omitted by the current privacy policy.")}
				</p>{/if}
			{#if allowNative && includeNative}<button
					class="btn btn-sm my-2"
					disabled={busy}
					on:click={nativeReview}>{translate("ui.recovery.report.include_and_review_previous_native_evidence" /* Include and review previous native evidence */, "Include and review previous native evidence")}</button
				>{/if}
			<label class="label" for="runtime-report-preview">{translate("ui.recovery.report.full_report_preview" /* Full report preview */, "Full report preview")}</label>
			<textarea
				id="runtime-report-preview"
				class="textarea textarea-bordered font-mono text-xs w-full h-48"
				readonly
				value={snapshot?.json ?? ''}
			></textarea>
			<p role="status" aria-live="polite" class="my-3 text-sm">{status}</p>
			<div class="flex flex-wrap gap-2 justify-end">
				<button
					class="btn btn-sm btn-primary"
					disabled={!snapshot || busy || !allowReport}
					on:click={reviewReport}>{translate("ui.recovery.report.review_report" /* Review report */, "Review report")}</button
				>
				<button class="btn btn-sm" disabled={!canExport || busy} on:click={() => run('copy')}
					>{translate("ui.recovery.report.copy_full_report" /* Copy full report */, "Copy full report")}</button
				>
				<button class="btn btn-sm" disabled={!canExport || busy} on:click={() => run('download')}
					>{translate("ui.recovery.report.download_full_report" /* Download full report */, "Download full report")}</button
				>
				<button class="btn btn-sm" disabled={!canExport || busy} on:click={() => run('save')}
					>{translate("ui.recovery.report.save_locally" /* Save locally */, "Save locally")}</button
				>
				<button class="btn btn-sm" disabled={!canExport || busy} on:click={() => run('email')}
					>{translate("ui.recovery.report.open_email_draft" /* Open email draft */, "Open email draft")}</button
				>
				<button class="btn btn-sm btn-ghost" on:click={() => (open = false)}>{translate("ui.recovery.report.dismiss" /* Dismiss */, "Dismiss")}</button>
			</div>
		</div>
	</div>
{/if}
