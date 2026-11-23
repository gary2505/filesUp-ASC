<script lang="ts">
  import Select from '$lib/ui/tpl/select.svelte';

  const items = [
    { value: 'fit', label: 'Fit to window' },
    { value: 'actual', label: 'Actual size' },
    { value: 'fill', label: 'Fill window' },
    { value: 'custom', label: 'Custom zoom', disabled: true }
  ];
  let value = $state('fit');
  let open = $state(false);
  let status = $state('');

  function applyZoom(next: string): boolean {
    status = next === 'fill' ? 'Fill window was rejected. The previous zoom is restored.' : '';
    return next !== 'fill';
  }
</script>

<Select id="ex-select" class="max-w-xs" ariaLabel="Preview zoom" {items} bind:value bind:open onchange={applyZoom} />
<p id="ex-select-status" class="mt-2" aria-live="polite">{open ? 'Choosing zoom' : `Current zoom: ${value}`}. {status}</p>
