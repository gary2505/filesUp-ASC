# Choice menu

Use `choice-menu.svelte` for one selected value with descriptions, icons/status dots and optional separate row actions. Use `select.svelte` for simple value selection and `contex-menu.svelte` for commands.

The feature supplies translated `ChoiceMenuItem[]`, the selected ID and callbacks. The template owns rendering, keyboard navigation and the shared popup lifecycle. Mount it in the feature's existing global host. Stable item IDs are data identifiers, not translated labels.

```svelte
<script lang="ts">
  import ChoiceMenu from '$lib/ui/tpl/choice-menu.svelte';
  import type { ChoiceMenuItem } from '$lib/ui/tpl/choice-menu';

  let { id, items, ariaLabel, placeholder, saveChoice, openSettings, value = $bindable('') }: {
    id: string;
    items: readonly ChoiceMenuItem[];
    ariaLabel: string;
    placeholder: string;
    value?: string;
    saveChoice: (id: string) => void;
    openSettings: (choiceId: string, actionId: string) => void;
  } = $props();
</script>

<ChoiceMenu {id} {items} {ariaLabel} {placeholder} bind:value
  onchange={saveChoice} onAction={openSettings} />
```

Each item has `id` and `label`, and may supply `description`, `icon` (an SVG path), `tone` (`success`, `warning`, `error`, `info`, `neutral`), `disabled`, and `action: { id, label, icon?, disabled? }`. An explicit icon takes precedence over a tone dot. Localize the action label with its target, for example the equivalent of “Configure Standard permissions”. An omitted action icon uses an ellipsis.

Selection changes `value` and closes the popup before notifying `onchange`. Saving and failed-save recovery belong to the feature. Row actions close the popup and report both IDs without changing selection. No permission is granted by this component.

Keyboard: Up/Down, Home/End and typing move focus without selecting; Enter/Space activate the focused choice or action. Disabled choices and actions are skipped. Escape and outside clicks close through Popup and return focus to the opener. The menu uses the existing Popup's scrolling and viewport constraints.

See `choice-menu.contract.json` for the full interface and `choice-menu.ts` for shared data types.
