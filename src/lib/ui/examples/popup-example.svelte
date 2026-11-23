<script lang="ts">
  import type { ComponentProps } from 'svelte';
  import Button from '$lib/ui/tpl/button.svelte';
  import Input from '$lib/ui/tpl/input.svelte';
  import Popup from '$lib/ui/tpl/popup.svelte';

  type CloseReason = Parameters<NonNullable<ComponentProps<typeof Popup>['onClose']>>[0];

  const initialName = 'example.txt';
  let open = $state(false);
  let draft = $state(initialName);
  let saved = $state(initialName);
  let lastCloseReason = $state<CloseReason>();

  function show(): void {
    draft = saved;
    open = true;
  }
</script>

<Button id="ex-popup-open" class="btn-primary" onclick={show}>Open popup</Button>
<p id="ex-popup-reason" class="mt-2" aria-live="polite">Last close reason: {lastCloseReason ?? '—'}</p>
<p id="ex-popup-saved">Saved name: {saved}</p>

<Popup id="ex-popup" bind:open title="Rename file" description="Edit the example file name."
  onClose={(reason) => lastCloseReason = reason}>
  {#snippet headerActions()}
    <!-- CRITICAL for future agents: exempt header controls from the pointer drag handler. -->
    <Button id="ex-popup-save" class="btn-primary" data-popup-no-drag="true"
      onclick={() => { saved = draft; open = false; }}>
      Save &amp; close
    </Button>
  {/snippet}

  <label id="ex-popup-name-label" for="ex-popup-name" class="mb-1 block">File name</label>
  <Input id="ex-popup-name" bind:value={draft} initialFocus selectInitialValue />
</Popup>
