<script lang="ts">
  // src/lib/global-search-v1/ignore-rules-panel.svelte
  // Search ignore rules: the editor behind the chevron of the Exclude row. It lies over
  // the results area of the popup grid (row 2) while the search stays where it is.
  // - "Files and folders": a lazy checkbox tree. A check adds the item's exact rule line
  //   to the folder draft, an uncheck removes that line only.
  // - "Edit patterns": the rules themselves, one pattern per line — the store's global
  //   rules and the search folder's own rules (the store is ONE JSON file,
  //   %APPDATA%\FilesUp\.search-ignore.json; the folder rules apply to that folder and
  //   all its descendants).
  // Both tabs work on ONE unsaved draft of the store. The search folder's `.ignore` is a
  // separate source — shown by its rules and edited only on request — and is never
  // copied into the store. The draft belongs to `draftRoot`, the folder selected when
  // the panel opened: its rules can only be saved under that folder's key, never into a
  // folder picked later. The tree starts at that same folder, and the popup opens down
  // while the panel is open so the tree has room.
  import { _ } from 'svelte-i18n';
  import Tabs from '$lib/ui/tpl/tabs.svelte';
  import { clickOutside } from '$lib/shared/clickOutside';
  import { readIgnoreStore, writeIgnoreFile, writeIgnoreStore } from './services/search.service';
  import { ignoreFilePath, pickerRule, addRule, pickerRules, removeRule, ruleCount } from './ignore-rules';
  import IgnoreTree from './ignore-tree.svelte';
  import type { IgnoreFileStatus, IgnoreTarget } from './types';

  type Tab = 'picker' | 'patterns';

  /** The store draft: the two edited texts plus the on-disk state behind them. */
  type StoreDraft = {
    status: IgnoreFileStatus;
    /** Texts as loaded (LF): the baseline of the unsaved-changes check. */
    savedGlobal: string;
    savedFolder: string;
    /** The unsaved drafts, LF line breaks. */
    global: string;
    folder: string;
    /** Stamp of the store on disk; Save hands it back so a changed store is not replaced. */
    stamp: string;
    invalidPatterns: string[];
    error: string | null;
    /** Where the store lives on disk (shown in the header). */
    storePath: string;
  };

  function emptyStore(): StoreDraft {
    return {
      status: 'missing',
      savedGlobal: '',
      savedFolder: '',
      global: '',
      folder: '',
      stamp: 'missing',
      invalidPatterns: [],
      error: null,
      storePath: ''
    };
  }

  /** The `.ignore` draft: what is on disk (`saved`, `stamp`) and what is edited (`text`). */
  type FileDraft = {
    status: IgnoreFileStatus;
    saved: string;
    text: string;
    stamp: string;
    invalidPatterns: string[];
    error: string | null;
  };

  function emptyDraft(): FileDraft {
    return { status: 'missing', saved: '', text: '', stamp: 'missing', invalidPatterns: [], error: null };
  }

  type Props = {
    /** Folder the panel was opened for — the only one the draft can be saved into. */
    draftRoot: string;
    /** The search folder selected right now (it may have changed since). */
    searchFolder: string;
    /** The draft has unsaved rules: the chevron then keeps the editor open. */
    dirty: boolean;
    /** Close the editor (the draft is discarded). */
    onClose(): void;
    /** A save finished: `changed` is false when there was nothing to write. */
    onSaved(changed: boolean): void;
  };

  let { draftRoot, searchFolder, dirty = $bindable(false), onClose, onSaved }: Props = $props();

  let store = $state<StoreDraft>(emptyStore());
  let ignore = $state<FileDraft>(emptyDraft());
  let loading = $state(true);
  let loadError = $state<string | null>(null);
  // Opens on the picker tab, as asked.
  let tab = $state<Tab>('picker');
  /** What the Edit patterns tab shows: `.ignore` only after its explicit Edit action. */
  let editing = $state<IgnoreTarget>('store');
  let saving = $state(false);
  /** A save that did not go through: the reason, and — after a conflict — the stamp
   *  needed to overwrite the changed file on a second, explicit step. */
  let saveError = $state<{ target: IgnoreTarget; message: string; conflictStamp: string | null } | null>(null);
  /** The search folder changed while the draft has unsaved rules. */
  let rootChanged = $state(false);
  let panelEl = $state<HTMLElement | null>(null);

  /** The picker rules (and so the footer's count) live in the folder draft. */
  const selectedCount = $derived(pickerRules(store.folder).length);
  const tabs = $derived([
    { id: 'picker', label: $_('gs.ignore.tab.picker'), closable: false },
    { id: 'patterns', label: $_('gs.ignore.tab.patterns'), closable: false }
  ]);
  /** Name behind the {file} of the Save/Create label and the messages. */
  const targetFile = $derived(editing === 'store' ? '.search-ignore.json' : '.ignore');
  const primaryLabel = $derived(
    editing === 'store'
      ? store.status === 'missing'
        ? $_('gs.ignore.create', { values: { file: targetFile } })
        : $_('gs.ignore.save', { values: { file: targetFile } })
      : ignore.status === 'missing'
        ? $_('gs.ignore.create', { values: { file: targetFile } })
        : $_('gs.ignore.save', { values: { file: targetFile } })
  );

  /** A missing store (or `.ignore`) can be created; a readable one edited. */
  function editable(target: IgnoreTarget): boolean {
    return target === 'store' ? store.status === 'ok' || store.status === 'missing' : ignore.status === 'ok' || ignore.status === 'missing';
  }

  function targetPath(target: IgnoreTarget): string {
    return target === 'store' ? store.storePath : ignoreFilePath(draftRoot, '.ignore');
  }

  function hasUnsaved(): boolean {
    return store.global !== store.savedGlobal || store.folder !== store.savedFolder || ignore.text !== ignore.saved;
  }

  const canClose = (): boolean => !loading && !saving && !hasUnsaved();

  /** A click outside closes the editor only while nothing is unsaved. */
  function closeIfClean(): void {
    if (canClose()) onClose();
  }

  // The store (and with it the root's `.ignore`) loads when the panel opens. A missing
  // store is normal; one that cannot be read is reported and stays closed for editing.
  $effect(() => {
    const root = draftRoot;
    let stale = false;
    void readIgnoreStore(root)
      .then((view) => {
        if (stale) return;
        const text = (t: string): string => t.replace(/\r\n/g, '\n');
        store = {
          status: view.status,
          savedGlobal: text(view.global),
          savedFolder: text(view.folder),
          global: text(view.global),
          folder: text(view.folder),
          stamp: view.stamp,
          invalidPatterns: view.invalidPatterns,
          error: view.error,
          storePath: view.storePath
        };
        ignore = {
          status: view.ignore.status,
          saved: text(view.ignore.content),
          text: text(view.ignore.content),
          stamp: view.ignore.stamp,
          invalidPatterns: view.ignore.invalidPatterns,
          error: view.ignore.error
        };
        loading = false;
      })
      .catch((e: unknown) => {
        if (stale) return;
        loadError = e instanceof Error ? e.message : String(e);
        loading = false;
      });
    return () => {
      stale = true;
    };
  });

  // The parent asks through this flag before it closes the editor from the chevron.
  $effect(() => {
    dirty = hasUnsaved();
  });

  // The search folder changed while the panel is open. Without unsaved rules the panel
  // just closes. With unsaved ones the draft stays bound to the folder it was opened
  // for and is never saved under the new one — the user is asked what to do.
  $effect(() => {
    if (loading) return;
    if (searchFolder === draftRoot) {
      rootChanged = false;
    } else if (hasUnsaved()) {
      rootChanged = true;
    } else if (!saving) {
      onClose();
    }
  });

  // Keyboard focus moves into the panel when it opens.
  $effect(() => {
    panelEl?.focus();
  });

  // Esc never discards unsaved rules: it closes the editor only while nothing is
  // unsaved. Captured on window — the popup's own Escape listens on the document and
  // would otherwise close the whole search.
  $effect(() => {
    const onEscape = (e: KeyboardEvent): void => {
      if (e.key !== 'Escape') return;
      e.preventDefault();
      e.stopPropagation();
      if (canClose()) onClose();
    };
    window.addEventListener('keydown', onEscape, true);
    return () => window.removeEventListener('keydown', onEscape, true);
  });

  /** Picker: a check adds the item's exact rule line, an uncheck removes that line only. */
  function onPick(relPath: string, isDir: boolean, checked: boolean): void {
    const rule = pickerRule(relPath, isDir);
    store.folder = checked ? addRule(store.folder, rule) : removeRule(store.folder, rule);
  }

  /** Write every changed draft, each only over the file state it was loaded from. */
  async function persist(): Promise<{ ok: boolean; changed: boolean }> {
    let changed = false;
    if (store.global !== store.savedGlobal || store.folder !== store.savedFolder) {
      const outcome = await writeIgnoreStore(draftRoot, store.global, store.folder, store.stamp);
      if (outcome.status === 'conflict') {
        // The store changed on disk: the draft stays; overwriting is a second, explicit step.
        saveError = {
          target: 'store',
          message: $_('gs.ignore.conflict', { values: { file: targetPath('store') } }),
          conflictStamp: outcome.stamp
        };
        return { ok: false, changed };
      }
      store.savedGlobal = store.global;
      store.savedFolder = store.folder;
      store.stamp = outcome.stamp;
      store.status = 'ok';
      store.invalidPatterns = [];
      changed = true;
    }
    if (ignore.text !== ignore.saved) {
      const outcome = await writeIgnoreFile(draftRoot, '.ignore', ignore.text, ignore.stamp);
      if (outcome.status === 'conflict') {
        saveError = {
          target: '.ignore',
          message: $_('gs.ignore.conflict', { values: { file: targetPath('.ignore') } }),
          conflictStamp: outcome.stamp
        };
        return { ok: false, changed };
      }
      ignore.saved = ignore.text;
      ignore.stamp = outcome.stamp;
      ignore.status = 'ok';
      ignore.invalidPatterns = [];
      changed = true;
    }
    saveError = null;
    return { ok: true, changed };
  }

  /** `overwrite` is only offered after a conflict: it targets the file as it is NOW. */
  async function save(overwrite = false): Promise<void> {
    if (saving || loading) return;
    if (overwrite && saveError?.conflictStamp) {
      if (saveError.target === 'store') store.stamp = saveError.conflictStamp;
      else ignore.stamp = saveError.conflictStamp;
    }
    saving = true;
    try {
      const outcome = await persist();
      if (outcome.ok) onSaved(outcome.changed);
    } catch (e: unknown) {
      const target = saveError?.target ?? editing;
      saveError = {
        target,
        message: $_('gs.ignore.saveFailed', {
          values: { file: targetPath(target), message: e instanceof Error ? e.message : String(e) }
        }),
        conflictStamp: null
      };
    } finally {
      saving = false;
    }
  }

  function editIgnore(): void {
    editing = '.ignore';
    tab = 'patterns';
  }

  /** True when the saved texts carry rules the matcher cannot compile. */
  const invalidShown = $derived(
    (editing === 'store'
      ? store.global === store.savedGlobal && store.folder === store.savedFolder
      : ignore.text === ignore.saved) &&
      (editing === 'store' ? store.invalidPatterns.length > 0 : ignore.invalidPatterns.length > 0)
  );
