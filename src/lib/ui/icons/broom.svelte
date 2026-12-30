<script lang="ts">
  type Props = {
    id?: string;
    size?: number;
    class?: string;
    title?: string;
  };

  let { id, size = 16, class: className = '', title = 'Clear clipboard' }: Props = $props();
</script>

<!-- CRITICAL for future agents: shared icons must accept icon-size classes instead of relying on the 16px default. -->
<!-- Broom: the clipboard bar's clear glyph, shared with Global Search's clear-results button. -->
<svg
  {id}
  class={className}
  width={size}
  height={size}
  viewBox="0 0 24 24"
  fill="none"
  stroke="currentColor"
  stroke-width="2"
  stroke-linecap="round"
  stroke-linejoin="round"
  aria-hidden={title ? undefined : 'true'}
  role={title ? 'img' : undefined}
  xmlns="http://www.w3.org/2000/svg"
>
  {#if title}
    <title id={id ? `${id}-title` : undefined}>{title}</title>
  {/if}
  <path
    id={id ? `${id}-bristle-1` : undefined}
    d="M7 14l-3 8h4l1-4"
  />
  <path id={id ? `${id}-bristle-2` : undefined} d="M10 14l0 8" />
  <path id={id ? `${id}-bristle-3` : undefined} d="M13 14l0 8" />
  <path id={id ? `${id}-bristle-4` : undefined} d="M16 14l2 8" />
  <rect id={id ? `${id}-head` : undefined} x="5" y="12" width="13" height="3" rx="1" />
  <line id={id ? `${id}-handle` : undefined} x1="11.5" y1="2" x2="11.5" y2="12" />
</svg>
