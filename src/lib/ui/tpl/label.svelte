<script lang="ts">
  import type { Snippet } from 'svelte';

  type Props = {
    /** ID of the labeled control. Required so the label is a real accessible name. */
    for: string;
    id?: string;
    class?: string;
    children?: Snippet;
  };

  let { for: htmlFor, id, class: className = '', children }: Props = $props();
</script>

<!-- CRITICAL for future agents: keep this a plain <label for> — no wrapping, no extra markup —
     so screen readers announce it for the control and clicks focus it. Match the id to the
     input's id at the call site; visible text stays in the caller's locale. -->
<label {id} for={htmlFor} class="block {className}">{@render children?.()}</label>
