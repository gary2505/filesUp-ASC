<script lang="ts">
  import { tick } from 'svelte';
  import { _ } from 'svelte-i18n';
  import Button from '$lib/ui/tpl/button.svelte';
  import ContextMenu from '$lib/ui/tpl/contex-menu.svelte';
  import type { ContextMenuItem } from '$lib/ui/tpl/context-menu';
  import Popup from '$lib/ui/tpl/popup.svelte';
  import type { ResultPanelMode, SearchPosition } from './search-prefs';

  type Field = HTMLInputElement | HTMLTextAreaElement;

  let { position, resultPanelMode, canRefresh, onPosition, onResultPanelMode, onRefresh, onClose }: {
    position: SearchPosition;
    resultPanelMode: ResultPanelMode;
    canRefresh: boolean;
    onPosition: (position: SearchPosition) => void;
    onResultPanelMode: (mode: ResultPanelMode) => void;
    onRefresh: () => void;
    onClose: () => void;
  } = $props();

  const positions: SearchPosition[] = ['default', 'left', 'center', 'right'];
  const panelModes: ResultPanelMode[] = ['auto', 'always'];
  const menuLayer = 60;
  let point = $state<{ x: number; y: number } | null>(null);
  let inputOpen = $state(false);
  let popupOpen = $state(false);
  let fieldSelection: { field: Field; start: number; end: number; value: string } | null = null;
  let quickActions = $state<ContextMenuItem[]>([]);
  let inputActions = $state<ContextMenuItem[]>([]);

  export function handleContextMenu(event: MouseEvent): void {
    const target = event.target;
    if (event.defaultPrevented || !(target instanceof Element) || target.closest('.cm-editor')) return;
    event.preventDefault();
    const bounds = target.getBoundingClientRect();
    point = event.clientX || event.clientY
      ? { x: event.clientX, y: event.clientY }
      : { x: bounds.left, y: bounds.bottom };

    const field = target instanceof HTMLInputElement || target instanceof HTMLTextAreaElement ? target : null;
    if (field && field.selectionStart !== null && field.selectionEnd !== null &&
        !(field instanceof HTMLInputElement && field.type === 'password')) {
      popupOpen = false;
      openInput(field);
    } else {
      inputOpen = false;
      popupOpen = true;
    }
  }

  function openInput(field: Field): void {
    field.focus({ preventScroll: true });
    const start = field.selectionStart ?? 0;
    const end = field.selectionEnd ?? start;
    const editable = !field.readOnly && !field.disabled;
    const hasSelection = start !== end;
    fieldSelection = { field, start, end, value: field.value };
    quickActions = [
      { id: 'undo', label: $_('common.undo'), icon: 'm9 14-5-5 5-5M4 9h10a5 5 0 0 1 0 10h-3',
        disabled: !editable || !document.queryCommandEnabled('undo') },
      { id: 'redo', label: $_('common.redo'), icon: 'm15 14 5-5-5-5m5 5H10a5 5 0 0 0 0 10h3',
        disabled: !editable || !document.queryCommandEnabled('redo') }
    ];
    inputActions = [
      { id: 'cut', label: $_('gs.menu.cut' /* Cut */), shortcut: 'Ctrl+X', disabled: !editable || !hasSelection },
      { id: 'copy', label: $_('gs.menu.copy' /* Copy */), shortcut: 'Ctrl+C', disabled: !hasSelection },
      { id: 'paste', label: $_('gs.menu.paste' /* Paste */), shortcut: 'Ctrl+V', disabled: !editable },
      { id: 'select-all', label: $_('gs.menu.selectAll' /* Select All */), shortcut: 'Ctrl+A', separatorBefore: true,
        disabled: !field.value || field.disabled }
    ];
    inputOpen = true;
  }

  async function runInputAction(action: string): Promise<void> {
    const selection = fieldSelection;
    await tick();
    if (!selection?.field.isConnected) return;
    const { field, start, end, value } = selection;
    field.focus({ preventScroll: true });
    if (action === 'select-all') {
      field.select();
      return;
    }

    field.setSelectionRange(start, end);
    // Native editing commands preserve the field's undo history and input events.
    if (action !== 'paste') {
      document.execCommand(action);
      return;
    }
    try {
      const text = await navigator.clipboard.readText();
      if (text && field.isConnected && document.activeElement === field && field.value === value &&
          field.selectionStart === start && field.selectionEnd === end) {
        document.execCommand('insertText', false, text);
      }
    } catch {
      // Leave the field intact when clipboard access is unavailable.
    }
  }

  function runPopupAction(action: () => void): void {
    popupOpen = false;
    action();
  }
</script>

<ContextMenu id="gs-input-context" bind:open={inputOpen} {point} {quickActions} items={inputActions}
  title={$_('gs.menu.input' /* Text editing */)} closeLabel={$_('gs.close' /* Close */)} quickLabel={$_('gs.ctx.quick')}
  layer={menuLayer} preventBodyScroll={false} onAction={(id) => void runInputAction(id)} />

<Popup id="gs-popup-context" bind:open={popupOpen} {point} title={$_('gs.menu.options')}
  closeLabel={$_('gs.close' /* Close */)} width="272px" layer={menuLayer} thinHeader compact preventBodyScroll={false}>
  <div class="grid gap-2 text-sm">
    <fieldset class="grid gap-1">
      <legend class="px-1 font-medium">{$_('gs.menu.position' /* Popup Position */)}</legend>
      <div class="grid grid-cols-4 gap-1">
        {#each positions as option (option)}
          <Button id={`gs-position-${option}`} class={`btn-xs px-1 ${position === option ? 'btn-active' : ''}`}
            aria-pressed={position === option} onclick={() => onPosition(option)}>
            {$_(`gs.menu.position.${option}`)}
          </Button>
        {/each}
      </div>
    </fieldset>
    <fieldset class="grid gap-1">
      <legend class="px-1 font-medium">{$_('gs.menu.results' /* Results Panel */)}</legend>
      <div class="grid grid-cols-2 gap-1">
        {#each panelModes as option (option)}
          <Button id={`gs-results-panel-${option}`} class={`btn-xs px-1 ${resultPanelMode === option ? 'btn-active' : ''}`}
            aria-pressed={resultPanelMode === option} onclick={() => onResultPanelMode(option)}>
            {$_(`gs.menu.results.${option}`)}
          </Button>
        {/each}
      </div>
    </fieldset>
    <div class="border-t border-base-300 pt-1">
      <Button id="gs-menu-refresh" class="btn-ghost btn-sm w-full justify-start px-1"
        disabled={!canRefresh} onclick={() => runPopupAction(onRefresh)}>{$_('gs.menu.refresh' /* Refresh Search */)}</Button>
      <Button id="gs-menu-close" class="btn-ghost btn-sm w-full justify-start px-1"
        onclick={() => runPopupAction(onClose)}>{$_('gs.close' /* Close */)}</Button>
    </div>
  </div>
</Popup>