</script>

{#snippet ignoreSource()}
  <!-- `.ignore` is applied as-is: a separate source, edited only on request. -->
  {#if ignore.status === 'missing'}
    <p class="text-xs text-base-content/50">{$_('gs.ignore.noIgnore')}</p>
  {:else if ignore.status !== 'ok'}
    <p class="text-xs text-error" role="alert">
      {$_('gs.ignore.unreadable', { values: { file: '.ignore' } })} {ignore.error}
    </p>
  {:else if editing === '.ignore'}
    <div class="flex items-center gap-2 text-xs text-base-content/60">
      <span class="min-w-0 flex-1 truncate">{$_('gs.ignore.editingIgnore')}</span>
      <!-- Search label: Back to ignore rules (tooltip + aria-label) -->
      <button
        type="button"
        class="btn btn-link btn-xs h-auto min-h-0 px-1"
        aria-label="{$_('gs.ignore.backToSearchIgnore')} — {targetPath('store')}"
        title="{$_('gs.ignore.backToSearchIgnore')} — {targetPath('store')}"
        onclick={() => (editing = 'store')}
      >
        {$_('gs.ignore.backToSearchIgnore')}
      </button>
    </div>
  {:else}
    <div class="flex items-center gap-2 text-xs text-base-content/60">
      <span class="min-w-0 flex-1 truncate">{$_('gs.ignore.hasIgnore', { values: { n: ruleCount(ignore.text) } })}</span>
      <!-- Search label: Edit .ignore (tooltip + aria-label) -->
      <button
        type="button"
        class="btn btn-link btn-xs h-auto min-h-0 px-1"
        aria-label="{$_('gs.ignore.editIgnore')} — {targetPath('.ignore')}"
        title="{$_('gs.ignore.editIgnore')} — {targetPath('.ignore')}"
        onclick={editIgnore}
      >
        {$_('gs.ignore.editIgnore')}
      </button>
    </div>
  {/if}
{/snippet}

<!-- Covers row 2 of the popup grid (the results area). The root is focusable so Esc and
     outside clicks behave like a dialog's; the little square points at the chevron. -->
<section
  bind:this={panelEl}
  class="absolute inset-2 z-20 flex flex-col rounded-lg border border-base-300 bg-base-100 shadow-xl outline-none"
  style="grid-area: 2 / 1 / 3 / 3"
  aria-label={$_('gs.ignore.rules')}
  tabindex="-1"
  use:clickOutside={closeIfClean}
>
  <span class="absolute -top-2 right-2.5 h-4 w-4 rotate-45 rounded-sm border-l border-t border-base-300 bg-base-100" aria-hidden="true"></span>
  <header class="flex flex-col gap-1 px-4 pb-2 pt-3">
    <h2 class="font-semibold">{$_('gs.ignore.rules')}</h2>
    <!-- Search label: Search folder (visible label) -->
    <p class="flex min-w-0 items-center gap-2 text-xs text-base-content/60">
      <span class="shrink-0">{$_('gs.ignore.searchFolder')}</span>
      <code class="min-w-0 truncate rounded bg-base-200 px-1.5 py-0.5 text-base-content/80" title={draftRoot}>{draftRoot}</code>
    </p>
    <!-- Search label: File (visible label) — the store, or the .ignore being edited -->
    <p class="flex min-w-0 items-center gap-2 text-xs text-base-content/60">
      <span class="shrink-0">{$_('gs.ignore.file')}</span>
      <code class="min-w-0 truncate rounded bg-base-200 px-1.5 py-0.5 text-base-content/80" title={targetPath(editing)}>{targetPath(editing)}</code>
    </p>
  </header>

  <div class="min-w-0 px-4">
    <div class="min-w-0 max-w-sm rounded-box bg-base-200 p-1">
      <Tabs id="gs-ignore-tabs" {tabs} activeTabId={tab} showClose={false} onSelectTab={(id) => (tab = id as Tab)} />
    </div>
  </div>

  {#if loading}
    <p class="flex min-h-0 flex-1 items-center justify-center px-4 text-base-content/50">{$_('gs.ignore.loading')}</p>
  {:else if loadError}
    <p class="flex min-h-0 flex-1 items-center justify-center px-4 text-center text-error" role="alert">
      {$_('gs.ignore.loadFailed', { values: { message: loadError } })}
    </p>
  {:else if tab === 'picker'}
    <div class="flex min-h-0 flex-1 flex-col gap-2 px-4 pt-2">
      <!-- Search label: Check the items you want to ignore. (visible hint) -->
      <p class="text-xs text-base-content/60">{$_('gs.ignore.pickerHint')}</p>
      {#if editable('store')}
        <IgnoreTree root={draftRoot} global={store.global} folder={store.folder} ignoreText={ignore.status === 'ok' ? ignore.text : ''} onPick={onPick} />
        {#if store.status === 'missing'}
          <p class="text-xs text-base-content/50">{$_('gs.ignore.createHint')}</p>
        {/if}
      {:else}
        <p class="flex min-h-0 flex-1 items-center justify-center rounded-md border border-error/40 bg-error/10 px-3 text-center text-error" role="alert">
          {$_('gs.ignore.unreadable', { values: { file: targetPath('store') } })} {store.error}
        </p>
      {/if}
      {@render ignoreSource()}
    </div>
  {:else}
    <div class="flex min-h-0 flex-1 flex-col gap-2 px-4 pt-2">
      {#if editable(editing)}
        {#if editing === 'store'}
          <!-- The store holds two lists: the global rules and the search folder's own
               (they apply to that folder and all its descendants). One pattern per line. -->
          <label class="flex min-h-0 flex-1 flex-col gap-1 text-base-content/60" for="gs-ignore-global">
            <span>{$_('gs.ignore.editorGlobal')}</span>
            <textarea
              id="gs-ignore-global"
              class="min-h-0 flex-1 resize-none rounded-md border border-base-300 bg-base-100 px-2 py-1.5 font-mono leading-5 text-base-content outline-none focus:border-primary [[data-theme=dark]_&]:border-base-content/35"
              placeholder={$_('gs.ignore.editorPlaceholder')}
              spellcheck="false"
              bind:value={store.global}
            ></textarea>
          </label>
          <label class="flex min-h-0 flex-1 flex-col gap-1 text-base-content/60" for="gs-ignore-patterns">
            <span>{$_('gs.ignore.editorFolder', { values: { folder: draftRoot } })}</span>
            <textarea
              id="gs-ignore-patterns"
              class="min-h-0 flex-1 resize-none rounded-md border border-base-300 bg-base-100 px-2 py-1.5 font-mono leading-5 text-base-content outline-none focus:border-primary [[data-theme=dark]_&]:border-base-content/35"
              placeholder={$_('gs.ignore.editorPlaceholder')}
              spellcheck="false"
              bind:value={store.folder}
            ></textarea>
          </label>
        {:else}
          <!-- Search label: Patterns in {file}, one per line (visible label) | *.log (placeholder) -->
          <label class="flex min-h-0 flex-1 flex-col gap-1 text-base-content/60" for="gs-ignore-patterns">
            <span>{$_('gs.ignore.editorLabel', { values: { file: '.ignore' } })}</span>
            <textarea
              id="gs-ignore-patterns"
              class="min-h-0 flex-1 resize-none rounded-md border border-base-300 bg-base-100 px-2 py-1.5 font-mono leading-5 text-base-content outline-none focus:border-primary [[data-theme=dark]_&]:border-base-content/35"
              placeholder={$_('gs.ignore.editorPlaceholder')}
              spellcheck="false"
              bind:value={ignore.text}
            ></textarea>
          </label>
        {/if}
        {#if invalidShown}
          <p class="text-xs text-warning">
            {$_('gs.ignore.invalidPatterns', {
              values: { rules: (editing === 'store' ? store.invalidPatterns : ignore.invalidPatterns).join(', ') }
            })}
          </p>
        {/if}
      {:else}
        <p class="flex min-h-0 flex-1 items-center justify-center rounded-md border border-error/40 bg-error/10 px-3 text-center text-error" role="alert">
          {$_('gs.ignore.unreadable', { values: { file: targetPath(editing) } })} {editing === 'store' ? store.error : ignore.error}
        </p>
      {/if}
      {@render ignoreSource()}
      <p class="text-xs text-base-content/45">{$_('gs.ignore.precedence')}</p>
    </div>
  {/if}

  {#if rootChanged}
    <!-- The search folder changed under an unsaved draft. -->
    <div class="flex items-center gap-2 border-t border-warning/40 bg-warning/10 px-4 py-2 text-xs" role="alert">
      <p class="min-w-0 flex-1 break-words">
        {$_('gs.ignore.rootChanged', { values: { folder: searchFolder, root: draftRoot } })}
      </p>
      <!-- Search label: Discard changes (tooltip + aria-label) -->
      <button type="button" class="btn btn-ghost btn-xs shrink-0" disabled={saving} onclick={onClose}>
        {$_('gs.ignore.discard')}
      </button>
      <!-- Search label: Save to the original folder (tooltip + aria-label) -->
      <button type="button" class="btn btn-warning btn-xs shrink-0" disabled={saving} onclick={() => void save()}>
        {$_('gs.ignore.saveToRoot')}
      </button>
    </div>
  {/if}

  {#if saveError}
    <!-- The draft stays on screen after a failed save. -->
    <div class="flex items-center gap-2 border-t border-error/40 bg-error/10 px-4 py-2 text-xs" role="alert">
      <p class="min-w-0 flex-1 break-words">{saveError.message}</p>
      {#if saveError.conflictStamp}
        <!-- Search label: Overwrite (tooltip + aria-label) -->
        <button type="button" class="btn btn-error btn-xs shrink-0" disabled={saving} onclick={() => void save(true)}>
          {$_('gs.ignore.overwrite')}
        </button>
      {/if}
    </div>
  {/if}

  <footer class="flex items-center gap-2 border-t border-base-300 px-4 py-2">
    <!-- Search label: {n} selected (visible count) -->
    <span class="text-base-content/70">{$_('gs.ignore.selected', { values: { n: selectedCount } })}</span>
    <div class="ml-auto flex items-center gap-2">
      <!-- Search label: Cancel (tooltip + aria-label) -->
      <button type="button" class="btn btn-ghost" disabled={saving} onclick={onClose}>{$_('gs.ignore.cancel')}</button>
      <!-- Search label: Save .search-ignore.json | Create .search-ignore.json | Save .ignore | Create .ignore (tooltip + aria-label) -->
      <button type="button" class="btn btn-primary" disabled={saving || loading} onclick={() => void save()}>
        {primaryLabel}
      </button>
    </div>
  </footer>
</section>
