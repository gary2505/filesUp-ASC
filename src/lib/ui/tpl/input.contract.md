# Input contract

Import `Input` from `$lib/ui/tpl/input.svelte`. See the [standalone example](../examples/input-example.svelte) and the [Popup focus example](../examples/popup-example.svelte).

| Prop | Type | Default | Behavior |
| --- | --- | --- | --- |
| `id` | `string` | Required | Native input ID. Match it with a label's `for` attribute. |
| `type` | `'text' \| 'search' \| 'email' \| 'password' \| 'url' \| 'tel'` | `'text'` | Native input type. |
| `value` | `string` | `''` | Bindable with `bind:value`. |
| `placeholder` | `string` | `''` | Native placeholder text. |
| `ariaLabel` | `string` | Omitted | Accessible name when a visible label is unavailable. |
| `disabled` | `boolean` | `false` | Native disabled state. |
| `invalid` | `boolean` | `false` | Sets `aria-invalid`. The caller handles validation and its message. |
| `maxlength` | `number` | Omitted | Native maximum length. |
| `describedBy` | `string` | Omitted | IDs of descriptive elements for `aria-describedby`. |
| `inputmode` | `HTMLInputAttributes['inputmode']` | Omitted | Native virtual keyboard hint. |
| `oninput` | `(event: Event) => void` | Omitted | Native input callback. |
| `onfocus` | `(event: FocusEvent) => void` | Omitted | Native focus callback. |
| `onblur` | `(event: FocusEvent) => void` | Omitted | Native blur callback. |
| `onkeydown` | `(event: KeyboardEvent) => void` | Omitted | Native keydown callback. |
| `autocomplete` | `HTMLInputAttributes['autocomplete']` | `'off'` | Native autocomplete setting. |
| `initialFocus` | `boolean` | `false` | Emits `data-popup-initial-focus="true"` for Popup. |
| `selectInitialValue` | `boolean` | `false` | Emits `data-popup-select-initial-value="true"`. Popup selects the text when this input receives initial focus. |
| `borderless` | `boolean` | `false` | Removes the border and takes precedence over `grayBorder`. |
| `grayBorder` | `boolean` | `false` | Uses the fixed gray border instead of the theme border. |
| `suffix` | `string` | Omitted | Inert right-inset decoration (e.g. `".pdf"`). Rendered `aria-hidden` with `pointer-events-none`, so it never becomes part of the value; input padding widens to keep typed text clear of it. Emits no extra element IDs beyond `${id}-suffix` when set. |

The template accepts no snippets. The focus props are hooks for the enclosing Popup, so a standalone Input follows normal browser focus behavior.
