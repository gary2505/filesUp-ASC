<script lang="ts">
	import { uiMessage } from '$lib/features/languages/i18n';
	import { tFallback as uiText } from '$lib/features/languages/i18n';
	import { onDestroy, onMount } from 'svelte';
	import Button from '$lib/ui/tpl/button.svelte';
	import Scrollbar from '$lib/ui/tpl/scrollbar.svelte';
	import FileIcon from '$lib/ui/icons/file.svelte';
	import {
		pickFileByExtension, pickFolder, readPickerDirectory,
		type FilePickerFilter, type PickerDirectory, type PickerDirectoryFilter
	} from '$lib/tauri/file-picker';
	import type { HomeDocument } from '$lib/features/sidepanel/p0-panels.svelte';
	import { IMAGE_EXTS, extOf } from '$lib/P3/Preview/filetypes';
	import { pathEq } from '$lib/shared/path-id';
	import { safeLocalStorageGet, safeLocalStorageSet } from '$lib/shared/safe-storage';

	let { format, explorerPath, onopen, dragged = false }: {
		format: Exclude<HomeDocument, 'documents'>;
		explorerPath: string;
		onopen: (path: string, isCurrent: () => boolean) => Promise<void>;
		dragged?: boolean;
	} = $props();

	type LastPickerFolder = { path: string; explorerPath: string };
	type FolderPicker = PickerDirectoryFilter & { storageKey: string };
	type Picker = { title: string; prompt: string } & ({ folder: FolderPicker } | { filter: FilePickerFilter });
	const folderError = 'Could not read the folder.';
	const id = $props.id();
	const pdfFilter = { name: 'PDF', extensions: ['pdf'] };
	const pickers = {
		pdf: { title: uiMessage("ui.copy.pdf_viewer" /* PDF Viewer */, "PDF Viewer"), prompt: 'Choose a PDF file.', filter: pdfFilter },
		docx: { title: uiMessage("ui.copy.office" /* Office */, "Office"), prompt: 'Choose a DOCX file.', filter: { name: 'DOCX', extensions: ['docx'] } },
		image: {
			title: uiMessage("ui.copy.photos_images" /* Photos & Images */, "Photos & Images"),
			prompt: 'Choose photos or image file.',
			folder: { kind: 'images', extensions: IMAGE_EXTS, storageKey: 'filesup-images-picker-folder' }
		},
		compress: { title: uiMessage("ui.copy.compress_pdf" /* Compress PDF */, "Compress PDF"), prompt: 'Choose a PDF file.', filter: pdfFilter },
		merge: { title: uiMessage("ui.copy.merge_pdfs" /* Merge PDFs */, "Merge PDFs"), prompt: 'Choose a PDF file.', filter: pdfFilter },
		split: { title: uiMessage("ui.pdf_js_v2.split_pdf" /* Split PDF */, "Split PDF"), prompt: 'Choose a PDF file.', filter: pdfFilter }
	} satisfies Record<Exclude<HomeDocument, 'documents'>, Picker>;
	const current = $derived<Picker>(pickers[format]);
	const browsing = new AbortController();
	let directory = $state.raw<PickerDirectory | null>(null);
	let picking = $state(false);
	let error = $state('');
	let launchExplorerPath = '';
	let heading: HTMLHeadingElement;
	const isCurrent = () => !browsing.signal.aborted;
	onMount(() => { if (!dragged) heading.focus({ preventScroll: true }); });
	onDestroy(() => browsing.abort());

	async function runPicker(action: () => Promise<void>, failure: string): Promise<void> {
		if (picking) return;
		picking = true;
		error = '';
		try {
			await action();
		} catch {
			if (isCurrent()) error = failure;
		} finally {
			if (isCurrent()) picking = false;
		}
	}

	async function loadFolder(path: string | null, picker: FolderPicker): Promise<void> {
		const next = await readPickerDirectory(path, picker, browsing.signal);
		if (!isCurrent()) return;
		directory = next;
		safeLocalStorageSet(picker.storageKey, { path: next.path, explorerPath: launchExplorerPath } satisfies LastPickerFolder);
		heading.focus({ preventScroll: true });
	}

	function startFolderPicker(picker: FolderPicker): Promise<void> {
		return runPicker(async () => {
			launchExplorerPath = explorerPath;
			const saved = safeLocalStorageGet<Partial<LastPickerFolder> | null>(picker.storageKey, null);
			const lastPath = typeof saved?.path === 'string' ? saved.path : '';
			const lastExplorerPath = typeof saved?.explorerPath === 'string' ? saved.explorerPath : '';
			const candidates = pathEq(launchExplorerPath, lastExplorerPath)
				? [lastPath, launchExplorerPath]
				: [launchExplorerPath, lastPath];
			for (const path of new Set(candidates.filter(Boolean))) {
				try {
					await loadFolder(path, picker);
					return;
				} catch {
					if (!isCurrent()) return;
				}
			}
			await loadFolder(null, picker);
		}, folderError);
	}

	async function browseFolder(path: string | null, chooseFolder = false): Promise<void> {
		if (!('folder' in current)) return;
		const { folder } = current;
		return runPicker(async () => {
			if (chooseFolder) {
				path = await pickFolder(path);
				if (!path || !isCurrent()) return;
			}
			await loadFolder(path, folder);
		}, folderError);
	}

	function pick(): Promise<void> {
		if ('folder' in current) return startFolderPicker(current.folder);
		const { filter, prompt } = current;
		return runPicker(async () => {
			const path = await pickFileByExtension(filter);
			if (!isCurrent() || !path) return;
			if (!filter.extensions.includes(extOf(path))) {
				error = prompt;
				return;
			}
			await onopen(path, isCurrent);
		}, 'Could not open the selected file.');
	}

	function openEntry(entry: PickerDirectory['entries'][number]): Promise<void> {
		if (entry.is_directory) return browseFolder(entry.path);
		return runPicker(() => onopen(entry.path, isCurrent), 'Could not open the selected file.');
	}
