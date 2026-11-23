# Checkbox group

Use `checkbox-group.svelte` for independent on/off values such as settings and permission flags. Use `choice-menu.svelte` when only one value may be selected.

The caller supplies translated labels, a stable instance ID, and the current values. A group can be used inline or composed with the shared Popup and Button templates. For a Save/Cancel dialog, bind to a draft; the caller decides when to apply it.

```svelte
<script lang="ts">
  import CheckboxGroup from '$lib/ui/tpl/checkbox-group.svelte';
  import type { CheckboxGroupItem } from '$lib/ui/tpl/checkbox-group';

  let { id, legend, items, draft = $bindable({}) }: {
    id: string;
    legend: string;
    items: readonly CheckboxGroupItem[];
    draft?: Record<string, boolean>;
  } = $props();
</script>

<CheckboxGroup {id} {legend} {items} bind:value={draft} />
```

Each item supports `id`, `label`, `description`, and `disabled`. Pass `disabled` on the group to disable all items, for example during a save. The optional `onchange` callback receives the item ID and new checked value. Reuse one group per section; native fieldset, legend and label semantics keep keyboard interaction and accessible names consistent.
