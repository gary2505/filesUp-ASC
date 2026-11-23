<script lang="ts">
  import { tick, type Snippet } from 'svelte';
  import { Dialog } from 'bits-ui';
  import XIcon from '../icons/x.svelte';
  import IconBtn from './icon-btn.svelte';
  import Scrollbar from './scrollbar.svelte';

  type DragState = {
    pointerId: number;
    offsetX: number;
    offsetY: number;
    width: number;
    height: number;
    resizing: boolean;
  };

  type CloseReason = 'programmatic' | 'outside' | 'escape' | 'close-button' | 'context-menu';

  type Props = {
    id: string;
    open?: boolean;
    title: string;
    titleClass?: string;
    description?: string;
    closeLabel?: string;
    headerBackground?: string;
    headerActions?: Snippet;
    borderWidth?: number;
    bodyBackground?: string;
    width?: string;
    maxHeight?: number;
    resizable?: boolean;
    anchorEl?: HTMLElement | null;
    point?: { x: number; y: number } | null;
    placement?: 'right' | 'above' | 'below-end';
    hideHeader?: boolean;
    thinHeader?: boolean;
    compact?: boolean;
    preventHorizontalScroll?: boolean;
    closeOnOutside?: boolean;
    closeOnInsideContextMenu?: boolean;
    onClose?: (reason: CloseReason) => void;
    children?: Snippet;
  };

  let {
    id,
    open = $bindable(true),
    title,
    titleClass = 'font-semibold',
    description,
    closeLabel = 'Close',
    headerBackground,
    headerActions,
    borderWidth = 1,
    bodyBackground,
    width = '520px',
    maxHeight,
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
  let positionedAnchorEl: HTMLElement | null = null;

  $effect(() => {
    if (!open || !point) return;
    const target = point;
    tick().then(() => {
      if (!panelElement || !open) return;
      const rect = panelElement.getBoundingClientRect();
      const position = clampDialogPosition(target.x, target.y, rect.width, rect.height);
      dialogX = position.x;
      dialogY = position.y;
    });
  });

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
      positionedAnchorEl = null;
    }

    wasOpen = open;
  });

  // 🔍 SEARCH: anchor-based positioning
  // CRITICAL for next agent: anchorEl positions popup near trigger button
  $effect(() => {
    if (open && !point && anchorEl && positionedAnchorEl !== anchorEl) {
      const targetAnchor = anchorEl;
      positionedAnchorEl = targetAnchor;
      tick().then(() => {
        requestAnimationFrame(() => {
          const aRect = targetAnchor.getBoundingClientRect();
          const el = panelElement;
          if (el) {
            const w = el.getBoundingClientRect().width;
            const h = el.getBoundingClientRect().height;
            let bx: number, by: number;
            if (placement === 'below-end') {
              bx = aRect.right - w;
              by = aRect.bottom + 4;
              if (by + h > window.innerHeight - 8) by = aRect.top - h - 4;
            } else if (placement === 'above') {
              bx = aRect.left + aRect.width / 2 - w / 2;
              by = aRect.top - h - 4;
            } else {
              bx = aRect.right + 4;
              by = aRect.top;
            }
            const pos = clampDialogPosition(bx, by, w, h);
            dialogX = pos.x;
            dialogY = pos.y;
          } else {
            dialogX = aRect.right + 4;
            dialogY = aRect.top;
          }
        });
      });
    }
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

  function closeOnContextMenu(event: MouseEvent): void {
    event.stopPropagation();
    const onOverlay = event.currentTarget instanceof HTMLElement && event.currentTarget.id === `${id}-overlay`;
    // CRITICAL for future agents: edit forms can keep the native input context menu
    // without losing the draft. Backdrop right-clicks still follow outside dismissal.
    if (!onOverlay && !closeOnInsideContextMenu) return;
    event.preventDefault();
    if (onOverlay && !closeOnOutside) return;
    closeReason = 'context-menu';
    open = false;
  }

  function focusInitialElement(): void {
    if (!panelElement) return;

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

  function startDrag(event: PointerEvent, resizing = false): void {
    if (event.button !== 0 || !panelElement || dragState) return;

    const target = event.target;
    if (target instanceof Element && target.closest('[data-popup-no-drag="true"]')) return;

    const handle = event.currentTarget as HTMLElement;
    const rect = panelElement.getBoundingClientRect();

    dialogX = rect.left;
    dialogY = rect.top;
    dragState = {
      pointerId: event.pointerId,
      offsetX: resizing ? event.clientX : event.clientX - rect.left,
      offsetY: resizing ? event.clientY : event.clientY - rect.top,
      width: rect.width,
      height: rect.height,
      resizing
    };

    handle.setPointerCapture(event.pointerId);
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

    const handle = event.currentTarget as HTMLElement;
    handle.releasePointerCapture(event.pointerId);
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
    if (!open || !panelElement || dialogX === null || dialogY === null) return;
    const rect = panelElement.getBoundingClientRect();
    const position = clampDialogPosition(dialogX, dialogY, rect.width, rect.height);
    if (dialogX !== position.x) dialogX = position.x;
    if (dialogY !== position.y) dialogY = position.y;
  }

  $effect(() => {
    const panel = panelElement;
    if (!open || !panel || typeof ResizeObserver === 'undefined') return;
    const observer = new ResizeObserver(fitDialogToViewport);
    observer.observe(panel);
    return () => observer.disconnect();
  });

  function getContentStyle(): string | undefined {
    const positioned = dialogX !== null && dialogY !== null;
    let style = `width: ${resizedWidth === undefined ? width : `${resizedWidth}px`}; border: ${borderWidth}px solid #808080; border-radius: var(--radius-box, 0.5rem);`;
    if (resizedHeight !== undefined) style += ` height: ${resizedHeight}px;`;
    if (maxHeight !== undefined) style += ` max-height: min(${maxHeight}px, calc(100dvh - ${positioned ? '1rem' : '6rem'}));`;
    if (positioned) style += ` left: ${dialogX}px; top: ${dialogY}px; transform: none;`;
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
     moving corner can be dragged across the dialog and overlay, even if it loses pointer capture. -->
<svelte:window
  onresize={fitDialogToViewport}
  onpointermovecapture={resizable ? (event) => dragDialog(event, true) : undefined}
  onpointerupcapture={resizable ? stopResize : undefined}
  onpointercancelcapture={resizable ? stopResize : undefined}
/>

<!-- CRITICAL for future agents: a top-20 dialog cannot use the full viewport height. Bound its height below that offset, keep the header outside scrolling, and delegate body overflow to the shared Scrollbar so small windows retain access to the last action. -->
<Dialog.Root bind:open>
  <Dialog.Portal>
    <Dialog.Overlay id={`${id}-overlay`} class="fixed inset-0 z-40" oncontextmenu={closeOnContextMenu} />
    <Dialog.Content
      bind:ref={panelElement}
      {id}
      class="fixed z-50 flex flex-col overflow-hidden max-w-[calc(100vw-2rem)] rounded-box border border-base-300 bg-base-100 text-base-content shadow-xl outline-none {dialogX === null || dialogY === null
        ? 'left-1/2 top-20 -translate-x-1/2 max-h-[calc(100dvh-6rem)]'
        : 'max-h-[calc(100dvh-1rem)]'}"
      style={getContentStyle()}
      onOpenAutoFocus={handleOpenAutoFocus}
      onCloseAutoFocus={handleCloseAutoFocus}
      onEscapeKeydown={() => { closeReason = 'escape'; }}
      oncontextmenu={closeOnContextMenu}
      onInteractOutside={(event) => {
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
        class="flex shrink-0 cursor-move touch-none select-none items-center rounded-t-box border-b border-base-300 bg-base-100 {thinHeader ? 'h-4 p-0 m-0' : compact ? 'h-8 gap-2 px-3' : 'h-14 gap-2 px-6'}"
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

      <Scrollbar id={`${id}-body`} x={!preventHorizontalScroll} class="min-h-0 rounded-b-box bg-base-100 {compact ? 'px-3 pb-3 pt-1' : 'p-6'} {resizable ? 'flex flex-auto flex-col' : ''}" style={getBodyStyle()}>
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
