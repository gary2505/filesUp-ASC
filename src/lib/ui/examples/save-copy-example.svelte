<script lang="ts">
  import Button from '$lib/ui/tpl/button.svelte';
  import SaveCopyDialog from '$lib/ui/tpl/save-copy.svelte';
  import { SVG_ICON_PATHS } from '$lib/services/IconService/svgIcons';

  const FORMATS = [
    { value: 'pdf', label: 'PDF — keep original format', icon: SVG_ICON_PATHS.pdf },
    { value: 'txt', label: 'TXT — plain text', icon: SVG_ICON_PATHS.file },
  ];
  // Demo of the conditional compatibility warning: a 'minor' level notice with details rows.
  const WARNING = {
    level: 'minor' as const,
    text: 'The copy may look slightly different in the new format.',
    detailsLabel: 'More details',
    detailsTitle: 'Regenerate supported content',
    detailsSummary: '2 found. Some details may change in the copy.',
    details: [
      { message: 'Table borders are regenerated with default styling.', part: 'Main document' },
      { message: 'Embedded charts are exported as static images.', part: null },
    ],
  };
  const RECENT = ['Documents\\EB\\Docs', 'Downloads'];

  let open = $state(false);
  let name = $state('example');
  let format = $state('pdf');
  let folder = $state('');
  let error = $state('');
  let saved = $state('');

  function save(): void {
    if (!name.trim()) { error = 'Name cannot be empty.'; return; }
    error = '';
    saved = `${name.trim()}.${format}`;
    open = false;
  }
</script>

<Button id="ex-save-copy-open" class="btn-primary" onclick={() => { error = ''; open = true; }}>Open save-copy dialog</Button>
<p id="ex-save-copy-saved">Saved as: {saved || '—'}</p>

<SaveCopyDialog
  id="ex-save-copy"
  bind:open
  title="Save a copy"
  subtitle="The original file will stay unchanged."
  nameLabel="File name"
  bind:name
  extension=".pdf"
  formatLabel="File format"
  formatAriaLabel="File format"
  formats={FORMATS}
  bind:format
  saveToLabel="Save to"
  folderLabel={folder || 'Original folder'}
  folderTitle={folder}
  browseLabel="Browse..."
  onbrowse={() => { folder = 'E:\\TMP'; }}
  warning={WARNING}
  cancelLabel="Cancel"
  saveLabel="Save Copy"
  {error}
  onsave={save}
>
  {#snippet folderMenu(close)}
    <button id="ex-save-copy-original" class="w-full cursor-pointer px-3 py-1.5 text-left hover:bg-base-200" onclick={() => { folder = ''; close(); }}>
      Original folder
    </button>
    {#each RECENT as f}
      <button class="w-full cursor-pointer truncate px-3 py-1.5 text-left hover:bg-base-200" onclick={() => { folder = f; close(); }}>
        {f}
      </button>
    {/each}
  {/snippet}
</SaveCopyDialog>
