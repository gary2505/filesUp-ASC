<script lang="ts">
  import Button from '$lib/ui/tpl/button.svelte';
  import ContextMenu from '$lib/ui/tpl/contex-menu.svelte';
  import type { ContextMenuItem } from '$lib/ui/tpl/context-menu';

  const items: ContextMenuItem[] = [
    { id: 'open-file', label: 'Open file' },
    { id: 'save-file', label: 'Save file' },
    { id: 'refresh', label: 'Refresh', keepOpen: true, separatorBefore: true },
    { id: 'reveal', label: 'Reveal in explorer' }
  ];
  const quickActions: ContextMenuItem[] = [
    { id: 'copy-name', label: 'Copy name', icon: 'M8 8h12v12H8zM4 16V4h12' }
  ];

  let open = $state(false);
  let point = $state<{ x: number; y: number } | null>(null);
  let anchorEl = $state<HTMLButtonElement | null>(null);
  let lastAction = $state('—');
  let closeCount = $state(0);

  function show(anchor: HTMLButtonElement, position: typeof point = null): void {
    // Focus the trigger on pointer activation so Popup can restore it on dismissal.
    anchor.focus();
    anchorEl = anchor;
    point = position;
    open = true;
  }
</script>

<Button id="ex-context-menu-open" class="btn-primary" aria-haspopup="dialog" aria-expanded={open}
  onclick={(event) => show(event.currentTarget)}
  oncontextmenu={(event) => {
    event.preventDefault();
    show(event.currentTarget, event.detail === 0 && !event.clientX && !event.clientY
      ? null : { x: event.clientX, y: event.clientY });
  }}>
  File actions
</Button>
<p id="ex-context-menu-help" class="mt-2">Activate the button or right-click it to open at the pointer.</p>
<p id="ex-context-menu-action" aria-live="polite">Last action: {lastAction}</p>
<p id="ex-context-menu-close-count">Times closed: {closeCount}</p>

<ContextMenu id="ex-context-menu" bind:open {anchorEl} {point} {items} {quickActions}
  title="File actions" closeLabel="Close file actions" quickLabel="Quick actions"
  onAction={(id) => lastAction = id} onClose={() => closeCount += 1} />
