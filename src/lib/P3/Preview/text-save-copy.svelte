<!--
FILE: src/lib/P3/Preview/text-save-copy.svelte
USED BY: P3-preview.svelte (File menu → Save As Copy for CodeMirror text files).
PURPOSE: hosts the tpl SaveCopyDialog for plain-text files — searchable format
         list (extension only, NO content conversion), Advanced options
         (encoding / line endings / preserve original encoding) and a
         byte-exact writer via save_file_base64 so every encoding is honored.
CRITICAL for next agent:
  1) Changing the extension does NOT convert content (no JSON/CSV/HTML export);
     RTF is deliberately absent (needs a dedicated exporter).
  2) A typed extension wins over the format dropdown ("text.md" + format txt
     saves as text.md). "All files (.*)" appends nothing.
  3) write_text_file is UTF-8 only — encodings other than UTF-8 go through
     text-encoding.ts + save_file_base64 (create, never clobbers an existing file).
  4) "Preserve original encoding" writes UTF-8 — the app's text pipeline is
     UTF-8 end-to-end, so preserving matches the direct Save path exactly.
-->
<script lang="ts">
	import { _ } from 'svelte-i18n';
	import { invoke } from '@tauri-apps/api/core';
	import SaveCopyDialog from '$lib/ui/tpl/save-copy.svelte';
	import Label from '$lib/ui/tpl/label.svelte';
	import Select from '$lib/ui/tpl/select.svelte';
	import Switcher from '$lib/ui/tpl/switcher.svelte';
	import { SVG_ICON_PATHS } from '$lib/services/IconService/svgIcons';
	import { validatePortableName } from '$lib/shared/namePolicy';
	import { dirtyFiles } from '$lib/shared/dirtyFiles.store';
	import { addToast } from '$lib/features/toast/toast-store';
	import { bytesToBase64, encodeTextBytes, type TextEncoding } from './text-encoding';

	type Props {
		open?: boolean;
		/** Real on-disk path of the source text file (never a virtual draft). */
		path: string;
		/** Current editor text (LF-normalized); P3 prefers the dirtyFiles draft. */
		getContent: () => string;
	}
	let { open = $bindable(false), path, getContent }: Props = $props();

	type FormatValue = 'txt' | 'md' | 'html' | 'csv' | 'json' | 'xml' | 'yaml' | 'log' | '*';
	type LineEndingValue = 'crlf' | 'lf' | 'cr';

	// 🔍 SEARCH: "text save formats" - extension-only formats; icons are filled-outline IconService paths
	const FORMAT_EXT: Record<Exclude<FormatValue, '*'>, string> = {
		txt: 'txt', md: 'md', html: 'html', csv: 'csv', json: 'json', xml: 'xml', yaml: 'yaml', log: 'log'
	};
	const FORMATS = $derived((['txt', 'md', 'html', 'csv', 'json', 'xml', 'yaml', 'log', '*'] as FormatValue[]).map((value) => ({
		value,
		label: value === '*' ? $_('textsave.fmt.all') : $_(`textsave.fmt.${value}`),
		icon: (['html', 'csv', 'json', 'xml', 'yaml'] as string[]).includes(value) ? SVG_ICON_PATHS.code : SVG_ICON_PATHS.file
	})));
	const ENCODING_ITEMS = $derived([
		{ value: 'utf-8', label: $_('textsave.enc_utf8') },
		{ value: 'utf-8-bom', label: $_('textsave.enc_utf8_bom') },
		{ value: 'utf-16le', label: $_('textsave.enc_utf16le') },
		{ value: 'utf-16be', label: $_('textsave.enc_utf16be') },
		{ value: 'windows-1252', label: $_('textsave.enc_cp1252') },
	]);
	const LINE_ENDING_ITEMS = $derived([
		{ value: 'crlf', label: $_('textsave.le_crlf') },
		{ value: 'lf', label: $_('textsave.le_lf') },
		{ value: 'cr', label: $_('textsave.le_cr') },
	]);

	let copyName = $state('');
	let copyFolder = $state('');
	let format = $state<FormatValue>('txt');
	let encoding = $state<TextEncoding>('utf-8');
	let lineEndings = $state<LineEndingValue>('lf');
	// 🔍 SEARCH: "text save preserve encoding" - ON by default for existing files
	let preserveEncoding = $state(true);
	let nameChecking = $state(false);
	let nameExists = $state(false);
	let saveError = $state('');
	let isSaving = $state(false);
	let knownFolders = $state<{ label: string; path: string }[]>([]);

	let origFolder = $derived(path.substring(0, Math.max(path.lastIndexOf('/'), path.lastIndexOf('\\'))));
	let sep = $derived(path.includes('\\') ? '\\' : '/');
	const suffix = $derived(format === '*' ? '' : `.${FORMAT_EXT[format]}`);

	// 🔍 SEARCH: "text save extension wins" - a typed extension beats the format dropdown
	function destFileName(name: string, fmt: FormatValue): string {
		const n = name.trim();
		const dot = n.lastIndexOf('.');
		if (dot > 0 && dot < n.length - 1) return n;
		const ext = fmt === '*' ? '' : FORMAT_EXT[fmt];
		return ext ? `${n}.${ext}` : n;
	}
	let destName = $derived(destFileName(copyName, format));

	// 🔍 SEARCH: "text save name validation" - existing OS restriction code (reserved CON.pdf, invalid chars, trailing dots)
	let nameValidation = $derived(validatePortableName(destName, 'file'));
	let nameError = $derived(
		!copyName.trim() ? $_('textsave.name_empty') :
		!nameValidation.ok ? (nameValidation.issues[0]?.message ?? $_('textsave.name_invalid')) :
		''
	);

	function sameFolder(a: string, b: string): boolean {
		const na = (a ?? '').replace(/[\\/]+$/, '').toLowerCase();
		const nb = (b ?? '').replace(/[\\/]+$/, '').toLowerCase();
		return !!na && na === nb;
	}

	function applyLineEndings(content: string, mode: LineEndingValue): string {
		const lf = content.replace(/\r\n/g, '\n').replace(/\r/g, '\n');
		return mode === 'crlf' ? lf.replace(/\n/g, '\r\n') : mode === 'cr' ? lf.replace(/\n/g, '\r') : lf;
	}

	function defaultFormatFrom(pathName: string): FormatValue {
		const ext = (pathName.split(/[/\\]/).pop() ?? '').split('.').pop()?.toLowerCase() ?? '';
		return (ext in FORMAT_EXT ? ext : 'txt') as FormatValue;
	}

	// 🔍 SEARCH: "text save open init" - name auto-increment "base - Copy [-N]"; mirrors the pdf dialog
	async function initCopyName(base: string) {
		nameChecking = true;
		let candidate = `${base} - Copy`;
		let n = 2;
		while (true) {
			const destPath = `${copyFolder}${sep}${destFileName(candidate, format)}`;
			try {
				if (!(await invoke<boolean>('path_exists', { path: destPath }))) break;
			} catch { break; }
			candidate = `${base} - Copy ${n}`;
			n++;
			if (n > 99) break;
		}
		copyName = candidate;
		nameChecking = false;
	}

	async function loadKnownFolders() {
		try {
			const { desktopDir, documentDir, downloadDir } = await import('@tauri-apps/api/path');
			const results = await Promise.allSettled([desktopDir(), documentDir(), downloadDir()]);
			knownFolders = ([
				{ label: 'Desktop',   path: results[0].status === 'fulfilled' ? results[0].value : '' },
				{ label: 'Documents', path: results[1].status === 'fulfilled' ? results[1].value : '' },
				{ label: 'Downloads', path: results[2].status === 'fulfilled' ? results[2].value : '' },
			] as { label: string; path: string }[]).filter(f => !!f.path);
		} catch { knownFolders = []; }
	}

	// 🔍 SEARCH: "text save open effect" - reinit every open so stale state never leaks between files
	$effect(() => {
		if (!open) return;
		const name = path.split(/[/\\]/).pop() ?? 'document';
		const dot = name.lastIndexOf('.');
		const base = dot > 0 ? name.slice(0, dot) : name;
		copyFolder = origFolder;
		format = defaultFormatFrom(path);
		preserveEncoding = true;
		encoding = 'utf-8';
		const original = dirtyFiles.peek(path)?.original ?? getContent();
		lineEndings = /\r\n/.test(original) ? 'crlf' : /\r(?!\n)/.test(original) ? 'cr' : 'lf';
		saveError = '';
		nameExists = false;
		void initCopyName(base);
		void loadKnownFolders();
	});

	// 🔍 SEARCH: "text save name exists" - debounced live existence check of the destination file
	let existsTimer: ReturnType<typeof setTimeout> | undefined;
	$effect(() => {
		const dest = destName;
		const folder = copyFolder;
		const s = sep;
		const blocked = !copyName.trim() || !!nameError || nameChecking || !folder;
		clearTimeout(existsTimer);
		if (blocked) { nameExists = false; return; }
		existsTimer = setTimeout(() => {
			void invoke<boolean>('path_exists', { path: `${folder}${s}${dest}` })
				.then((exists) => { nameExists = exists; })
				.catch(() => { nameExists = false; });
		}, 400);
		return () => clearTimeout(existsTimer);
	});

	// 🔍 SEARCH: "text save choose folder picker" - arg is suggestedPath (camelCase) — Tauri 2 drops snake_case args
	async function handleChooseFolder() {
		try {
			const selected = await invoke<string | null>('pick_folder_dialog', {
				suggestedPath: copyFolder || null
			});
			if (selected) copyFolder = selected;
		} catch { /* keep the current folder */ }
	}

	function handleClose() {
		nameExists = false;
		saveError = '';
	}

	// 🔍 SEARCH: "text save copy handler" - byte-exact write; create-only so an existing file never gets clobbered
	async function handleSave() {
		if (isSaving || nameChecking || nameError) return;
		if (!copyFolder) return;
		isSaving = true;
		saveError = '';
		try {
			const content = applyLineEndings(getContent(), lineEndings);
			const chosen: TextEncoding = preserveEncoding ? 'utf-8' : encoding;
			const bytes = encodeTextBytes(content, chosen);
			const destPath = `${copyFolder}${sep}${destName}`;
			await invoke('save_file_base64', { path: destPath, base64Data: bytesToBase64(bytes) });
			addToast('success', `Saved "${destName}"`, 2000);
			open = false;
		} catch (e: any) {
			saveError = typeof e === 'string' ? e : (e?.message ?? $_('textsave.save_failed'));
		} finally {
			isSaving = false;
		}
	}
