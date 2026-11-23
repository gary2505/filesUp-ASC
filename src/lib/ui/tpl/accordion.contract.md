# Accordion contract

Import `Accordion` from `$lib/ui/tpl/accordion.svelte`. See the [example](../examples/accordion-example.svelte).

| Required prop | Type | Behavior |
| --- | --- | --- |
| `id` | `string` | Prefix for section, toggle and content IDs. |
| `items` | `{ id: string; label: string; content: string }[]` | Stable unique item IDs, caller-localized labels, and plain text content with preserved whitespace. |
| `openSections` | `Set<string>` | IDs of expanded sections. The caller owns the set and may open multiple sections. |
| `onToggle` | `(id: string) => void` | Receives the ID when its native button is activated. Replace the set or use a reactive set. |

The component has no bindable props, snippets, or caller data hooks. It renders one section wrapper per item.
