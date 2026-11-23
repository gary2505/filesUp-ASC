# Grid View contract

Import `GridView` from `$lib/ui/tpl/grid-view.svelte`. See the [workshop example](../examples/grid-view-example.svelte).

| Prop | Type | Default | Behavior |
| --- | --- | --- | --- |
| `id` | `string` | Required | Unique ID on the outer section and prefix for the default table IDs. |
| `ariaLabel` | `string` | Required | Accessible name for the section and, in table mode, the table. |
| `mode` | `'table'` or `'list'` | `'table'` | Table mode uses the shared Scrollbar on both axes. List mode renders a section with separators between children. |
| `class` | `string` | `''` | Additional classes on the outer section in either mode. |
| `tableClass` | `string` | `'min-w-[32rem]'` | Additional classes on the table. Supplying it replaces the default minimum width. |
| `tableId`, `headId`, `bodyId` | `string` | `${id}-table`, `${id}-head`, `${id}-body` | Optional overrides for the table, header and body IDs. |
| `headers` | `Snippet` | Omitted | Parameterless snippet for header rows (`tr` with `th` cells). Table mode renders a sticky header when supplied. |
| `children` | `Snippet` | Required | Parameterless content snippet. Supply rows with cells in table mode and ordinary flow content in list mode. |

In table mode, `data-grid-has-detail="true"` suppresses the separator on the row immediately before its detail row. A row with `aria-selected="true"` receives selected styling. The caller owns row IDs, interaction, selection semantics and any empty or loading content. The template exposes no bindable props or callbacks.
