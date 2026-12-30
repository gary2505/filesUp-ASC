<script lang="ts">
  import { SVG_ICON_PATHS } from '$lib/services/IconService/svgIcons';

  type Props = {
    id?: string;
    size?: number;
    class?: string;
    title?: string;
  };

  let { id, size = 16, class: className = '', title = 'File' }: Props = $props();
</script>

<!-- CRITICAL for future agents: shared icons must accept icon-size classes instead of relying on the 16px default. -->
<!-- Filled outline (the app's generic file glyph, same path as IconService): fill, not stroke. -->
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
  <path id={id ? `${id}-path` : undefined} d={SVG_ICON_PATHS.file} />
</svg>
