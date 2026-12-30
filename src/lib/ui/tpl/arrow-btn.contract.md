# Arrow Button contract

Import `ArrowBtn` from `$lib/ui/tpl/arrow-btn.svelte`. See the [example](../examples/arrow-btn-example.svelte).

| Prop | Type | Default | Behavior |
| --- | --- | --- | --- |
| `id` | `string` | Required | Unique native button ID. The progress label ID is `${id}-progress`. |
| `label` | `string` | Required | Accessible name via `aria-label`. |
| `title` | `string` | `label` | Native tooltip text. |
| `direction` | `'right' \| 'left'` | `'right'` | The way the arrow points; `'left'` mirrors the icon. |
| `thick` | `boolean` | `false` | Increases the stroke weight of the built-in arrow. |
| `percent` | `number \| null` | `null` | Progress from 0 to 100, clamped. A number replaces the arrow with a fill and the rounded percentage and sets `aria-busy`; `null` shows the arrow. |
| `disabled` | `boolean` | `false` | Disables activation and switches the button to its inactive look. |
| `class` | `string` | `''` | Added to the shared arrow button classes. |
| `children` | `Snippet` | Omitted | Parameterless icon snippet that replaces the built-in arrow, for a caller that keeps an icon of its own. |

Other `HTMLButtonAttributes` are forwarded, including `onclick`. The rendered button uses `type="button"`. No props are bindable and the template accepts no caller data hooks.

The button is active (primary color) only when it is enabled and `percent` is `null`. A caller that shows progress passes the same condition to `disabled`, so the arrow cannot be pressed twice. The arrow is 24px and the percentage keeps its own 9px size as a status glyph; the button takes the font size of its surroundings for everything else.
