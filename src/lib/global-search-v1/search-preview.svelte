<script lang="ts">
  // src/lib/global-search-v1/search-preview.svelte
  // Fright: previews the selected file with the SAME CodeMirror component as P3.
  // Replace (v2): read-only until the caller flips `readOnly` (editable compartment
  // reconfigures in place); the widget's replace session (preserve-case, replaced-range
  // memory, atomic Undo All) lives in cm-find-widget.svelte and is driven from Ftop.
  // The find widget's Ctrl+F inside the editor keeps its own in-file scope; its portaled
  // root is excluded from popup dismissal via data-popup-portal-root.
  import { tick } from 'svelte';
  import { _ } from 'svelte-i18n';
  import CodeEditor from '$lib/P3/Preview/code-editor.svelte';
  import { extOf } from '$lib/P3/Preview/filetypes';
  import { cmSurfaceColors } from '$lib/P3/Preview/codemirror/cm-theme';
  import { syntaxSettings } from '$lib/P3/Preview/codemirror/syntax-colors';
  import { basenameOf } from './path-utils';
  import type { PreviewState, ReplaceRequest } from './types';

  type Props = {
    preview: PreviewState;
    /** Show the "Select a file to preview" hint only after a completed search returned
     *  results: never over an empty results area. The header strip is independent of it:
     *  it names the loaded file and appears only after a preview loaded. */
    showEmptyHint?: boolean;
    /** false = editable (Replace unlocked it); drives CodeEditor's editable compartment. */
    readOnly?: boolean;
    /** Selected file has unsaved changes → dirty dot + Save button in the header. */
    dirty?: boolean;
    onSave?(): void;
    onChange?(value: string): void;
  };

  let { preview, showEmptyHint = false, readOnly = true, dirty = false, onSave, onChange }: Props = $props();

  // The header strip and the hint / error panes wear the CodeMirror surface palette
  // (same hexes the editor itself paints, per the app theme), so the preview reads as
  // one surface instead of DaisyUI chrome around a differently-colored editor.
  const surface = $derived(cmSurfaceColors($syntaxSettings.editorSyntaxPalette));

  interface EditorApi {
    revealMatch(line: number, col: number, length: number): void;
    scrollToLine(line: number): void;
    focusEditor(): void;
    seedReplace(q: ReplaceRequest): void;
    runReplaceAllNow(): number;
    undoReplaceAllNow(): void;
    canUndoReplace(): boolean;
  }
  let editorRef: EditorApi | null = $state(null);

  export function seedReplace(q: ReplaceRequest): void {
    editorRef?.seedReplace(q);
  }
  export function runReplaceAllNow(): number {
    return editorRef?.runReplaceAllNow() ?? 0;
  }
  export function undoReplaceAllNow(): void {
    editorRef?.undoReplaceAllNow();
  }

  // After a ready preview lands, reveal the requested match (select + scroll to line).
  $effect(() => {
    if (preview.status !== 'ready') return;
    const reveal = preview.reveal;
    if (!reveal) return;
    void tick().then(() => {
      if (preview.status !== 'ready') return;
      editorRef?.revealMatch(reveal.line, reveal.col, reveal.length);
    });
  });
</script>

<div class="flex h-full min-h-0 flex-col">
  <!-- The strip names the loaded file and appears only after a preview loaded (a file was
       clicked — loading or ready). Over the "Select a file to preview" state no header
       shows: a bare "Preview" label before anything loaded reads as a stub. -->
  <div class="flex shrink-0 items-center gap-2 border-b px-3 py-1 {preview.path ? '' : 'hidden'}" style="background: {surface.background}; color: {surface.foreground}; border-color: {surface.border}">
    {#if preview.path}
      <span class="min-w-0 truncate font-medium" title={preview.path}>{basenameOf(preview.path)}</span>
      <span class="shrink-0 opacity-50">{extOf(preview.path) ? `.${extOf(preview.path)}` : ''}</span>
      {#if dirty}
        <!-- CRITICAL: the affected file is always named next to unsaved state (fix #4). -->
        <span class="shrink-0 text-warning" title={$_('gs.replace.dirtyTitle' /* {name} has unsaved changes */, { values: { name: basenameOf(preview.path) } })}>●</span>
        <button
          type="button"
          class="btn btn-ghost btn-xs h-6 min-h-6 shrink-0 px-2 shadow-none hover:border-primary hover:text-primary"
          onclick={onSave}
          title={$_('gs.replace.saveTitle' /* Save {name} */, { values: { name: basenameOf(preview.path) } })}
        >
          {$_('gs.replace.save' /* Save */)} <span class="text-base-content/45">{basenameOf(preview.path)}</span>
        </button>
      {/if}
      {#if preview.status === 'loading'}
        <span class="ml-auto shrink-0">{$_('gs.preview.loading' /* Loading… */)}</span>
      {/if}
    {/if}
  </div>

  <div class="min-h-0 flex-1 overflow-hidden" style="background: {surface.background}">
    {#if preview.status === 'none'}
      {#if showEmptyHint}
        <div class="flex h-full items-center justify-center px-6 text-center opacity-60">
          <p>{$_('gs.preview.empty' /* Select a file to preview */)}</p>
        </div>
      {/if}
    {:else if preview.status === 'unsupported'}
      <div class="flex h-full flex-col items-center justify-center gap-1 px-6 text-center opacity-80">
        <p class="font-medium">{$_('gs.preview.unsupportedTitle' /* Cannot preview this file */)}</p>
        <p class="text-xs opacity-60">{$_('gs.preview.unsupported' /* Only text and code files can be previewed here. */)}</p>
      </div>
    {:else if preview.status === 'office' && preview.path}
      <!-- Word/LibreOffice documents, same previewers as P3 (read-only here): .docm via
           docx-preview, docx/doc/odt via the office-v1-2 page renderer. -->
      {@const path = preview.path}
      {@const useQuickPreview = path.toLowerCase().endsWith('.docm')}
      {#await (useQuickPreview
        ? import('$lib/P3/Preview/quickview/previewers/QuickDocx.svelte')
        : import('$lib/office-v1-2/office-preview.svelte'))}
        <p class="p-4 text-sm" role="status">{$_('gs.preview.loading' /* Loading… */)}</p>
      {:then { default: DocumentPreview }}
        <DocumentPreview {path} />
      {:catch}
        <p class="p-4 text-sm text-error" role="alert">{$_('gs.preview.errorTitle' /* Preview failed */)}</p>
      {/await}
    {:else if preview.status === 'error'}
      <div class="flex h-full flex-col items-center justify-center gap-1 px-6 text-center text-error opacity-80">
        <p class="font-medium">{$_('gs.preview.errorTitle' /* Preview failed */)}</p>
        <p class="text-xs opacity-60">{preview.message}</p>
      </div>
    {:else if preview.status === 'ready' && preview.content !== null}
      <CodeEditor
        bind:this={editorRef}
        content={preview.content}
        fileExtension={extOf(preview.path ?? '')}
        {readOnly}
        findAnchorEl={null}
        onChange={(value) => onChange?.(value)}
        onSave={() => onSave?.()}
      />
    {/if}
  </div>
</div>
