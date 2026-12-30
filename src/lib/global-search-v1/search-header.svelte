<script lang="ts" module>
  // Search-path history store: one app-wide list (last 20 roots, favorites survive the
  // recency trim) shared with global-search.svelte, which records a path when a search
  // actually starts. Same rules and helpers as the find history (cm-find-history.ts).
  import { loadFindHistory, recordFindTerm, saveFindHistory } from '$lib/P3/Preview/codemirror/cm-find-history';

  export const PATH_HISTORY_KEY = 'filesup.globalSearch.pathHistory';

  /** `path` moves to the front (newest) and keeps its favorite status. */
  export function recordSearchPath(path: string): void {
    const stored = loadFindHistory(PATH_HISTORY_KEY);
    const next = recordFindTerm(stored, path);
    if (next === stored) return;
    saveFindHistory(PATH_HISTORY_KEY, next);
  }
</script>

<script lang="ts">
  // src/lib/global-search-v1/search-header.svelte
  // Ftop header row (fix #7): title, folder picker + editable path with the mode checkboxes
  // overlaid on its right end, Fullscreen/Restore + Close × at the far right. Doubles as the
  // popup drag handle. A chevron inside the path input's left end lists the recent search
  // paths (same UI as the Find input's history).
  import { _ } from 'svelte-i18n';
  import ChevronDownIcon from '$lib/ui/icons/chevron-down.svelte';
  import StarIcon from '$lib/ui/icons/star.svelte';
  import type { FindHistoryItem } from '$lib/P3/Preview/codemirror/cm-find-history';
  import Popup from '$lib/ui/tpl/popup.svelte';
  import EllipsisIcon from '$lib/ui/icons/ellipsis.svelte';
  import FolderIcon from '$lib/ui/icons/folder.svelte';
  import MaximizeIcon from '$lib/ui/icons/maximize.svelte';
  import RestoreIcon from '$lib/ui/icons/restore.svelte';
  import XIcon from '$lib/ui/icons/x.svelte';
  import Input from '$lib/ui/tpl/input.svelte';
  import { trackOverlayWidth } from './input-overlay';
  import type { SearchMode } from './types';

  type Props = {
    folder: string;
    fullscreen: boolean;
    modes: Record<SearchMode, boolean>;
    onChooseFolder(): void;
    onToggleFullscreen(): void;
    onClose(): void;
    onSetMode(mode: SearchMode, checked: boolean): void;
    /** The search root holds at least one subfolder: only then is the toggle shown. */
    hasSubfolders: boolean;
    /** Search inside the subfolders of the search root too. */
    subfolders: boolean;
    onSetSubfolders(checked: boolean): void;
    /** The search details block (Include / Exclude) is shown (kebab toggle state). */
    detailsOpen: boolean;
    onToggleDetails(): void;
  };

  let { folder = $bindable(''), fullscreen, modes, onChooseFolder, onToggleFullscreen, onClose, onSetMode, hasSubfolders, subfolders, onSetSubfolders, detailsOpen, onToggleDetails }: Props = $props();

  const MODE_ROWS: { id: SearchMode; labelKey: string }[] = [
    { id: 'text', labelKey: 'gs.mode.text' },
    { id: 'file', labelKey: 'gs.mode.file' },
    { id: 'folder', labelKey: 'gs.mode.folder' },
    { id: 'quick', labelKey: 'gs.mode.quick' }
  ];

  // ---- Search-path history (chevron inside the path input's left end) ---------------
  // Same rules as the Find input's history: favorites survive the 20-item recency trim.
  let pathHistory = $state<FindHistoryItem[]>([]);
  let pathHistoryOpen = $state(false);
  let pathHistoryActiveIdx = $state(-1);
  /** The chevron the history popup anchors to (the list opens beside the icon, tops
   *  aligned). tpl Popup portals the list over the search popup — an inline absolute
   *  list is clipped by the popup's scroll body. */
  let pathHistoryAnchor: HTMLElement | null = $state(null);
  /** When dismissal came from a pointer outside the popup (the chevron itself, the path
   *  input included), that click is already answered — the chevron's own click must not
   *  immediately reopen the list. */
  let outsideClosedAt = 0;

  /** The tpl Input renders the id on the native input; ref-binding isn't exposed. */
  function pathInput(): HTMLInputElement | null {
    return document.getElementById('gs-folder-path') as HTMLInputElement | null;
  }

  function closePathMenu(): void {
    pathHistoryOpen = false;
    pathHistoryActiveIdx = -1;
  }

  function togglePathMenu(): void {
    if (Date.now() - outsideClosedAt < 250) return;
    if (pathHistoryOpen) {
      closePathMenu();
    } else {
      pathHistory = loadFindHistory(PATH_HISTORY_KEY);
      pathHistoryActiveIdx = -1;
      pathHistoryOpen = true;
    }
    pathInput()?.focus();
  }

  /** Picking a path re-binds the search root: the popup's own effects re-arm the search. */
  function selectPathItem(path: string): void {
    closePathMenu();
    folder = path;
    pathInput()?.focus();
  }

  function togglePathFavorite(path: string): void {
    pathHistory = pathHistory.map((h) => (h.term === path ? { ...h, fav: !h.fav } : h));
    saveFindHistory(PATH_HISTORY_KEY, pathHistory);
    pathInput()?.focus();
  }

  function removePathItem(path: string): void {
    pathHistory = pathHistory.filter((h) => h.term !== path);
    saveFindHistory(PATH_HISTORY_KEY, pathHistory);
    if (pathHistoryActiveIdx >= pathHistory.length) pathHistoryActiveIdx = pathHistory.length - 1;
    pathInput()?.focus();
  }

  function clearPathHistory(): void {
    pathHistory = [];
    saveFindHistory(PATH_HISTORY_KEY, []);
    closePathMenu();
    pathInput()?.focus();
  }

  // Esc closes the list alone (captured on window: the popup's own Escape handler would
  // otherwise close the whole search), like the Find input's history.
  $effect(() => {
    if (!pathHistoryOpen) return;
    const onEscape = (e: KeyboardEvent): void => {
      if (e.key !== 'Escape') return;
      e.preventDefault();
      e.stopPropagation();
      closePathMenu();
      pathInput()?.focus();
    };
    window.addEventListener('keydown', onEscape, true);
    return () => window.removeEventListener('keydown', onEscape, true);
  });

  // Dismiss on pointerdown / contextmenu outside the portaled list. The tpl handles its
  // own overlay, but the search popup paints above that overlay (z-50 over z-40), so its
  // clicks — the path input included — and right-clicks never reach the tpl. This capture
  // handler answers them; inside the list nothing is dismissed (star / × keep working).
  $effect(() => {
    if (!pathHistoryOpen) return;
    const outside = (target: EventTarget | null): boolean => {
      const el = target instanceof Element ? target : null;
      if (el?.closest('#gs-path-history-popup')) return false;
      closePathMenu();
      outsideClosedAt = Date.now();
      return true;
    };
    const onPointerDown = (e: PointerEvent): void => {
      outside(e.target);
    };
    const onContextMenu = (e: MouseEvent): void => {
      if (outside(e.target)) e.preventDefault();
    };
    window.addEventListener('pointerdown', onPointerDown, true);
    window.addEventListener('contextmenu', onContextMenu, true);
    return () => {
      window.removeEventListener('pointerdown', onPointerDown, true);
      window.removeEventListener('contextmenu', onContextMenu, true);
    };
  });

  function onPathKeydown(e: KeyboardEvent): void {
    // List open: ↑↓ move its highlight, Enter picks that row.
    if (pathHistoryOpen && (e.key === 'ArrowDown' || e.key === 'ArrowUp')) {
      e.preventDefault();
      if (pathHistory.length > 0) {
        pathHistoryActiveIdx =
          e.key === 'ArrowDown'
            ? pathHistoryActiveIdx < pathHistory.length - 1
              ? pathHistoryActiveIdx + 1
              : 0
            : pathHistoryActiveIdx > 0
              ? pathHistoryActiveIdx - 1
              : pathHistory.length - 1;
      }
      return;
    }
    if (e.key === 'Enter' && !e.isComposing && e.keyCode !== 229) {
      e.preventDefault();
      if (pathHistoryOpen && pathHistoryActiveIdx >= 0 && pathHistoryActiveIdx < pathHistory.length) {
        selectPathItem(pathHistory[pathHistoryActiveIdx].term);
        return;
      }
      closePathMenu();
    }
  }
