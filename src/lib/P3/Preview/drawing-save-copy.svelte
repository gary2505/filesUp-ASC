<!--
FILE: src/lib/P3/Preview/drawing-save-copy.svelte
USED BY: P3-preview.svelte (File menu → Save As Copy for drawing-capable images).
PURPOSE: Drawing image "Save As Copy" dialog on the tpl save-copy template. Owns the
         destination name/folder/format state and the existence + OS-name checks; the
         format list offers the other save formats and P3-preview converts (or renders
         unsaved drawing changes into) the chosen format via the existing pipeline.
CONTRACT: mount fresh per open ({#if} at the call site); onsave receives the composed
          destination path and the selected format value (png/jpg/webp/tiff/gif/pdf).
-->
<script lang="ts">
	import { invoke } from '@tauri-apps/api/core';
	import { tFallback as uiText } from '$lib/features/languages/i18n';
	import SaveCopyDialog from '$lib/ui/tpl/save-copy.svelte';
	import { validatePortableName } from '$lib/shared/namePolicy';
	import { SVG_ICON_PATHS } from '$lib/services/IconService/svgIcons';

	type Props = {
		/** Bindable visibility; the call site mounts this host fresh per open. */
		open?: boolean;
		/** Source image path — drives the default name, folder and path separator. */
		path: string;
		/** Receives destination + selected format; the caller renders/converts the copy. */
		onsave: (destination: string, format: string) => void;
	};
	let { open = $bindable(false), path, onsave }: Props = $props();

	const sourceSep = path.includes('\\') ? '\\' : '/';
	const sourceDir = path.substring(0, Math.max(path.lastIndexOf('/'), path.lastIndexOf('\\')));
	const sourceBase = path.split(/[\\/]/).pop()?.replace(/\.[^.\\/]+$/, '') ?? 'image';
	const sourceExt = (path.split(/[\\/]/).pop()?.match(/\.([^.\\/]+)$/)?.[1] ?? '').toLowerCase();

	// Mirrors SAVE_FORMAT_EXTS normalized to distinct formats (tif/tiff and jpeg fold in).
	const FORMATS = $derived([
		{ value: 'png', label: 'PNG', icon: SVG_ICON_PATHS.image },
		{ value: 'jpg', label: 'JPG', icon: SVG_ICON_PATHS.image },
		{ value: 'webp', label: 'WEBP', icon: SVG_ICON_PATHS.image },
		{ value: 'tiff', label: 'TIFF', icon: SVG_ICON_PATHS.image },
		{ value: 'gif', label: 'GIF', icon: SVG_ICON_PATHS.image },
		{ value: 'pdf', label: 'PDF', icon: SVG_ICON_PATHS.pdf }
	]);
	function normalizeSourceFormat(ext: string): string {
		if (ext === 'jpeg' || ext === 'jpg') return 'jpg';
		if (ext === 'tif' || ext === 'tiff') return 'tiff';
		return ['png', 'webp', 'gif', 'pdf'].includes(ext) ? ext : 'png';
	}

	let name = $state(`${sourceBase}-copy`);
	let folder = $state(sourceDir);
	let format = $state(normalizeSourceFormat(sourceExt));
	let nameChecking = $state(false);

	// 🔍 SEARCH: "drawing copy name validation" - live OS name check on the final file name
	let nameValidation = $derived(validatePortableName(`${name.trim()}.${format}`, 'file'));
	let nameError = $derived(
		!name.trim()
			? 'Name cannot be empty.'
			: !nameValidation.ok
				? (nameValidation.issues[0]?.message ?? 'Invalid name.')
				: ''
	);
	let destination = $derived(`${folder}${sourceSep}${name.trim()}.${format}`);

	// 🔍 SEARCH: "drawing copy destination exists" - debounced live check; warning only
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

	// 🔍 SEARCH: "drawing copy name auto-increment" - finds the first free "<base>-copy[-N]" slot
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

	// 🔍 SEARCH: "drawing copy choose folder" - rfd native picker; arg is suggestedPath (camelCase)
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

	function handleSave(): void {
		if (!name.trim() || nameError) return;
		open = false;
		onsave(destination, format);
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
	id="drawing-save-copy"
	bind:open
	title={$uiText('preview.toolbar.saveAsCopy' /* Save As Copy */, 'Save As Copy')}
	subtitle={$uiText('ui.pdf_js_v2.save_copy_subtitle' /* The original file will stay unchanged. */, 'The original file will stay unchanged.')}
	closeLabel={$uiText('gs.close' /* Close */, 'Close')}
	nameLabel={$uiText('ui.pdf_js_v2.file_name' /* File name */, 'File name')}
	bind:name
	extension={`.${format}`}
	nameError={nameError}
	nameWarning={nameExists
		? $uiText('ui.pdf_js_v2.file_exists' /* File exists. Select a different name. */, 'File exists. Select a different name.')
		: ''}
	nameChecking={nameChecking}
	formatLabel={$uiText('ui.pdf_js_v2.file_format' /* File format */, 'File format')}
	formatAriaLabel={$uiText('ui.pdf_js_v2.file_format' /* File format */, 'File format')}
	formats={FORMATS}
	bind:format
	saveToLabel={$uiText('cmsec.split.saveTo' /* Save to */, 'Save to')}
	folderLabel={sameFolder(folder, sourceDir)
		? $uiText('cmsec.split.originalFolder' /* Original folder */, 'Original folder')
		: saveToLabel(folder)}
	folderTitle={folder}
	browseLabel={$uiText('ui.pdf_js_v2.browse' /* Browse... */, 'Browse...')}
	onbrowse={() => {
		void handleChooseFolder();
	}}
	cancelLabel={$uiText('recent.cancel' /* Cancel */, 'Cancel')}
	saveLabel={$uiText('preview.toolbar.saveCopy' /* Save Copy */, 'Save Copy')}
	saveDisabled={!!nameError || nameChecking}
	onsave={handleSave}
>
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
