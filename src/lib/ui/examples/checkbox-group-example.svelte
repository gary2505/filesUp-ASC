<script lang="ts">
  import CheckboxGroup from '$lib/ui/tpl/checkbox-group.svelte';
  import type { CheckboxGroupItem } from '$lib/ui/tpl/checkbox-group';

  type Preference = 'line-numbers' | 'word-wrap' | 'minimap';

  const items: readonly CheckboxGroupItem<Preference>[] = [
    { id: 'line-numbers', label: 'Line numbers' },
    { id: 'word-wrap', label: 'Word wrap', description: 'Wrap long lines in the editor.' },
    { id: 'minimap', label: 'Minimap', disabled: true }
  ];
  let value = $state<Partial<Record<Preference, boolean>>>({ 'line-numbers': true });
  let lastChange = $state('—');
  const selected = $derived(items.filter((item) => value[item.id]).map((item) => item.label));
</script>

<CheckboxGroup id="ex-checkbox-group" legend="Editor display" {items} bind:value
  onchange={(id, checked) => lastChange = `${id} ${checked ? 'enabled' : 'disabled'}`} />
<p id="ex-checkbox-group-value" class="mt-3">Enabled: {selected.join(', ') || 'None'}</p>
<p id="ex-checkbox-group-change" aria-live="polite">Last change: {lastChange}</p>
