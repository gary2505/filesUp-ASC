<!--
FILE: src/lib/P2/parts/recent-item-row.svelte
USED BY: src/lib/P2/recent-view.svelte (card variant) + recent-full.svelte (line variant)
PURPOSE: One Recent item. 'card' = bordered two-line block for the overview columns;
	'line' = single-line full-width row (time pushed right, × always visible) for
	the full-list screen. The × removes the entry from Recent ONLY — never the disk item.
TRIGGER: Rendered per visible entry; click/dblclick/keyboard dispatched to parent.
EVENT FLOW: click → select | dblclick/Enter/Space → open | × / Delete → remove
FUNCTIONS: formatOpenedAt (Today/Yesterday/date + time via Intl + svelte-i18n)
CRITICAL: The × must stopPropagation so it never selects or opens the row.
	Local items render an empty cloud slot to keep icon alignment stable.
-->
<script lang="ts">
	import { _, locale } from 'svelte-i18n';
	import IconButton from '$lib/ui/tpl/icon-btn.svelte';
	import { getFileIconFromPath } from '$lib/services/IconService/consolidatedIcons';
	import type { RecentEntry } from '$lib/recent/recent-history.service';

	type Props = {
		entry: RecentEntry;
		rowId: string;
		/** 'card' = overview two-line block; 'line' = full-list single-line row */
		variant?: 'card' | 'line';
		selected?: boolean;
		missing?: boolean;
		onSelect?: (entry: RecentEntry) => void;
		onOpen?: (entry: RecentEntry) => void;
		onRemove?: (entry: RecentEntry) => void;
	};
	let {
		entry,
		rowId,
		variant = 'card',
		selected = false,
		missing = false,
		onSelect,
		onOpen,
		onRemove
	}: Props = $props();

	const icon = $derived(getFileIconFromPath(entry.path, entry.isDirectory));
	const openedLabel = $derived(formatOpenedAt(entry.openedAt));
	// 'line' rows carry the "Last opened …" prefix; cards keep the bare timestamp
	const timeLabel = $derived(
		variant === 'line' ? $_('recent.lastOpenedAt', { values: { t: openedLabel } }) : openedLabel
	);
	const fullLabel = $derived(
		new Intl.DateTimeFormat($locale || 'en', {
			dateStyle: 'full',
			timeStyle: 'medium'
		}).format(new Date(entry.openedAt))
	);
	const tooltip = $derived(`${entry.name}\n${entry.path}\n${fullLabel}`);

	/**
	 * Last-opened label: "Today, 10:42 AM" / "Yesterday, 6:20 PM" /
	 * "Nov 15, 2026, 3:45 PM" — system locale + time zone via Intl.
	 */
	function formatOpenedAt(ts: number): string {
		const d = new Date(ts);
		const now = new Date();
		const dayMs = 86400000;
		const startOfDay = (x: Date) => Date.UTC(x.getFullYear(), x.getMonth(), x.getDate());
		const dayDiff = Math.round((startOfDay(now) - startOfDay(d)) / dayMs);
		const time = new Intl.DateTimeFormat($locale || 'en', {
			hour: 'numeric',
			minute: '2-digit'
		}).format(d);
		if (dayDiff === 0) return `${$_('recent.today')}, ${time}`;
		if (dayDiff === 1) return `${$_('recent.yesterday')}, ${time}`;
		return new Intl.DateTimeFormat($locale || 'en', {
			year: 'numeric',
			month: 'short',
			day: 'numeric',
			hour: 'numeric',
			minute: '2-digit'
		}).format(d);
	}

	function handleKeydown(e: KeyboardEvent) {
		if (e.key === 'Enter' || e.key === ' ') {
			e.preventDefault();
			onOpen?.(entry);
		} else if (e.key === 'Delete') {
			e.preventDefault();
			onRemove?.(entry);
		}
	}
</script>

<div
	class="recent-row"
	class:line={variant === 'line'}
	class:selected
	class:missing
	role="button"
	tabindex="0"
	data-key={rowId}
	aria-label="{entry.name} — {openedLabel}"
	title={tooltip}
	onclick={() => onSelect?.(entry)}
	ondblclick={() => onOpen?.(entry)}
	onkeydown={handleKeydown}
