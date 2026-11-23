# Choice Menu contract

Import `ChoiceMenu` from `$lib/ui/tpl/choice-menu.svelte` and `ChoiceMenuItem` from `$lib/ui/tpl/choice-menu`. See the [example](../examples/choice-menu-example.svelte).

| Prop | Type | Default | Behavior |
| --- | --- | --- | --- |
| `id` | `string` | Required | Unique root ID and prefix for the trigger, popup and rows. |
| `items` | `readonly ChoiceMenuItem[]` | Required | Display choices with stable IDs. |
| `ariaLabel` | `string` | Required | Accessible name for the menu and prefix for the trigger label. |
| `value` | `string` | `''` | Bindable selected item ID. |
| `open` | `boolean` | `false` | Bindable popup state. |
| `placeholder` | `string` | `''` | Trigger text when the ID has no matching item. |
| `disabled` | `boolean` | `false` | Disables the trigger and closes an open menu. |
| `width` | `string` | `'320px'` | CSS width passed to Popup. |
| `placement` | `'right' \| 'above' \| 'below-end'` | `'above'` | Popup placement relative to its trigger. |
| `onchange` | `(value: string) => void` | Omitted | Reports a changed selected ID after assigning it. Reselecting the same choice closes the menu. |
| `onAction` | `(choiceId: string, actionId: string) => void` | Omitted | Closes the menu and reports a row action while preserving the selected value. Required to enable row actions. |
| `onClose` | `() => void` | Omitted | Optional notification when Popup closes. |

Each item requires `id` and `label`, and can supply `description`, `icon` (SVG path), `tone` (`success`, `warning`, `error`, `info`, `neutral`), `disabled`, and `action: { id, label, icon?, disabled? }`. An explicit icon takes precedence over a tone dot. An action without an icon shows an ellipsis.

The component accepts no snippets or caller data hooks. It manages `data-choice-search` and Popup's initial focus internally. Arrow keys, Home, End and typeahead move focus across enabled choices and actions. Activate a focused control to select it or run its action.
