<script lang="ts">
  type Props = {
    id?: string;
    size?: number;
    class?: string;
    title?: string;
  };

  let { id, size = 16, class: className = '', title = 'More' }: Props = $props();
</script>

<!-- CRITICAL for future agents: shared icons must accept icon-size classes instead of relying on the 16px default. -->
<svg
  {id}
  class={className}
  width={size}
  height={size}
  viewBox="0 0 24 24"
  fill="currentColor"
  aria-hidden={title ? undefined : 'true'}
  role={title ? 'img' : undefined}
  xmlns="http://www.w3.org/2000/svg"
>
  {#if title}
    <title id={id ? `${id}-title` : undefined}>{title}</title>
  {/if}
  <circle id={id ? `${id}-dot-1` : undefined} cx="5" cy="12" r="2" />
  <circle id={id ? `${id}-dot-2` : undefined} cx="12" cy="12" r="2" />
  <circle id={id ? `${id}-dot-3` : undefined} cx="19" cy="12" r="2" />
</svg>
