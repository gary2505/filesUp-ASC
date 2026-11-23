# Scrollbar contract

Import `Scrollbar` from `$lib/ui/tpl/scrollbar.svelte`. See the [workshop example](../examples/scrollbar-example.svelte).

| Prop | Type | Default | Behavior |
| --- | --- | --- | --- |
| `id` | `string` | Required | Unique ID on the scrolling element. |
| `as` | `'div' \| 'section' \| 'aside' \| 'main' \| 'nav'` | `'div'` | Element rendered as the viewport. |
| `ariaLabel` | `string` | Omitted | Accessible label for the viewport when applicable to the chosen element. |
| `class` | `string` | `''` | Additional viewport classes. Use a bounded height and/or width on the axes that should scroll. |
| `style` | `string` | Omitted | Inline viewport styles. |
| `x` | `boolean` | `false` | Allows horizontal scrolling when content overflows. |
| `y` | `boolean` | `true` | Allows vertical scrolling when content overflows. |
| `children` | `Snippet` | Omitted | Parameterless content snippet rendered inside the viewport. |

The template exposes no bindable props or event callbacks. It manages `data-window-active` and `data-scrollbar-hover` (`vertical` or `horizontal` while over a scrollbar gutter) for its own styling, including hover on nested CodeMirror viewports. Callers supply sizing and content.
