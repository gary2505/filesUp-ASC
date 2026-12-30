<script lang="ts">
  // src/lib/global-search-v1/ignore-tree.svelte
  // "Files and folders" tab of the Search ignore rules editor: a lazy checkbox tree of
  // the search folder. Checking a folder writes its rule (`/dist/`: the whole subtree),
  // checking a file its exact rule (`/logs/debug.log`); unchecking removes that line.
  // Already ignored items stay listed so they can be managed: a rule that still excludes
  // an item — or an excluded folder above it — is shown next to it, so the user can edit
  // that rule in the patterns tab.
  import { onDestroy } from 'svelte';
  import { _ } from 'svelte-i18n';
  import FolderIcon from '$lib/ui/icons/folder.svelte';
  import FileIcon from '$lib/ui/icons/file.svelte';
  import ChevronDownIcon from '$lib/ui/icons/chevron-down.svelte';
  import { tri } from '$lib/folderTree/parts/tri';
  import { explainIgnore, listIgnoreFolder, type SearchCall } from './services/search.service';
  import { pickerState, relToRoot } from './ignore-rules';
  import type { IgnoreExplain } from './types';

  type Node = {
    path: string;
    /** Relative to the search folder, `/`-separated ('' for the root itself). */
    rel: string;
    name: string;
    isDir: boolean;
    depth: number;
    expanded: boolean;
    loading: boolean;
    failed: boolean;
    /** `null` until the folder was expanded the first time. */
    children: Node[] | null;
    /** Children shown so far: a large folder grows on demand. */
    shown: number;
  };

  type Props = {
    /** Folder the tree is rooted at — the one the folder rules belong to. */
    root: string;
    /** Unsaved global rules of the store (they color already-excluded items too). */
    global: string;
    /** Unsaved folder rules: a checked item has its exact rule line in them. */
    folder: string;
    /** Unsaved `.ignore` text ('' when that file does not exist). */
    ignoreText: string;
    onPick(relPath: string, isDir: boolean, checked: boolean): void;
  };

  let { root, global, folder, ignoreText, onPick }: Props = $props();

  /** Children listed before a folder offers "Show all". */
  const SHOWN_STEP = 200;

  function makeNode(path: string, rel: string, name: string, isDir: boolean, depth: number): Node {
    return { path, rel, name, isDir, depth, expanded: false, loading: false, failed: false, children: null, shown: SHOWN_STEP };
  }

  let rootNode = $state<Node>(makeNode('', '', '', true, 0));
  /** Folder listings still running; each is cancelled when the tree goes away. */
  const inflight = new Set<SearchCall<unknown>>();

  /** Lazy load: a folder's children are listed when it is expanded the first time. */
  async function loadChildren(node: Node): Promise<void> {
    node.loading = true;
    const call = listIgnoreFolder(node.path);
    inflight.add(call);
    try {
      const items = await call.promise;
      node.children = items.map((item) =>
        makeNode(item.path, relToRoot(item.path, root), item.name, item.kind === 'folder', node.depth + 1)
      );
      node.failed = false;
    } catch {
      node.failed = true;
    } finally {
      inflight.delete(call);
      node.loading = false;
    }
  }

  function toggleExpanded(node: Node): void {
    node.expanded = !node.expanded;
    if (node.expanded && node.children === null && !node.loading) void loadChildren(node);
  }

  // The tree belongs to the folder it was opened for; the root's children load when it
  // mounts. A failed load waits for Retry instead of starting over by itself.
  $effect(() => {
    const node = rootNode;
    if (node.path !== root) {
      node.path = root;
      node.name = root;
      // The search folder itself starts expanded.
      node.expanded = true;
    }
    if (node.children === null && !node.loading && !node.failed) void loadChildren(node);
  });

  /** Children of the expanded folders, in display order. */
  const rows = $derived.by(() => {
    const list: Node[] = [];
    const visit = (folder: Node): void => {
      for (const child of (folder.children ?? []).slice(0, folder.shown)) {
        list.push(child);
        if (child.isDir && child.expanded && child.children) visit(child);
      }
    };
    visit(rootNode);
    return list;
  });

  // ---- What a rule already excludes: the backend's matcher, on the draft texts ------
  /** Last answer of the matcher, per relative path. */
  let states = $state<Record<string, IgnoreExplain>>({});
  let explainSeq = 0;

  // The same matcher the search walks with says which listed items a rule excludes — for
  // the DRAFT texts. Recomputed when a draft or the listed rows change; a slower earlier
  // answer is dropped.
  $effect(() => {
    const texts = { global: global || null, folder: folder || null, ignore: ignoreText || null };
    const items = rows.map((node) => ({ path: node.rel, isDir: node.isDir }));
    if (items.length === 0) return;
    const seq = ++explainSeq;
    void explainIgnore(texts, items)
      .then((result) => {
        if (seq !== explainSeq) return;
        const next: Record<string, IgnoreExplain> = {};
        result.forEach((explained, i) => {
          const item = items[i];
          if (item) next[item.path] = explained;
        });
        states = next;
      })
      .catch(() => {
        /* the previous answer stays */
      });
  });

  /** The rule that excludes an item which has no selection of its own. */
  function inheritedLabel(rel: string): string {
    const info = states[rel];
    if (!info) return '';
    const values = { rule: info.rule ?? '' };
    return info.source === '.ignore'
      ? $_('gs.ignore.inheritedInIgnore', { values })
      : $_('gs.ignore.inheritedBy', { values });
  }

  function showAll(node: Node): void {
    node.shown = node.children?.length ?? node.shown;
  }

  onDestroy(() => {
    for (const call of inflight) call.cancel();
    inflight.clear();
  });
