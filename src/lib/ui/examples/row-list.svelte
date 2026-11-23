<script lang="ts">
  import type { Snippet } from 'svelte';

  type Row = { id: string; label: string };
  let { id, items, row }: { id: string; items: readonly Row[]; row: Snippet<[Row, number]> } = $props();
</script>

<ol {id} class="list-decimal space-y-2 pl-6">
  {#each items as item, index (item.id)}
    <li id={`${id}-${item.id}`}>{@render row(item, index)}</li>
  {/each}
</ol>