</script>

{#snippet browseFolders(path: string | null)}
	<Button id={`${id}-browse`} class="btn-sm btn-ghost" disabled={picking}
		onclick={() => browseFolder(path, true)}>{$uiText("ui.home_page.browse_folders" /* Browse folders… */, "Browse folders…")}</Button>
{/snippet}

<section aria-labelledby={`${id}-title`} class="flex h-full min-h-0 flex-col bg-base-100">
	<header class="flex min-h-11 shrink-0 items-center border-b border-base-300 bg-base-200 px-4">
		<h1 id={`${id}-title`} class="font-semibold" bind:this={heading} tabindex="-1">{current.title}</h1>
	</header>
	{#if directory}
		{@const folder = directory}
		<div class="flex shrink-0 flex-wrap items-center gap-2 border-b border-base-300 p-3">
			<Button id={`${id}-up`} class="btn-sm btn-ghost" disabled={picking || folder.parent === null}
				onclick={() => browseFolder(folder.parent)}>{$uiText("ui.home_page.up" /* Up */, "Up")}</Button>
			{@render browseFolders(folder.path)}
			<span class="min-w-0 flex-1 truncate text-sm" title={folder.path}>{folder.path}</span>
		</div>
		{#if picking}<p class="px-4 py-2 text-sm" role="status">{$uiText("diff.status.loading", "Loading…")}</p>{/if}
		{#if error}<p class="px-4 py-2 text-error" role="alert">{error}</p>{/if}
		{#key folder.path}
			<Scrollbar id={`${id}-files`} as="section" ariaLabel={$uiText("ui.copy.and_folders" /* {value1} and folders */, "{value1} and folders", { value1: (current.title) })} class="min-h-0 flex-1" x={false}>
				<ul class="p-2">
					{#each folder.entries as entry, index (entry.path)}
						<li>
							<Button id={`${id}-entry-${index}`} class="btn-ghost btn-sm w-full justify-start" disabled={picking}
								aria-label={entry.is_directory ? $uiText("ui.copy.folder_3" /* {value1}, folder */, "{value1}, folder", { value1: (entry.name) }) : entry.name} onclick={() => openEntry(entry)}>
								<span aria-hidden="true">{entry.is_directory ? '📁' : '📄'}</span>
								<span class="truncate" title={entry.name}>{entry.name}</span>
							</Button>
						</li>
					{:else}
					<li class="px-2 py-3 text-sm">No {$uiText("ui.copy.images" /* images */, "images")} or folders here.</li>
					{/each}
				</ul>
			</Scrollbar>
		{/key}
	{:else}
		<div class="grid flex-1 place-content-center justify-items-center gap-4 p-4">
			<FileIcon title="" class="h-12 w-12 text-primary" />
			<Button id={`${id}-open`} class="btn-primary" loading={picking} onclick={pick}>
				{current.prompt}
			</Button>
			{#if error}
				<p class="text-error" role="alert">{error}</p>
				{#if 'folder' in current}{@render browseFolders(null)}{/if}
			{/if}
		</div>
	{/if}
</section>
