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
    inputmode?: HTMLInputAttributes['inputmode'];
    oninput?: (event: Event) => void;
    onfocus?: (event: FocusEvent) => void;
    onblur?: (event: FocusEvent) => void;
    initialFocus?: boolean;
    selectInitialValue?: boolean;
    autocomplete?: HTMLInputAttributes['autocomplete'];
    borderless?: boolean;
    grayBorder?: boolean;
    onkeydown?: (event: KeyboardEvent) => void;
    /** Inert right-inset decoration, e.g. a file extension like ".pdf". */
    suffix?: string;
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
    inputmode,
    oninput,
    onfocus,
    onblur,
    initialFocus = false,
    selectInitialValue = false,
    autocomplete = 'off',
    borderless = false,
    grayBorder = false,
    onkeydown,
    suffix = ''
  }: Props = $props();

  const suffixPad = $derived(suffix ? `padding-right: calc(${suffix.length}ch + 0.75rem);` : '');
</script>

<!-- CRITICAL for future agents: default borders use DaisyUI base-content contrast in the app's data-theme=dark mode; preserve borderless/custom-gray options and the focus accent. -->
<!-- CRITICAL for future agents: the suffix is decorative (aria-hidden, pointer-events-none) so it never
     becomes part of the value; the padding style keeps typed text clear of it at any font size. -->
{#if suffix}
<div class="relative block">
  <input
    {id}
    {type}
    bind:value
    {placeholder}
    {maxlength}
    {inputmode}
    aria-label={ariaLabel}
    aria-invalid={invalid}
    aria-describedby={describedBy}
    {oninput}
    {onfocus}
    {onblur}
    {disabled}
    autocomplete={autocomplete}
    data-popup-initial-focus={initialFocus ? 'true' : undefined}
    data-popup-select-initial-value={selectInitialValue ? 'true' : undefined}
    class="block h-10 w-full rounded-md {borderless ? 'border-0' : grayBorder ? 'border border-gray-400' : 'border border-base-300 [[data-theme=dark]_&]:border-base-content/35 [[data-theme=dark]_&]:focus:border-primary'} bg-base-100 px-3 text-base-content outline-none shadow-none ring-0 focus:outline-none focus:shadow-none focus:ring-0 transition-colors placeholder:text-base-content/40 focus:border-primary disabled:cursor-not-allowed disabled:opacity-60"
    style={suffixPad}
    onkeydown={onkeydown}
  />
  <span id={`${id}-suffix`} class="pointer-events-none absolute inset-y-0 right-3 flex items-center text-base-content/50 select-none" aria-hidden="true">{suffix}</span>
</div>
{:else}
<input
  {id}
  {type}
  bind:value
  {placeholder}
  {maxlength}
  {inputmode}
  aria-label={ariaLabel}
  aria-invalid={invalid}
  aria-describedby={describedBy}
  {oninput}
  {onfocus}
  {onblur}
  {disabled}
  autocomplete={autocomplete}
  data-popup-initial-focus={initialFocus ? 'true' : undefined}
  data-popup-select-initial-value={selectInitialValue ? 'true' : undefined}
  class="block h-10 w-full rounded-md {borderless ? 'border-0' : grayBorder ? 'border border-gray-400' : 'border border-base-300 [[data-theme=dark]_&]:border-base-content/35 [[data-theme=dark]_&]:focus:border-primary'} bg-base-100 px-3 text-base-content outline-none shadow-none ring-0 focus:outline-none focus:shadow-none focus:ring-0 transition-colors placeholder:text-base-content/40 focus:border-primary disabled:cursor-not-allowed disabled:opacity-60"
  onkeydown={onkeydown}
/>
{/if}
