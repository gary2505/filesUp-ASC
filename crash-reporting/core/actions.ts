import type { ReportSnapshot } from './capture';

export interface ActionResult {
	ok: boolean;
	message: string;
}
export interface ReportActionHost {
	copy(text: string): Promise<void>;
	download(filename: string, text: string): void | Promise<void>;
	openDraft(url: string): void | Promise<void>;
}

/** Bound the complete percent-encoded URL; email contains a reference, never report evidence. */
export function buildMailDraft(
	snapshot: ReportSnapshot,
	recipient: string,
	maxEncodedLength = 1800
): string {
	if (!snapshot.reviewed) throw new Error('Review the report before opening an email draft');
	if (snapshot.report.category === 'disabled') throw new Error('Crash reporting is disabled');
	if (
		!/^[A-Z0-9.!#$%&'*+/=?^_`{|}~-]+@[A-Z0-9.-]+\.[A-Z]{2,}$/i.test(recipient) ||
		recipient.length > 160
	)
		throw new Error('Invalid report recipient');
	const subject = `Crash report ${snapshot.reportId}`;
	const body = `Report ${snapshot.reportId}\nCategory: ${snapshot.report.category}\nCopy or download the reviewed JSON report and attach it if you choose.`;
	const url = `mailto:${encodeURIComponent(recipient)}?subject=${encodeURIComponent(subject)}&body=${encodeURIComponent(body)}`;
	if (url.length > Math.max(256, Math.min(maxEncodedLength, 4096)))
		throw new Error('Email draft URL exceeds its encoded size limit');
	return url;
}

/** Hosts inject clipboard/download/navigation so the core has no browser or Tauri dependency. */
export function createReportActions(
	host: ReportActionHost,
	isCurrent: (snapshot: ReportSnapshot) => boolean = () => true,
	translate: (key: string, fallback: string) => string = (_key, fallback) => fallback
) {
	const run = async (
		snapshot: ReportSnapshot,
		action: () => void | Promise<void>,
		success: string
	): Promise<ActionResult> => {
		if (!snapshot.reviewed || !isCurrent(snapshot) || snapshot.report.category === 'disabled')
			return { ok: false, message: translate("ui.recovery.report.review_the_current_permitted_report_before_continuing" /* Review the current permitted report before continuing. */, "Review the current permitted report before continuing.") };
		try {
			await action();
			return { ok: true, message: success };
		} catch {
			return {
				ok: false,
				message: translate("ui.recovery.report.action_failed_keep_this_report_open_and_try_copy_or" /* Action failed. Keep this report open and try copy or download. */, "Action failed. Keep this report open and try copy or download.")
			};
		}
	};
	return {
		copy: (snapshot: ReportSnapshot) =>
			run(snapshot, () => host.copy(snapshot.json), translate("ui.recovery.report.reviewed_report_copied" /* Reviewed report copied. */, "Reviewed report copied.")),
		download: (snapshot: ReportSnapshot) =>
			run(
				snapshot,
				() => host.download(`${snapshot.reportId}.json`, snapshot.json),
				translate("ui.recovery.report.reviewed_report_download_requested" /* Reviewed report download requested. */, "Reviewed report download requested.")
			),
		openDraft: (snapshot: ReportSnapshot, recipient: string) =>
			run(
				snapshot,
				() => host.openDraft(buildMailDraft(snapshot, recipient)),
				translate("ui.recovery.report.email_draft_requested_opening_or_delivery_cannot_be_confirmed_copy" /* Email draft requested. Opening or delivery cannot be confirmed; copy or download is still available. */, "Email draft requested. Opening or delivery cannot be confirmed; copy or download is still available.")
			)
	};
}
