import { DraftAutosave, type DraftStatus } from '$lib/office-v1-2/documents-v1-1/draft-autosave';
import { draftCall, type DraftMetadata, type DraftRecovery } from '$lib/office-v1-2/documents-v1-1/draft-service';
import type { HomeView } from '$lib/features/sidepanel/p0-panels.svelte';
import type { SideState } from './types';

/** Any page the comparison can be closed back to. */
export type ComparisonHome = Exclude<HomeView, null>;
type SessionLocation = { tabId: string | null; returnTo?: ComparisonHome };
export type CompareSnapshot = { left: SideState | null; right: SideState | null };
type CompareMetadata = DraftMetadata<SessionLocation>;
export type RecoveredComparison = { metadata: CompareMetadata; files: CompareSnapshot };

export async function listCompareRecovery(): Promise<RecoveredComparison[]> {
	const { drafts } = await draftCall<DraftRecovery<CompareMetadata>>('list_document_drafts', { includeCompare: true });
	return drafts
		.sort((a, b) => b.metadata.modifiedAt.localeCompare(a.metadata.modifiedAt))
		.flatMap(({ metadata, text }) => {
			try {
				const files = JSON.parse(text ?? 'null') as CompareSnapshot | null;
				if (files && metadata.editorState &&
					[files.left, files.right].some((file) => file?.loaded && typeof file.content === 'string')) {
					return [{ metadata, files }];
				}
			} catch {
				// Keep an unreadable draft in recovery storage.
			}
			return [];
		});
}

export class CompareRecovery extends DraftAutosave {
	constructor(
		read: () => CompareSnapshot | null,
		location: () => SessionLocation,
		report: (status: DraftStatus) => void,
		recovered?: CompareMetadata
	) {
		const id = recovered?.id ?? crypto.randomUUID();
		let workId = crypto.randomUUID();
		let exists = !!recovered;
		const createdAt = recovered?.createdAt ?? new Date().toISOString();
		super(recovered?.revision ?? 0, async (revision) => {
			const snapshot = read();
			if (!snapshot) {
				if (!exists) return;
				await draftCall('remove_document_draft', { id, workId });
				workId = crypto.randomUUID();
				exists = false;
				return;
			}
			const metadata: CompareMetadata = {
				id, displayName: 'Compare', format: 'json', mode: 'compare', createdAt,
				modifiedAt: new Date().toISOString(), revision, generated: false, editorState: location()
			};
			exists = true;
			await draftCall('backup_document_draft', { workId, metadata, text: JSON.stringify(snapshot) });
		}, report);
	}
}
