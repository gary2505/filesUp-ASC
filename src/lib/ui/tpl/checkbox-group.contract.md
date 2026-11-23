# Checkbox Group contract

Import `CheckboxGroup` from `$lib/ui/tpl/checkbox-group.svelte` and `CheckboxGroupItem` from `$lib/ui/tpl/checkbox-group`. See the [workshop example](../examples/checkbox-group-example.svelte).

| Prop | Type | Default | Behavior |
| --- | --- | --- | --- |
| `id` | `string` | Required | Unique fieldset ID. Individual input IDs derive from the group ID and encoded item IDs. |
| `legend` | `string` | Required | Visible, accessible group name. |
| `items` | `readonly CheckboxGroupItem<T>[]` | Required | Ordered items with stable, unique IDs. `T` extends `string`. |
| `value` | `Partial<Record<T, boolean>>` | `{}` | Bindable with `bind:value`. Missing entries are unchecked. Toggling replaces the map with a copy. |
| `disabled` | `boolean` | `false` | Disables all checkboxes. |
| `onchange` | `(id: T, checked: boolean) => void` | Omitted | Called with the changed item and new value after an enabled toggle. |

Each item has `id: T`, `label: string`, optional `description: string`, and optional `disabled: boolean`. Labels toggle their own checkboxes. Tab reaches enabled inputs and Space toggles the focused checkbox. The caller owns persistence and may bind a draft for Save and Cancel flows. The template accepts no snippets or caller-set data hooks.
