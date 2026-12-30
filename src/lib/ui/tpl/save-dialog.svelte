<script lang="ts">
  import { _ } from 'svelte-i18n';
  import FileIcon from '../icons/file.svelte';
  import Button from './button.svelte';
  import Popup from './popup.svelte';

  type Choice = 'save' | 'discard';
  interface Props {
    id: string;
    open: boolean;
    filename: string;
    onconfirm: (choice: Choice) => Promise<boolean>;
  }

  let { id, open = $bindable(false), filename, onconfirm }: Props = $props();
  let pending = $state<Choice | null>(null);
  let failure = $state('');
  const question = $derived($_('saveDialog.question', { values: { filename: '{filename}' } }));
  const [before, after] = $derived(question.split('{filename}'));

  $effect(() => {
    if (!open) failure = '';
  });

  async function confirm(choice: Choice) {
    if (pending) return;
    pending = choice;
    failure = '';
    try {
      if (!await onconfirm(choice)) failure = $_('saveDialog.saveFailed');
    } catch (error) {
      failure = error instanceof Error && error.message ? error.message : $_('saveDialog.saveFailed');
    } finally {
      pending = null;
    }
  }
</script>

<!-- Search label: Save changes? | Close -->
<Popup
  {id}
  bind:open={() => open, (value) => { if (!pending) open = value; }}
  title={$_('saveDialog.title')}
  closeLabel={$_('common.close')}
  titleClass="text-xl font-bold"
  width="540px"
  centered
  closeOnOutside={false}
  closeOnInsideContextMenu={false}
>
  <div class="flex items-center gap-4 border-b border-base-content/20 pb-5">
    <FileIcon size={42} class="shrink-0 text-info" title="" />
    <!-- Search label: Do you want to save changes to {filename}? -->
    <p class="min-w-0 text-base break-words">{before}<strong>{filename}</strong>{after}</p>
  </div>
  {#if failure}
    <!-- Search label: Could not save changes. -->
    <p role="alert" class="mt-3 max-h-48 overflow-y-auto whitespace-pre-wrap break-words text-error">{failure}</p>
  {/if}
  <div class="mt-5 grid grid-cols-3 gap-2">
    <!-- Search label: Save -->
    <Button id={id + '-save'} class="btn-primary" data-popup-initial-focus="true"
      loading={pending === 'save'} disabled={!!pending} onclick={() => confirm('save')}>
      {$_('common.save')}
    </Button>
    <!-- Search label: Don’t save -->
    <Button id={id + '-discard'} loading={pending === 'discard'} disabled={!!pending}
      onclick={() => confirm('discard')}>
      {$_('saveDialog.dontSave')}
    </Button>
    <!-- Search label: Cancel -->
    <Button id={id + '-cancel'} disabled={!!pending} onclick={() => open = false}>
      {$_('common.cancel')}
    </Button>
  </div>
</Popup>