</script>

{#snippet row(node: Node)}
  {@const state = node.depth > 0 ? pickerState(folder, node.rel, node.isDir, states[node.rel] ?? null) : 'free'}
  {@const hidden = (node.children?.length ?? 0) - node.shown}
  <div
    class="flex h-7 items-center gap-1 pr-2"
    role="treeitem"
    aria-level={node.depth + 1}
    aria-expanded={node.isDir ? node.expanded : undefined}
    aria-selected={state === 'direct'}
    style="padding-left: {node.depth * 16 + 8}px"
  >
    {#if node.isDir}
      <!-- Search label: Expand folder | Collapse folder (tooltip + aria-label, per state) -->
      <button
        type="button"
        class="btn btn-ghost btn-xs h-5 min-h-5 w-5 px-0 shadow-none text-base-content/70"
        aria-label={node.expanded ? $_('gs.ignore.collapse') : $_('gs.ignore.expand')}
        title={node.expanded ? $_('gs.ignore.collapse') : $_('gs.ignore.expand')}
        onclick={() => toggleExpanded(node)}
      >
        <ChevronDownIcon size={12} class="transition-transform {node.expanded ? '' : '-rotate-90'}" title="" />
      </button>
    {:else}
      <span class="w-5 shrink-0" aria-hidden="true"></span>
    {/if}
    {#if node.depth > 0}
      <!-- A direct selection is a checkbox; what a rule already covers shows a dashed box
           (the DOM property, styled by DaisyUI's :indeterminate) plus the rule. -->
      <input
        type="checkbox"
        class="checkbox checkbox-sm checkbox-primary"
        use:tri={state === 'inherited'}
        checked={state === 'direct'}
        disabled={state === 'inherited'}
        aria-label={node.name}
        onchange={(e) => onPick(node.rel, node.isDir, e.currentTarget.checked)}
      />
    {:else}
      <span class="w-4 shrink-0" aria-hidden="true"></span>
    {/if}
    {#if node.isDir}
      <FolderIcon size={16} class="shrink-0 text-primary" title="" />
    {:else}
      <FileIcon size={16} class="shrink-0 text-base-content/50" title="" />
    {/if}
    <span class="min-w-0 flex-1 truncate" title={node.path}>{node.name}</span>
    {#if node.loading}
      <span class="shrink-0 text-xs text-base-content/50">{$_('gs.ignore.loading')}</span>
    {:else if node.failed}
      <!-- Search label: This folder could not be loaded. | Retry (tooltip + aria-label) -->
      <span class="shrink-0 text-xs text-error" role="alert">{$_('gs.ignore.loadFolderFailed')}</span>
      <button
        type="button"
        class="btn btn-link btn-xs h-auto min-h-0 px-1 text-xs"
        aria-label="{$_('gs.ignore.retry')} — {node.name}"
        title="{$_('gs.ignore.retry')} — {node.name}"
        onclick={() => void loadChildren(node)}
      >
        {$_('gs.ignore.retry')}
      </button>
    {:else if node.expanded && hidden > 0}
      <!-- Search label: Show all {n} items (tooltip + aria-label) -->
      <button
        type="button"
        class="btn btn-link btn-xs h-auto min-h-0 shrink-0 px-1"
        onclick={() => showAll(node)}
      >
        {$_('gs.ignore.showAll', { values: { n: node.children?.length ?? 0 } })}
      </button>
    {:else if state === 'inherited'}
      <span class="shrink-0 max-w-[55%] truncate text-xs text-base-content/50" title={inheritedLabel(node.rel)}>
        {inheritedLabel(node.rel)}
      </span>
    {/if}
  </div>
{/snippet}

<div class="min-h-0 flex-1 overflow-y-auto rounded-md border border-base-300 py-1" role="tree" aria-label={$_('gs.ignore.tab.picker')}>
  <!-- The root is the search folder: its own rules cannot exclude it, so it has no checkbox. -->
  {@render row(rootNode)}
  {#if !rootNode.loading && !rootNode.failed && rootNode.children?.length === 0}
    <p class="px-3 py-1.5 text-xs text-base-content/50">{$_('gs.ignore.treeEmpty')}</p>
  {/if}
  {#each rows as node (node.path)}
    {@render row(node)}
    {#if node.isDir && node.expanded && node.children?.length === 0}
      <p class="py-0.5 text-xs text-base-content/50" style="padding-left: {(node.depth + 1) * 16 + 28}px">
        {$_('gs.ignore.treeEmpty')}
      </p>
    {/if}
  {/each}
</div>
