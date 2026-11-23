# Switcher contract

Import `Switcher` from `$lib/ui/tpl/switcher.svelte`. See the [example](../examples/switcher-example.svelte).

| Prop | Type | Default | Behavior |
| --- | --- | --- | --- |
| `id` | `string` | Required | Root label ID and prefix for derived IDs. |
| `inputId` | `string` | `${id}-input` | Optional unique override for the native control ID. |
| `label` | `string` | Required | Visible label and default accessible name. |
| `ariaLabel` | `string` | Omitted | Overrides the accessible name. Keep it stable across state changes. |
| `checked` | `boolean` | Required | Controlled state. Update it in `onchange`. |
| `disabled` | `boolean` | `false` | Disables the control. |
| `onLabel`, `offLabel` | `string` | `'ON'`, `'OFF'` | Visible state labels. The native switch supplies the accessible state. |
| `class` | `string` | `'inline-flex items-center'` | Replaces the default label layout classes. |
| `children` | `Snippet` | Omitted | Parameterless leading content inside the label. |
| `onchange` | `(checked: boolean) => void` | Omitted | Reports the native input's next checked state. |

The component exposes no bindable props or caller data hooks. Use the native switch's focus and Space interaction.
