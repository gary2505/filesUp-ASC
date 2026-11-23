<script lang="ts">
  import RowList from './row-list.svelte';

  const items = [
    { id: 'alpha', label: 'Alpha' },
    { id: 'beta', label: 'Beta' },
    { id: 'gamma', label: 'Gamma' }
  ];
</script>

<!-- The child chooses when to render each row. The parent supplies its markup. -->
<RowList id="ex-snippet-list" {items}>
  {#snippet row(item, index)}
    <span id={`ex-snippet-label-${item.id}`} class={index === 0 ? 'font-semibold' : undefined}>
      {item.label}
    </span>
  {/snippet}
</RowList>
