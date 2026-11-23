<script lang="ts">
  import Scrollbar from '$lib/ui/tpl/scrollbar.svelte';
  import Button from '$lib/ui/tpl/button.svelte';

  const rows = Array.from({ length: 18 }, (_, index) => index + 1);
  let horizontal = $state(true);
</script>

<Button id="ex-scrollbar-toggle-x" aria-pressed={horizontal} onclick={() => horizontal = !horizontal}>
  Horizontal scrolling
</Button>
<Scrollbar id="ex-scrollbar" as="section" ariaLabel="Scrollable sample rows" x={horizontal}
  class="mt-3 h-48 max-w-sm rounded-box border border-base-300">
  <ul id="ex-scrollbar-rows" class="divide-y divide-base-300 {horizontal ? 'min-w-[32rem]' : ''}">
    {#each rows as row (row)}
      <li id={`ex-scrollbar-row-${row}`} class="flex justify-between gap-4 px-3 py-2">
        <span id={`ex-scrollbar-start-${row}`}>Row {row}</span>
        <span id={`ex-scrollbar-end-${row}`}>End of row {row}</span>
      </li>
    {/each}
  </ul>
</Scrollbar>
