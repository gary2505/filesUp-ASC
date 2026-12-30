# Label contract

Import `Label` from `$lib/ui/tpl/label.svelte`.

| Prop | Type | Default | Behavior |
| --- | --- | --- | --- |
| `for` | `string` | Required | ID of the labeled control. Clicks on the label focus the control. |
| `id` | `string` | Omitted | Native label ID, for tests and `aria-labelledby` references. |
| `class` | `string` | `''` | Added to `block` on the native label. |
| `children` | `Snippet` | Omitted | Visible label text in the caller's locale. |

The template accepts no snippets beyond `children`, no events and no data hooks. A visible
label takes the place of an input's `ariaLabel`; give the control an accessible name one way
or the other. Match `for` to the control's `id` exactly — a mismatched pair silently breaks
screen-reader announcement and click-to-focus.
