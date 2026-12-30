<script module lang="ts">
	const illustrated = new Set([
		'home', 'explorer', 'compare', 'refresh', 'documents', 'images',
		'database', 'system', 'agent', 'extensions', 'settings'
	]);
</script>

<script lang="ts">
	let { name }: { name: string } = $props();
</script>

{#if illustrated.has(name)}
	<svg class="workspace-symbol" viewBox="0 0 24 24" fill="none" aria-hidden="true">
		{#if name === 'home'}
			<path fill="currentColor" d="M10.9 2.9a1.7 1.7 0 0 1 2.2 0l9 7.5a1 1 0 0 1-.6 1.7H20v7.7a1.4 1.4 0 0 1-1.4 1.4H14v-5.1a1.2 1.2 0 0 0-1.2-1.2h-1.6a1.2 1.2 0 0 0-1.2 1.2v5.1H5.4A1.4 1.4 0 0 1 4 19.8v-7.7H2.5a1 1 0 0 1-.6-1.7Z" />
		{:else if name === 'explorer'}
			<path fill="#eaa100" d="M1 5.5A2.5 2.5 0 0 1 3.5 3h5l2.7 2.7h9.3A2.5 2.5 0 0 1 23 8.2v10.3a2.5 2.5 0 0 1-2.5 2.5h-17A2.5 2.5 0 0 1 1 18.5Z" />
			<path fill="#ffcc22" d="M1 9.9c0-1.3 1-2.3 2.3-2.3h6L12 5.7h8.5A2.5 2.5 0 0 1 23 8.2v10.3a2.5 2.5 0 0 1-2.5 2.5h-17A2.5 2.5 0 0 1 1 18.5Z" />
		{:else if name === 'compare'}
			<path d="M2.5 7h19m-4.5-4.5L21.5 7 17 11.5M21.5 17h-19M7 12.5 2.5 17 7 21.5" stroke="var(--workspace-compare, #9dd3f3)" stroke-width="2.2" stroke-linecap="round" stroke-linejoin="round" />
		{:else if name === 'refresh'}
			<path d="M3 10a9.2 9.2 0 0 1 15.8-4.3L21 8m0-4.5V8h-4.5M21 14a9.2 9.2 0 0 1-15.8 4.3L3 16m0 4.5V16h4.5" stroke="var(--workspace-refresh, #30c6ef)" stroke-width="2.2" stroke-linecap="round" stroke-linejoin="round" />
		{:else if name === 'documents'}
			<path fill="#268fe7" d="M5 1.5h10l6 6V20a2.5 2.5 0 0 1-2.5 2.5h-13A2.5 2.5 0 0 1 3 20V4a2.5 2.5 0 0 1 2-2.5Z" />
			<path fill="#a4deff" d="M15 1.5v5a1 1 0 0 0 1 1h5Z" />
			<path d="M7.5 11h9m-9 3.5h9m-9 3.5h7" stroke="#eaf8ff" stroke-width="1.5" stroke-linecap="round" />
		{:else if name === 'images'}
			<rect x="1" y="3" width="22" height="18" rx="3.5" fill="#25ad32" />
			<circle cx="17" cy="8" r="2" fill="#efffec" />
			<path d="m3.5 17.5 4.2-4.4a1.2 1.2 0 0 1 1.7 0l2.7 2.7 3.6-4a1.2 1.2 0 0 1 1.8 0l3 3.3v3.5h-17Z" fill="#efffec" />
		{:else if name === 'database'}
			<path fill="#8a63ec" d="M2 6h20v12c0 2.7-4.5 4.8-10 4.8S2 20.7 2 18Z" />
			<ellipse cx="12" cy="6" rx="10" ry="4.8" fill="#b79bff" />
			<path d="M2 10.6c0 2.6 4.5 4.7 10 4.7s10-2.1 10-4.7M2 16c0 2.6 4.5 4.7 10 4.7s10-2.1 10-4.7" stroke="#524194" stroke-width="1.5" />
		{:else if name === 'system'}
			<rect x="1.5" y="2.5" width="21" height="15" rx="2.5" fill="#086cb0" stroke="#1cc6ef" stroke-width="2" />
			<path d="M5 10h2.5l2-3.6 3 7 2.4-4.5 1.3 1.1H19M12 18.5v3m-4 0h8" stroke="#1cc6ef" stroke-width="1.8" stroke-linecap="round" stroke-linejoin="round" />
		{:else if name === 'agent'}
			<path fill="#9255ef" d="M10.9 2.1a1.15 1.15 0 0 1 2.2 0l1.1 3.4a6.6 6.6 0 0 0 4.3 4.3l3.4 1.1a1.15 1.15 0 0 1 0 2.2l-3.4 1.1a6.6 6.6 0 0 0-4.3 4.3l-1.1 3.4a1.15 1.15 0 0 1-2.2 0l-1.1-3.4a6.6 6.6 0 0 0-4.3-4.3l-3.4-1.1a1.15 1.15 0 0 1 0-2.2l3.4-1.1a6.6 6.6 0 0 0 4.3-4.3Z" />
		{:else if name === 'extensions'}
			<path fill="var(--workspace-neutral, #adbccd)" d="M7.5 6A2.8 2.8 0 1 1 12 6h5.3A1.7 1.7 0 0 1 19 7.7V11a2.8 2.8 0 1 1 0 4.5v4.8a1.7 1.7 0 0 1-1.7 1.7h-4.6a2.8 2.8 0 1 0-5.4 0H3.7A1.7 1.7 0 0 1 2 20.3v-4.1a2.7 2.7 0 1 0 0-5V7.7A1.7 1.7 0 0 1 3.7 6Z" />
		{:else if name === 'settings'}
			<path fill="var(--workspace-neutral, #adbccd)" fill-rule="evenodd" d="M9.7 2h4.6l.6 3a7.7 7.7 0 0 1 1.8 1l2.9-1 2.3 4-2.3 2a8.3 8.3 0 0 1 0 2l2.3 2-2.3 4-2.9-1a7.7 7.7 0 0 1-1.8 1l-.6 3H9.7l-.6-3a7.7 7.7 0 0 1-1.8-1l-2.9 1-2.3-4 2.3-2a8.3 8.3 0 0 1 0-2L2.1 9l2.3-4 2.9 1a7.7 7.7 0 0 1 1.8-1Zm2.3 5.5a4.5 4.5 0 1 0 0 9 4.5 4.5 0 0 0 0-9Z" />
		{/if}
	</svg>
{:else}
	<span class="workspace-icon" class:pdf={name === 'pdf'} class:docx={name === 'docx'} aria-hidden="true">
		{#if name === 'pdf' || name === 'docx'}
			<span class="file-label">{name === 'pdf' ? 'PDF' : 'W'}</span>
		{:else}
			{name}
		{/if}
	</span>
{/if}

<style>
	.workspace-symbol {
		display: block;
		inline-size: 1em;
		block-size: 1em;
		overflow: visible;
	}

	.workspace-icon {
		display: inline-grid;
		flex: none;
		place-items: center;
		block-size: 1em;
		font-weight: 750;
		line-height: 1;
	}

	.pdf, .docx {
		inline-size: 0.86em;
		block-size: 1em;
		border-radius: 0.18em 0.27em 0.18em 0.18em;
		background: linear-gradient(145deg, #ff6956, #d71915);
		box-shadow: inset 0 0 0 1px #ffffff38, 0 2px 4px #1e387038;
		color: white;
	}

	.pdf .file-label { font-size: 0.38em; }
	.docx { background: linear-gradient(145deg, #33aaff, #0756d9); }
	.docx .file-label { font-size: 0.69em; }
</style>
