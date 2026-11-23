<script lang="ts">
  import type { HTMLInputAttributes } from 'svelte/elements';

  type InputType = 'text' | 'search' | 'email' | 'password' | 'url' | 'tel';

  type Props = {
    id: string;
    type?: InputType;
    value?: string;
    placeholder?: string;
    ariaLabel?: string;
    disabled?: boolean;
    invalid?: boolean;
    maxlength?: number;
    describedBy?: string;
    oninput?: (event: Event) => void;
    onblur?: (event: FocusEvent) => void;
    initialFocus?: boolean;
    selectInitialValue?: boolean;
    autocomplete?: HTMLInputAttributes['autocomplete'];
    borderless?: boolean;
    grayBorder?: boolean;
    onkeydown?: (event: KeyboardEvent) => void;
  };

  let {
    id,
    type = 'text',
    value = $bindable(''),
    placeholder = '',
    ariaLabel,
    disabled = false,
    invalid = false,
    maxlength,
    describedBy,
    oninput,
    onblur,
    initialFocus = false,
    selectInitialValue = false,
    autocomplete = 'off',
    borderless = false,
    grayBorder = false,
    onkeydown
  }: Props = $props();
</script>

<!-- CRITICAL for future agents: default borders use DaisyUI base-content contrast in the app's data-theme=dark mode; preserve borderless/custom-gray options and the focus accent. -->
<input
  {id}
  {type}
  bind:value
  {placeholder}
  {maxlength}
  aria-label={ariaLabel}
  aria-invalid={invalid}
  aria-describedby={describedBy}
  {oninput}
  {onblur}
  {disabled}
  autocomplete={autocomplete}
  data-popup-initial-focus={initialFocus ? 'true' : undefined}
  data-popup-select-initial-value={selectInitialValue ? 'true' : undefined}
  class="block h-10 w-full rounded-md {borderless ? 'border-0' : grayBorder ? 'border border-gray-400' : 'border border-base-300 [[data-theme=dark]_&]:border-base-content/35 [[data-theme=dark]_&]:focus:border-primary'} bg-base-100 px-3 text-base-content outline-none shadow-none ring-0 focus:outline-none focus:shadow-none focus:ring-0 transition-colors placeholder:text-base-content/40 focus:border-primary disabled:cursor-not-allowed disabled:opacity-60"
  onkeydown={onkeydown}
/>
