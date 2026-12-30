<script lang="ts">
  type Props = {
    id?: string;
    size?: number;
    class?: string;
    title?: string;
  };

  let { id, size = 16, class: className = '', title = 'Refresh' }: Props = $props();
</script>

<!-- CRITICAL for future agents: shared icons must accept icon-size classes instead of relying on the 16px default. -->
<!-- Refresh: two curved arrows forming a circle (run the search again). -->
<svg
  {id}
  class={className}
  width={size}
  height={size}
  viewBox="0 0 24 24"
  fill="none"
  aria-hidden={title ? undefined : 'true'}
  role={title ? 'img' : undefined}
  xmlns="http://www.w3.org/2000/svg"
>
  {#if title}
    <title id={id ? `${id}-title` : undefined}>{title}</title>
  {/if}
  <path
    id={id ? `${id}-path` : undefined}
    d="M20.5 12a8.5 8.5 0 1 1-2.49-6.01"
    stroke="currentColor"
    stroke-width="1.8"
    stroke-linecap="round"
  />
  <path
    id={id ? `${id}-path-2` : undefined}
    d="M20.75 2.5v4h-4"
    stroke="currentColor"
    stroke-width="1.8"
    stroke-linecap="round"
    stroke-linejoin="round"
  />
</svg>
