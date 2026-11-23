<script lang="ts">
  import Accordion from '$lib/ui/tpl/accordion.svelte';

  const items = [
    { id: 'layout', label: 'Layout', content: 'Columns: 2\nGap: 16px' },
    { id: 'preview', label: 'Preview', content: 'Theme: Dark\nWidth: 640px' }
  ];
  let openSections = $state(new Set(['layout']));

  function toggle(id: string): void {
    const next = new Set(openSections);
    if (next.has(id)) next.delete(id);
    else next.add(id);
    openSections = next;
  }
</script>

<Accordion id="ex-accordion" {items} {openSections} onToggle={toggle} />
