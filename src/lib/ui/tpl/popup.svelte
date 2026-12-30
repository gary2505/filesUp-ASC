<script lang="ts">
  import { tick, type Snippet } from 'svelte';
  import { Dialog } from 'bits-ui';
  import XIcon from '../icons/x.svelte';
  import MaximizeIcon from '../icons/maximize.svelte';
  import RestoreIcon from '../icons/restore.svelte';
  import IconBtn from './icon-btn.svelte';
  import Scrollbar from './scrollbar.svelte';

  type DragState = {
    pointerId: number;
    offsetX: number;
    offsetY: number;
    width: number;
    height: number;
    resizing: boolean;
    handle: HTMLElement;
    /** False for drags taken over from a no-drag control: they track moves on the
     *  window instead of pointer capture, so the control's own click still works. */
    captured: boolean;
  };

  type CloseReason = 'programmatic' | 'outside' | 'escape' | 'close-button' | 'context-menu';
  type PopupPoint = { x: number; y: number; align?: 'left' | 'center' | 'right' };

  type Props = {
    id: string;
    open?: boolean;
    title: string;
    titleClass?: string;
    description?: string;
    centered?: boolean;
    closeLabel?: string;
    headerBackground?: string;
    headerActions?: Snippet;
    borderWidth?: number;
    bodyBackground?: string;
    width?: string;
    maxHeight?: number;
    minHeight?: number;
    resizable?: boolean;
    anchorEl?: HTMLElement | null;
    point?: PopupPoint | null;
    placement?: 'right' | 'above' | 'below-end' | 'left';
    hideHeader?: boolean;
    thinHeader?: boolean;
    compact?: boolean;
    preventHorizontalScroll?: boolean;
    closeOnOutside?: boolean;
    closeOnInsideContextMenu?: boolean;
    onContextMenu?: (event: MouseEvent) => void;
    fullscreenable?: boolean;
    fullscreen?: boolean;
    fullscreenLabel?: string;
    restoreLabel?: string;
    trapFocus?: boolean;
    bodyScrollY?: boolean;
    preventBodyScroll?: boolean;
    bodyClass?: string;
    layer?: number;
    onClose?: (reason: CloseReason) => void;
    children?: Snippet;
  };

  let {
    id,
    open = $bindable(true),
    title,
    titleClass = 'font-semibold',
    description,
    centered = false,
    closeLabel = 'Close',
    headerBackground,
    headerActions,
    borderWidth = 1,
    bodyBackground,
    width = '520px',
    maxHeight,
    minHeight,
    resizable = false,
    anchorEl = null,
    point = null,
    placement = 'right',
    hideHeader = false,
    thinHeader = false,
    compact = false,
    preventHorizontalScroll = false,
    closeOnOutside = true,
    closeOnInsideContextMenu = true,
    onContextMenu,
    fullscreenable = false,
    fullscreen = $bindable(false),
    fullscreenLabel = 'Fullscreen',
    restoreLabel = 'Restore',
    trapFocus = true,
    bodyScrollY = true,
    preventBodyScroll = true,
    bodyClass = '',
    layer,
    onClose,
    children
  }: Props = $props();

  let panelElement = $state<HTMLElement | null>(null);
  let returnFocusElement: HTMLElement | null = null;
  let wasOpen = false;
  let closeReason: CloseReason = 'programmatic';
  let dialogX = $state<number | null>(null);
  let dialogY = $state<number | null>(null);
  let dragState = $state<DragState | null>(null);
  let resizedWidth = $state<number>();
  let resizedHeight = $state<number>();
  let fullscreenBottom = $state(25);

  function measureStatusbarHeight(): number {
    // CRITICAL for future agents: derive the app shell's status bar height at runtime
    // instead of hardcoding it; the fallback only covers a missing status bar.
    if (typeof document === 'undefined') return 25;
    const el = document.querySelector('.status-bar-container');
    if (el instanceof HTMLElement) {
      const h = Math.round(el.getBoundingClientRect().height);
      if (h > 0) return h;
    }
    return 25;
  }

  // 🔍 SEARCH: "popup fullscreen exports" — callers with hideHeader render their own
  // Fullscreen/Restore and close controls in their content and drive them through here.
  export function toggleFullscreen(): void {
    fullscreen = !fullscreen;
    if (fullscreen) {
      fullscreenBottom = measureStatusbarHeight();
      dialogX = null;
      dialogY = null;
      dragState = null;
    }
  }

  export function isFullscreen(): boolean {
    return fullscreen;
  }

  export function requestClose(reason: CloseReason = 'programmatic'): void {
    closeReason = reason;
    open = false;
  }

  $effect(() => {
    if (open && !wasOpen && typeof document !== 'undefined') {
      closeReason = 'programmatic';
      returnFocusElement = document.activeElement instanceof HTMLElement ? document.activeElement : null;
    }

    if (!open && wasOpen) {
      onClose?.(closeReason);
    }

    if (!open) {
      dialogX = null;
      dialogY = null;
      dragState = null;
      resizedWidth = undefined;
      resizedHeight = undefined;
      fullscreen = false;
    }

    wasOpen = open;
  });

  $effect(() => {
    const panel = panelElement;
    if (!open || fullscreen || !panel) return;
    const targetPoint = point;
    const targetAnchor = targetPoint ? null : anchorEl;
    const anchorPlacement = placement;
    if (!targetPoint && !targetAnchor) {
      dialogX = null;
      dialogY = null;
      return;
    }

    const frame = requestAnimationFrame(() => {
      let { width, height } = panel.getBoundingClientRect();
      let x: number, y: number;
      if (targetPoint) {
        const offset = targetPoint.align === 'right' ? width : targetPoint.align === 'center' ? width / 2 : 0;
        x = targetPoint.x - offset;
        y = targetPoint.y;
      } else if (targetAnchor) {
        const anchor = targetAnchor.getBoundingClientRect();
        if (anchorPlacement === 'below-end') {
          x = anchor.right - width;
          y = anchor.bottom + 4;
          if (y + height > window.innerHeight - 8) y = anchor.top - height - 4;
        } else if (anchorPlacement === 'above') {
          x = anchor.left + anchor.width / 2 - width / 2;
          y = anchor.top - height - 4;
        } else if (anchorPlacement === 'left') {
          // Leave the anchor visible even when there is little space beside it.
          const available = anchor.left - 20;
          if (width > available) {
            resizedWidth = Math.max(240, Math.round(available));
            width = Math.max(240, available);
          }
          x = anchor.left - width - 48;
          y = anchor.top;
        } else {
          x = anchor.right + 4;
          y = anchor.top;
        }
      } else return;
      const position = clampDialogPosition(x, y, width, height);
      dialogX = position.x;
      dialogY = position.y;
    });
    return () => cancelAnimationFrame(frame);
  });

  function handleOpenAutoFocus(event: Event): void {
    event.preventDefault();

    tick().then(() => {
      requestAnimationFrame(() => {
        focusInitialElement();
      });
    });
  }

  function handleCloseAutoFocus(event: Event): void {
    event.preventDefault();
    if(returnFocusElement?.isConnected&&returnFocusElement.getClientRects().length)returnFocusElement.focus();
    returnFocusElement = null;
  }

  function isInsidePortalRoot(target: EventTarget | null): boolean {
    return target instanceof Element && target.closest('[data-popup-portal-root]') !== null;
  }

  function closeOnContextMenu(event: MouseEvent): void {
    // CRITICAL for future agents: interactions inside a caller's portaled widget
    // (e.g. the CodeMirror find widget) belong to that widget, never dismiss the dialog.
    if (isInsidePortalRoot(event.target)) return;
    event.stopPropagation();
    const onOverlay = event.currentTarget instanceof HTMLElement && event.currentTarget.id === `${id}-overlay`;
    if (!onOverlay && !event.defaultPrevented) onContextMenu?.(event);
    // CRITICAL for future agents: edit forms can keep the native input context menu
    // without losing the draft. Backdrop right-clicks still follow outside dismissal.
    if (!onOverlay && (!closeOnInsideContextMenu || (onContextMenu && event.defaultPrevented))) return;
    event.preventDefault();
    if (onOverlay && !closeOnOutside) return;
    closeReason = 'context-menu';
    open = false;
  }

  function focusInitialElement(): void {    if (!panelElement) return;

    const explicitInitialFocus = panelElement.querySelector<HTMLElement>('[data-popup-initial-focus="true"]');
    const selectedOption = panelElement.querySelector<HTMLElement>('[role="option"][aria-selected="true"]');
    const firstOption = panelElement.querySelector<HTMLElement>('[role="option"]');
    const firstFocusable = panelElement.querySelector<HTMLElement>(
      'button, [href], input, select, textarea, [tabindex]:not([tabindex="-1"])'
    );
    const target = explicitInitialFocus ?? selectedOption ?? firstOption ?? firstFocusable;

    target?.focus();
    // CRITICAL for future agents: select a creation dialog's default only during
    // initial popup focus, so later focus changes leave the user's selection alone.
    if (target instanceof HTMLInputElement && target.dataset.popupSelectInitialValue === 'true') {
      target.select();
    }
  }

  function startDrag(event: PointerEvent, resizing = false, handleOverride?: HTMLElement): void {
    if (event.button !== 0 || !panelElement || dragState || fullscreen) return;

    const target = event.target;
    if (target instanceof Element && target.closest('[data-popup-no-drag="true"]')) return;

    // CRITICAL for future agents: with hideHeader, callers render their own header row
    // marked data-popup-drag-handle — the Content-level capture handler delegates to it.
    const handle = handleOverride ?? (event.currentTarget as HTMLElement);
    if (!handle) return;
    const rect = panelElement.getBoundingClientRect();

    dialogX = rect.left;
    dialogY = rect.top;
    dragState = {
      pointerId: event.pointerId,
      offsetX: resizing ? event.clientX : event.clientX - rect.left,
      offsetY: resizing ? event.clientY : event.clientY - rect.top,
      width: rect.width,
      height: rect.height,
      resizing,
      handle,
      captured: true
    };

    handle.setPointerCapture(event.pointerId);
    event.preventDefault();
  }

  /** Guard state: a press on a no-drag control inside the handle row. If the pointer
   *  moves it becomes a real drag (without pointer capture) and the control's drop
   *  click is suppressed — fullscreen / details / close firing on a dropped drag read
   *  as "the popup changed size by itself". A plain click (no movement) still fires. */
  let clickGuard: { x: number; y: number; pointerId: number; handle: HTMLElement } | null = null;
  let suppressClick = false;

  /** Drag taken over from a no-drag control: window-level move tracking instead of
   *  pointer capture, so the control keeps receiving its own (suppressed) click. */
  function startUncapturedDrag(event: PointerEvent, handle: HTMLElement): void {
    if (!panelElement || dragState || fullscreen) return;
    const rect = panelElement.getBoundingClientRect();
    dialogX = rect.left;
    dialogY = rect.top;
    dragState = {
      pointerId: event.pointerId,
      offsetX: event.clientX - rect.left,
      offsetY: event.clientY - rect.top,
      width: rect.width,
      height: rect.height,
      resizing: false,
      handle,
      captured: false
    };
  }

  function onWindowPointerMove(event: PointerEvent): void {
    if (clickGuard) {
      if (event.pointerId !== clickGuard.pointerId) return;
      if (Math.hypot(event.clientX - clickGuard.x, event.clientY - clickGuard.y) <= 6) return;
      const handle = clickGuard.handle;
      clickGuard = null;
      suppressClick = true;
      startUncapturedDrag(event, handle);
    }
    if (dragState && !dragState.captured) dragDialog(event, false);
    if (resizable) dragDialog(event, true);
  }

  function onWindowPointerUp(event: PointerEvent): void {
    if (clickGuard && event.pointerId === clickGuard.pointerId) clickGuard = null;
    if (resizable) stopResize(event);
    stopDrag(event);
    // The click (if any) is dispatched before this timer runs, so a suppressed
    // drop-click can't leak into the next unrelated click.
    if (suppressClick) setTimeout(() => { suppressClick = false; }, 0);
  }

  function onWindowClickCapture(event: MouseEvent): void {
    if (!suppressClick) return;
    suppressClick = false;
    event.stopPropagation();
    event.preventDefault();
  }

  function dragDialog(event: PointerEvent, resizing = false): void {
    if (!dragState || dragState.pointerId !== event.pointerId || dragState.resizing !== resizing) return;

    const nextX = event.clientX - dragState.offsetX;
    const nextY = event.clientY - dragState.offsetY;
    if (dragState.resizing) {
      if (nextX || resizedWidth !== undefined) resizedWidth = Math.max(240, dragState.width + nextX);
      if (nextY || resizedHeight !== undefined) resizedHeight = Math.max(96, dragState.height + nextY);
      event.preventDefault();
      return;
    }

    const position = clampDialogPosition(nextX, nextY, dragState.width, dragState.height);

    dialogX = position.x;
    dialogY = position.y;
    event.preventDefault();
  }

  function stopDrag(event: PointerEvent): void {
    if (!dragState || dragState.pointerId !== event.pointerId) return;

    if (dragState.captured) dragState.handle.releasePointerCapture(event.pointerId);
    dragState = null;
  }

  function stopResize(event: PointerEvent): void {
    if (dragState?.resizing && dragState.pointerId === event.pointerId) dragState = null;
  }

  function clampDialogPosition(x: number, y: number, width: number, height: number): { x: number; y: number } {
    if (typeof window === 'undefined') return { x, y };

    const margin = 8;
    const maxX = Math.max(margin, window.innerWidth - width - margin);
    const maxY = Math.max(margin, window.innerHeight - height - margin);

    return {
      x: Math.min(Math.max(x, margin), maxX),
      y: Math.min(Math.max(y, margin), maxY)
    };
  }

  // CRITICAL for future agents: anchored/dragged dialogs must be reclamped when
  // the window shrinks or their content grows; cached positions can leave actions off-screen.
  function fitDialogToViewport(): void {
    if (fullscreen) return;
    if (!open || !panelElement || dialogX === null || dialogY === null) return;
    const rect = panelElement.getBoundingClientRect();
    const position = clampDialogPosition(dialogX, dialogY, rect.width, rect.height);
    if (dialogX !== position.x) dialogX = position.x;
    if (dialogY !== position.y) dialogY = position.y;
  }

  $effect(() => {
    const panel = panelElement;
    if (!open || !panel || fullscreen || typeof ResizeObserver === 'undefined') return;
    const observer = new ResizeObserver(fitDialogToViewport);
    observer.observe(panel);
    return () => observer.disconnect();
  });

  function getContentStyle(): string {
    // CRITICAL for future agents: fullscreen is inline-style first — it must override
    // any centered or dragged position, and its bottom tracks the app status bar.
    if (fullscreen) {
      return `width: 100vw; height: calc(100dvh - ${fullscreenBottom}px); max-height: none; left: 0; top: 0; transform: none; border-left-width: 0; border-right-width: 0; border-bottom-width: 0; border-radius: 0; -webkit-app-region: no-drag;`;
    }
    const positioned = dialogX !== null && dialogY !== null;
    let style = '';
    // CRITICAL for future agents: a height set with the corner handle replaces the caller's
    // cap (like a resized width replaces `width`) — but BOTH stay viewport-bounded: min()
    // re-evaluates live, so a window that shrinks (maximized → restored) cannot leave the
    // open popup hanging off-screen (fitDialogToViewport only re-clamps position).
    // Without a drag-resize the caller's `width` prop applies verbatim (viewport-capped by
    // the max-w-[calc(100vw-2rem)] class) — dropping it here silently breaks every caller.
    if (resizedWidth !== undefined) style += ` width: min(${resizedWidth}px, calc(100vw - 1rem));`;
    else style += ` width: ${width};`;
    if (resizedHeight !== undefined) style += ` height: min(${resizedHeight}px, calc(100dvh - 1rem));`;
    if (maxHeight !== undefined && resizedHeight === undefined) style += ` max-height: min(${maxHeight}px, calc(100dvh - ${positioned ? '1rem' : '6rem'}));`;
    if (minHeight !== undefined) style += ` min-height: min(${minHeight}px, calc(100dvh - ${positioned ? '1rem' : '6rem'}));`;
    if (positioned) style += ` left: ${dialogX}px; top: ${dialogY}px; transform: none;`;
    // CRITICAL for future agents: WebView2's -webkit-app-region hit-testing bleeds through
    // DOM overlays — without no-drag here, dragging a popup that overlaps the tab bar's
    // drag region starts an OS window drag (a maximized window restores = size jump).
    style += ' -webkit-app-region: no-drag;';
    return style;
  }

  function getHeaderStyle(): string | undefined {
    return headerBackground ? `background: ${headerBackground};` : undefined;
  }

  function getBodyStyle(): string | undefined {
    return bodyBackground ? `background: ${bodyBackground};` : undefined;
  }
