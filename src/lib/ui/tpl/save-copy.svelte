<!--
FILE: src/lib/ui/tpl/save-copy.svelte
USED BY: feature save/copy dialogs (e.g. pdf-v2 Save a copy).
PURPOSE: Reusable "Save a copy" dialog template built from the tpl primitives.
         Owns the layout chrome only; the caller owns every string, the folder
         list content and all save logic.
COMPOSED FROM: Popup (hideHeader + drag-handle header row), Label, Input (suffix),
               Select (per-item icons), Button (dialog variants), shared icons.
LAYOUT (image design, DaisyUI tokens instead of the mockup palette):
  [ (file-icon tile) Title                ✕ ]
  [      subtitle                              ]
  [ File name   [value...............] .pdf   ]
  [ File format [(icon) label            ⌄]   ]
  [   (formatSearchable → panel with search)   ]
  [ caller banner snippet (optional)           ]
  [ ⚠ caller warning row + details triangle    ]
  [    (optional; 'loss' adds a confirm box)    ]
  [ Save to     [(folder) label    ⌄] [Browse…]]
  [              caller folderMenu rows        ]
  [ ▲ Advanced options (caller snippet)        ]
  ────────────────────────────────────────────
  [                    Cancel  [Save copy]    ]
-->
<script lang="ts">
  import type { ComponentProps, Snippet } from 'svelte';
  import { tick } from 'svelte';
  import FileIcon from '../icons/file.svelte';
  import FolderIcon from '../icons/folder.svelte';
  import ChevronDownIcon from '../icons/chevron-down.svelte';
  import XIcon from '../icons/x.svelte';
  import Button from './button.svelte';
  import CheckboxGroup from './checkbox-group.svelte';
  import IconBtn from './icon-btn.svelte';
  import Input from './input.svelte';
  import Label from './label.svelte';
  import Popup from './popup.svelte';
  import Select from './select.svelte';

  type CloseReason = Parameters<NonNullable<ComponentProps<typeof Popup>['onClose']>>[0];
  type FormatOption = { value: string; label: string; disabled?: boolean; icon?: string };
  /** Conditional compatibility warning; the caller picks the level and all content. */
  type SaveCopyWarning = {
    /** 'minor' = soft notice row; 'loss' = impact text + required confirmation checkbox. */
    level: 'minor' | 'loss';
    /** Visible warning text. */
    text: string;
    /** Tooltip + accessible label for the details triangle button. */
    detailsLabel: string;
    /** Heading for the details popup; defaults to detailsLabel. */
    detailsTitle?: string;
    /** Line above the details list (e.g. "14 found. Some details may change in the copy."). */
    detailsSummary: string;
    /** Details rows; the optional part renders as a muted line under the message. */
    details: { message: string; part?: string | null }[];
    /** level 'loss' only: fieldset legend for the confirmation checkbox. */
    confirmLegend?: string;
    /** level 'loss' only: checkbox label; Save stays disabled until checked. */
    confirmLabel?: string;
  };

  type Props = {
    /** Unique instance ID; all element IDs derive from it. */
    id: string;
    open?: boolean;
    /** Visible dialog title (accessible title is managed by Popup). */
    title: string;
    /** Muted line under the title. */
    subtitle?: string;
    closeLabel?: string;
    /** Label above the file-name input. */
    nameLabel: string;
    /** File name without extension; the caller binds it. */
    name?: string;
    /** Decorative input suffix, e.g. ".pdf". */
    extension?: string;
    /** Validation message; shown under the input and wired via aria-describedby. */
    nameError?: string;
    /** Soft warning under the input (e.g. "File exists."); shown only when nameError is empty. */
    nameWarning?: string;
    /** While true the name input is disabled (async uniqueness checks). */
    nameChecking?: boolean;
    formatLabel: string;
    /** Accessible name for the format Select trigger. */
    formatAriaLabel: string;
    formats: readonly FormatOption[];
    format?: string;
    /** Receives the new format value after assignment. */
    onformat?: (value: string) => void;
    /** When true the format control becomes a searchable dropdown panel (for long format lists). */
    formatSearchable?: boolean;
    /** Accessible name for the format search input (searchable mode). */
    formatSearchLabel?: string;
    /** Placeholder for the format search input (searchable mode). */
    formatSearchPlaceholder?: string;
    saveToLabel: string;
    /** Visible folder display text (e.g. "Original folder" or a shortened path). */
    folderLabel: string;
    /** Tooltip for the folder trigger; pass the full path. */
    folderTitle?: string;
    /** Rows for the folder dropdown. Receives a close() callback; rows must call it after selecting. */
    folderMenu: Snippet<[close: () => void]>;
    browseLabel: string;
    /** Opens the OS folder picker. */
    onbrowse?: () => void;
    cancelLabel: string;
    saveLabel: string;
    /** Save button loading state. */
    saving?: boolean;
    /** Extra caller-side disable conditions for the Save button. */
    saveDisabled?: boolean;
    /** Save failure text, shown above the footer buttons. */
    error?: string;
    /** Optional caller content between the format row and the Save-to row (e.g. an OCR warning). */
    banner?: Snippet;
    /** Conditional compatibility warning between the banner and Save to; null/undefined hides the row. */
    warning?: SaveCopyWarning | null;
    /** Optional collapsible section after Save to (e.g. encoding / line endings). */
    advanced?: Snippet;
    /** Header label for the collapsible section. */
    advancedLabel?: string;
    /** Called for every close (escape, cancel, close button, programmatic). */
    onclose?: (reason: CloseReason) => void;
    onsave: () => void | Promise<void>;
    /** Overrides the Popup stacking level; pass the value your workspace requires. */
    layer?: number;
    width?: string;
  };

  let {
    id,
    open = $bindable(false),
    title,
    subtitle = '',
    closeLabel = 'Close',
    nameLabel,
    name = $bindable(''),
    extension = '',
    nameError = '',
    nameWarning = '',
    nameChecking = false,
    formatLabel,
    formatAriaLabel,
    formats,
    format = $bindable(''),
    onformat,
    formatSearchable = false,
    formatSearchLabel = '',
    formatSearchPlaceholder = '',
    saveToLabel,
    folderLabel,
    folderTitle = '',
    folderMenu,
    browseLabel,
    onbrowse,
    cancelLabel,
    saveLabel,
    saving = false,
    saveDisabled = false,
    error = '',
    banner,
    warning = null,
    advanced,
    advancedLabel = '',
    onclose,
    onsave,
    layer,
    width = '640px'
  }: Props = $props();

  // 🔍 SEARCH: "save-copy popup ref" - hideHeader mode: close control drives through requestClose
  let popup = $state<{ requestClose: (reason?: CloseReason) => void } | null>(null);
  // 🔍 SEARCH: "save-copy folder list" - dropdown open state owned here; rows close it via the snippet param
  let folderOpen = $state(false);
  // 🔍 SEARCH: "save-copy searchable format menu" - open state + live query for the format panel
  let formatOpen = $state(false);
  let formatQuery = $state('');
  // 🔍 SEARCH: "save-copy advanced options" - collapsible section state; open by default (matches the design image)
  let advancedOpen = $state(true);
  // 🔍 SEARCH: "save-copy conditional warning" - caller-driven notice; the triangle opens an anchored details popup
  let warningOpen = $state(false);
  let warningAnchor: HTMLElement | null = $state(null);
  // 🔍 SEARCH: "save-copy loss confirmation" - Save stays disabled until the level 'loss' checkbox is accepted
  let confirmValue: Partial<Record<'accept', boolean>> = $state({});
  const lossUnconfirmed = $derived(warning?.level === 'loss' && !confirmValue.accept);
  // 🔍 SEARCH: "save-copy select layer" - the portaled Select listbox must stack above this dialog
  // CRITICAL for next agent: callers pass the Popup layer (e.g. 800); the format dropdown portals to
  // document.body, so without a higher layer it opens BEHIND the dialog.
  const selectLayer = $derived((layer ?? 400) + 20);
  const selectedFormat = $derived(formats.find(item => item.value === format));
  const visibleFormats = $derived(
    formatQuery.trim() ? formats.filter(item => item.label.toLowerCase().includes(formatQuery.trim().toLowerCase())) : formats
  );

  $effect(() => { if (!open) { folderOpen = false; formatOpen = false; warningOpen = false; } });
  // The loss acceptance never carries over a recomputed warning (e.g. the caller reacts to a format change).
  $effect(() => { void warning; confirmValue = {}; });

  function toggleFolder(event: MouseEvent): void {
    // stopPropagation keeps the window outside-click handler from re-closing the just-opened list.
    event.stopPropagation();
    folderOpen = !folderOpen;
  }

  function toggleFormat(event: MouseEvent): void {
    event.stopPropagation();
    formatOpen = !formatOpen;
    if (formatOpen) {
      formatQuery = '';
      void tick().then(() => { document.getElementById(`${id}-format-search`)?.focus(); });
    }
  }

  function chooseFormat(value: string): void {
    format = value;
    onformat?.(value);
    formatOpen = false;
  }

  // 🔍 SEARCH: "save-copy format panel keyboard" - arrows/Home/End walk the filtered rows; Esc closes only the panel.
  function formatPanelKeydown(event: KeyboardEvent): void {
    if (event.key === 'Escape') {
      event.preventDefault();
      event.stopPropagation();
      formatOpen = false;
      return;
    }
    if (!['ArrowDown', 'ArrowUp', 'Home', 'End'].includes(event.key)) return;
    event.preventDefault();
    const buttons = [...(event.currentTarget as HTMLElement).querySelectorAll<HTMLButtonElement>('button[data-format-option]')];
    if (!buttons.length) return;
    const index = buttons.indexOf(document.activeElement as HTMLButtonElement);
    const next = buttons[event.key === 'Home' ? 0 : event.key === 'End' ? buttons.length - 1
      : (index + (event.key === 'ArrowUp' ? -1 : 1) + buttons.length) % buttons.length];
    next?.focus();
  }
