<script lang="ts">
  type Props = {
    id?: string;
    size?: number;
    class?: string;
    title?: string;
  };

  let { id, size = 16, class: className = '', title = 'Previous' }: Props = $props();
</script>

<!-- CRITICAL for future agents: prev/next arrow icons must accept shared icon-size classes instead of relying on the 16px default. Preserve explicit size consumers. -->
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
  <!-- Same arrow as the CodeMirror find widget prev button (cm-find-widget.svelte). -->
  <path
    id={id ? `${id}-path` : undefined}
    d="M12 19V5M5 12l7-7 7 7"
    stroke="currentColor"
    stroke-width="1.8"
    stroke-linecap="round"
    stroke-linejoin="round"
  />
</svg>
