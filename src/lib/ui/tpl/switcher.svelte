<script lang="ts">
  import type { Snippet } from 'svelte';

  type Props = {
    id: string;
    inputId?: string;
    label: string;
    ariaLabel?: string;
    checked: boolean;
    disabled?: boolean;
    onLabel?: string;
    offLabel?: string;
    class?: string;
    children?: Snippet;
    onchange?: (checked: boolean) => void;
  };

  let {
    id, inputId, label, ariaLabel, checked, disabled = false,
    onLabel = 'ON', offLabel = 'OFF', class: className = 'inline-flex items-center',
    children, onchange,
  }: Props = $props();
</script>

<!-- CRITICAL for future agents: keep the switch label stable for assistive technology and expose ON/OFF as visible text so the state is clear without relying on color. -->
<label {id} for={inputId ?? `${id}-input`} class={className} class:cursor-pointer={!disabled}>
  {@render children?.()}
  <span id={`${id}-control`} class="inline-flex shrink-0 items-center gap-2">
    <span id={`${id}-label`}>{label}</span>
    <input id={inputId ?? `${id}-input`} type="checkbox" role="switch" class="toggle toggle-sm"
      aria-label={ariaLabel} aria-labelledby={ariaLabel ? undefined : `${id}-label`} {checked} {disabled}
      onchange={(event) => onchange?.(event.currentTarget.checked)} />
    <span id={`${id}-state`} aria-hidden="true" class="min-w-[3ch]">{checked ? onLabel : offLabel}</span>
  </span>
</label>
