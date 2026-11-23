<script lang="ts">
  import IconButton from '$lib/ui/tpl/icon-btn.svelte';

  let pinned = $state(false);
</script>

<div id="ex-icon-btn-controls" class="flex items-center gap-2">
  <IconButton id="ex-icon-btn-pin" label="Pin preview" aria-pressed={pinned} onclick={() => pinned = !pinned}>
    <svg id="ex-icon-btn-pin-icon" class="icon-app-md" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.5" aria-hidden="true">
      <path id="ex-icon-btn-pin-path" d="m15 3 6 6-3 1-3 5-2 2-6-6 2-2 5-3 1-3ZM10 14l-6 6" />
    </svg>
  </IconButton>
  <IconButton id="ex-icon-btn-clear" label="Clear pinned preview" danger disabled={!pinned} onclick={() => pinned = false}>
    <svg id="ex-icon-btn-clear-icon" class="icon-app-md" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.5" aria-hidden="true">
      <path id="ex-icon-btn-clear-path" d="M6 6l12 12M18 6 6 18" />
    </svg>
  </IconButton>
</div>
<p id="ex-icon-btn-status" class="mt-2" aria-live="polite">{pinned ? 'Preview pinned' : 'Preview unpinned'}</p>
