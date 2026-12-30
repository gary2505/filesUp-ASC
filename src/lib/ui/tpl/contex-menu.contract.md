# Context Menu contract

Import `ContextMenu` from `$lib/ui/tpl/contex-menu.svelte` and `ContextMenuItem` from `$lib/ui/tpl/context-menu`. See the [file actions example](../examples/context-menu-example.svelte).

| Prop | Type | Default | Behavior |
| --- | --- | --- | --- |
| `id` | `string` | Required | Unique instance ID forwarded to Popup. Use stable item IDs that produce distinct descendant IDs. |
| `title` | `string` | Required | Accessible dialog title and menu label. |
| `closeLabel` | `string` | Required | Accessible label for the close control. |
| `quickLabel` | `string` | Required | Accessible label for the quick actions group. |
| `open` | `boolean` | `false` | Bindable with `bind:open`. |
| `point` | `{ x: number; y: number } \| null` | `null` | Viewport coordinates for pointer invocation. Takes precedence over `anchorEl`. |
| `anchorEl` | `HTMLElement \| null` | `null` | Trigger element used to position the popup when `point` is absent. |
| `quickIconSize` | `number` | Omitted | Override quick action icon size in pixels. |
| `quickActions` | `ContextMenuItem[]` | `[]` | Icon actions above the item list. Supply each icon as an SVG path string. |
| `items` | `ContextMenuItem[]` | `[]` | Text actions in display order. |
| `layer` | `number` | Omitted | Sets the Popup stacking level when opening over another surface. |
| `preventBodyScroll` | `boolean` | `true` | Enables the Popup document scroll lock while the menu is open. |
| `dropdown` | `boolean` | `false` | Aligns the menu below the trigger, hides Popup's visible header and hides the quick actions region when empty. |
| `onAction` | `(id: string) => void` | Required | Receives the activated action's ID. The menu closes unless the action sets `keepOpen`. |
| `onClose` | `() => void` | Omitted | Optional dismissal notification. |

Both item arrays require `id: string` and `label: string` on each item. Optional `icon: string` and `danger: boolean` style quick actions. Optional `shortcut: string` is a display label for a text action and `separatorBefore: boolean` inserts a divider. Both kinds support `disabled: boolean` and `keepOpen: boolean`. Use unique lowercase kebab-case action IDs across both arrays to avoid collisions after ID normalization.

The template accepts no snippets or caller-set data attributes. It manages quick-action tooltips and initial focus via `data-tip` and `data-popup-initial-focus`. Arrow keys cycle through enabled actions. Home and End jump to the ends, and Popup handles Escape and focus restoration. The caller supplies the trigger and implements actions.
