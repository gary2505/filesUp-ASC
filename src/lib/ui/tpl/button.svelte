<script lang="ts">
  import type { Snippet } from 'svelte';
  import type { HTMLButtonAttributes } from 'svelte/elements';

  type Props = Omit<HTMLButtonAttributes, 'children'> & {
    id: string;
    loading?: boolean;
    variant?: 'default' | 'dialog' | 'dialog-primary';
    children?: Snippet;
  };

  let {
    id,
    type = 'button',
    disabled = false,
    loading = false,
    variant = 'default',
    class: className = '',
    children,
    ...restProps
  }: Props = $props();

  const dialogColors = {
    dialog: 'bg-base-content/10 text-base-content enabled:hover:bg-base-content/15',
    'dialog-primary': 'btn-primary enabled:hover:bg-primary enabled:hover:brightness-110'
  };
  const variantClass = $derived(variant === 'default'
    ? '[font-size:inherit]'
    : `h-auto min-h-0 rounded-[6px] border-0 px-[16px] py-[8px] text-[14px] font-normal leading-normal shadow-none ${dialogColors[variant]}`
  );
</script>

<!-- Dialog buttons match the bookmark rename controls. Loading overlays the label to preserve the button dimensions. -->
<button
  {...restProps}
  {id}
  {type}
  class="btn relative {variantClass} {className}"
  disabled={disabled || loading}
  aria-busy={loading || restProps['aria-busy']}
>
  <span id={`${id}-label`} class="inline-flex min-w-0 items-center justify-center gap-[inherit]" class:opacity-0={loading}>{@render children?.()}</span>
  {#if loading}<span id={`${id}-loading`} class="loading loading-spinner loading-xs absolute inset-0 m-auto" aria-hidden="true"></span>{/if}
</button>
