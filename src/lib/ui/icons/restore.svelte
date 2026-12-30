<script lang="ts">
  type Props = {
    id?: string;
    size?: number;
    class?: string;
    title?: string;
  };

  let { id, size = 16, class: className = '', title = 'Restore' }: Props = $props();
</script>

<!-- CRITICAL for future agents: fullscreen/restore toggle icons must accept shared icon-size classes instead of relying on the 16px default. -->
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
  <rect
    id={id ? `${id}-rect` : undefined}
    x="4"
    y="9"
    width="11"
    height="11"
    rx="1.2"
    stroke="currentColor"
    stroke-width="1.8"
  />
  <path
    id={id ? `${id}-path` : undefined}
    d="M9 5.5V5a1.5 1.5 0 0 1 1.5-1.5H19A1.5 1.5 0 0 1 20.5 5v8.5A1.5 1.5 0 0 1 19 15h-.5"
    stroke="currentColor"
    stroke-width="1.8"
    stroke-linecap="round"
  />
</svg>
