<script lang="ts">
  import { onMount, type Snippet } from 'svelte';

  type ScrollbarTag = 'div' | 'section' | 'aside' | 'main' | 'nav';

  type Props = {
    id: string;
    as?: ScrollbarTag;
    ariaLabel?: string;
    class?: string;
    style?: string;
    x?: boolean;
    y?: boolean;
    children?: Snippet;
  };

  let {
    id,
    as = 'div',
    ariaLabel,
    class: className = '',
    style,
    x = false,
    y = true,
    children
  }: Props = $props();

  let windowActive = $state(true);

  function syncWindowActive(): void {
    if (typeof document === 'undefined') return;
    windowActive = document.hasFocus() && document.visibilityState !== 'hidden';
  }

  onMount(() => {
    syncWindowActive();

    const root = document.getElementById(id);
    let hoveredViewport: HTMLElement | null = null;

    function clearScrollbarHover(): void {
      hoveredViewport?.removeAttribute('data-scrollbar-hover');
      hoveredViewport = null;
    }

    function updateScrollbarHover(event: PointerEvent): void {
      if (!root || event.pointerType === 'touch') {
        clearScrollbarHover();
        return;
      }
      const viewports = [root, ...root.querySelectorAll<HTMLElement>('.cm-scroller')];
      for (const viewport of viewports) {
        const rect = viewport.getBoundingClientRect();
        const left = rect.left + viewport.clientLeft;
        const top = rect.top + viewport.clientTop;
        const right = left + viewport.clientWidth;
        const bottom = top + viewport.clientHeight;
        const vertical = viewport.scrollHeight > viewport.clientHeight &&
          viewport.offsetWidth > viewport.clientWidth + viewport.clientLeft &&
          event.clientX >= right && event.clientX < rect.right &&
          event.clientY >= top && event.clientY < bottom;
        const horizontal = viewport.scrollWidth > viewport.clientWidth &&
          viewport.offsetHeight > viewport.clientHeight + viewport.clientTop &&
          event.clientY >= bottom && event.clientY < rect.bottom &&
          event.clientX >= left && event.clientX < right;
        if (vertical || horizontal) {
          if (hoveredViewport !== viewport) clearScrollbarHover();
          viewport.setAttribute('data-scrollbar-hover', vertical ? 'vertical' : 'horizontal');
          hoveredViewport = viewport;
          return;
        }
      }
      clearScrollbarHover();
    }

    root?.addEventListener('pointermove', updateScrollbarHover, true);
    root?.addEventListener('pointerleave', clearScrollbarHover);
    window.addEventListener('blur', clearScrollbarHover);

    window.addEventListener('focus', syncWindowActive);
    window.addEventListener('blur', syncWindowActive);
    document.addEventListener('visibilitychange', syncWindowActive);

    return () => {
      clearScrollbarHover();
      root?.removeEventListener('pointermove', updateScrollbarHover, true);
      root?.removeEventListener('pointerleave', clearScrollbarHover);
      window.removeEventListener('blur', clearScrollbarHover);
      window.removeEventListener('focus', syncWindowActive);
      window.removeEventListener('blur', syncWindowActive);
      document.removeEventListener('visibilitychange', syncWindowActive);
    };
  });
</script>

<svelte:element
  this={as}
  {id}
  aria-label={ariaLabel}
  data-window-active={windowActive ? 'true' : 'false'}
  class="tpl-scrollbar {x ? 'overflow-x-auto' : 'overflow-x-hidden'} {y ? 'overflow-y-auto' : 'overflow-y-hidden'} {className}"
  {style}
>
  {@render children?.()}
</svelte:element>

