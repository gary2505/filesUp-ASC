<script lang="ts">
	import Button from '$lib/ui/tpl/button.svelte';
	import GridView from '$lib/ui/tpl/grid-view.svelte';
	import IconButton from '$lib/ui/tpl/icon-btn.svelte';
	import EllipsisIcon from '$lib/ui/icons/ellipsis.svelte';
	import ArrowUp from '$lib/ui/icons/arrow-up.svelte';
	import StarIcon from '$lib/ui/icons/star.svelte';
	import ContextMenu from '$lib/ui/tpl/contex-menu.svelte';
	import { formatBytes } from '$lib/shared/format';
	import { dirOf } from '$lib/global-search-v1/path-utils';
	import { normalizePathId } from '$lib/shared/path-id';
	import { tFallback as uiText } from '$lib/features/languages/i18n';
	import FileName from './file-name.svelte';
	import { folderLabel, locationLabel } from './grid-labels';
	import Glyph from './glyph.svelte';
	import type { DocumentRow, FolderRow } from './model';

	let { rows, folders = [], label, favorites, busy, selected, checked, oncheck, onselect, onopen, onfolder, onpreview, onreveal, oncopypath, ontoggle, ontrash }: {
		rows: DocumentRow[];
		folders?: FolderRow[];
		label: string;
		favorites: Set<string>;
		busy: boolean;
		selected: string;
		checked: ReadonlyMap<string, string>;
		oncheck: (path: string, checked: boolean) => void;
		onselect: (path: string) => void;
		onopen: (path: string) => void;
		onfolder?: (folder: FolderRow) => void;
		onpreview: (path: string) => void;
		onreveal: (path: string) => void;
		oncopypath: (path: string) => void;
		ontoggle: (path: string) => void;
		ontrash: (row: DocumentRow) => void;
	} = $props();

	const id = $props.id();
	const dates = new Intl.DateTimeFormat(undefined, { dateStyle: 'medium', timeStyle: 'short' });
	const collator = new Intl.Collator(undefined, { numeric: true });
	const columns = [
		{ key: 'name', label: 'Name', width: 'w-[35%]' },
		{ key: 'location', label: 'Location', width: '' },
		{ key: 'date', label: 'Modified', width: 'w-[max(9rem,21%)]' },
		{ key: 'size', label: 'Size', width: 'w-[4.5rem]' }
	] as const;
	type SortColumn = typeof columns[number]['key'];
	type SortOrder = { column: SortColumn; direction: 'ascending' | 'descending' };
	type SortableRow = Omit<DocumentRow, 'path'> & { path?: string };
	let sort = $state<SortOrder>();
	const sorted = $derived(sortRows(rows, sort));
	const sortedFolders = $derived(sortRows(folders, sort));
	const selectedId = $derived(normalizePathId(selected));
	const fileActions = [
		{ id: 'preview-in-window', label: 'Preview in Window' },
		{ id: 'reveal-in-explorer', label: 'Reveal in Explorer' },
		{ id: 'copy-as-path', label: 'Copy As Path' }
	];
	const nameButtonClass = 'btn-ghost btn-sm h-auto min-h-10 w-full justify-start gap-2.5 px-3 text-left font-normal';
	let menuOpen = $state(false);
	let fromContextMenu = $state(false);
	let point = $state<{ x: number; y: number } | null>(null);
	let anchorEl = $state<HTMLButtonElement | null>(null);
	let menuPath = '';
	const items = $derived(fromContextMenu ? fileActions : [{ id: 'open', label: 'Open' }, ...fileActions]);

	function toggleSort(column: SortColumn) {
		const direction = sort?.column === column && sort.direction === 'ascending' ? 'descending' : 'ascending';
		sort = { column, direction };
	}

	function sortValue(row: SortableRow, column: SortColumn) {
		if (column === 'location') return row.path ? dirOf(row.path) : undefined;
		return row[column];
	}

	function sortRows<T extends SortableRow>(items: T[], order: SortOrder | undefined): T[] {
		if (!order) return items;
		const direction = order.direction === 'ascending' ? 1 : -1;
		return [...items].sort((a, b) => {
			const left = sortValue(a, order.column);
			const right = sortValue(b, order.column);
			if (left == null) return right == null ? collator.compare(a.name, b.name) : 1;
			if (right == null) return -1;
			const comparison = typeof left === 'number' && typeof right === 'number'
				? left - right : collator.compare(String(left), String(right));
			return direction * comparison || collator.compare(a.name, b.name);
		});
	}

	function selectRow(event: MouseEvent & { currentTarget: HTMLTableRowElement }, path: string) {
		if (busy || (event.target instanceof Element && event.target.closest('button, label[data-row-actions]'))) return;
		onselect(path);
		event.currentTarget.querySelector('button')?.focus({ preventScroll: true });
	}

	function openFileRow(event: MouseEvent, path: string) {
		if (busy || (event.target instanceof Element && event.target.closest('[data-row-actions]'))) return;
		onopen(path);
	}

	function openOnEnter(event: KeyboardEvent, open: () => void) {
		if (event.key !== 'Enter') return;
		event.preventDefault();
		open();
	}

	function showMenu(button: HTMLButtonElement, path: string, event?: MouseEvent) {
		if (event) {
			event.preventDefault();
			onselect(path);
		}
		button.focus();
		anchorEl = button;
		menuPath = path;
		fromContextMenu = !!event;
		point = event && (event.detail !== 0 || event.clientX || event.clientY)
			? { x: event.clientX, y: event.clientY }
			: null;
		menuOpen = true;
	}

	function openContextMenu(event: MouseEvent & { currentTarget: HTMLTableRowElement }, path: string) {
		const button = event.currentTarget.querySelector('button');
		if (button) showMenu(button, path, event);
	}

	function runMenuAction(action: string) {
		switch (action) {
			case 'open': onopen(menuPath); break;
			case 'preview-in-window': onpreview(menuPath); break;
			case 'reveal-in-explorer': onreveal(menuPath); break;
			case 'copy-as-path': oncopypath(menuPath); break;
		}
	}
