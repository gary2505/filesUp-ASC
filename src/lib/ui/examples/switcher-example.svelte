<script lang="ts">
  import Switcher from '$lib/ui/tpl/switcher.svelte';

  let checked = $state(false);
</script>

<Switcher id="ex-switcher" label="Live preview" {checked} onLabel="On" offLabel="Off"
  class="inline-flex items-center gap-2" onchange={(next) => checked = next}>
  <svg id="ex-switcher-icon" class="icon-app-md" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.5" aria-hidden="true">
    <path id="ex-switcher-icon-path" d="M2 12s4-6 10-6 10 6 10 6-4 6-10 6-10-6-10-6Z M15 12a3 3 0 1 1-6 0 3 3 0 0 1 6 0Z" />
  </svg>
</Switcher>
