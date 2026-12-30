<script lang="ts">
	import Button from '$lib/ui/tpl/button.svelte';
	import ContextMenu from '$lib/ui/tpl/contex-menu.svelte';
	import type { ContextMenuItem } from '$lib/ui/tpl/context-menu';
	import FolderIcon from '$lib/ui/icons/folder.svelte';
	import type { Filter, Location } from './model';

	let { filter, busy, locations, recent, onpick, oncreate }: {
		filter: Filter;
		busy: boolean;
		locations: Location[];
		recent: { path: string; name: string }[];
		onpick: (path: string | null) => void;
		oncreate: (format: string) => void;
	} = $props();

	const id = $props.id();
	const titles: Record<Filter, string> = {
		all: 'Create a new document', pdf: 'Create a new PDF document', word: 'Create a new Word document',
		odt: 'Create a new ODT document', text: 'Create a new text or code document', other: 'Create a new document'
	};
	const types = [
		{ id: 'docx', label: 'Word document (.docx)', filter: 'word' },
		{ id: 'odt', label: 'OpenDocument text (.odt)', filter: 'odt' },
		{ id: 'pdf', label: 'PDF (blank)', filter: 'pdf' },
		{ id: 'txt', label: 'Text file (.txt)', filter: 'text' },
		{ id: 'md', label: 'Markdown (.md)', filter: 'text' },
		{ id: 'js', label: 'JavaScript (.js)', filter: 'text' },
		{ id: 'ts', label: 'TypeScript (.ts)', filter: 'text' },
		{ id: 'json', label: 'JSON (.json)', filter: 'text' },
		{ id: 'html', label: 'HTML (.html)', filter: 'text' },
		{ id: 'xml', label: 'XML (.xml)', filter: 'text' }
	];
	let menu = $state<'open' | 'new' | 'onedrive' | 'pins' | 'recent'>('open');
	let shown = $state(false);
	let anchorEl = $state<HTMLButtonElement | null>(null);
	const cloud = $derived(locations.filter(({ tab }) => tab === 'onedrive'));
	const pins = $derived(locations.filter(({ pinned }) => pinned));
	const folders = $derived(menu === 'onedrive' ? cloud : menu === 'pins' ? pins :
		recent.slice(0, 12).map(({ path, name }) => ({ path, label: name })));
	const items = $derived.by<ContextMenuItem[]>(() => {
		if (menu === 'new') {
			const selected = types.filter((type) => type.filter === filter);
			return selected.length ? selected : types;
		}
		if (menu !== 'open') return folders.map(({ label }, index) => ({ id: `folder-${index}`, label }));
		return [
			{ id: 'local', label: 'From this PC…', shortcut: 'Ctrl+O' },
			{ id: 'onedrive', label: 'From OneDrive…', disabled: !cloud.length },
			{ id: 'pins', label: 'From Bookmarks…', disabled: !pins.length, keepOpen: true },
			{ id: 'recent', label: 'Recent folders…', disabled: !recent.length, keepOpen: true }
		].map((item) => item.id === 'onedrive' ? { ...item, keepOpen: cloud.length > 1 } : item);
	});
	const title = $derived(menu === 'new' ? titles[filter] : menu === 'open' ? 'Open files' :
		menu === 'onedrive' ? 'OneDrive folders' : menu === 'pins' ? 'Bookmarked folders' : 'Recent folders');

	function show(target: HTMLButtonElement, next: 'open' | 'new') {
		target.focus();
		anchorEl = target;
		menu = next;
		shown = true;
	}

	function choose(action: string) {
		if (menu === 'new') return oncreate(action);
		if (menu !== 'open') return onpick(folders[Number(action.slice('folder-'.length))]?.path ?? null);
		if (action === 'local') return onpick(null);
		if (action === 'onedrive' && cloud.length === 1) return onpick(cloud[0].path);
		if (action === 'onedrive' || action === 'pins' || action === 'recent') menu = action;
	}
</script>

<div class="flex shrink-0 flex-wrap items-center gap-2">
	<Button id={`${id}-open`} class="btn-primary btn-sm" aria-haspopup="dialog" aria-expanded={shown && menu !== 'new'}
		disabled={busy} onclick={(event) => show(event.currentTarget, 'open')}><FolderIcon title="" /> Open files <span aria-hidden="true">⌄</span></Button>
	<Button id={`${id}-new`} class="btn-outline btn-sm" aria-haspopup="dialog" aria-expanded={shown && menu === 'new'}
		title={titles[filter]} disabled={busy} onclick={(event) => show(event.currentTarget, 'new')}>
		<span aria-hidden="true">+</span> New <span aria-hidden="true">⌄</span>
	</Button>
</div>
<ContextMenu id={`${id}-menu`} bind:open={shown} {anchorEl} {items} {title} closeLabel="Close document menu"
	quickLabel="Quick actions" onAction={choose} />
