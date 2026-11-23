# Icon Button contract

Import `IconButton` from `$lib/ui/tpl/icon-btn.svelte`. See the [example](../examples/icon-btn-example.svelte).

| Prop | Type | Default | Behavior |
| --- | --- | --- | --- |
| `id` | `string` | Required | Unique native button ID. |
| `label` | `string` | Required | Accessible name via `aria-label`. |
| `title` | `string` | `label` | Native tooltip text. |
| `danger` | `boolean` | `false` | Uses error colors on hover. |
| `disabled` | `boolean` | `false` | Disables activation. |
| `class` | `string` | `''` | Added to the shared icon button classes. |
| `children` | `Snippet` | Omitted | Parameterless icon snippet. A decorative icon can use `aria-hidden="true"`. |

Other `HTMLButtonAttributes` are forwarded, including `onclick`, `aria-pressed` and caller data hooks such as `data-popup-no-drag`. The rendered button uses `type="button"` and the `label` prop supplies its accessible name. No props are bindable.