</script>

<!-- Outside-click dismissal for the folder and format lists; triggers stop propagation, rows close themselves. -->
<svelte:window
  onclick={(event) => {
    if (!folderOpen && !formatOpen) return;
    const target = event.target instanceof Element ? event.target : null;
    if (folderOpen && !target?.closest(`#${id}-folder-list`)) folderOpen = false;
    if (formatOpen && !target?.closest(`#${id}-format-list`)) formatOpen = false;
  }}
/>

<Popup
  bind:this={popup}
  {id}
  bind:open
  {title}
  {closeLabel}
  hideHeader
  centered
  {width}
  {layer}
  closeOnOutside={false}
  closeOnInsideContextMenu={false}
  onClose={onclose}
>
  <!-- Header row: file icon tile + title + subtitle + close. The row is the drag handle;
       interactive controls inside it carry data-popup-no-drag. -->
  <div class="flex items-start justify-between gap-3" data-popup-drag-handle="true">
    <div class="flex min-w-0 items-center gap-4">
      <div id={`${id}-icon-tile`} class="grid size-12 shrink-0 place-items-center rounded-xl bg-primary/15 text-primary select-none" aria-hidden="true">
        <FileIcon size={26} title="" />
      </div>
      <div class="min-w-0">
        <h2 id={`${id}-heading`} class="truncate text-xl font-bold leading-tight">{title}</h2>
        {#if subtitle}
          <!-- Search label: {subtitle} -->
          <p id={`${id}-subtitle`} class="truncate text-sm text-base-content/60">{subtitle}</p>
        {/if}
      </div>
    </div>
    <!-- Search label: Close -->
    <IconBtn id={`${id}-close`} label={closeLabel} data-popup-no-drag="true" onclick={() => popup?.requestClose('close-button')}>
      <XIcon id={`${id}-close-icon`} class="icon-app-md" title={closeLabel} />
    </IconBtn>
  </div>

  <div class="mt-5 flex flex-col gap-5">
    <!-- File name -->
    <div class="flex flex-col gap-1">
      <div class="flex items-center gap-2">
        <Label for={`${id}-name`}>{nameLabel}</Label>
        {#if nameChecking}
          <span id={`${id}-name-checking`} class="loading loading-spinner loading-xs opacity-60" aria-hidden="true"></span>
        {/if}
      </div>
      <Input
        id={`${id}-name`}
        bind:value={name}
        suffix={extension}
        invalid={!!nameError}
        disabled={nameChecking}
        describedBy={nameError ? `${id}-name-error` : nameWarning ? `${id}-name-warning` : undefined}
        initialFocus
        selectInitialValue
      />
      {#if nameError}
        <!-- Search label: {nameError} -->
        <p id={`${id}-name-error`} class="text-error" role="alert">{nameError}</p>
      {:else if nameWarning}
        <!-- Search label: {nameWarning} -->
        <p id={`${id}-name-warning`} class="text-warning" role="alert">{nameWarning}</p>
      {/if}
    </div>

    <!-- File format -->
    <div class="flex flex-col gap-1">
      <Label for={`${id}-format-trigger`}>{formatLabel}</Label>
      {#if formatSearchable}
        <!-- 🔍 SEARCH: "save-copy searchable format menu" - trigger + panel with a search row; checkmark marks the selected format -->
        <div class="relative">
          <!-- Search label: {formatLabel} -->
          <button
            id={`${id}-format-trigger`}
            type="button"
            class="flex h-10 min-w-0 w-full cursor-pointer items-center gap-3 rounded-md border border-base-300 bg-base-100 px-3 text-left text-base-content outline-none transition-colors [[data-theme=dark]_&]:border-base-content/35 focus-visible:border-primary"
            aria-haspopup="listbox"
            aria-expanded={formatOpen}
            onclick={toggleFormat}
          >
            {#if selectedFormat?.icon}
              <svg id={`${id}-format-icon`} class="icon-app-md shrink-0" viewBox="0 0 24 24" fill="currentColor" aria-hidden="true"><path id={`${id}-format-icon-path`} d={selectedFormat.icon} /></svg>
            {/if}
            <span id={`${id}-format-label`} class="min-w-0 flex-1 truncate">{selectedFormat?.label ?? ''}</span>
            <ChevronDownIcon class="icon-app-md shrink-0 {formatOpen ? 'rotate-180' : ''}" title="" />
          </button>
          {#if formatOpen}
            <div
              id={`${id}-format-list`}
              role="listbox"
              aria-label={formatAriaLabel}
              class="absolute left-0 right-0 top-full z-20 rounded-md border border-base-300 bg-base-100 text-base-content shadow-lg"
              onkeydown={formatPanelKeydown}
            >
              <div class="border-b border-base-content/10 p-2">
                <!-- Search label: {formatSearchLabel} -->
                <Input id={`${id}-format-search`} bind:value={formatQuery} ariaLabel={formatSearchLabel || formatAriaLabel} placeholder={formatSearchPlaceholder} />
              </div>
              <div id={`${id}-format-panel`} class="flex max-h-60 flex-col overflow-y-auto p-1">
                {#each visibleFormats as item (item.value)}
                  <button
                    data-format-option
                    id={`${id}-format-option-{item.value}`}
                    type="button"
                    role="option"
                    aria-selected={format === item.value}
                    class="flex w-full cursor-pointer items-center gap-3 rounded px-3 py-2 text-left hover:bg-base-200"
                    onclick={() => chooseFormat(item.value)}
                  >
                    {#if item.icon}
                      <svg id={`${id}-format-option-{item.value}-icon`} class="icon-app-md shrink-0" viewBox="0 0 24 24" fill="currentColor" aria-hidden="true"><path id={`${id}-format-option-{item.value}-icon-path`} d={item.icon} /></svg>
                    {/if}
                    <span id={`${id}-format-option-{item.value}-label`} class="min-w-0 flex-1 truncate">{item.label}</span>
                    {#if format === item.value}
                      <svg id={`${id}-format-option-{item.value}-check`} class="icon-app-md shrink-0 text-primary" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2" aria-hidden="true"><path id={`${id}-format-option-{item.value}-check-path`} d="m20 6-11 11-5-5" /></svg>
                    {/if}
                  </button>
                {/each}
              </div>
            </div>
          {/if}
        </div>
      {:else}
        <Select id={`${id}-format`} items={formats} bind:value={format} ariaLabel={formatAriaLabel} layer={selectLayer} onchange={onformat} />
      {/if}
    </div>

    {@render banner?.()}

    {#if warning}
      <!-- 🔍 SEARCH: "save-copy conditional warning" - minor differences vs content loss; the triangle opens the details popup -->
      <div
        id={`${id}-warning`}
        class="flex items-start gap-2 rounded-md border px-3 py-2 {warning.level === 'loss' ? 'border-error/40 bg-error/10' : 'border-warning/40 bg-warning/10'}"
        role={warning.level === 'loss' ? 'alert' : 'note'}
      >
        <!-- Search label: {warning.text} -->
        <p id={`${id}-warning-text`} class="min-w-0 flex-1 text-sm {warning.level === 'loss' ? 'text-error' : 'text-warning'}">{warning.text}</p>
        <span bind:this={warningAnchor} class="inline-flex shrink-0">
          <!-- Search label: {warning.detailsLabel} -->
          <IconBtn id={`${id}-warning-details`} label={warning.detailsLabel} aria-haspopup="dialog" onclick={() => { warningOpen = !warningOpen; }}>
            <svg id={`${id}-warning-icon`} class="icon-app-md {warning.level === 'loss' ? 'text-error' : 'text-warning'}" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2" aria-hidden="true">
              <path id={`${id}-warning-icon-border`} d="M10.29 3.86 1.82 18a2 2 0 0 0 1.71 3h16.94a2 2 0 0 0 1.71-3L13.71 3.86a2 2 0 0 0-3.42 0z" />
              <line x1="12" y1="9" x2="12" y2="13" />
              <line x1="12" y1="17" x2="12.01" y2="17" />
            </svg>
          </IconBtn>
        </span>
      </div>
      {#if warning.level === 'loss' && warning.confirmLabel}
        <CheckboxGroup
          id={`${id}-warning-confirm`}
          legend={warning.confirmLegend ?? warning.confirmLabel}
          items={[{ id: 'accept' as const, label: warning.confirmLabel }]}
          bind:value={confirmValue}
        />
      {/if}
    {/if}

    <!-- Save to -->
    <div class="relative flex flex-col gap-1">
      <Label for={`${id}-folder-trigger`}>{saveToLabel}</Label>
      <div class="flex items-stretch gap-2">
        <!-- Search label: {folderLabel} -->
        <button
          id={`${id}-folder-trigger`}
          type="button"
          class="flex h-10 min-w-0 flex-1 cursor-pointer items-center gap-3 rounded-md border border-base-300 bg-base-100 px-3 text-left text-base-content outline-none transition-colors [[data-theme=dark]_&]:border-base-content/35 focus-visible:border-primary"
          title={folderTitle}
          onclick={toggleFolder}
        >
          <FolderIcon class="icon-app-md shrink-0 text-warning" title="" />
          <span id={`${id}-folder-label`} class="min-w-0 flex-1 truncate">{folderLabel}</span>
          <ChevronDownIcon class="icon-app-md shrink-0" title="" />
        </button>
        <!-- Search label: {browseLabel} -->
        <Button id={`${id}-browse`} variant="dialog" class="shrink-0" onclick={onbrowse}>{browseLabel}</Button>
      </div>
      {#if folderOpen}
        <div
          id={`${id}-folder-list`}
          class="absolute left-0 right-0 top-full z-20 max-h-60 overflow-y-auto rounded-md border border-base-300 bg-base-100 p-1 text-base-content shadow-lg"
        >
          {@render folderMenu(() => { folderOpen = false; })}
        </div>
      {/if}
    </div>

    {#if advanced}
      <!-- 🔍 SEARCH: "save-copy advanced options" - collapsible caller section after Save to -->
      <div class="flex flex-col gap-3 border-t border-base-content/15 pt-3">
        <!-- Search label: {advancedLabel} -->
        <button
          id={`${id}-advanced-toggle`}
          type="button"
          class="flex w-full cursor-pointer items-center gap-2 text-left font-medium"
          aria-expanded={advancedOpen}
          aria-controls={`${id}-advanced`}
          onclick={() => { advancedOpen = !advancedOpen; }}
        >
          <ChevronDownIcon class="icon-app-md shrink-0 {advancedOpen ? 'rotate-180' : ''}" title="" />
          <span id={`${id}-advanced-label`}>{advancedLabel}</span>
        </button>
        {#if advancedOpen}
          <div id={`${id}-advanced`} class="grid grid-cols-2 gap-3">
            {@render advanced()}
          </div>
        {/if}
      </div>
    {/if}
  </div>

  <!-- Footer -->
  <div class="mt-6 flex flex-col gap-2 border-t border-base-content/15 pt-4">
    {#if error}
      <!-- Search label: {error} -->
      <p id={`${id}-error`} class="text-error" role="alert">{error}</p>
    {/if}
    <div class="flex justify-end gap-3">
      <!-- Search label: {cancelLabel} -->
      <Button id={`${id}-cancel`} variant="dialog" onclick={() => { open = false; }}>{cancelLabel}</Button>
      <!-- Search label: {saveLabel} -->
      <Button id={`${id}-save`} variant="dialog-primary" loading={saving} disabled={saveDisabled || lossUnconfirmed} onclick={() => { void onsave(); }}>{saveLabel}</Button>
    </div>
  </div>
</Popup>

{#if warning}
  <!-- 🔍 SEARCH: "save-copy warning details popup" - anchored to the triangle button; shares the format Select's stacking level -->
  <Popup
    id={`${id}-warning-popup`}
    bind:open={warningOpen}
    title={warning.detailsTitle ?? warning.detailsLabel}
    anchorEl={warningAnchor}
    placement="below-end"
    width="480px"
    maxHeight={320}
    layer={selectLayer}
    compact
  >
    <!-- Search label: {warning.detailsSummary} -->
    <p class="mb-3 text-sm text-base-content/70">{warning.detailsSummary}</p>
    {#if warning.details.length}
      <ul class="max-h-56 list-disc space-y-2 overflow-y-auto break-words pl-5 text-sm">
        {#each warning.details as detail}
          <li>
            {detail.message}
            {#if detail.part}
              <span class="block text-xs opacity-70">{detail.part}</span>
            {/if}
          </li>
        {/each}
      </ul>
    {/if}
  </Popup>
{/if}
