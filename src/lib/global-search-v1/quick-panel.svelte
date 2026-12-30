<script lang="ts">
	import { tFallback as uiText } from '$lib/features/languages/i18n';
  // src/lib/global-search-v1/quick-panel.svelte
  // Ftop Quick-mode rows (fix #5):
  // - Recent files   → mtime scan of the CHOSEN folder ("what changed", search_recent)
  // - Largest files  → size top-N scan of the chosen folder (search_largest)
  // - Recently opened→ recent-history store ("what did I open", global)
  // - Duplicate files / Git changes → deferred to v2 (disabled rows + status message)
  import { _ } from 'svelte-i18n';
  import { recentFiles, recentFolders, type RecentEntry } from '$lib/recent/recent-history.service';

  type Props = {
    sizeMb: number;
    active: 'recent' | 'largest' | 'opened' | null;
    onRow(id: 'recent' | 'largest' | 'opened' | 'duplicates' | 'git'): void;
  };

  let { sizeMb = $bindable(100), active, onRow }: Props = $props();

  function fmtCount(n: number): string {
    return String(n);
  }

  const recentCount = $derived($recentFiles.length + $recentFolders.length);

  function rowClasses(isActive: boolean, disabled = false): string {
    const base = 'flex w-full items-center gap-3 rounded-md border border-base-300 bg-base-100 px-3 py-2 text-left';
    if (disabled) return `${base} opacity-50 cursor-not-allowed`;
    return `${base} hover:border-primary hover:bg-base-200/60 ${isActive ? 'border-primary bg-primary/10' : ''}`;
  }

  function openedLabel(e: RecentEntry): string {
    return e.isDirectory ? $_('gs.quick.openedFolder' /* Folder */) : $_('gs.quick.openedFile' /* File */);
  }
</script>

<div class="flex flex-col gap-2 px-1">
  <!-- Recent files = what CHANGED in the chosen folder -->
  <button type="button" class={rowClasses(active === 'recent')} onclick={() => onRow('recent')} aria-pressed={active === 'recent'}>
    <span class="text-lg" aria-hidden="true">🕒</span>
    <span class="min-w-0 flex-1 truncate">{$_('gs.quick.recentFiles' /* Recent files */)}</span>
    <span class="text-xs text-base-content/50" title={$_('gs.quick.recentHint' /* Recently changed in the search folder */)}>i</span>
  </button>

  <!-- Largest files = size top-N in the chosen folder -->
  <div class="flex items-center gap-2 rounded-md border border-base-300 bg-base-100 px-3 py-2 {active === 'largest' ? 'border-primary bg-primary/10' : ''}">
    <button type="button" class="flex min-w-0 flex-1 items-center gap-3 text-left" onclick={() => onRow('largest')} aria-pressed={active === 'largest'}>
      <span class="text-lg" aria-hidden="true">🗄️</span>
      <span class="min-w-0 flex-1 truncate">{$_('gs.quick.largestFiles' /* Largest files */)}</span>
    </button>
    <span class="shrink-0 text-base-content/70" aria-hidden="true">&gt;</span>
    <input
      type="number"
      min="0"
      step="10"
      class="h-8 w-24 shrink-0 rounded-md border border-base-300 bg-base-100 px-2 outline-none focus:border-primary"
      aria-label={$_('gs.quick.sizeMb' /* Minimum size in MB */)}
      bind:value={sizeMb}
    />
    <span class="shrink-0 text-xs text-base-content/50">{$uiText("gs.size.mb", "MB")}</span>
    <span class="w-4 shrink-0 text-center text-xs text-base-content/50" title={$_('gs.quick.sizeHint' /* Find files larger than this size. */)}>i</span>
  </div>

  <!-- Recently opened = MRU history (what did I open) -->
  <button type="button" class={rowClasses(active === 'opened')} onclick={() => onRow('opened')} aria-pressed={active === 'opened'}>
    <span class="text-lg" aria-hidden="true">🕘</span>
    <span class="min-w-0 flex-1 truncate">{$_('gs.quick.recentlyOpened' /* Recently opened */)}</span>
    <span class="shrink-0 text-xs text-base-content/50">{fmtCount(recentCount)}</span>
  </button>

  <!-- Deferred rows (v2) -->
  <button type="button" class={rowClasses(false, true)} disabled title={$_('gs.quick.deferred' /* Coming in a later version */)}>
    <span class="text-lg" aria-hidden="true">📄</span>
    <span class="min-w-0 flex-1 truncate">{$_('gs.quick.duplicates' /* Duplicate files */)}</span>
    <span class="text-xs text-base-content/50">v2</span>
  </button>
  <button type="button" class={rowClasses(false, true)} disabled title={$_('gs.quick.deferred' /* Coming in a later version */)}>
    <span class="text-lg" aria-hidden="true">🌿</span>
    <span class="min-w-0 flex-1 truncate">{$_('gs.quick.gitChanges' /* Git changes */)}</span>
    <span class="text-xs text-base-content/50">v2</span>
  </button>

  {#if active === 'opened'}
    <div class="max-h-32 overflow-y-auto rounded-md border border-base-300 px-2 py-1">
      {#if $recentFiles.length === 0 && $recentFolders.length === 0}
        <p class="px-1 py-1 text-xs text-base-content/50">{$_('gs.quick.noHistory' /* Nothing opened yet */)}</p>
      {:else}
        {#each [...$recentFolders, ...$recentFiles] as entry (entry.path)}
          <p class="truncate px-1 py-0.5 text-base-content/70" title={entry.path}>
            <span class="text-base-content/45">{openedLabel(entry)}</span>
            {entry.name}
          </p>
        {/each}
      {/if}
    </div>
  {/if}
</div>
