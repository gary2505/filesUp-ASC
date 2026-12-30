// src/lib/global-search-v1/input-overlay.ts
// Svelte action for a control overlay on an input's right end. The overlay's parent is the
// `relative` wrap around the tpl Input, and the input's right padding reads a CSS length
// from `varName`. Overlays widen with their ":On" suffix (and per language), so the wrap
// listens for every size change instead of relying on a fixed padding.
// Used by: find-bar.svelte (option toggles), search-header.svelte (mode checkboxes)
// Trigger: Applied as use:trackOverlayWidth={'--gs-ctrl-w'} on the absolute overlay

/** Overlay width + its right-1 offset + breathing room for typed text. */
const OVERLAY_SLACK = 16;

export function trackOverlayWidth(node: HTMLElement, varName: string) {
  const wrap = node.parentElement;
  const apply = () => {
    if (wrap) wrap.style.setProperty(varName, `${node.offsetWidth + OVERLAY_SLACK}px`);
  };
  apply();
  const ro = new ResizeObserver(apply);
  ro.observe(node);
  return {
    destroy() {
      ro.disconnect();
    }
  };
}
