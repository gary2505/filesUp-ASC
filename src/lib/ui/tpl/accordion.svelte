<script lang="ts">
  // 🔍 SEARCH: accordion reusable UI template — like popup.svelte
  // CRITICAL for next agent: items[i].label must be pre-translated by parent. This component has no i18n dependency.

  type AccordionItem = {
    id: string;
    label: string;
    content: string;
  };

  type Props = {
    id: string;
    items: AccordionItem[];
    openSections: Set<string>;
    onToggle: (id: string) => void;
  };

  let { id, items, openSections, onToggle }: Props = $props();
</script>

{#each items as item (item.id)}
  {@const isOpen = openSections.has(item.id)}
  <div id={`${id}-${item.id}`} class="border-b border-base-200 last:border-b-0">
    <button
      id={`${id}-${item.id}-toggle`}
      type="button"
      class="flex items-center gap-1 w-full px-2 py-1 text-app-md font-medium text-base-content/80 hover:bg-base-200 transition-colors duration-100"
      onclick={() => onToggle(item.id)}
    >
      <svg
        id={`${id}-${item.id}-icon`}
        class="w-3 h-3 transition-transform duration-150 {isOpen ? 'rotate-90' : ''}"
        viewBox="0 0 16 16"
        fill="currentColor"
      ><path id={`${id}-${item.id}-icon-path`} d="M6 4l4 4-4 4z"/></svg>
      {item.label}
    </button>
    {#if isOpen}
      <div id={`${id}-${item.id}-content`} class="px-2 py-1.5 text-app-md text-base-content/60 whitespace-pre font-mono leading-relaxed">
        {item.content}
      </div>
    {/if}
  </div>
{/each}