</script>

<!-- Search label: Save a copy / The original file will stay unchanged. / File name / File format / Search formats / Browse... / Save Copy — wording carried by the textsave.* keys below -->
<SaveCopyDialog
	id="text-save-copy"
	bind:open
	title={$_('textsave.title')}
	subtitle={$_('textsave.subtitle')}
	closeLabel={$_('common.close')}
	nameLabel={$_('textsave.file_name')}
	bind:name={copyName}
	extension={suffix}
	nameError={nameError}
	nameWarning={nameExists ? $_('textsave.file_exists') : ''}
	nameChecking={nameChecking}
	formatLabel={$_('textsave.file_format')}
	formatAriaLabel={$_('textsave.file_format')}
	formats={FORMATS}
	format={format}
	onformat={(value) => { format = value as FormatValue; }}
	formatSearchable
	formatSearchLabel={$_('textsave.file_format')}
	formatSearchPlaceholder={$_('textsave.search_formats')}
	saveToLabel={$_('cmsec.split.saveTo')}
	folderLabel={sameFolder(copyFolder, origFolder) ? $_('cmsec.split.originalFolder') : copyFolder}
	folderTitle={copyFolder}
	browseLabel={$_('textsave.browse')}
	onbrowse={() => { void handleChooseFolder(); }}
	cancelLabel={$_('recent.cancel')}
	saveLabel={$_('preview.toolbar.saveCopy')}
	saving={isSaving}
	saveDisabled={!!nameError || !copyFolder || nameChecking}
	error={saveError}
	onclose={handleClose}
	onsave={handleSave}
	layer={800}
