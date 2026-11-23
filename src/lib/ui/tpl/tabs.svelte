<script lang="ts">
  import { tick, type Snippet } from 'svelte';
  import Popup from './popup.svelte';
  import XIcon from '../icons/x.svelte';
  import { tFallback } from '$lib/features/languages/i18n';

  // 🔍 SEARCH: reusable tabs component — draggable, overflow-aware, right-click context menu
  // CRITICAL for next agent: labels and action labels must be pre-translated by parent or use i18n keys.
//**Features included:**
//- Custom icon actions (`headerActions` with `action()` callback)
//- Fullscreen + close X icons (hideable via `showFullscreen`/`showClose`)
//- Drag-to-reorder with pointer events
//- Overflow `>>` popup when tabs exceed available width
//- Right-click context menu (Add Tab, Rename, Duplicate, Hide Tab, Close) using `Popup` component
//
 // ── Types ──

  type TabItem = {
    id: string;
    label: string;
    labelColor?: string;
    icon?: Snippet;
    closable?: boolean; // default true
  };

  type HeaderAction = {
    id: string;
    icon?: Snippet;
    label: string;
    action: () => void;
  };

  type ContextMenuAction = 'add' | 'rename' | 'duplicate' | 'close';

  type Props = {
    id: string;
    tabs: TabItem[];
    activeTabId: string;
    headerActions?: HeaderAction[];
    showFullscreen?: boolean;
    showClose?: boolean;
    activeTabBold?: boolean;
    onSelectTab: (id: string) => void;
    closeTabTitle?: string;
    onCloseTab?: (id: string) => void;
    onDeleteTab?: (id: string) => void;
    onNewChatInTab?: (id: string) => void;
    newChatInTabButtonId?: string;
    addTabButtonId?: string;
    addTabLabelKey?: string;
    allowCloseLastTab?: boolean;
    showAddTabButton?: boolean;
    addTabIcon?: Snippet;
    onReorderTabs?: (ids: string[]) => void;
    onFullscreen?: () => void;
    onAddTab?: () => void;
    onRenameTab?: (id: string) => void;
    onDuplicateTab?: (id: string) => void;
    onTabContextMenu?: (event: MouseEvent, id: string) => void;
  };

  let {
    id,
    tabs,
    activeTabId,
    headerActions = [],
    showFullscreen = false,
    showClose = true,
    activeTabBold = true,
    onSelectTab,
    closeTabTitle,
    onCloseTab,
    onDeleteTab,
    onNewChatInTab,
    newChatInTabButtonId,
    addTabButtonId,
    addTabLabelKey = 'tabs.context.addTab',
    allowCloseLastTab = false,
    showAddTabButton = true,
    addTabIcon,
    onReorderTabs,
    onFullscreen,
    onAddTab,
    onRenameTab,
    onDuplicateTab,
    onTabContextMenu
  }: Props = $props();

  // ── State ──

  let tabRowRef = $state<HTMLElement | null>(null);
  let visibleCount = $state(0);

  // Context menu
  let ctxOpen = $state(false);
  let ctxTabId = $state<string | null>(null);
  let ctxAnchorEl = $state<HTMLElement | null>(null);

  // Overflow popup
  let overflowOpen = $state(false);
  let overflowBtnEl = $state<HTMLElement | null>(null);

  // Drag state
  let dragIdx = $state<number | null>(null);
  let dragOverIdx = $state<number | null>(null);

  // ── Overflow detection via ResizeObserver ──

  $effect(() => {
    const row = tabRowRef;
    if (!row || tabs.length === 0) return;
    const allTabs = tabs;

    const measure = () => {
      const items = row.querySelectorAll<HTMLElement>('.tabs-tab-item');
      // 🔍 SEARCH: if no tab items in DOM yet, show all — ResizeObserver will remeasure on next render
      if (items.length === 0) { visibleCount = allTabs.length; return; }
      const rowWidth = row.getBoundingClientRect().width;
      // Account for overflow button width (32px) and action buttons at start
      const overflowBtnWidth = 32;
      const addTabBtnWidth = onAddTab && showAddTabButton ? 28 : 0;
      const actionsWidth = (headerActions.length * 28) + (showFullscreen ? 28 : 0) + (showClose ? 28 : 0) + 8;
      const available = rowWidth - actionsWidth - overflowBtnWidth - addTabBtnWidth;

      let used = 0;
      let count = 0;
      for (let i = 0; i < items.length; i++) {
        const w = items[i]!.getBoundingClientRect().width;
        if (used + w <= available) {
          used += w;
          count++;
        } else {
          break;
        }
      }
      // 🔍 SEARCH: if all visible tabs fit and more exist, try one more — lets overflow tabs return on panel widen
      if (count === items.length && items.length < allTabs.length) {
        count = items.length + 1;
        tick().then(measure);
      }
      // Ensure at least 1 tab visible
      if (count === 0 && items.length > 0) count = 1;
      visibleCount = count;
    };

    const ro = new ResizeObserver(() => measure());
    ro.observe(row);
    measure();

    return () => ro.disconnect();
  });

  // ── Helpers ──

  function visibleTabs(): TabItem[] {
    const visible = tabs.slice(0, visibleCount);
    if (visible.length === 0 || visible.some(tab => tab.id === activeTabId)) return visible;

    const activeTab = tabs.find(tab => tab.id === activeTabId);
    if (!activeTab) return visible;

    return [...visible.slice(0, -1), activeTab];
  }

  function overflowMenuTabs(): TabItem[] {
    const visibleIds = new Set(visibleTabs().map(tab => tab.id));
    return tabs.filter(tab => !visibleIds.has(tab.id));
  }

  function isOverflowed(): boolean {
    return overflowMenuTabs().length > 0;
  }

  function getTab(id: string | null): TabItem | undefined {
    if (!id) return undefined;
    return tabs.find(tab => tab.id === id);
  }

  function isTabClosable(tab: TabItem | undefined): boolean {
    return !!onCloseTab && !!tab && tab.closable !== false && (allowCloseLastTab || tabs.length > 1);
  }

  function contextItems(): { action: ContextMenuAction; key: string }[] {
    const tab = getTab(ctxTabId);
    return CTX_ITEMS.filter((item) => {
      if (item.action === 'rename') return !!onRenameTab;
      if (item.action === 'duplicate') return !!onDuplicateTab;
      if (item.action === 'close') return isTabClosable(tab);
      return false;
    });
  }

  // ── Tab context menu handlers (native contextmenu is blocked globally in main.ts) ──

  function handleTabContextMenu(e: MouseEvent, tabId: string) {
    e.preventDefault();
    if (onTabContextMenu) {
      onTabContextMenu(e, tabId);
      return;
    }
    const tab = getTab(tabId);
    if (!onAddTab && !onRenameTab && !onDuplicateTab && !isTabClosable(tab)) return;
    ctxTabId = tabId;
    ctxAnchorEl = e.currentTarget as HTMLElement;
    overflowOpen = false;
    ctxOpen = true;
  }

  function handleCtxAction(action: ContextMenuAction) {
    const id = ctxTabId;
    ctxOpen = false;
    if (!id) return;
    switch (action) {
      case 'rename': onRenameTab?.(id); break;
      case 'duplicate': onDuplicateTab?.(id); break;
      case 'close': if (isTabClosable(getTab(id))) onCloseTab?.(id); break;
    }
  }

  function handleCtxAdd() {
    ctxOpen = false;
    onAddTab?.();
  }

  const CTX_ITEMS: { action: ContextMenuAction; key: string }[] = [
    { action: 'rename', key: 'tabs.context.rename' },
    { action: 'duplicate', key: 'tabs.context.duplicate' },
    { action: 'close', key: 'tabs.context.close' },
  ];


  // ── Drag to reorder ──

  function onDragStart(e: PointerEvent, idx: number) {
    if (!onReorderTabs) return;
    if (e.button !== 0) return;
    if ((e.target as HTMLElement | null)?.closest('button, a, input, textarea, select')) return;
    e.preventDefault();
    dragIdx = idx;
    const el = e.currentTarget as HTMLElement;
    el.setPointerCapture(e.pointerId);

    const onMove = (ev: PointerEvent) => {
      const items = tabRowRef?.querySelectorAll<HTMLElement>('.tabs-tab-item');
      if (!items) return;
      let targetIdx: number | null = null;
      items.forEach((item, i) => {
        if (i === idx) return;
        const rect = item.getBoundingClientRect();
        const mid = rect.left + rect.width / 2;
        if (ev.clientX > mid && i > idx) targetIdx = i;
        else if (ev.clientX < mid && i < idx) targetIdx = i;
      });
      dragOverIdx = targetIdx;
    };

    const onUp = () => {
      const target = dragOverIdx;
      if (target !== null && dragIdx !== null && target !== dragIdx) {
        const arr = [...tabs];
        const moved = arr.splice(dragIdx, 1)[0];
        arr.splice(target, 0, moved!);
        onReorderTabs(arr.map(t => t.id));
      }
      dragIdx = null;
      dragOverIdx = null;
      window.removeEventListener('pointermove', onMove);
      window.removeEventListener('pointerup', onUp);
    };

    window.addEventListener('pointermove', onMove);
    window.addEventListener('pointerup', onUp);
  }
