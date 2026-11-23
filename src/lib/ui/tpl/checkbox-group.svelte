<script lang="ts" generics="T extends string">
  import type { CheckboxGroupItem } from './checkbox-group';
  type Props = {
    id: string;
    legend: string;
    items: readonly CheckboxGroupItem<T>[];
    value?: Partial<Record<T, boolean>>;
    disabled?: boolean;
    onchange?: (id: T, checked: boolean) => void;
  };
  let { id, legend, items, value = $bindable({} as Partial<Record<T, boolean>>), disabled = false, onchange }: Props = $props();
  const inputId = (key: string) => `${id}-checkbox-${Array.from(key).map(char => char.codePointAt(0)!.toString(16)).join('-') || 'empty'}`;
  function change(item: CheckboxGroupItem<T>, checked: boolean): void {
    if (disabled || item.disabled) return;
    value = { ...value, [item.id]: checked };
    onchange?.(item.id, checked);
  }
</script>

<!-- CRITICAL for future agents: independent settings need native labeled checkboxes, not single-choice menu items. Keep root typography, content-driven row heights and instance-derived IDs. This template edits values only; persistence belongs to the caller. -->
<fieldset {id} {disabled} class="min-w-0">
  <legend id={`${id}-legend`} class="mb-2">{legend}</legend>
  <div id={`${id}-items`} class="flex min-w-0 flex-col gap-1">
    {#each items as item (item.id)}
      <label id={`${inputId(item.id)}-label`} for={inputId(item.id)} class="flex min-w-0 cursor-pointer items-start gap-2 rounded px-1 py-1 hover:bg-base-200 has-[:disabled]:cursor-default has-[:disabled]:opacity-50">
        <input id={inputId(item.id)} type="checkbox" class="checkbox checkbox-sm shrink-0"
          checked={value[item.id] === true} disabled={disabled || item.disabled}
          aria-labelledby={`${inputId(item.id)}-text`} aria-describedby={item.description ? `${inputId(item.id)}-description` : undefined}
          onchange={event => change(item, event.currentTarget.checked)} />
        <span id={`${inputId(item.id)}-content`} class="flex min-w-0 flex-col">
          <span id={`${inputId(item.id)}-text`} class="whitespace-normal break-words">{item.label}</span>
          {#if item.description}<span id={`${inputId(item.id)}-description`} class="whitespace-normal break-words text-base-content/70">{item.description}</span>{/if}
        </span>
      </label>
    {/each}
  </div>
</fieldset>
