<script lang="ts">
  import Popup from './popup.svelte';
  import IconBtn from './icon-btn.svelte';
  import type { ContextMenuItem } from './context-menu';
  let { id, open = $bindable(false), title, closeLabel, quickLabel, point = null, anchorEl = null,
    quickIconSize, quickActions = [], items = [], layer, preventBodyScroll, dropdown = false, onAction, onClose
  }: {
    id: string; open?: boolean; title: string; closeLabel: string; quickLabel: string;
    point?: { x: number; y: number } | null; anchorEl?: HTMLElement | null;
    quickIconSize?: number; quickActions?: ContextMenuItem[]; items?: ContextMenuItem[];
    layer?: number;
    preventBodyScroll?: boolean;
    dropdown?: boolean;
    onAction: (id: string) => void; onClose?: () => void;
  } = $props();

  function navigate(event: KeyboardEvent): void {
    if (!['ArrowDown', 'ArrowUp', 'ArrowLeft', 'ArrowRight', 'Home', 'End'].includes(event.key)) return;
    const buttons = [...(event.currentTarget as HTMLElement).querySelectorAll<HTMLButtonElement>('button:not(:disabled)')];
    const index = buttons.indexOf(document.activeElement as HTMLButtonElement);
    const backward = event.key === 'ArrowUp' || event.key === 'ArrowLeft';
    const next = event.key === 'Home' ? 0 : event.key === 'End' ? buttons.length - 1
      : (index + (backward ? -1 : 1) + buttons.length) % buttons.length;
    event.preventDefault();
    buttons[next]?.focus();
  }
  const domId = (action: string) => `${id}-${action.replace(/[A-Z]/g, letter => `-${letter.toLowerCase()}`)}`;
  function run(item: ContextMenuItem): void {
    if (item.disabled) return;
    if (!item.keepOpen) open = false;
    onAction(item.id);
  }
</script>

<!-- CRITICAL for future agents: quick-action icons use IconBtn with danger for destructive actions. Menu actions reveal borders only on hover; labels and shortcuts inherit root typography, including AI Connections' More menu. -->
<Popup {id} bind:open {title} {closeLabel} description={title} width={dropdown ? '260px' : '231px'}
  {point} {anchorEl} {layer} {preventBodyScroll} hideHeader={dropdown} thinHeader={!dropdown}
  placement={dropdown ? 'below-end' : 'right'} compact preventHorizontalScroll {onClose}>
  <div id={`${id}-menu`} class="min-w-0 w-full" role="menu" aria-label={title} tabindex="-1" onkeydown={navigate}>
    {#if !dropdown || quickActions.length}
    <div id={`${id}-quick-actions`} class="flex items-center justify-between py-1" role="group" aria-label={quickLabel}>
      {#each quickActions as item (item.id)}
        <div id={`${domId(item.id)}-tooltip`} class="tooltip tooltip-bottom [&::before]:[font-size:inherit]" data-tip={item.label}>
          <IconBtn id={domId(item.id)} role="menuitem" class="h-6! min-h-0! w-6!" danger={item.danger}
            label={item.label} disabled={item.disabled} data-popup-initial-focus={!item.disabled || undefined} onclick={() => run(item)}>
            <svg id={`${domId(item.id)}-icon`} class={quickIconSize ? undefined : "icon-app-md"} width={quickIconSize} height={quickIconSize} viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.8" aria-hidden="true"><path id={`${domId(item.id)}-path`} d={item.icon} /></svg>
          </IconBtn>
        </div>
      {/each}
    </div>
    <div id={`${id}-divider`} class="divider my-0" role="separator"></div>
    {/if}
    <ul id={`${id}-items`} class="menu min-w-0 w-full p-0 [font-size:inherit]" role="presentation">
      {#each items as item (item.id)}
        {#if item.separatorBefore}<li id={`${domId(item.id)}-separator`} role="separator" class="divider my-0"></li>{/if}
        <li id={`${domId(item.id)}-row`} class="min-w-0" role="presentation"><button id={domId(item.id)} class="flex min-w-0 items-center justify-between gap-2 whitespace-normal border border-transparent shadow-none hover:border-base-content/40" type="button" role="menuitem" disabled={item.disabled} onclick={() => run(item)}><span id={`${domId(item.id)}-label`} class="min-w-0 break-words">{item.label}</span>{#if item.shortcut}<kbd id={`${domId(item.id)}-shortcut`} class="shrink-0 whitespace-nowrap opacity-60 [font-family:inherit]">{item.shortcut}</kbd>{/if}</button></li>
      {/each}
    </ul>
  </div>
</Popup>
