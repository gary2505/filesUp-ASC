<script lang="ts">
  type Props = {
    id?: string;
    size?: number;
    class?: string;
    title?: string;
    /** Favorite: filled star; outlined while off. */
    filled?: boolean;
  };

  let { id, size = 16, class: className = '', title = 'Favorite', filled = false }: Props = $props();
</script>

<!-- CRITICAL for future agents: shared icons must accept icon-size classes instead of relying on the 16px default. -->
<svg
  {id}
  class={className}
  width={size}
  height={size}
  viewBox="0 0 24 24"
  fill={filled ? 'currentColor' : 'none'}
  aria-hidden={title ? undefined : 'true'}
  role={title ? 'img' : undefined}
  xmlns="http://www.w3.org/2000/svg"
>
  {#if title}
    <title id={id ? `${id}-title` : undefined}>{title}</title>
  {/if}
  <path
    id={id ? `${id}-path` : undefined}
    d="M12 3l2.8 5.9 6.4.8-4.7 4.4 1.2 6.3L12 17.4l-5.7 3 1.2-6.3L2.8 9.7l6.4-.8z"
    stroke="currentColor"
    stroke-width="1.8"
    stroke-linejoin="round"
  />
</svg>
