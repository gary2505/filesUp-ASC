<script lang="ts">
	import Button from '$lib/ui/tpl/button.svelte';
	import GridView from '$lib/ui/tpl/grid-view.svelte';
	import IconButton from '$lib/ui/tpl/icon-btn.svelte';
	import FileIcon from '$lib/ui/icons/file.svelte';
	import EllipsisIcon from '$lib/ui/icons/ellipsis.svelte';
	import StarIcon from '$lib/ui/icons/star.svelte';
	import ContextMenu from '$lib/ui/tpl/contex-menu.svelte';
	import { formatBytes } from '$lib/shared/format';
	import { dirOf } from '$lib/global-search-v1/path-utils';
	import { normalizePathId } from '$lib/shared/path-id';
	import { documentFormat, type DocumentRow } from './model';

	let { rows, label, favorites, busy, selected, onselect, onopen, onreveal, ontoggle }: {
		rows: DocumentRow[];
		label: string;
		favorites: Set<string>;
		busy: boolean;
		selected: string;
		onselect: (path: string) => void;
		onopen: (path: string) => void;
		onreveal: (path: string) => void;
		ontoggle: (path: string) => void;
	} = $props();

	const id = $props.id();
	const colors = {
		pdf: 'text-error', word: 'text-primary', odt: 'text-accent',
		text: 'text-base-content/65', other: 'text-secondary'
	};
	const dates = new Intl.DateTimeFormat(undefined, { dateStyle: 'medium', timeStyle: 'short' });
	const actions = [{ id: 'open', label: 'Open' }, { id: 'reveal', label: 'Show in Explorer' }];
	let menuOpen = $state(false);
	let anchorEl = $state<HTMLButtonElement | null>(null);
	let menuPath = '';
</script>

{#snippet openButton(row: DocumentRow, index: number)}
	<Button id={`${id}-open-${index}`} class="btn-ghost btn-sm h-auto min-h-8 w-full justify-start gap-2 px-1.5 text-left font-normal"
			disabled={busy} onclick={() => onselect(row.path)} ondblclick={() => onopen(row.path)}
			onkeydown={(event) => { if (event.key === 'Enter') { event.preventDefault(); onopen(row.path); } }} title={row.path}>
		<FileIcon title="" class={`shrink-0 ${colors[documentFormat(row.path) ?? 'other']}`} />
		<span class="grid min-w-0 gap-0.5 py-1">
			<span class="truncate font-medium">{row.name}</span>
			{#if row.match}<span class="truncate text-xs text-base-content/70">{row.match}</span>{/if}
		</span>
	</Button>
{/snippet}

{#snippet favoriteButton(row: DocumentRow, index: number)}
	{@const starred = favorites.has(normalizePathId(row.path))}
	<IconButton id={`${id}-favorite-${index}`} label={starred ? `Remove ${row.name} from favorites` : `Add ${row.name} to favorites`}
			aria-pressed={starred} class={starred ? 'text-warning' : 'text-base-content/60'} onclick={() => ontoggle(row.path)}>
		<StarIcon title="" filled={starred} />
	</IconButton>
{/snippet}

<GridView {id} ariaLabel={label} tableClass="min-w-[34rem]" class="max-h-[25rem]">
	{#snippet headers()}
		<tr class="text-xs">
			<th scope="col" class="w-[37%]">Name</th>
			<th scope="col">Location</th>
			<th scope="col" class="w-[9rem]">Modified</th>
			<th scope="col" class="w-[4.5rem]">Size</th>
			<th scope="col" class="w-[4.5rem]"><span class="sr-only">Actions</span></th>
		</tr>
	{/snippet}
	{#each rows as row, index (normalizePathId(row.path))}
			<tr aria-selected={normalizePathId(selected) === normalizePathId(row.path)} class="even:bg-base-200/55">
				<td class="!p-0">{@render openButton(row, index)}</td>
				<td class="truncate text-xs text-base-content/70" title={row.path}>{dirOf(row.path)}</td>
				<td class="truncate text-xs">{row.date ? dates.format(row.date) : '—'}</td>
				<td class="whitespace-nowrap text-xs">{row.size == null ? '—' : formatBytes(row.size)}</td>
				<td class="!p-0"><div class="flex items-center">
					{@render favoriteButton(row, index)}
					<IconButton id={`${id}-actions-${index}`} label={`Actions for ${row.name}`} aria-haspopup="dialog"
						onclick={(event) => {
							event.currentTarget.focus();
							anchorEl = event.currentTarget;
							menuPath = row.path;
							menuOpen = true;
						}}><EllipsisIcon title="" /></IconButton>
				</div></td>
			</tr>
	{/each}
</GridView>
<ContextMenu id={`${id}-menu`} bind:open={menuOpen} {anchorEl} items={actions}
	title="File actions" closeLabel="Close file actions" quickLabel="Quick actions"
	onAction={(action) => action === 'open' ? onopen(menuPath) : onreveal(menuPath)} />
