<script lang="ts">
	import Button from '$lib/ui/tpl/button.svelte';
	import IconButton from '$lib/ui/tpl/icon-btn.svelte';
	import Scrollbar from '$lib/ui/tpl/scrollbar.svelte';
	import ArrowUp from '$lib/ui/icons/arrow-up.svelte';
	import Folder from '$lib/ui/icons/folder.svelte';
	import { normalizePathId } from '$lib/shared/path-id';
	import { folderLabel, locationLabel } from './grid-labels';
	import Glyph from './glyph.svelte';
	import type { Location } from './model';

	let { path, folders, upDestination, onup, onfolder }: {
		path: string;
		folders: Location[];
		upDestination?: string;
		onup: () => void;
		onfolder: (path: string) => void;
	} = $props();
	const id = $props.id();
</script>

{#if path && upDestination}
	<div class="flex min-w-0 items-center gap-2">
		<IconButton id={id + '-up'} class="shrink-0" label={`Up to ${upDestination}`}
			title={`Up to ${upDestination} (Alt+↑)`} aria-keyshortcuts="Alt+ArrowUp" onclick={onup}>
			<span class="grid place-items-center" aria-hidden="true">
				<Folder title="" size={20} class="col-start-1 row-start-1" />
				<ArrowUp title="" size={10} class="col-start-1 row-start-1 translate-y-px" />
			</span>
		</IconButton>
		<p class="truncate text-left text-sm" title={path}>
			<span class="block truncate" dir="rtl" aria-hidden="true"><bdi dir="ltr">{locationLabel(path, 15)}</bdi></span>
			<span class="sr-only">{path}</span>
		</p>
	</div>
{/if}
{#if folders.length}
	<Scrollbar id={id + '-folders'} as="section" ariaLabel={path ? 'Subfolders' : 'Folders and drives'} class="max-h-24">
		<div class="flex flex-wrap gap-1.5 p-1">
			{#each folders as folder, index (normalizePathId(folder.path))}
				<Button id={id + '-folder-' + index} class="docs-button btn-sm max-w-full" title={folder.path} aria-label={folder.label}
					onclick={() => onfolder(folder.path)}>
					<Glyph name="folder" />
					<span class="truncate" title={folder.label}>{folderLabel(folder.label)}</span>
				</Button>
			{/each}
		</div>
	</Scrollbar>
{/if}
