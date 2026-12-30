<script lang="ts">
	import WorkspaceIcon from '$lib/home-page/homepage-v1-0/workspace-icon.svelte';
	import ClockIcon from '$lib/ui/icons/clock.svelte';
	import StarIcon from '$lib/ui/icons/star.svelte';
	import FileIcon from '$lib/ui/icons/file.svelte';
	import { documentFormat } from './model';

	let { name = '', path }: { name?: string; path?: string } = $props();
	const glyph = $derived(path ? documentFormat(path) ?? 'file' : name);
	const paths: Record<string, string> = {
		search: 'M15.5 15.5 21 21M17 10a7 7 0 1 1-14 0 7 7 0 0 1 14 0Z',
		'this-pc': 'M3 4h18v12H3zM12 16v4m-5 0h10',
		downloads: 'M12 3v12m-4-4 4 4 4-4M4 16v4h16v-4',
		other: 'm12 3 9 5-9 5-9-5 9-5ZM3 12l9 5 9-5M3 16l9 5 9-5',
		all: 'M4 3h16v18H4zM8 8h8m-8 4h8m-8 4h5',
		info: 'M21 12a9 9 0 1 1-18 0 9 9 0 0 1 18 0ZM12 11v5m0-8v.1',
		trash: 'M3 6h18m-2 0-1 14H6L5 6m4 0V3h6v3m-5 4v6m4-6v6',
		external: 'M13 4h7v7m0-7-8 8m7 1v7H4V5h7'
	};
</script>

{#if glyph === 'pdf' || glyph === 'word' || glyph === 'documents' || glyph === 'folder' || glyph === 'odt'}
	<span aria-hidden="true" class="contents">
		<WorkspaceIcon name={glyph === 'word' ? 'docx' : glyph === 'folder' ? 'explorer' : glyph === 'odt' ? 'documents' : glyph} />
	</span>
{:else if glyph === 'recent'}
	<ClockIcon title="" class="h-[1em] w-[1em]" />
{:else if glyph === 'favorites' || glyph === 'bookmarks'}
	<StarIcon title="" filled={glyph === 'bookmarks'} class="h-[1em] w-[1em]" />
{:else if glyph === 'onedrive'}
	<svg viewBox="0 0 24 24" class="glyph" aria-hidden="true">
		<path fill="#0078d4" d="M7 17h11a4.5 4.5 0 0 0 .7-8.94A6 6 0 0 0 7.6 7.1 5 5 0 0 0 7 17Z" />
		<path fill="#29a5fa" d="M2 13.5A4.5 4.5 0 0 1 6.5 9c1.5 0 2.5.6 3.5 1.4l5.8 4.2A4 4 0 0 0 18 16h2a4 4 0 0 1-3.5 2H6.5A4.5 4.5 0 0 1 2 13.5Z" />
	</svg>
{:else if paths[glyph] && !path}
	<svg viewBox="0 0 24 24" class="glyph" fill="none" stroke="currentColor" stroke-width="1.8" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true">
		<path d={paths[glyph]} />
	</svg>
{:else}
	<FileIcon title="" class="h-[1em] w-[1em]" />
{/if}

<style>
	.glyph { width: 1em; height: 1em; flex: none; }
</style>
