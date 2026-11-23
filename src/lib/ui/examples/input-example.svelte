<script lang="ts">
  import Input from '$lib/ui/tpl/input.svelte';

  let value = $state('');
  let touched = $state(false);
  const invalid = $derived(touched && value.trim().length < 3);
</script>

<div id="ex-input-form" class="max-w-md">
  <label id="ex-input-label" class="mb-1 block" for="ex-input-name">Display name</label>
  <Input id="ex-input-name" bind:value {invalid} maxlength={40} describedBy="ex-input-help"
    placeholder="Enter a display name" onblur={() => touched = true} />
  <p id="ex-input-help" class="mt-2" class:text-error={invalid} aria-live="polite">
    {invalid ? 'Enter at least three characters.' : 'Use 3 to 40 characters.'}
  </p>
  <p id="ex-input-value">Current value: {value || '—'}</p>
</div>