>
	{#snippet advanced()}
		<!-- 🔍 SEARCH: "text save advanced options" - encoding / line endings / preserve; grid cells of the template section -->
		<div class="col-span-2 flex flex-col gap-1">
			<!-- Search label: Encoding -->
			<Label for="text-save-copy-encoding-trigger">{$_('textsave.encoding')}</Label>
			<Select id="text-save-copy-encoding" items={ENCODING_ITEMS} value={encoding} ariaLabel={$_('textsave.encoding')} disabled={preserveEncoding}
				onchange={(value) => { encoding = value as TextEncoding; }} />
		</div>
		<div class="col-span-2 flex flex-col gap-1">
			<!-- Search label: Line endings -->
			<Label for="text-save-copy-line-endings-trigger">{$_('textsave.line_endings')}</Label>
			<Select id="text-save-copy-line-endings" items={LINE_ENDING_ITEMS} value={lineEndings} ariaLabel={$_('textsave.line_endings')}
				onchange={(value) => { lineEndings = value as LineEndingValue; }} />
		</div>
		<div class="col-span-2">
			<!-- Search label: Preserve original encoding -->
			<Switcher id="text-save-copy-preserve" label={$_('textsave.preserve_encoding')} checked={preserveEncoding}
				onchange={(checked) => { preserveEncoding = checked; if (checked) encoding = 'utf-8'; }} />
		</div>
	{/snippet}

	{#snippet folderMenu(close)}
		<!-- Search label: Original folder -->
		<button class="w-full cursor-pointer px-3 py-1.5 text-left hover:bg-base-200" title={origFolder}
			onclick={() => { copyFolder = origFolder; close(); }}>
			{$_('cmsec.split.originalFolder')}
		</button>
		{#if knownFolders.length}
			<div class="my-1 border-t border-base-300"></div>
			{#each knownFolders as kf}
				<button class="w-full cursor-pointer px-3 py-1.5 text-left hover:bg-base-200"
					onclick={() => { copyFolder = kf.path; close(); }}>{kf.label}</button>
			{/each}
		{/if}
	{/snippet}
</SaveCopyDialog>
