<script lang="ts">
	import Button from '$lib/ui/tpl/button.svelte';
	import ContextMenu from '$lib/ui/tpl/contex-menu.svelte';
	import type { ContextMenuItem } from '$lib/ui/tpl/context-menu';
	import ChevronDown from '$lib/ui/icons/chevron-down.svelte';
	import FolderIcon from '$lib/ui/icons/folder.svelte';
	import { tFallback as uiText } from '$lib/features/languages/i18n';
	import type { Filter } from './model';

	let { busy, filter, defaultType, onpick, oncreate, oncompare, compareTooltip, ontemplate, ondefault }: {
		busy: boolean;
		filter: Filter;
		defaultType: string;
		onpick: () => void;
		oncreate: (format: string) => void;
		oncompare?: () => void;
		compareTooltip?: string;
		ontemplate: () => void;
		ondefault: (format: string) => void;
	} = $props();

	const id = $props.id();
	const otherTooltip = 'Open others format file.';
	const openTooltips: Record<Filter, string> = {
		all: 'Open document',
		pdf: 'Open PDF file',
		word: 'Open word document',
		text: 'Open text or code file.',
		other: otherTooltip,
		odt: 'Open ODT document'
	};
	const newActions = {
		all: { format: null, tooltip: 'Create a new file' },
		pdf: { format: 'pdf', tooltip: 'Create a PDF document' },
		word: { format: 'docx', tooltip: 'Create a Word document' },
		odt: { format: 'odt', tooltip: 'Create an ODT document' },
		text: { format: 'txt', tooltip: 'Create a text or code file' },
		other: { format: null, tooltip: 'Choose a file type' }
	} satisfies Record<Filter, { format: string | null; tooltip: string }>;
	const newAction = $derived(newActions[filter]);
	const types = [
		{ id: 'docx', label: 'Word document (.docx)' },
		{ id: 'odt', label: 'OpenDocument text (.odt)' },
		{ id: 'pdf', label: 'PDF (blank)' },
		{ id: 'txt', label: 'Text file (.txt)' },
		{ id: 'md', label: 'Markdown (.md)' },
		{ id: 'js', label: 'JavaScript (.js)' },
		{ id: 'ts', label: 'TypeScript (.ts)' },
		{ id: 'json', label: 'JSON (.json)' },
		{ id: 'html', label: 'HTML (.html)' },
		{ id: 'xml', label: 'XML (.xml)' }
	];
	const titles = { new: 'New document', default: 'Default document type', more: 'More document types' };
	let menu = $state<keyof typeof titles>('new');
	let shown = $state(false);
	let anchorEl = $state<HTMLButtonElement | null>(null);
	const defaultFormat = $derived(types.find(({ id }) => id === defaultType));
	const items = $derived.by<ContextMenuItem[]>(() => {
		if (menu === 'new') {
			const formats = types.slice(0, 4).filter(({ id }) => id !== defaultType);
			if (defaultFormat) formats.unshift({ ...defaultFormat, label: defaultFormat.label + ' · Default' });
			return [
				...formats,
				{ id: 'template', label: 'From template…', separatorBefore: true },
				{ id: 'default', label: 'Set default type…' },
				{ id: 'more', label: 'More types…' }
			].map((item) => item.id === 'default' || item.id === 'more' ? { ...item, keepOpen: true } : item);
		}
		if (menu === 'default') return [
			...types.map((type) => ({ ...type, label: type.id === defaultType ? type.label + ' · Default' : type.label })),
			{ id: 'clear', label: 'Clear default', disabled: !defaultFormat, separatorBefore: true }
		];
		return types.slice(4).filter(({ id }) => filter === 'other' || id !== defaultType);
	});

	function showNew(target: HTMLButtonElement) {
		if (newAction.format) {
			oncreate(newAction.format);
			return;
		}
		target.focus();
		anchorEl = target;
		menu = filter === 'other' ? 'more' : 'new';
		shown = true;
	}

	function choose(action: string) {
		if (menu === 'default') return ondefault(action === 'clear' ? '' : action);
		if (action === 'default' || action === 'more') menu = action;
		else if (action === 'template') ontemplate();
		else oncreate(action);
	}
</script>

{#snippet compareButton()}
	<Button id={id + '-compare'} class="docs-button docs-command h-11 min-h-11 px-4 disabled:pointer-events-none disabled:opacity-50"
		disabled={busy || !!compareTooltip} onclick={oncompare}>
		{$uiText('diff.sidebar.label', 'Compare')}
	</Button>
{/snippet}

<div class="flex flex-wrap items-center gap-3">
	<Button id={id + '-open'} class="docs-button docs-command docs-primary h-11 min-h-11 px-4"
		title={openTooltips[filter]} disabled={busy} onclick={onpick}>
		<FolderIcon title="" size={20} /> Open File...
	</Button>
	<Button id={id + '-new'} class="docs-button docs-command h-11 min-h-11 px-4"
		title={newAction.tooltip} aria-haspopup={newAction.format ? undefined : 'dialog'}
		aria-expanded={newAction.format ? undefined : shown}
		disabled={busy} onclick={(event) => showNew(event.currentTarget)}>
		<span aria-hidden="true" class="text-2xl font-normal leading-none text-[var(--docs-accent)]">+</span> New
		{#if !newAction.format}<ChevronDown title="" />{/if}
	</Button>
	{#if oncompare}
		{#if compareTooltip}
			<!-- svelte-ignore a11y_no_noninteractive_tabindex (Make the disabled button's tooltip reachable by keyboard.) -->
			<div class="tooltip tooltip-bottom [&:focus-visible::before]:opacity-100 [&:focus-visible::after]:opacity-100"
				role="group" tabindex="0" aria-label={compareTooltip} data-tip={compareTooltip}>
				{@render compareButton()}
			</div>
		{:else}
			{@render compareButton()}
		{/if}
	{/if}
</div>
<ContextMenu id={id + '-menu'} bind:open={shown} {anchorEl} {items} title={titles[menu]} closeLabel="Close document menu"
	quickLabel="Quick actions" onAction={choose} dropdown />
