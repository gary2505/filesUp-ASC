<script lang="ts">
	import { _ } from '$lib/features/languages/i18n';
	import { onDestroy, untrack } from 'svelte';
	import OfficePage from '$lib/office-v1-2/office-page.svelte';
	import type { PageRect } from '$lib/office-v1-2/office-types';
	import { documentRanges, type CompareDocument } from './compare-document';
	import { useComparison } from './store.svelte';
	import type { Side, SideState } from './types';

	let { document, file, side, onscrolltop, onscrollleft }: {
		document: CompareDocument;
		file: SideState;
		side: Side;
		onscrolltop: (top: number) => void;
		onscrollleft?: (left: number) => void;
	} = $props();
	const compare = useComparison();
	const workspace = untrack(() => document.workspace);
	const snapshot = workspace.state;
	function onPageFit(fit: { width: number; height: number }) {
		compare.setPageFit(file, fit);
	}
	onDestroy(() => compare.setPageFit(file, null));
	const revision = $derived($snapshot.info?.revision);
	const target = $derived(side === 'left' ? 'right' : 'left');
	const label = $derived($_(target === 'left' ? 'diff.block.copyLeft' : 'diff.block.copyRight'));
	type Mark = { rect: PageRect; index: number; color: string; arrow: boolean };
	let marks = $state.raw(new Map<number, Mark[]>());
	let anchors = $state.raw<PageRect[]>([]);
	let page = $state<OfficePage>();
	let pageCount = $state(0);
	let top = 0;
	let left = 0;

	export function setScrollTop(value: number) {
		top = value;
		page?.scrollTo(top, left);
	}

	export function setScrollLeft(value: number) {
		left = value;
		page?.scrollTo(top, left);
	}

	function scroll(nextTop: number, nextLeft: number) {
		top = nextTop;
		left = nextLeft;
		compare.recordPosition(file, { ...file.position, top, left, editing: false });
		onscrolltop(top);
		onscrollleft?.(left);
	}

	$effect(() => {
		const hunks = compare.hunks;
		const copied = compare.copiedBlocks.flatMap(({ feedback, fading }) =>
			feedback.ranges[side].map((span) => ({ span, fading, target: feedback.target === side }))
		);
		marks = new Map();
		anchors = [];
		if (!revision || compare.status !== 'ready' || revision !== document.revision || (!hunks.length && !copied.length)) return;
		const ranges = documentRanges(document.paragraphs, hunks, side, copied.map(({ span }) => span));
		let active = true;
		async function locate(revision: string) {
			const result = new Map<number, Mark[]>();
			const positions: PageRect[] = [];
			for (let offset = 0; offset < ranges.length && active; offset += 200) {
				const response = await workspace.client.surface(revision, {
					type: 'range-rects', ranges: ranges.slice(offset, offset + 200)
				});
				if (!active) return;
				for (const [i, rects] of (response.rangeRects ?? []).entries()) {
					const index = offset + i;
					const hunk = hunks[index];
					if (!hunk) {
						const copy = copied[index - hunks.length];
						for (const rect of rects) {
							const list = result.get(rect.page) ?? [];
							const color = copy.target ? '#64748b66' : '#30394755';
							list.push({ index: -1, rect, color: copy.fading ? color.slice(0, 7) + '22' : color, arrow: false });
							result.set(rect.page, list);
						}
						continue;
					}
					const empty = side === 'left' ? hunk.leftStart === hunk.leftEnd : hunk.rightStart === hunk.rightEnd;
					const color = empty ? '#64748b55' : hunk.kind === 'change' ? '#f59e0b45'
						: side === 'left' ? '#ef444445' : '#22c55e45';
					for (const [line, rect] of rects.entries()) {
						const list = result.get(rect.page) ?? [];
						list.push({ index, rect, color, arrow: line === 0 && !empty });
						result.set(rect.page, list);
					}
					if (rects[0]) positions[index] = rects[0];
				}
			}
			if (active) {
				marks = result;
				anchors = positions;
			}
		}
		void locate(revision).catch((error) => {
			if (active && document.current) workspace.reportError(error);
		});
		return () => { active = false; };
	});

	$effect(() => {
		if (!page || !pageCount) return;
		const position = untrack(() => file.position);
		top = position?.top ?? 0;
		left = position?.left ?? 0;
		page.scrollTo(top, left);
	});

	$effect(() => {
		const rect = anchors[compare.current];
		if (pageCount && rect && !compare.copyHolding) void page?.reveal(rect);
	});
</script>

{#if $snapshot.error}
	<p class="bg-error/10 px-2 py-1 text-sm text-error" role="alert">{$snapshot.error}</p>
{/if}
{#if $snapshot.info}
	<OfficePage
		bind:this={page}
		bind:pageCount
		{workspace}
		revision={$snapshot.info.revision}
		epoch={$snapshot.epoch}
		editable={file.loaded && $snapshot.info.capabilities.editText && !compare.saving && !compare.closePrompt && !compare.copyReview}
		viewMode="normal"
		navInStatusBar
		scrollId={'office-page-scroll-' + side}
		zoom={compare.zoom}
		fit={false}
		{onPageFit}
		onscroll={scroll}
		{marks}
		currentMark={compare.current}
		copyDirection={target}
		copyLabel={label}
		canCopy={compare.canCopyTo(target)}
		oncopy={(index) => compare.apply(index, target)}
	/>
{/if}