<style>
  .tpl-scrollbar {
    --tpl-scrollbar-width: 2px;
    --tpl-scrollbar-height: 2px;
    --tpl-scrollbar-thumb: color-mix(in oklch, currentColor 30%, transparent);
  }

  /* CodeMirror owns its viewport; keep its native scrollbars in this template too. */
  .tpl-scrollbar,
  .tpl-scrollbar :global(.cm-scroller) {
    scrollbar-color: auto;
    scrollbar-width: auto;
  }

  .tpl-scrollbar[data-window-active='true'] {
    --tpl-scrollbar-thumb: color-mix(in oklch, currentColor 50%, transparent);
  }

  /* attr is set at runtime via setAttribute (hover tracking) — :global keeps these from being pruned as unused */
  .tpl-scrollbar:global([data-scrollbar-hover='vertical']),
  .tpl-scrollbar :global(.cm-scroller[data-scrollbar-hover='vertical']) {
    --tpl-scrollbar-width: 4px;
  }

  .tpl-scrollbar:global([data-scrollbar-hover='horizontal']),
  .tpl-scrollbar :global(.cm-scroller[data-scrollbar-hover='horizontal']) {
    --tpl-scrollbar-height: 4px;
  }

  .tpl-scrollbar::-webkit-scrollbar,
  .tpl-scrollbar :global(.cm-scroller::-webkit-scrollbar) {
    width: var(--tpl-scrollbar-width);
    height: var(--tpl-scrollbar-height);
  }

  .tpl-scrollbar::-webkit-scrollbar-track,
  .tpl-scrollbar :global(.cm-scroller::-webkit-scrollbar-track) {
    background: transparent;
  }

  .tpl-scrollbar::-webkit-scrollbar-thumb,
  .tpl-scrollbar :global(.cm-scroller::-webkit-scrollbar-thumb) {
    background-color: var(--tpl-scrollbar-thumb);
    border-radius: 999px;
  }

  .tpl-scrollbar::-webkit-scrollbar-thumb:hover,
  .tpl-scrollbar :global(.cm-scroller::-webkit-scrollbar-thumb:hover) {
    background-color: color-mix(in oklch, currentColor 90%, transparent);
  }

  .tpl-scrollbar::-webkit-scrollbar-corner,
  .tpl-scrollbar :global(.cm-scroller::-webkit-scrollbar-corner) {
    background: transparent;
  }

  .tpl-scrollbar::-webkit-scrollbar-button,
  .tpl-scrollbar :global(.cm-scroller::-webkit-scrollbar-button) {
    display: none;
    width: 0;
    height: 0;
    background: transparent center / 4px 4px no-repeat;
  }

  .tpl-scrollbar:global([data-scrollbar-hover='vertical'])::-webkit-scrollbar-button:vertical:single-button,
  .tpl-scrollbar:global([data-scrollbar-hover='horizontal'])::-webkit-scrollbar-button:horizontal:single-button,
  .tpl-scrollbar :global(.cm-scroller[data-scrollbar-hover='vertical']::-webkit-scrollbar-button:vertical:single-button),
  .tpl-scrollbar :global(.cm-scroller[data-scrollbar-hover='horizontal']::-webkit-scrollbar-button:horizontal:single-button) {
    display: block;
    width: 4px;
    height: 4px;
  }

  .tpl-scrollbar::-webkit-scrollbar-button:vertical:decrement,
  .tpl-scrollbar :global(.cm-scroller::-webkit-scrollbar-button:vertical:decrement) {
    background-image: url("data:image/svg+xml,%3Csvg xmlns='http://www.w3.org/2000/svg' viewBox='0 0 4 4'%3E%3Cpath fill='%23888' d='M0 3 2 1 4 3Z'/%3E%3C/svg%3E");
  }

  .tpl-scrollbar::-webkit-scrollbar-button:vertical:increment,
  .tpl-scrollbar :global(.cm-scroller::-webkit-scrollbar-button:vertical:increment) {
    background-image: url("data:image/svg+xml,%3Csvg xmlns='http://www.w3.org/2000/svg' viewBox='0 0 4 4'%3E%3Cpath fill='%23888' d='M0 1 2 3 4 1Z'/%3E%3C/svg%3E");
  }

  .tpl-scrollbar::-webkit-scrollbar-button:horizontal:decrement,
  .tpl-scrollbar :global(.cm-scroller::-webkit-scrollbar-button:horizontal:decrement) {
    background-image: url("data:image/svg+xml,%3Csvg xmlns='http://www.w3.org/2000/svg' viewBox='0 0 4 4'%3E%3Cpath fill='%23888' d='M3 0 1 2 3 4Z'/%3E%3C/svg%3E");
  }

  .tpl-scrollbar::-webkit-scrollbar-button:horizontal:increment,
  .tpl-scrollbar :global(.cm-scroller::-webkit-scrollbar-button:horizontal:increment) {
    background-image: url("data:image/svg+xml,%3Csvg xmlns='http://www.w3.org/2000/svg' viewBox='0 0 4 4'%3E%3Cpath fill='%23888' d='M1 0 3 2 1 4Z'/%3E%3C/svg%3E");
  }

  @supports not selector(::-webkit-scrollbar) {
    .tpl-scrollbar,
    .tpl-scrollbar :global(.cm-scroller) {
      scrollbar-width: thin;
      scrollbar-color: var(--tpl-scrollbar-thumb) transparent;
    }
  }
</style>
