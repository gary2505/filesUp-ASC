<!--
FILE: src/lib/office-v1-2/office-save-copy.svelte
USED BY: office-editor.svelte (the "Save copy…" toolbar action and the refused-save offer).
PURPOSE: Office "Save a document copy" dialog rebuilt on the tpl save-copy template.
         Owns the destination name/folder/format state, the destination existence and
         OS-name checks, the Regenerate-supported-content checkbox and the conditional
         compatibility warning (minor differences vs content loss).
CONTRACT: mount fresh per open ({#if} at the call site); onreview receives the composed
          destination path, format and semantic choice — the caller runs the save
          assessment (reviewCopy) and opens SaveRiskDialog.
-->
<script lang="ts">
	import { invoke } from '@tauri-apps/api/core';
	import { tFallback as uiText } from '$lib/features/languages/i18n';
	import SaveCopyDialog from '$lib/ui/tpl/save-copy.svelte';
	import CheckboxGroup from '$lib/ui/tpl/checkbox-group.svelte';
	import { validatePortableName } from '$lib/shared/namePolicy';
	import type { Finding, OfficeFormat } from './office-types';

	type Props = {
		/** Bindable visibility; the call site mounts this host fresh per open. */
		open?: boolean;
		/** Source document path — drives the default name, folder and path separator. */
		path: string;
		/** Office-engine findings for the open document; drives the warning tiers. */
		findings: Finding[];
		/** Source format — picks the default copy format and the semantic default. */
		sourceFormat?: OfficeFormat;
		/** Receives destination, format and the semantic choice; the caller assesses + reviews. */
		onreview: (destination: string, format: OfficeFormat, semantic: boolean) => void;
	};
	let { open = $bindable(false), path, findings, sourceFormat, onreview }: Props = $props();

	// Default destination: "<base>-copy" beside the original in the source format family.
	// CRITICAL for next agent: a refused DOCX save never opts the user into reconstruction —
	// the Regenerate-supported-content checkbox defaults OFF for DOCX sources, ON for
	// ODT/DOC sources whose preserving export cannot reproduce the package.
	const sourceSep = path.includes('\\') ? '\\' : '/';
	const sourceDir = path.substring(0, Math.max(path.lastIndexOf('/'), path.lastIndexOf('\\')));
	const sourceBase = path.split(/[\\/]/).pop()?.replace(/\.[^.\\/]+$/, '') ?? 'document';

	// Finding kinds that mean real content loss in a regenerated copy.
	const LOSS_KINDS = new Set<Finding['kind']>(['known-loss', 'unsupported', 'risk']);

	let name = $state(`${sourceBase}-copy`);
	let folder = $state(sourceDir);
	let format = $state(sourceFormat === 'odt' ? 'odt' : 'docx');
	let semanticValue = $state<Partial<Record<'semantic', boolean>>>(
		sourceFormat === 'docx' ? {} : { semantic: true }
	);
	let nameChecking = $state(false);

	const FORMATS = $derived([
		{ value: 'docx', label: 'DOCX' },
		{ value: 'odt', label: 'ODT' },
		{ value: 'doc', label: $uiText('ui.office_v1_2.format_doc_limited' /* DOC (limited) */, 'DOC (limited)') }
	]);

	// 🔍 SEARCH: "office copy name validation" - live OS name check on the final file name
	let nameValidation = $derived(validatePortableName(`${name.trim()}.${format}`, 'file'));
	let nameError = $derived(
		!name.trim()
			? 'Name cannot be empty.'
			: !nameValidation.ok
				? (nameValidation.issues[0]?.message ?? 'Invalid name.')
				: ''
	);
	let destination = $derived(`${folder}${sourceSep}${name.trim()}.${format}`);

	// 🔍 SEARCH: "office copy destination exists" - debounced live check of the destination file
	// CRITICAL for next agent: warning only — the engine itself refuses existing destinations;
	// the auto-increment below keeps the suggested "-copy" slot free on open.
	let nameExists = $state(false);
	let existsTimer: ReturnType<typeof setTimeout> | undefined;
	$effect(() => {
		const dest = destination;
		const blocked = !name.trim() || !!nameError || nameChecking || !folder;
		clearTimeout(existsTimer);
		if (blocked) {
			nameExists = false;
			return;
		}
		existsTimer = setTimeout(() => {
			void invoke<boolean>('path_exists', { path: dest })
				.then((exists) => {
					nameExists = exists;
				})
				.catch(() => {
					nameExists = false;
				});
		}, 400);
		return () => clearTimeout(existsTimer);
	});

	// 🔍 SEARCH: "office copy name auto-increment" - finds the first free "<base>-copy[-N]" slot
	async function initCopyName(): Promise<void> {
		nameChecking = true;
		const baseName = name.replace(/-copy(-\d+)?$/i, '');
		let candidate = `${baseName}-copy`;
		let n = 2;
		while (true) {
			const destPath = `${folder}${sourceSep}${candidate}.${format}`;
			try {
				const exists = await invoke<boolean>('path_exists', { path: destPath });
				if (!exists) break;
			} catch {
				break;
			}
			candidate = `${baseName}-copy-${n}`;
			n++;
			if (n > 99) break;
		}
		name = candidate;
		nameChecking = false;
	}
	void initCopyName();

	// 🔍 SEARCH: "office copy warning tiers" - none | minor differences | content loss
	// CRITICAL for next agent: DOC targets are text-only, so any DOC copy is the loss tier
	// even when the engine reported no findings for the source document.
	let lossFindings = $derived(findings.filter((finding) => LOSS_KINDS.has(finding.kind)));
	let minorFindings = $derived(findings.filter((finding) => !LOSS_KINDS.has(finding.kind)));
	let semantic = $derived(!!semanticValue.semantic);

	function detailRows(list: Finding[]): { message: string; part?: string | null }[] {
		return list.map((finding) => ({
			message: finding.message,
			part:
				finding.part === 'word/document.xml' || finding.part === 'content.xml'
					? $uiText('ui.copy.main_document' /* Main document */, 'Main document')
					: finding.part
		}));
	}

	let warning = $derived(buildWarning());
	function buildWarning() {
		const docTarget = format === 'doc';
		const loss = lossFindings.length > 0 || docTarget;
		if (!loss && !minorFindings.length && !semantic && format === sourceFormat) return null;
		const details = loss
			? [
					...detailRows(lossFindings),
					...(docTarget
						? [
								{
									message: $uiText(
										'ui.office_v1_2.doc_copies_contain_plain_text_only' /* DOC copies contain plain text only; rich formatting is not written. */,
										'DOC copies contain plain text only; rich formatting is not written.'
									)
								}
							]
						: [])
				]
			: detailRows(minorFindings);
		const detailsSummary = details.length
			? $uiText(
					'ui.office_v1_2.count_found_some_details_may_change_in_the_copy' /* {count} found. Some details may change in the copy. */,
					'{count} found. Some details may change in the copy.',
					{ count: details.length }
				)
			: $uiText(
					'ui.office_v1_2.some_details_may_change_in_the_copy' /* Some details may change in the copy. */,
					'Some details may change in the copy.'
				);
		const detailsLabel = $uiText('ui.office_v1_2.more_details' /* More details */, 'More details');
		const detailsTitle = $uiText(
			'ui.office_v1_2.regenerate_supported_content' /* Regenerate supported content */,
			'Regenerate supported content'
		);
		return loss
			? {
					level: 'loss' as const,
					text: $uiText(
						'ui.office_v1_2.content_or_functionality_could_be_lost_in_the_copy' /* Content or functionality could be lost in the copy. */,
						'Content or functionality could be lost in the copy.'
					),
					detailsLabel,
					detailsTitle,
					detailsSummary,
					details,
					confirmLegend: $uiText(
						'ui.office_v1_2.confirm_compatibility_losses' /* Confirm compatibility losses */,
						'Confirm compatibility losses'
					),
					confirmLabel: $uiText(
						'ui.copy.i_accept_the_compatibility_changes_in_this_copy' /* I accept the compatibility changes in this copy. */,
						'I accept the compatibility changes in this copy.'
					)
				}
			: {
					level: 'minor' as const,
					text: $uiText(
						'ui.office_v1_2.the_copy_may_look_slightly_different_in_the_new_format' /* The copy may look slightly different in the new format. */,
						'The copy may look slightly different in the new format.'
					),
					detailsLabel,
					detailsTitle,
					detailsSummary,
					details
				};
	}

	// 🔍 SEARCH: "office copy choose folder" - rfd native picker; arg is suggestedPath (camelCase)
	async function handleChooseFolder(): Promise<void> {
		try {
			const selected = await invoke<string | null>('pick_folder_dialog', {
				suggestedPath: folder || null
			});
			if (selected) folder = selected;
		} catch {
			// folder picker failed; keep the current folder
		}
	}

	function handleReview(): void {
		if (!name.trim() || nameError) return;
		open = false;
		onreview(destination, format as OfficeFormat, semantic);
	}

	function sameFolder(a: string, b: string): boolean {
		const na = (a ?? '').replace(/[\\/]+$/, '').toLowerCase();
		const nb = (b ?? '').replace(/[\\/]+$/, '').toLowerCase();
		return !!na && na === nb;
	}
	function saveToLabel(folderPath: string): string {
		return folderPath.length > 40 ? `…${folderPath.slice(-40)}` : folderPath;
	}
</script>

<SaveCopyDialog
	id="office-save-copy"
	bind:open
	title={$uiText('ui.office_v1_2.save_a_document_copy' /* Save a document copy */, 'Save a document copy')}
	subtitle={$uiText('ui.office_v1_2.choose_the_new_file_path_and_format' /* Choose the new file path and format. */, 'Choose the new file path and format.')}
	closeLabel={$uiText('gs.close' /* Close */, 'Close')}
	nameLabel={$uiText('ui.office_v1_2.file_name' /* File name */, 'File name')}
	bind:name
	extension={`.${format}`}
	nameError={nameError}
	nameWarning={nameExists
		? $uiText('ui.office_v1_2.file_exists_select_a_different_name' /* File exists. Select a different name. */, 'File exists. Select a different name.')
		: ''}
	nameChecking={nameChecking}
	formatLabel={$uiText('ui.office_v1_2.copy_format' /* Copy format */, 'Copy format')}
	formatAriaLabel={$uiText('ui.office_v1_2.copy_format' /* Copy format */, 'Copy format')}
	formats={FORMATS}
	bind:format
	{warning}
	saveToLabel={$uiText('cmsec.split.saveTo' /* Save to */, 'Save to')}
	folderLabel={sameFolder(folder, sourceDir)
		? $uiText('cmsec.split.originalFolder' /* Original folder */, 'Original folder')
		: saveToLabel(folder)}
	folderTitle={folder}
	browseLabel={$uiText('ui.office_v1_2.browse' /* Browse... */, 'Browse...')}
	onbrowse={() => {
		void handleChooseFolder();
	}}
	cancelLabel={$uiText('recent.cancel' /* Cancel */, 'Cancel')}
	saveLabel={$uiText('ui.office_v1_2.review_copy' /* Review copy */, 'Review copy')}
	saveDisabled={!!nameError || nameChecking}
	onsave={handleReview}
>
	{#snippet banner()}
		<CheckboxGroup
			id="office-copy-compatibility"
			legend={$uiText('ui.office_v1_2.compatibility' /* Compatibility */, 'Compatibility')}
			items={[
				{
					id: 'semantic' as const,
					label: $uiText('ui.office_v1_2.regenerate_supported_content' /* Regenerate supported content */, 'Regenerate supported content'),
					description: $uiText('ui.office_v1_2.allow_a_semantic_copy_after_reviewing_compatibility_loss' /* Allow a semantic copy after reviewing compatibility losses. */, 'Allow a semantic copy after reviewing compatibility losses.')
				}
			]}
			bind:value={semanticValue}
		/>
	{/snippet}
	{#snippet folderMenu(close)}
		<!-- Search label: Original folder -->
		<button
			class="w-full cursor-pointer truncate px-3 py-1.5 text-left hover:bg-base-200"
			title={sourceDir}
			onclick={() => {
				folder = sourceDir;
				close();
			}}
		>
			{$uiText('cmsec.split.originalFolder' /* Original folder */, 'Original folder')}
		</button>
	{/snippet}
</SaveCopyDialog>
