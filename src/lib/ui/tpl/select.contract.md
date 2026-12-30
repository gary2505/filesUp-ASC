# Select contract

Import `Select` from `$lib/ui/tpl/select.svelte`. See the [example](../examples/select-example.svelte).

| Prop | Type | Default | Behavior |
| --- | --- | --- | --- |
| `id` | `string` | Required | Root ID and prefix for the trigger, listbox and options. |
| `items` | `readonly { value: string; label: string; disabled?: boolean; icon?: string }[]` | Required | Stable unique values and caller-localized labels. An optional `icon` is a filled-outline SVG path (IconService style) shown before the label in the option row and, for the selected item, in the trigger. |
| `ariaLabel` | `string` | Required | Accessible label for the trigger and scroll viewport. |
| `value` | `string` | `''` | Bindable selected value. |
| `open` | `boolean` | `false` | Bindable dropdown state. |
| `placeholder` | `string` | `''` | Trigger text when `value` has no matching item. |
| `disabled` | `boolean` | `false` | Disables the control and closes its list. |
| `borderWidth` | `number` | `1` | Trigger border width in pixels, with a minimum of zero. |
| `size` | `'sm' \| 'md'` | `'md'` | Opt into compact trigger and option typography with `'sm'`. |
| `class` | `string` | `''` | Added to the root wrapper. |
| `layer` | `number` | Omitted | Overrides the portaled list’s stacking level. Set it above the containing popup when needed. |
| `onchange` | `(value: string) => void \| boolean \| Promise<void \| boolean>` | Omitted | Receives the new value after assignment. Returning `false` or throwing restores the previous value if the change is still current. |

Bits UI owns single-selection keyboard navigation. The portaled list uses the shared Scrollbar and closes on Escape, outside interaction or context menu. The component accepts no caller snippets or data hooks. Its option state attributes belong to Bits UI.
