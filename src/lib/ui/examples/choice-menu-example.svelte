<script lang="ts">
  import ChoiceMenu from '$lib/ui/tpl/choice-menu.svelte';
  import type { ChoiceMenuItem } from '$lib/ui/tpl/choice-menu';

  const items: readonly ChoiceMenuItem[] = [
    { id: 'standard', label: 'Standard', description: 'Balanced preview quality.', tone: 'success' },
    { id: 'detailed', label: 'Detailed', description: 'Show fine detail in the preview.', tone: 'info',
      action: { id: 'configure', label: 'Configure Detailed preview' } },
    { id: 'draft', label: 'Draft', disabled: true }
  ];
  let value = $state('standard');
  let open = $state(false);
  let lastEvent = $state('—');
</script>

<ChoiceMenu id="ex-choice-menu" ariaLabel="Preview quality" {items} bind:value bind:open placement="below-end"
  onchange={(id) => lastEvent = `Selected ${id}`}
  onAction={(id, action) => lastEvent = `${action}: ${id}`}
  onClose={() => { if (lastEvent === '—') lastEvent = 'Menu closed'; }} />
<p id="ex-choice-menu-status" class="mt-2" aria-live="polite">Selected: {value}. Last event: {lastEvent}</p>
