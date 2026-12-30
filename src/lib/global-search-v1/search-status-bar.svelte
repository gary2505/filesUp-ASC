<script lang="ts">
  // src/lib/global-search-v1/search-status-bar.svelte
  // FstatusBar (fix #7): one row for search progress, result counts and status
  // messages (Searching… / No results / errors), plus cap/skip reporting (fix #9).
  import { _ } from 'svelte-i18n';
  import type { SearchStatus } from './types';

  type Props = {
    status: SearchStatus;
    nameCount: number;
    matchCount: number;
    statCount: number;
    quickMode: boolean;
    /** The stopped branches' "Search stopped at N matches…" notices, joined for this
     *  chip's tooltip; empty while every branch finished below its limit. */
    cappedText: string;
  };

  let { status, nameCount, matchCount, statCount, quickMode, cappedText }: Props = $props();
  const message = $derived(typeof status.message === 'object'
    ? $_(status.message.key, { values: status.message.values })
    : status.message);

  const parts = $derived.by(() => {
    const list: string[] = [];
    if (quickMode) {
      if (statCount > 0) list.push($_('gs.status.statCount', { values: { n: statCount } }));
    } else {
      if (nameCount > 0) list.push($_('gs.status.nameCount', { values: { n: nameCount } }));
      if (matchCount > 0) list.push($_('gs.status.matchCount', { values: { n: matchCount } }));
    }
    return list;
  });
</script>

<div class="flex min-h-4 min-w-0 items-center gap-3 overflow-hidden" role="status" aria-live="polite">
  {#if status.kind === 'searching'}
    <span class="shrink-0 font-medium text-primary">{$_('gs.status.searching' /* Searching… */)}</span>
    {#if status.scanned != null && status.scanned > 0}
      <span class="shrink-0 text-base-content/50">{$_('gs.status.scanned', { values: { n: status.scanned } })}</span>
    {/if}
  {:else if status.kind === 'error'}
    <span class="shrink-0 font-medium text-error truncate" title={message}>{$_('gs.status.error' /* Search error: */)} {message}</span>
  {:else if status.kind === 'cancelled'}
    <span class="shrink-0 text-base-content/50">{$_('gs.status.cancelled' /* Search cancelled */)}</span>
  {:else if message}
    <span class="shrink-0 truncate text-base-content/60" title={message}>{message}</span>
  {/if}

  {#each parts as part, i (part)}
    {#if i > 0}<span class="text-base-content/30" aria-hidden="true">·</span>{/if}
    <span class="shrink-0 text-base-content/70">{part}</span>
  {/each}

  {#if status.kind === 'done' && status.truncated}
    <!-- Search label: Results capped (visible) | tooltip = the "Search stopped at {limit, number, integer} matches…" notices composed in global-search.svelte -->
    <span class="shrink-0 text-warning" title={cappedText}>{$_('gs.status.truncated' /* Results capped */)}</span>
  {/if}
  {#if status.skippedSize}
    <span class="shrink-0 text-base-content/45" title={$_('gs.status.skippedSizeHint' /* Files over the 1 MB text-search limit */)}>{$_('gs.status.skippedSize', { values: { n: status.skippedSize } })}</span>
  {/if}
  {#if status.skippedBinary}
    <span class="shrink-0 text-base-content/45" title={$_('gs.status.skippedBinaryHint' /* Binary files are not searched as text. Documents like .docx are found by name only. */)}>{$_('gs.status.skippedBinary', { values: { n: status.skippedBinary } })}</span>
  {/if}
  {#if status.skippedDenied}
    <!-- Search label: Skipped {n, plural, one {# folder} other {# folders}} due to access restrictions. (visible summary chip) -->
    <span class="shrink-0 truncate text-warning">{$_('gs.status.accessSkipped', { values: { n: status.skippedDenied } })}</span>
  {/if}
</div>