</script>

<!-- CRITICAL for future agents: keep resize events on the window in the capture phase so the
     moving corner can be dragged across the dialog and overlay, even if it loses pointer capture.
     The same window capture drives the clickGuard takeover drag and its suppressed drop-click. -->
<svelte:window
  onresize={fitDialogToViewport}
  onpointermovecapture={onWindowPointerMove}
  onpointerupcapture={onWindowPointerUp}
  onpointercancelcapture={onWindowPointerUp}
  onclickcapture={onWindowClickCapture}
/>

<!-- CRITICAL for future agents: a top-20 dialog cannot use the full viewport height. Bound its height below that offset, keep the header outside scrolling, and delegate body overflow to the shared Scrollbar so small windows retain access to the last action. -->
<Dialog.Root bind:open>
  <Dialog.Portal>
    <Dialog.Overlay id={`${id}-overlay`} class="fixed inset-0 z-40"
      style={`-webkit-app-region: no-drag; ${layer === undefined ? '' : `z-index: ${layer - 1};`}`} oncontextmenu={closeOnContextMenu} />
    <Dialog.Content
      bind:ref={panelElement}
      {id}
      {trapFocus}
      preventScroll={preventBodyScroll}
      class="fixed z-50 flex flex-col overflow-hidden max-w-[calc(100vw-2rem)] border border-base-content/30 bg-base-100 text-base-content shadow-xl outline-none {fullscreen
        ? 'rounded-none'
        : 'rounded-box'} {dialogX === null || dialogY === null
        ? centered
          ? 'left-1/2 top-1/2 -translate-x-1/2 -translate-y-1/2 max-h-[calc(100dvh-1rem)]'
          : 'left-1/2 top-20 -translate-x-1/2 max-h-[calc(100dvh-6rem)]'
        : 'max-h-[calc(100dvh-1rem)]'}"
      style={`${getContentStyle()}${layer === undefined ? '' : ` z-index: ${layer};`}`}
      onOpenAutoFocus={handleOpenAutoFocus}
      onCloseAutoFocus={handleCloseAutoFocus}
      onEscapeKeydown={() => { closeReason = 'escape'; }}
      onpointerdowncapture={(event) => {
        // CRITICAL for future agents: with hideHeader, any caller element marked
        // data-popup-drag-handle inside the content becomes the drag handle.
        if (!hideHeader || dragState || fullscreen) return;
        const target = event.target;
        if (!(target instanceof Element)) return;
        const handle = target.closest<HTMLElement>('[data-popup-drag-handle]');
        if (!handle) return;
        const noDrag = target.closest('[data-popup-no-drag="true"]');
        if (noDrag) {
          // Controls inside the handle row stay clickable: a plain click fires
          // normally, a real drag from them moves the popup instead (see clickGuard).
          // Text-entry targets keep their native selection and never arm the guard.
          if (!target.closest('input, textarea, select, [contenteditable="true"], [contenteditable=""]')) {
            clickGuard = { x: event.clientX, y: event.clientY, pointerId: event.pointerId, handle };
          }
          return;
        }
        startDrag(event, false, handle);
      }}
      onpointermove={(event) => dragDialog(event)}
      onpointerup={(event) => stopDrag(event)}
      onpointercancel={(event) => stopDrag(event)}
      oncontextmenu={closeOnContextMenu}
      onInteractOutside={(event) => {
        // CRITICAL for future agents: interactions inside a caller's portaled widget
        // (e.g. the CodeMirror find widget) belong to that widget — never dismiss.
        if (isInsidePortalRoot(event.target)) { event.preventDefault(); return; }
        // CRITICAL for future agents: honor the caller's backdrop dismissal setting.
        // Defer right-click dismissal to contextmenu to avoid opening a menu underneath.
        if (!closeOnOutside || event.button === 2) { event.preventDefault(); return; }
        closeReason = 'outside';
      }}
    >
      {#if !hideHeader}
      <div
        id={`${id}-header`}
        role="none"
        class="flex shrink-0 cursor-move touch-none select-none items-center rounded-t-box border-b border-base-content/15 bg-base-200 {thinHeader ? 'h-4 p-0 m-0' : compact ? 'h-8 gap-2 px-3' : 'h-14 gap-2 px-6'}"
        style={getHeaderStyle()}
        data-popup-drag-handle="true"
        onpointerdown={startDrag}
        onpointermove={dragDialog}
        onpointerup={stopDrag}
        onpointercancel={stopDrag}
      >
        <Dialog.Title id={`${id}-title`} class={thinHeader ? 'sr-only' : `min-w-0 truncate ${titleClass} ${headerActions ? 'shrink-0' : 'flex-1'}`}>
          {title}
        </Dialog.Title>
        {#if !thinHeader}{@render headerActions?.()}{/if}

        {#if fullscreenable && !thinHeader}
          <!-- CRITICAL for future agents: fullscreen keeps dialog state (position, drag, body) —
               only the geometry switches; callers with hideHeader drive toggleFullscreen() themselves. -->
          <IconBtn
            id={`${id}-fullscreen`}
            label={fullscreen ? restoreLabel : fullscreenLabel}
            title={fullscreen ? restoreLabel : fullscreenLabel}
            class="ml-auto"
            data-popup-no-drag="true"
            onclick={toggleFullscreen}
          >
            {#if fullscreen}
              <RestoreIcon id={`${id}-fullscreen-restore-icon`} class="icon-app-md" title={restoreLabel} />
            {:else}
              <MaximizeIcon id={`${id}-fullscreen-icon`} class="icon-app-md" title={fullscreenLabel} />
            {/if}
          </IconBtn>
        {/if}

        {#if thinHeader}
          <span id={`${id}-header-spacer`} class="flex-1" aria-hidden="true"></span>
        {/if}
        <!-- CRITICAL for future agents: normal and compact close icons use IconBtn's hover-only border and primary icon color; only destructive actions use danger. Preserve Dialog.Close's forwarded dismissal handlers and the shared fixed SVG size when user fonts change. -->
        <Dialog.Close id={`${id}-close`} onclick={() => { closeReason = 'close-button'; }}>
          {#snippet child({ props }: { props: Record<string, unknown> })}
            <IconBtn {...props} id={`${id}-close`} label={closeLabel} title={closeLabel} class={thinHeader ? 'm-0 h-4! min-h-0! w-4! min-w-0! rounded-none p-0!' : ''} data-popup-no-drag="true">
              <XIcon id={`${id}-close-icon`} class="icon-app-md" title={closeLabel} />
            </IconBtn>
          {/snippet}
        </Dialog.Close>
      </div>
      {/if}

      {#if hideHeader}<Dialog.Title id={`${id}-title`} class="sr-only">{title}</Dialog.Title>{/if}
      {#if description}
        <Dialog.Description id={`${id}-description`} class="sr-only">
          {description}
        </Dialog.Description>
      {/if}

      <Scrollbar id={`${id}-body`} x={!preventHorizontalScroll} y={bodyScrollY} class="min-h-0 rounded-b-box bg-base-100 {compact ? 'px-3 pb-3 pt-1' : 'p-6'} {resizable || bodyClass ? 'flex flex-auto flex-col' : ''} {bodyClass}" style={getBodyStyle()}>
        {@render children?.()}
      </Scrollbar>
      {#if resizable}
        <div
          id={`${id}-resize`}
          aria-hidden="true"
          class="absolute bottom-0 right-0 z-10 size-5 cursor-nwse-resize touch-none select-none text-base-content/55 hover:text-base-content after:pointer-events-none after:absolute after:bottom-1 after:right-1 after:size-2.5 after:bg-[linear-gradient(135deg,transparent_50%,currentColor_50%)]"
          onpointerdown={(event) => startDrag(event, true)}
        ></div>
      {/if}
    </Dialog.Content>
  </Dialog.Portal>
</Dialog.Root>
