<script lang="ts">
	import Button from '$lib/ui/tpl/button.svelte';
	import FolderIcon from '$lib/ui/icons/folder.svelte';
	import FileIcon from '$lib/ui/icons/file.svelte';
	import { readPickerDirectory, type PickerDirectory } from '$lib/tauri/file-picker';
	import { documentExtensions, documentFormat, type Filter } from './model';
	import FolderBranch from './folder-branch.svelte';

	let { path, label, filter, onfile, root = false, onremove }: {
		path: string;
		label: string;
		filter: Filter;
		onfile: (path: string) => void;
		root?: boolean;
		onremove?: (path: string) => void;
	} = $props();

	const id = $props.id();
	let expanded = $state(false);
	let directory = $state.raw<PickerDirectory>();
	let error = $state(false);
	const extensions = documentExtensions('all');
	$effect(() => { if (root) expanded = true; });
	$effect(() => {
		if (!expanded || directory) return;
		const controller = new AbortController();
		error = false;
		void readPickerDirectory(path, { kind: 'documents', extensions }, controller.signal).then((data) => {
			if (!controller.signal.aborted) directory = data;
		}).catch(() => {
			if (!controller.signal.aborted) error = true;
		});
		return () => controller.abort();
	});
	const visible = $derived(directory?.entries.filter((entry) =>
		entry.is_directory || filter === 'all' || documentFormat(entry.path) === filter) ?? []);
</script>

<div class="min-w-0">
	<div class="flex items-center">
		<Button id={`${id}-toggle`} class="btn-ghost btn-xs min-w-0 flex-1 justify-start gap-1 text-left font-normal"
			aria-expanded={expanded} aria-controls={expanded ? `${id}-items` : undefined} title={path} onclick={() => expanded = !expanded}>
			<span aria-hidden="true" class="w-3">{expanded ? '▾' : '▸'}</span>
			<FolderIcon title="" class="shrink-0 text-primary" />
			<span class="truncate">{label}</span>
		</Button>
		{#if onremove}<Button id={`${id}-remove`} class="btn-ghost btn-xs" aria-label={`Remove ${label}`} onclick={() => onremove?.(path)}>Remove</Button>{/if}
	</div>
	{#if expanded}
		<ul id={`${id}-items`} class="ml-4 border-l border-base-300 pl-1">
			{#each visible as item, index (item.path)}
				<li>
					{#if item.is_directory}
						<FolderBranch path={item.path} label={item.name} {filter} {onfile} />
					{:else}
						<Button id={`${id}-file-${index}`} class="btn-ghost btn-xs w-full justify-start gap-1 text-left font-normal"
							onclick={() => onfile(item.path)} title={item.path}>
							<FileIcon title="" class="shrink-0 text-primary" /><span class="truncate">{item.name}</span>
						</Button>
					{/if}
				</li>
			{:else}
				<li class="px-2 py-1 text-xs text-base-content/65" role="status">
					{error ? 'Could not read this folder.' : directory ? 'No matching documents or folders.' : 'Loading folder…'}
				</li>
			{/each}
		</ul>
	{/if}
</div>