>
	<!-- Cloud slot: OneDrive icon or empty spacer so file icons stay aligned -->
	<span class="recent-cloud" aria-hidden="true">{#if entry.cloud === 'onedrive'}☁️{/if}</span>
	<span class="recent-icon" aria-hidden="true">{icon}</span>

	<span class="recent-body">
		<span class="recent-name">{entry.name}</span>
		<span class="recent-time">
			{timeLabel}
			{#if missing}<span class="recent-missing-tag">{$_('recent.notFound')}</span>{/if}
		</span>
	</span>

	<!-- Remove from Recent only — stopPropagation keeps click from selecting/opening -->
	<IconButton
		id="recent-remove-{rowId}"
		label={$_('recent.removeOne')}
		title={$_('recent.removeOne')}
		danger
		class="recent-remove"
		onclick={(e) => {
			e.stopPropagation();
			onRemove?.(entry);
		}}
	>
		<svg class="h-3.5 w-3.5" viewBox="0 0 20 20" fill="currentColor" aria-hidden="true">
			<path
				fill-rule="evenodd"
				d="M4.293 4.293a1 1 0 011.414 0L10 8.586l4.293-4.293a1 1 0 111.414 1.414L11.414 10l4.293 4.293a1 1 0 01-1.414 1.414L10 11.414l-4.293 4.293a1 1 0 01-1.414-1.414L8.586 10 4.293 5.707a1 1 0 010-1.414z"
				clip-rule="evenodd"
			/>
		</svg>
	</IconButton>
</div>

<style>
	/* Card block: white surface + hairline border so it pops off the section bg
	   (--bc alpha border — --b3 was invisible in the light theme) */
	.recent-row {
		display: flex;
		align-items: center;
		gap: 6px;
		padding: 3px 4px 3px 8px;
		border: 1px solid hsl(var(--bc) / 0.18);
		border-radius: 8px;
		background: hsl(var(--b1));
		cursor: pointer;
		user-select: none;
		text-align: left;
		transition:
			background 0.12s ease,
			border-color 0.12s ease;
	}

	.recent-row:hover {
		background: hsl(var(--p) / 0.08);
		border-color: hsl(var(--p) / 0.3);
	}

	.recent-row.selected {
		background: hsl(var(--p) / 0.14);
		border-color: hsl(var(--p) / 0.4);
	}

	.recent-row:focus-visible {
		outline: 2px solid hsl(var(--p));
		outline-offset: -2px;
	}

	.recent-row.missing {
		opacity: 0.55;
	}

	/* Line variant (full-list screen): one line, time + × pinned to the right */
	.recent-row.line {
		padding: 4px 8px;
	}

	.recent-row.line .recent-body {
		flex-direction: row;
		align-items: center;
		gap: 12px;
	}

	.recent-row.line .recent-time {
		flex: 0 0 auto;
		margin-left: auto;
	}

	.recent-row.line :global(.recent-remove) {
		opacity: 0.55;
	}

	.recent-row.line:hover :global(.recent-remove),
	.recent-row.line :global(.recent-remove:focus-visible) {
		opacity: 1;
	}

	/* Fixed slots keep name/× columns aligned across rows with and without cloud */
	.recent-cloud {
		flex: 0 0 16px;
		width: 16px;
		font-size: 0.7rem;
		line-height: 1;
		text-align: center;
	}

	.recent-icon {
		flex: 0 0 20px;
		width: 20px;
		font-size: 1rem;
		line-height: 1;
		text-align: center;
	}

	.recent-body {
		flex: 1 1 auto;
		min-width: 0;
		display: flex;
		flex-direction: column;
		gap: 1px;
	}

	.recent-name {
		font-size: 0.85rem;
		font-weight: 500;
		color: hsl(var(--bc) / 0.9);
		overflow: hidden;
		text-overflow: ellipsis;
		white-space: nowrap;
	}

	.recent-row.line .recent-name {
		flex: 1 1 auto;
	}

	.recent-time {
		font-size: 0.72rem;
		color: hsl(var(--bc) / 0.55);
		overflow: hidden;
		text-overflow: ellipsis;
		white-space: nowrap;
	}

	.recent-missing-tag {
		margin-left: 6px;
		padding: 0 5px;
		border-radius: 9999px;
		border: 1px solid hsl(var(--e) / 0.4);
		color: hsl(var(--e) / 0.9);
		font-size: 0.62rem;
		line-height: 1.4;
	}

	/* × stays in the DOM (accessible) but is revealed on card hover/focus */
	.recent-row :global(.recent-remove) {
		flex: 0 0 auto;
		opacity: 0;
		height: 1.5rem;
		min-height: 1.5rem;
		width: 1.5rem;
		transition: opacity 0.12s ease;
	}

	.recent-row:hover :global(.recent-remove),
	.recent-row:focus-within :global(.recent-remove),
	.recent-row :global(.recent-remove:focus-visible) {
		opacity: 1;
	}
</style>
