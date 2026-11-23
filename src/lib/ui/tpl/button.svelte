<script lang="ts">
  import type { Snippet } from 'svelte';
  import type { HTMLButtonAttributes } from 'svelte/elements';

  type Props = Omit<HTMLButtonAttributes, 'children'> & {
    id: string;
    loading?: boolean;
    children?: Snippet;
  };

  let {
    id,
    type = 'button',
    disabled = false,
    loading = false,
    class: className = '',
    children,
    ...restProps
  }: Props = $props();
</script>

<!-- CRITICAL for future agents: app.css owns shared text sizing, inherited typography and medium weight. Loading disables activation and overlays a spinner while the original label reserves its dimensions. -->
<button
  {...restProps}
  {id}
  {type}
  class="btn relative [font-size:inherit] {className}"
  disabled={disabled || loading}
  aria-busy={loading || restProps['aria-busy']}
>
  <span id={`${id}-label`} class="inline-flex min-w-0 items-center justify-center gap-[inherit]" class:opacity-0={loading}>{@render children?.()}</span>
  {#if loading}<span id={`${id}-loading`} class="loading loading-spinner loading-xs absolute inset-0 m-auto" aria-hidden="true"></span>{/if}
</button>