</script>

<!-- CRITICAL: data-popup-drag-handle makes this row the popup drag handle (hideHeader
     template delegation); every interactive child carries data-popup-no-drag. -->
<div class="flex cursor-move items-center gap-2" data-popup-drag-handle="true">
  <h2 class="min-w-0 shrink-0 select-none pl-1 font-semibold" title={$_('gs.title' /* Search */)}>{$_('gs.title' /* Search */)}</h2>

  <button
    type="button"
    class="btn btn-ghost btn-sm btn-square h-8 min-h-8 w-8 shrink-0 border border-base-300 shadow-none hover:border-primary hover:bg-base-200 hover:text-primary"
    aria-label={$_('gs.pickFolder' /* Choose search folder */)}
    title={$_('gs.pickFolder' /* Choose search folder */)}
    data-popup-no-drag="true"
    onclick={onChooseFolder}
  >
    <FolderIcon class="h-4 w-4" title={$_('gs.pickFolder' /* Choose search folder */)} />
  </button>

  <!-- Mode checkboxes (Text + File + Folder combinable; Quick exclusive, fix #2): absolute
       overlay on the path input's right end (same layout as the Find bar's option toggles).
       The input's right padding tracks the measured overlay width (--gs-modes-w) so a long
       path never runs under them. Direct child only: the checkboxes are inputs too. The Subfolders
       toggle ends the row while the search root holds one. -->
  <div
    class="relative min-w-0 flex-1 [&>input]:pr-[var(--gs-modes-w,12rem)] [&>input]:pl-8"
    data-popup-no-drag="true"
  >
    <Input
      id="gs-folder-path"
      type="text"
      bind:value={folder}
      ariaLabel={$_('gs.searchFolder' /* Search folder */)}
      placeholder={$_('gs.searchFolderPlaceholder' /* Folder to search in */)}
      oninput={closePathMenu}
      onkeydown={onPathKeydown}
    />
    <!-- Search path history: a chevron INSIDE the path input's left end (same as the Find
         input's history chevron); the input's left padding keeps the path clear of it. -->
    <div class="pointer-events-none absolute inset-y-0 left-1 flex items-center">
      <!-- Search label: Search history (tooltip + aria-label) -->
      <button
        type="button"
        bind:this={pathHistoryAnchor}
        class="btn btn-ghost btn-xs h-6 min-h-6 w-6 px-0 shadow-none pointer-events-auto {pathHistoryOpen ? 'bg-primary/20 text-primary' : 'text-base-content/70'}"
        aria-haspopup="dialog"
        aria-expanded={pathHistoryOpen}
        aria-controls={pathHistoryOpen ? 'gs-path-history-popup' : undefined}
        aria-label={$_('gs.history.open')}
        title={$_('gs.history.open')}
        onclick={togglePathMenu}
      >
        <ChevronDownIcon title="" />
      </button>
    </div>
    <!-- Search label: Recent searches (popup title + menu aria-label) | No recent searches -->
    <!-- tpl Popup anchored to the chevron (placement right: the list's left edge sits
         4px right of the icon, tops aligned — it opens beside the icon, never covering
         it): portals OVER the search popup, compact draggable header, Esc / outside
         click / right-click close. Keyboard ↑↓ / Enter stay on the input (trapFocus
         false). [&_.btn]:[font-size:inherit] keeps DaisyUI btn sizes at the root
         cascade — the portal lands outside the search popup's own font root (the
         text-sm wrapper does the same for the rows). -->
    <Popup
      id="gs-path-history-popup"
      bind:open={pathHistoryOpen}
      title={$_('gs.history.menu')}
      compact
      trapFocus={false}
      width="360px"
      anchorEl={pathHistoryAnchor}
      placement="right"
      bodyClass="!p-1 [&_.btn]:[font-size:inherit]"
      onClose={closePathMenu}
    >
      <div class="text-sm" role="menu" aria-label={$_('gs.history.menu')}>
        {#if pathHistory.length === 0}
          <div class="px-3 py-1.5 text-base-content/60">{$_('gs.history.empty')}</div>
        {:else}
          {#each pathHistory as item, idx (item.term)}
            <!-- The row is a search path; star (favorite) + × (delete) show on row hover only. -->
            <div class="group flex items-center {idx === pathHistoryActiveIdx ? 'bg-base-200' : 'hover:bg-base-200'}">
              <button
                type="button"
                role="menuitem"
                class="min-w-0 flex-1 truncate px-3 py-1.5 text-left"
                title={item.term}
                onclick={() => selectPathItem(item.term)}
              >
                {item.term}
              </button>
              <span class="hidden shrink-0 items-center gap-0.5 pr-1 group-hover:flex">
                <!-- Search label: Add to favorites | Remove from favorites -->
                <button
                  type="button"
                  class="btn btn-ghost btn-xs h-6 min-h-6 w-6 px-0 shadow-none {item.fav ? 'text-warning' : 'text-base-content/60'}"
                  aria-pressed={item.fav}
                  aria-label={$_(item.fav ? 'gs.history.removeFavorite' : 'gs.history.addFavorite')}
                  title={$_(item.fav ? 'gs.history.removeFavorite' : 'gs.history.addFavorite')}
                  onclick={() => togglePathFavorite(item.term)}
                >
                  <StarIcon size={12} filled={item.fav} title="" />
                </button>
                <!-- Search label: Delete (tooltip) | Delete from history (aria-label) -->
                <button
                  type="button"
                  class="btn btn-ghost btn-xs h-6 min-h-6 w-6 px-0 shadow-none text-base-content/60"
                  aria-label={$_('gs.history.deleteAria')}
                  title={$_('common.delete')}
                  onclick={() => removePathItem(item.term)}
                >
                  <XIcon size={12} title="" />
                </button>
              </span>
            </div>
          {/each}
          <div class="my-1 h-px bg-base-300" role="separator"></div>
          <!-- Search label: Clear history -->
          <button
            type="button"
            role="menuitem"
            class="block w-full px-3 py-1.5 text-left text-base-content/60 hover:bg-base-200 hover:text-base-content"
            onclick={clearPathHistory}
          >
            {$_('gs.history.clear')}
          </button>
        {/if}
      </div>
    </Popup>
    <!-- Search label (aria-label): Search modes -->
    <div
      use:trackOverlayWidth={'--gs-modes-w'}
      class="pointer-events-none absolute inset-y-0 right-1 flex items-center gap-5"
      role="group"
      aria-label={$_('gs.modes' /* Search modes */)}
    >
      {#snippet checkbox(labelKey: string, hintKey: string, checked: boolean, setChecked: (checked: boolean) => void)}
        <!-- Search label (caption, tooltip): Text, Search inside text files | File, Find files by name | Folder, Find folders by name | Quick, Recent, largest, opened (exclusive) | Subfolders, Also search inside subfolders (off: this folder only) -->
        <label class="pointer-events-auto flex cursor-pointer items-center gap-2 text-xs select-none" title={$_(hintKey)}>
          <input
            type="checkbox"
            class="checkbox checkbox-xs checkbox-primary"
            {checked}
            onchange={(e) => setChecked(e.currentTarget.checked)}
          />
          <span>{$_(labelKey)}</span>
        </label>
      {/snippet}
      {#each MODE_ROWS as row (row.id)}
        {@render checkbox(row.labelKey, `gs.mode.${row.id}.hint`, modes[row.id], (checked: boolean) => onSetMode(row.id, checked))}
      {/each}
      <!-- Subfolders: shown only while the search root holds one. On = the search goes into
           them, off = the root's own entries only (Rust: includeSubfolders). -->
      {#if hasSubfolders}
        {@render checkbox('gs.mode.subfolders', 'gs.mode.subfolders.hint', subfolders, onSetSubfolders)}
      {/if}
    </div>
  </div>

  <!-- Search label: Show include and exclude rules. | Hide include and exclude rules. -->
  <button
    type="button"
    class="btn btn-ghost btn-sm btn-square h-8 min-h-8 w-8 shrink-0 shadow-none hover:border-primary hover:bg-base-200 hover:text-primary {detailsOpen ? 'bg-primary/20 text-primary' : ''}"
    aria-pressed={detailsOpen}
    aria-label={$_(detailsOpen ? 'gs.details.hide' /* Hide include and exclude rules. */ : 'gs.details.toggle' /* Show include and exclude rules. */)}
    title={$_(detailsOpen ? 'gs.details.hide' /* Hide include and exclude rules. */ : 'gs.details.toggle' /* Show include and exclude rules. */)}
    data-popup-no-drag="true"
    onclick={onToggleDetails}
  >
    <EllipsisIcon class="h-4 w-4" title={$_(detailsOpen ? 'gs.details.hide' /* Hide include and exclude rules. */ : 'gs.details.toggle' /* Show include and exclude rules. */)} />
  </button>

  <button
    type="button"
    class="btn btn-ghost btn-sm btn-square h-8 min-h-8 w-8 shrink-0 shadow-none hover:border-primary hover:bg-base-200 hover:text-primary"
    aria-label={fullscreen ? $_('gs.restore' /* Restore */) : $_('gs.fullscreen' /* Fullscreen */)}
    title={fullscreen ? $_('gs.restore' /* Restore */) : $_('gs.fullscreen' /* Fullscreen */)}
    data-popup-no-drag="true"
    onclick={onToggleFullscreen}
  >
    {#if fullscreen}
      <RestoreIcon class="h-4 w-4" title={$_('gs.restore' /* Restore */)} />
    {:else}
      <MaximizeIcon class="h-4 w-4" title={$_('gs.fullscreen' /* Fullscreen */)} />
    {/if}
  </button>

  <button
    type="button"
    class="btn btn-ghost btn-sm btn-square h-8 min-h-8 w-8 shrink-0 shadow-none hover:border-primary hover:bg-base-200 hover:text-primary"
    aria-label={$_('gs.close' /* Close */)}
    title={$_('gs.close' /* Close */)}
    data-popup-no-drag="true"
    onclick={onClose}
  >
    <XIcon class="h-4 w-4" title={$_('gs.close' /* Close */)} />
  </button>
</div>
