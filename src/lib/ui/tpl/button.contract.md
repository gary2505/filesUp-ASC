# Button contract

Import `Button` from `$lib/ui/tpl/button.svelte`. See the [example](../examples/button-example.svelte).

| Prop | Type | Default | Behavior |
| --- | --- | --- | --- |
| `id` | `string` | Required | ID on the native button. The label and spinner IDs derive from it. |
| `type` | `HTMLButtonAttributes['type']` | `'button'` | Use `'submit'` explicitly when needed. |
| `disabled` | `boolean` | `false` | Disables activation. |
| `loading` | `boolean` | `false` | Disables activation, sets `aria-busy` and shows a spinner while keeping the label's space. |
| `class` | `string` | `''` | Added to the shared button classes. |
| `children` | `Snippet` | Omitted | Parameterless label or content snippet. |

Other `HTMLButtonAttributes` are forwarded, including `onclick`, ARIA attributes and `data-*` attributes such as Popup's `data-popup-no-drag`. When loading is off, a supplied `aria-busy` value is retained. No props are bindable.