</script>

<!-- 🔍 SEARCH: tab-row with overflow detection, drag reorder, context menu -->
<div
  {id}
  bind:this={tabRowRef}
  class="tabs-row flex items-center gap-0.5 min-h-0 shrink-0 overflow-hidden px-1"
  role="tablist"
>
  <!-- Custom header actions (left) -->
  {#each headerActions as action (action.id)}
    <button
      id={`${id}-action-${action.id}`}
      type="button"
      class="btn btn-ghost btn-xs min-h-0 h-7 w-7 p-0 shrink-0"
      title={action.label}
      aria-label={action.label}
      onclick={action.action}
    >
      {@render action.icon?.()}
    </button>
  {/each}

  <!-- Tabs -->
  {#each visibleTabs() as tab, idx (tab.id)}
    {@const isActive = tab.id === activeTabId}
    <div
      id={`${id}-tab-${tab.id}`}
      class="tabs-tab-item group flex items-center gap-1 px-2 py-1 rounded-t-md cursor-pointer select-none shrink-0 transition-colors {isActive ? 'bg-base-100 text-base-content' : 'text-base-content/60 hover:bg-base-300/50 hover:text-base-content'} {isActive && activeTabBold ? 'font-medium' : 'font-normal'} {dragIdx === idx ? 'opacity-50' : ''} {dragOverIdx === idx && dragIdx !== null && dragOverIdx !== dragIdx ? 'border-l-2 border-primary' : ''}"
      role="tab"
      data-tab-id={tab.id}
      tabindex={isActive ? 0 : -1}
      aria-selected={isActive}
      onclick={() => onSelectTab(tab.id)}
      onkeydown={(e) => {
        if (e.key === 'Delete' && e.shiftKey && !e.ctrlKey && !e.metaKey && !e.altKey && onDeleteTab) {
          e.preventDefault();
          e.stopPropagation();
          if (!e.repeat) onDeleteTab(tab.id);
        } else if (e.target === e.currentTarget && (e.key === 'Enter' || e.key === ' ')) {
          e.preventDefault();
          onSelectTab(tab.id);
        }
      }}
      oncontextmenu={(e) => handleTabContextMenu(e, tab.id)}
      onpointerdown={(e) => onDragStart(e, idx)}
    >
      {#if onNewChatInTab}
        <button
          id={`${newChatInTabButtonId ?? `${id}-start-new-chat`}-${tab.id}`}
          type="button"
          class="tabs-new-chat btn btn-ghost btn-xs min-h-0 h-5 w-5 p-0 shrink-0"
          title={$tFallback('p4.tabs.startNewChat', 'Start new chat')}
          aria-label={$tFallback('p4.tabs.startNewChat', 'Start new chat')}
          onclick={(e) => { e.stopPropagation(); onNewChatInTab?.(tab.id); }}
        >
          <svg id={`${id}-tab-${tab.id}-new-chat-icon`} xmlns="http://www.w3.org/2000/svg" width="12" height="12" viewBox="0 0 24 24" fill="none" aria-hidden="true">
            <path id={`${id}-tab-${tab.id}-new-chat-icon-path`} fill="currentColor" fill-rule="evenodd" d="M12.5 19.5v-3.75h3.25V12.5H21L21 1H1v21.8043L6.28656 19.5H12.5ZM5 8h10V6H5v2Zm0 4.5h7v-2H5v2ZM17.25 14v3.25H14v2.5h3.25V23h2.5v-3.25H23v-2.5h-3.25V14h-2.5Z" clip-rule="evenodd" stroke-width="1" />
          </svg>
        </button>
      {/if}
      {#if tab.icon}
        <span id={`${id}-tab-${tab.id}-icon`} class="w-4 h-4 shrink-0">{@render tab.icon()}</span>
      {/if}
      <span id={`${id}-tab-${tab.id}-label`} class="truncate max-w-40" class:text-app-md={!!onNewChatInTab} style:color={tab.labelColor}>{tab.label}</span>
      {#if isTabClosable(tab)}
        <button
          id={`${id}-tab-${tab.id}-close`}
          type="button"
          class="btn btn-ghost btn-xs min-h-0 h-4 w-4 p-0 rounded-sm hover:bg-base-300 hover:text-error shrink-0 opacity-0 group-hover:opacity-100 group-focus-within:opacity-100 focus:opacity-100"
          title={closeTabTitle ?? $tFallback('tabs.context.close', 'Close')}
          aria-label={$tFallback('tabs.context.close', 'Close')}
          onclick={(e) => {
            e.stopPropagation();
            if (e.shiftKey && onDeleteTab) onDeleteTab(tab.id);
            else onCloseTab?.(tab.id);
          }}
        >
          <XIcon id={`${id}-tab-${tab.id}-close-icon`} size={12} title="" />
        </button>
      {/if}
    </div>
  {/each}

  <!-- Add tab button -->
  {#if onAddTab && showAddTabButton}
    <button
      id={addTabButtonId ?? `${id}-add-tab`}
      type="button"
      class="btn btn-ghost btn-xs min-h-0 h-6 w-6 p-0 shrink-0 text-base-content/50 hover:text-base-content"
      title={$tFallback(addTabLabelKey, 'Add tab')}
      aria-label={$tFallback(addTabLabelKey, 'Add tab')}
      onclick={() => onAddTab()}
    >
      {#if addTabIcon}
        {@render addTabIcon()}
      {:else}
        <svg id={`${id}-add-tab-icon`} width="12" height="12" viewBox="0 0 16 16" fill="currentColor">
          <path id={`${id}-add-tab-icon-path`} d="M8 2a.75.75 0 0 1 .75.75v4.5h4.5a.75.75 0 0 1 0 1.5h-4.5v4.5a.75.75 0 0 1-1.5 0v-4.5h-4.5a.75.75 0 0 1 0-1.5h4.5v-4.5A.75.75 0 0 1 8 2z"/>
        </svg>
      {/if}
    </button>
  {/if}

  <!-- Overflow ">>" button -->
  {#if isOverflowed()}
    <button
      id={`${id}-overflow-trigger`}
      type="button"
      class="btn btn-ghost btn-xs min-h-0 h-7 w-7 p-0 shrink-0"
      title={$tFallback('tabs.overflow.title', 'More tabs')}
      aria-label={$tFallback('tabs.overflow.title', 'More tabs')}
      bind:this={overflowBtnEl}
      onclick={() => overflowOpen = true}
    >
      <svg id={`${id}-overflow-icon`} class="icon-app-sm" viewBox="0 0 16 16" fill="currentColor">
        <path id={`${id}-overflow-icon-path-1`} d="M5.5 3a.75.75 0 0 1 .53.22l4.5 4.5a.75.75 0 0 1 0 1.06l-4.5 4.5a.75.75 0 0 1-1.06-1.06L9.44 8 4.97 3.53A.75.75 0 0 1 5.5 3z"/>
        <path id={`${id}-overflow-icon-path-2`} d="M10.5 3a.75.75 0 0 1 .53.22l4.5 4.5a.75.75 0 0 1 0 1.06l-4.5 4.5a.75.75 0 0 1-1.06-1.06L14.44 8 9.97 3.53A.75.75 0 0 1 10.5 3z"/>
      </svg>
    </button>
  {/if}

  <!-- Right-side actions -->
  <div id={`${id}-actions`} class="flex items-center gap-0.5 ml-auto shrink-0">
    {#if showFullscreen}
      <button
        id={`${id}-fullscreen`}
        type="button"
        class="btn btn-ghost btn-xs min-h-0 h-7 w-7 p-0"
        title={$tFallback('tabs.fullscreen', 'Fullscreen')}
        aria-label={$tFallback('tabs.fullscreen', 'Fullscreen')}
        onclick={() => onFullscreen?.()}
      >
        <svg id={`${id}-fullscreen-icon`} width="14" height="14" viewBox="0 0 16 16" fill="currentColor">
          <path id={`${id}-fullscreen-icon-path`} d="M1.5 1a.5.5 0 0 0-.5.5v4a.5.5 0 0 0 1 0V2h3.5a.5.5 0 0 0 0-1h-4zm13 0a.5.5 0 0 1 .5.5v4a.5.5 0 0 1-1 0V2h-3.5a.5.5 0 0 1 0-1h4zM1 13.5a.5.5 0 0 0 1 0V10h3.5a.5.5 0 0 0 0-1h-4a.5.5 0 0 0-.5.5v4zm14 0a.5.5 0 0 1-1 0V10h-3.5a.5.5 0 0 0 0 1h4a.5.5 0 0 0 .5-.5v-4z"/>
        </svg>
      </button>
    {/if}
    {#if showClose && isTabClosable(getTab(activeTabId))}
      <button
        id={`${id}-close`}
        type="button"
        class="btn btn-ghost btn-xs min-h-0 h-7 w-7 p-0"
        title={$tFallback('tabs.close', 'Close')}
        aria-label={$tFallback('tabs.close', 'Close')}
        onclick={() => onCloseTab?.(activeTabId)}
      >
        <XIcon id={`${id}-close-icon`} size={14} />
      </button>
    {/if}
  </div>
</div>

<!-- Context menu popup -->
<Popup
  id={`${id}-context-menu`}
  bind:open={ctxOpen}
  title={$tFallback('tabs.context.title', 'Tab options')}
  description={$tFallback('tabs.context.title', 'Tab options')}
  width="160px"
  anchorEl={ctxAnchorEl}
  hideHeader
  onClose={() => ctxOpen = false}
>
  <div id={`${id}-context-menu-items`} class="flex flex-col gap-0.5 w-36">
    {#if onAddTab}
      <button
        id={`${id}-context-menu-add-tab`}
        type="button"
        class="btn btn-ghost btn-xs justify-start whitespace-normal text-left"
        onclick={handleCtxAdd}
      >{$tFallback('tabs.context.addTab', 'Add tab')}</button>
    {/if}
    {#if onAddTab && contextItems().length > 0}
      <div id={`${id}-context-menu-separator`} class="border-t border-base-200 my-0.5"></div>
    {/if}
    {#each contextItems() as item (item.action)}
      <button
        id={`${id}-context-menu-${item.action}`}
        type="button"
        class="btn btn-ghost btn-xs justify-start whitespace-normal text-left"
        onclick={() => handleCtxAction(item.action)}
      >{$tFallback(item.key)}</button>
    {/each}
  </div>
</Popup>

<style>
  .tabs-new-chat svg {
    width: 12px;
    height: 12px;
    transition: transform 180ms ease;
  }

  .tabs-new-chat:hover svg {
    transform: rotate(90deg) scale(1.15);
  }

  @media (prefers-reduced-motion: reduce) {
    .tabs-new-chat svg {
      transition: none;
    }
  }
</style>

<!-- Overflow popup -->
<Popup
  id={`${id}-overflow`}
  bind:open={overflowOpen}
  title={$tFallback('tabs.overflow.title', 'More tabs')}
  description={$tFallback('tabs.overflow.title', 'More tabs')}
  width="200px"
  anchorEl={overflowBtnEl}
  hideHeader
  onClose={() => overflowOpen = false}
>
  <div id={`${id}-overflow-items`} class="flex flex-col gap-0.5 w-44">
    {#each overflowMenuTabs() as tab (tab.id)}
      <button
        id={`${id}-overflow-tab-${tab.id}`}
        type="button"
        class="btn btn-ghost btn-xs justify-start whitespace-normal text-left break-words"
        style:color={tab.labelColor}
        onclick={() => { onSelectTab(tab.id); overflowOpen = false; }}
      >
        {tab.label}
      </button>
    {/each}
  </div>
</Popup>
