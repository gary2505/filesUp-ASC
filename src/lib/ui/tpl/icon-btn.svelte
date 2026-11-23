<script lang="ts">
  import type { Snippet } from 'svelte';
  import type { HTMLButtonAttributes } from 'svelte/elements';

  type Props = Omit<HTMLButtonAttributes, 'children'> & {
    id: string;
    label: string;
    danger?: boolean;
    children?: Snippet;
  };

  let {
    id,
    label,
    title = label,
    danger = false,
    disabled = false,
    class: className = '',
    children,
    ...restProps
  }: Props = $props();
</script>

<!-- CRITICAL for future agents: icon buttons have no visible border at rest; hover reveals the border and changes icon color. Destructive/delete icons use DaisyUI error for both; other icons use primary. Keep inherited font size. -->
<button
  {...restProps}
  {id}
  type="button"
  class="btn btn-ghost btn-sm btn-square h-8 min-h-8 w-8 rounded-md border border-transparent shadow-none text-base-content/80 [font-size:inherit] transition-colors focus-visible:outline-2 focus-visible:outline-offset-2 focus-visible:outline-primary {danger
    ? 'hover:border-error hover:bg-error/10 hover:text-error'
    : 'hover:border-primary hover:bg-base-200 hover:text-primary'} {className}"
  aria-label={label}
  {title}
  {disabled}
>
  {@render children?.()}
</button>
