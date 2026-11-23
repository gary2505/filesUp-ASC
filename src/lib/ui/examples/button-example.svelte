<script lang="ts">
  import Button from '$lib/ui/tpl/button.svelte';

  let loading = $state(false);
  let saved = $state(0);
</script>

<div id="ex-button-controls" class="flex flex-wrap gap-2">
  <Button id="ex-button-save" class="btn-primary" {loading} onclick={() => loading = true}>
    Save draft
  </Button>
  <Button id="ex-button-finish" disabled={!loading} onclick={() => { loading = false; saved += 1; }}>
    Complete save
  </Button>
</div>
<p id="ex-button-status" class="mt-2" aria-live="polite">{loading ? 'Saving draft…' : `Saves completed: ${saved}`}</p>