</script>

{#snippet openButton(row: DocumentRow, index: number)}
	<label class="ms-2.5 grid w-8 shrink-0 cursor-pointer place-items-center rounded focus-within:ring-2 focus-within:ring-primary" data-row-actions>
		<input type="checkbox" class="peer checkbox checkbox-sm checkbox-primary col-start-1 row-start-1 h-6 w-6 opacity-0 checked:opacity-100"
			aria-label={$uiText('ui.documents.select_file', 'Select {name} for comparison', { name: row.name })}
			checked={checked.has(normalizePathId(row.path))} disabled={busy}
			onchange={(event) => oncheck(row.path, event.currentTarget.checked)} />
		<span class="pointer-events-none col-start-1 row-start-1 text-2xl leading-none text-[var(--docs-icon)] peer-checked:invisible" aria-hidden="true">
			<Glyph path={row.path} />
		</span>
	</label>
	<Button id={`${id}-open-${index}`} class={`${nameButtonClass} min-w-0 flex-1 pl-1`}
			disabled={busy} onclick={() => onselect(row.path)}
			onkeydown={(event) => openOnEnter(event, () => onopen(row.path))} title={row.path}>
		<span class="grid min-w-0 gap-0.5 py-1">
			<FileName name={row.name} />
			{#if row.match}<span class="truncate text-xs text-base-content/70">{row.match}</span>{/if}
		</span>
	</Button>
{/snippet}

{#snippet locationCell(path: string | undefined)}
	{@const location = path ? dirOf(path) : ''}
	<td class="truncate text-sm" title={location}>
		<span class="block truncate text-left" dir="rtl" aria-hidden="true"><bdi dir="ltr">{locationLabel(location)}</bdi></span>
		<span class="sr-only">{location}</span>
	</td>
{/snippet}

{#snippet favoriteButton(row: DocumentRow, index: number)}
	{@const starred = favorites.has(normalizePathId(row.path))}
	<IconButton id={`${id}-favorite-${index}`} label={starred
			? $uiText('ui.copy.remove_from_favorites_3', 'Remove from favorites')
			: $uiText('ui.copy.add_to_favorites_2', 'Add to favorites')}
			aria-pressed={starred} class={starred ? 'text-amber-500' : 'text-[var(--docs-icon)]'} onclick={() => ontoggle(row.path)}>
		<StarIcon title="" filled={starred} />
	</IconButton>
{/snippet}

<GridView {id} ariaLabel={label} tableClass="docs-table min-w-[34rem]" class="max-h-[25rem]">
	{#snippet headers()}
		<tr class="text-sm">
			{#each columns as column (column.key)}
				{@const direction = sort?.column === column.key ? sort.direction : undefined}
				<th scope="col" class={column.width} aria-sort={direction}>
					<Button id={`${id}-sort-${column.key}`} class="btn-link h-7 min-h-7 gap-1 px-0 font-medium text-[var(--docs-accent)]"
						onclick={() => toggleSort(column.key)}>
						{column.label}
						{#if direction}
							<ArrowUp title="" class={direction === 'descending' ? 'rotate-180' : ''} />
						{/if}
					</Button>
				</th>
			{/each}
			<th scope="col" class="w-24"><span class="sr-only">Actions</span></th>
		</tr>
	{/snippet}
	{#each sortedFolders as folder, index (folder.id)}
		{@const target = folder.path ?? folder.id}
		<!-- svelte-ignore a11y_click_events_have_key_events,a11y_no_noninteractive_element_interactions (The folder button provides keyboard access.) -->
		<tr aria-selected={selectedId === normalizePathId(target)} onclick={(event) => selectRow(event, target)}>
			<td class="!p-0">
				<Button id={id + '-folder-' + index} class={nameButtonClass} title={folder.path ?? folder.name} aria-label={folder.name}
					disabled={busy} onclick={() => onselect(target)} ondblclick={() => onfolder?.(folder)}
					onkeydown={(event) => openOnEnter(event, () => onfolder?.(folder))}>
					<span class="shrink-0 text-2xl leading-none"><Glyph name="folder" /></span>
					<span class="truncate font-semibold" title={folder.name}>{folderLabel(folder.name)}</span>
				</Button>
			</td>
			{@render locationCell(folder.path)}
			<td></td>
			<td></td>
			<td></td>
		</tr>
	{/each}
	{#each sorted as row, index (normalizePathId(row.path))}
			<!-- svelte-ignore a11y_click_events_have_key_events,a11y_no_noninteractive_element_interactions (The file name button selects the row with the keyboard.) -->
			<tr class="group" aria-selected={selectedId === normalizePathId(row.path)} onclick={(event) => selectRow(event, row.path)}
				ondblclick={(event) => openFileRow(event, row.path)}
				oncontextmenu={(event) => openContextMenu(event, row.path)}>
				<td class="!p-0"><div class="flex min-w-0">{@render openButton(row, index)}</div></td>
				{@render locationCell(row.path)}
				<td class="truncate text-sm">{row.date == null ? '—' : dates.format(row.date)}</td>
				<td class="whitespace-nowrap text-sm">{row.size == null ? '—' : formatBytes(row.size)}</td>
				<td class="!p-0" data-row-actions><div class="flex items-center">
					{@render favoriteButton(row, index)}
					<IconButton id={`${id}-trash-${index}`} label={$uiText('system.move_to_recycle_bin', 'Move to Recycle Bin')}
						danger disabled={busy} class="pointer-events-none text-[var(--docs-icon)] opacity-0 group-hover:pointer-events-auto group-hover:opacity-100 focus-visible:pointer-events-auto focus-visible:opacity-100"
						onclick={() => ontrash(row)}><Glyph name="trash" /></IconButton>
					<IconButton id={`${id}-actions-${index}`} label={$uiText('ui.documents.more_actions', 'More Actions')} aria-haspopup="dialog" class="text-[var(--docs-icon)]"
						onclick={(event) => showMenu(event.currentTarget, row.path)}><EllipsisIcon title="" /></IconButton>
				</div></td>
			</tr>
	{/each}
</GridView>
<ContextMenu id={`${id}-menu`} bind:open={menuOpen} {anchorEl} {point} {items}
	title="File actions" closeLabel="Close file actions" quickLabel="Quick actions"
	onAction={runMenuAction} dropdown />

<style>
	:global(.docs-table thead) { background: var(--docs-tint); color: inherit; }
	:global(.docs-table thead),
	:global(.docs-table tbody tr) { border-color: var(--docs-border) !important; }
	:global(.docs-table tbody tr) { cursor: pointer; }
	:global(.docs-table tbody tr:nth-child(even)) { background: var(--docs-tint); }
	:global(.docs-table tbody tr:hover) { background: var(--docs-hover); }
	:global(.docs-table tbody tr[aria-selected='true']) { background: var(--docs-selected); }
	:global(.docs-table tbody tr:focus-within) { background: var(--docs-focus); }
	:global(.docs-table tbody tr:focus-within > td:first-child) { box-shadow: inset 3px 0 var(--docs-accent); }
</style>
