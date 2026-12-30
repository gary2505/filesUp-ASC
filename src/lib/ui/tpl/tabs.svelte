<script lang="ts">
  import { onDestroy, tick, type Snippet } from 'svelte';
  import { Portal } from 'bits-ui';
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
    shortLabel?: string;
    title?: string;
    labelColor?: string;
    icon?: Snippet;
    closable?: boolean; // default true
    alwaysShowClose?: boolean;
  };

  type HeaderAction = {
    id: string;
    icon?: Snippet;
    label: string;
    disabled?: boolean;
    action: () => void;
  };

  type ContextMenuAction = 'add' | 'rename' | 'duplicate' | 'close';

  type Props = {
    id: string;
    tabs: TabItem[];
    activeTabId: string;
    headerActions?: HeaderAction[];
    trailingActions?: HeaderAction[];
    showFullscreen?: boolean;
    showClose?: boolean;
    showOverflowClose?: boolean;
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
    trailingActions = [],
    showFullscreen = false,
    showClose = true,
    showOverflowClose = false,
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
  let dragId = $state<string | null>(null);
  let dragOverId = $state<string | null>(null);
  let dragGhost = $state<{ x: number; y: number; width: number; height: number }>();
  const draggedTab = $derived(getTab(dragId));
  let dragSession: AbortController | undefined;
  let suppressClick = false;

  onDestroy(() => dragSession?.abort());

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
      const actionsWidth = (headerActions.length + trailingActions.length) * 30 +
        (showFullscreen ? 28 : 0) + (showClose ? 28 : 0) + 8;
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

  function closeTab(event: MouseEvent, tabId: string): void {
    event.stopPropagation();
    if (event.shiftKey && onDeleteTab) onDeleteTab(tabId);
    else onCloseTab?.(tabId);
  }

  async function closeOverflowTab(event: MouseEvent, tabId: string, index: number): Promise<void> {
    closeTab(event, tabId);
    await tick();
    if (!overflowOpen) return;

    const remaining = overflowMenuTabs();
    if (remaining.length) {
      const next = remaining[Math.min(index, remaining.length - 1)];
      const nextId = `${id}-overflow-tab-${next.id}`;
      (document.getElementById(`${nextId}-close`) ?? document.getElementById(nextId))?.focus();
    } else {
      overflowOpen = false;
      await tick();
      tabRowRef?.querySelector<HTMLElement>('[role="tab"][aria-selected="true"]')?.focus();
    }
  }

  function onTabKeydown(event: KeyboardEvent, tabId: string, index: number): void {
    if (event.key === 'Delete' && event.shiftKey && !event.ctrlKey && !event.metaKey && !event.altKey && onDeleteTab) {
      event.preventDefault();
      event.stopPropagation();
      if (!event.repeat) onDeleteTab(tabId);
      return;
    }
    if (event.target !== event.currentTarget) return;
    if (event.key === 'Enter' || event.key === ' ') {
      event.preventDefault();
      onSelectTab(tabId);
      return;
    }
    if (!['ArrowLeft', 'ArrowRight', 'Home', 'End'].includes(event.key)) return;
    const items = tabRowRef?.querySelectorAll<HTMLElement>('[role=tab]');
    if (!items?.length) return;
    event.preventDefault();
    const next = event.key === 'Home' ? 0 : event.key === 'End' ? items.length - 1 :
      (index + (event.key === 'ArrowLeft' ? -1 : 1) + items.length) % items.length;
    items[next]?.focus();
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

  function onDragStart(e: PointerEvent, tabId: string, idx: number) {
    suppressClick = false;
    if (!onReorderTabs || dragSession || e.button !== 0) return;
    if ((e.target as HTMLElement | null)?.closest('button, a, input, textarea, select')) return;
    e.preventDefault();
    const el = e.currentTarget as HTMLElement;
    const rect = el.getBoundingClientRect();
    const offsetX = e.clientX - rect.left;
    const offsetY = e.clientY - rect.top;
    const controller = new AbortController();
    const listeners = { signal: controller.signal };
    dragSession = controller;
    el.setPointerCapture(e.pointerId);

    const onMove = (ev: PointerEvent) => {
      if (ev.pointerId !== e.pointerId) return;
      if (!dragGhost && Math.hypot(ev.clientX - e.clientX, ev.clientY - e.clientY) < 4) return;
      dragId = tabId;
      dragGhost = { x: ev.clientX - offsetX, y: ev.clientY - offsetY, width: rect.width, height: rect.height };
      const items = tabRowRef?.querySelectorAll<HTMLElement>('.tabs-tab-item');
      if (!items) return;
      let target: string | null = null;
      for (const [i, item] of items.entries()) {
        if (i === idx) continue;
        const rect = item.getBoundingClientRect();
        const mid = rect.left + rect.width / 2;
        if (i < idx && ev.clientX < mid) {
          target = item.dataset.tabId ?? null;
          break;
        }
        if (i > idx && ev.clientX > mid) target = item.dataset.tabId ?? null;
      }
      dragOverId = target;
    };

    const clearDrag = () => {
      controller.abort();
      dragSession = undefined;
      dragId = null;
      dragOverId = null;
      dragGhost = undefined;
      if (el.hasPointerCapture(e.pointerId)) el.releasePointerCapture(e.pointerId);
    };

    const finish = (ev: PointerEvent) => {
      if (ev.pointerId !== e.pointerId) return;
      const ids = tabs.map((tab) => tab.id);
      const source = ids.indexOf(tabId);
      const target = dragOverId === null ? -1 : ids.indexOf(dragOverId);
      suppressClick = Boolean(dragGhost) && ev.type === 'pointerup';
      clearDrag();
      if (ev.type === 'pointerup' && source >= 0 && target >= 0 && source !== target) {
        ids.splice(source, 1);
        ids.splice(target, 0, tabId);
        onReorderTabs(ids);
      }
    };

    window.addEventListener('pointermove', onMove, listeners);
    window.addEventListener('pointerup', finish, listeners);
    window.addEventListener('pointercancel', finish, listeners);
    window.addEventListener('blur', clearDrag, listeners);
    el.addEventListener('lostpointercapture', finish, listeners);
  }
</script>

{#snippet tabLabel(tab: TabItem, prefix?: string)}
  {#if tab.icon}
    <span id={prefix ? prefix + '-icon' : undefined} class="w-4 h-4 shrink-0">{@render tab.icon()}</span>
  {/if}
  <span id={prefix ? prefix + '-label' : undefined} class="truncate max-w-40" class:text-app-md={!!onNewChatInTab} style:color={tab.labelColor}>{tab.shortLabel ?? tab.label}</span>
{/snippet}

{#snippet closeButton(tab: TabItem, prefix: string, overflowIndex?: number)}
  {@const inOverflow = overflowIndex !== undefined}
  {@const label = inOverflow ? $tFallback('tabbar.close_tab', 'Close tab') : $tFallback('tabs.context.close', 'Close')}
  <button
    id={`${prefix}-close`}
    type="button"
    class="btn btn-ghost btn-xs min-h-0 p-0 rounded-sm hover:bg-base-300 hover:text-error shrink-0
      {inOverflow ? 'h-6 w-6' : 'h-4 w-4 group-focus-within:opacity-100 focus:opacity-100'}
      {inOverflow || !tab.alwaysShowClose ? 'opacity-0 group-hover:opacity-100 focus-visible:opacity-100' : ''}"
    title={closeTabTitle ?? label}
    aria-label={label}
    aria-describedby={inOverflow ? prefix : undefined}
    onclick={(event) => inOverflow ? closeOverflowTab(event, tab.id, overflowIndex) : closeTab(event, tab.id)}
  >
    <XIcon id={`${prefix}-close-icon`} size={12} title="" />
  </button>
{/snippet}

{#snippet stripAction(action: HeaderAction)}
  <button
    id={`${id}-action-${action.id}`}
    type="button"
    class="btn btn-ghost btn-xs min-h-0 h-7 w-7 p-0 shrink-0"
    title={action.label}
    aria-label={action.label}
    disabled={action.disabled}
    onclick={action.action}
  >
    {@render action.icon?.()}
  </button>
{/snippet}

<!-- 🔍 SEARCH: tab-row with overflow detection, drag reorder, context menu -->
<div
  {id}
  bind:this={tabRowRef}
  class="tabs-row flex items-center gap-0.5 min-h-0 shrink-0 overflow-hidden px-1"
  role="tablist"
>
  <!-- Custom header actions (left) -->
  {#each headerActions as action (action.id)}
    {@render stripAction(action)}
  {/each}

  <!-- Tabs -->
  {#each visibleTabs() as tab, idx (tab.id)}
    {@const isActive = tab.id === activeTabId}
    <div
      id={`${id}-tab-${tab.id}`}
      class="tabs-tab-item group flex items-center gap-1 px-2 py-1 rounded-t-md cursor-pointer select-none shrink-0 transition-colors {isActive ? 'bg-base-100 text-base-content' : 'text-base-content/60 hover:bg-base-300/50 hover:text-base-content'} {isActive && activeTabBold ? 'font-medium' : 'font-normal'} {dragId === tab.id ? 'opacity-50' : ''} {dragOverId === tab.id ? 'border-l-2 border-primary' : ''}"
      role="tab"
      data-tab-id={tab.id}
      title={tab.title}
      tabindex={isActive ? 0 : -1}
      aria-label={tab.label}
      aria-selected={isActive}
      onclick={() => {
        if (!suppressClick) onSelectTab(tab.id);
        suppressClick = false;
      }}
      onkeydown={(event) => onTabKeydown(event, tab.id, idx)}
      oncontextmenu={(e) => handleTabContextMenu(e, tab.id)}
      onpointerdown={(e) => onDragStart(e, tab.id, idx)}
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
      {@render tabLabel(tab, `${id}-tab-${tab.id}`)}
      {#if isTabClosable(tab)}
        {@render closeButton(tab, `${id}-tab-${tab.id}`)}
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
      <svg id={`${id}-overflow-icon`} class="icon-app-sm" viewBox="0 -2 20 20" fill="currentColor" aria-hidden="true">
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
    {#each trailingActions as action (action.id)}
      {@render stripAction(action)}
    {/each}
  </div>
</div>

{#if dragGhost && draggedTab}
  <Portal>
    <div data-tab-ghost aria-hidden="true"
      class="pointer-events-none fixed z-[1000] flex items-center gap-1 overflow-hidden rounded-md border border-primary/40 bg-base-100 px-2 text-base-content shadow-lg opacity-90"
      style:left={dragGhost.x + 'px'} style:top={dragGhost.y + 'px'}
      style:width={dragGhost.width + 'px'} style:height={dragGhost.height + 'px'}>
      {@render tabLabel(draggedTab)}
    </div>
  </Portal>
{/if}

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
      >{$tFallback(addTabLabelKey, 'Add tab')}</button>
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
    {#each overflowMenuTabs() as tab, index (tab.id)}
      {@const prefix = `${id}-overflow-tab-${tab.id}`}
      <div class="group flex items-center gap-1">
        <button
          id={prefix}
          type="button"
          class="btn btn-ghost btn-xs min-w-0 flex-1 justify-start whitespace-normal text-left break-words"
          style:color={tab.labelColor}
          title={tab.title}
          aria-label={tab.label}
          onclick={() => { onSelectTab(tab.id); overflowOpen = false; }}
        >
          {tab.shortLabel ?? tab.label}
        </button>
        {#if showOverflowClose && isTabClosable(tab)}
          {@render closeButton(tab, prefix, index)}
        {/if}
      </div>
    {/each}
  </div>
</Popup>
