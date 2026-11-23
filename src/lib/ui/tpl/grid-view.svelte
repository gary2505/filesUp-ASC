<script lang="ts">
  import type { Snippet } from 'svelte';
  import Scrollbar from './scrollbar.svelte';

  type Props = {
    id: string;
    ariaLabel: string;
    mode?: 'table' | 'list';
    class?: string;
    tableClass?: string;
    tableId?: string;
    headId?: string;
    bodyId?: string;
    headers?: Snippet;
    children: Snippet;
  };

  let {
    id,
    ariaLabel,
    mode = 'table',
    class: className = '',
    tableClass = 'min-w-[32rem]',
    tableId = `${id}-table`,
    headId = `${id}-head`,
    bodyId = `${id}-body`,
    headers,
    children
  }: Props = $props();
</script>

<!-- CRITICAL for future agents: connection rows and report tables share this compact,
     root-font-inheriting DaisyUI template. Keep half-pixel separators at #525252
     in data-theme=dark, as requested; retain theme-content separators in light mode.
     Callers own semantic rows, localized empty/loading content and interactions;
     headers supplies tr/th, children supplies tr/td in table mode. -->
{#if mode === 'list'}
  <section {id} aria-label={ariaLabel} class="grid min-w-0 content-start [&>*+*]:border-t-[0.5px] [&>*+*]:border-base-content/60 [[data-theme=dark]_&>*+*]:border-[#525252] {className}">
    {@render children()}
  </section>
{:else}
  <Scrollbar {id} as="section" {ariaLabel} x class="core-scroll min-h-0 min-w-0 w-full {className}">
    <table id={tableId} aria-label={ariaLabel} class="table table-fixed w-full [font-size:inherit] {tableClass}">
      {#if headers}
        <thead id={headId} class="sticky top-0 z-10 border-b-[0.5px] border-base-content/60 [[data-theme=dark]_&]:border-[#525252] bg-base-200 text-base-content [font-size:inherit] [&>tr>th]:h-8 [&>tr>th]:truncate [&>tr>th]:px-3 [&>tr>th]:py-1 [&>tr>th]:font-medium">
          {@render headers()}
        </thead>
      {/if}
      <tbody id={bodyId} class="[&>tr]:border-base-content/60 [[data-theme=dark]_&>tr]:border-[#525252] [&>tr:not(:last-child)]:border-b-[0.5px] [&>tr[data-grid-has-detail=true]]:border-b-0 [&>tr>td]:px-3 [&>tr>td]:py-1.5 [&>tr>td]:align-middle [&>tr:hover]:bg-base-200/50 [&>tr:focus-within]:bg-base-200/50 [&>tr[aria-selected=true]]:bg-primary/15 [&>tr:focus-visible]:outline-2 [&>tr:focus-visible]:-outline-offset-2 [&>tr:focus-visible]:outline-primary">
        {@render children()}
      </tbody>
    </table>
  </Scrollbar>
{/if}
