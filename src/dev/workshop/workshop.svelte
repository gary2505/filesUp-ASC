<script lang="ts">
  import { examples } from '$lib/ui/examples/registry';
  import readme from '$lib/ui/examples/README.md?raw';
  import agentGuide from '$lib/ui/examples/Agent.md?raw';
  import maintenanceGuide from '$lib/ui/tpl/PROMPT.md?raw';
  import Input from '$lib/ui/tpl/input.svelte';

  const docs = [
    { id: 'readme', title: 'README', source: readme },
    { id: 'agent', title: 'Agent', source: agentGuide },
    { id: 'maintaining', title: 'Maintaining', source: maintenanceGuide }
  ] as const;
  const docHash = (id: string) => `#${id}`;
  const groups = ['tpl', 'snippets'] as const;
  const exampleHash = (id: string) => `#ex-${id}`;
  let hash = $state(window.location.hash);
  let query = $state('');
  const search = $derived(query.trim().toLowerCase());
  const grid = $derived(hash === '#grid');
  const activeDoc = $derived(docs.find((doc) => docHash(doc.id) === hash));
  const selected = $derived(examples.find((example) => exampleHash(example.id) === hash) ?? examples[0]);
  const matches = $derived(examples.filter((example) =>
    `${example.title} ${example.description}`.toLowerCase().includes(search)
  ));
</script>

<svelte:window onhashchange={() => hash = window.location.hash} />

{#snippet demo(example: (typeof examples)[number])}
  {@const ExampleComponent = example.component}
  <p id={`workshop-description-${example.id}`} class="mb-4 text-base-content/75">{example.description}</p>
  <div id={`workshop-example-${example.id}`} class="min-w-0 rounded-box border border-base-300 bg-base-100 p-4">
    <ExampleComponent />
  </div>
  <p id={`workshop-note-${example.id}`} class="mt-3 break-words text-base-content/75">
    {#each example.note.split('`') as part, index (index)}
      {#if index % 2}<code id={`workshop-note-${example.id}-code-${index}`}>{part}</code>{:else}{part}{/if}
    {/each}
  </p>
{/snippet}

<!-- 🔍 SEARCH: workshop-sidebar -->
<div id="workshop-layout" class="flex h-dvh flex-col bg-base-200 text-base-content sm:flex-row">
  <nav id="workshop-sidebar" aria-label="Workshop" class="max-h-[38dvh] shrink-0 overflow-auto border-base-300 bg-base-100 p-3 sm:max-h-none sm:w-64 sm:border-r">
    <label id="workshop-search-label" for="workshop-search" class="mb-1 block">Search examples</label>
    <Input id="workshop-search" type="search" bind:value={query} />
    <div id="workshop-view-links" class="mt-2 flex flex-wrap gap-1">
      <a id="workshop-grid-link" class="btn btn-ghost justify-start {grid ? 'btn-active' : ''}"
        href="#grid" aria-current={grid ? 'page' : undefined}>Grid view</a>
      {#each docs as doc (doc.id)}
        {@const active = activeDoc?.id === doc.id}
        <a id={`workshop-${doc.id}-link`} href={docHash(doc.id)}
          class="btn btn-ghost justify-start {active ? 'btn-active' : ''}"
          aria-current={active ? 'page' : undefined}>{doc.title}</a>
      {/each}
    </div>
    {#each groups as group (group)}
      {@const items = matches.filter((example) => example.group === group)}
      {#if items.length}
        <section id={`workshop-group-${group}`} aria-labelledby={`workshop-label-${group}`} class="mt-3">
          <h2 id={`workshop-label-${group}`} class="mb-1 px-2 font-semibold">{group}</h2>
          <div id={`workshop-items-${group}`} class="flex flex-wrap gap-1 sm:flex-col">
            {#each items as example (example.id)}
              {@const active = !grid && !activeDoc && example.id === selected?.id}
              <a id={`workshop-item-${example.id}`} href={exampleHash(example.id)}
                class="btn btn-ghost justify-start {active ? 'btn-active' : ''}"
                aria-current={active ? 'page' : undefined}>{example.title}</a>
            {/each}
          </div>
        </section>
      {/if}
    {/each}
    <p id="workshop-search-status" role="status" class={matches.length ? 'sr-only' : 'mt-3'}>
      {matches.length ? `${matches.length} examples found` : 'No matching examples.'}
    </p>
  </nav>

  <main id="workshop-main" class="min-h-0 min-w-0 flex-1 overflow-auto p-4 sm:p-6">
    {#if activeDoc}
      <h1 id="workshop-title" class="mb-4 font-semibold">{activeDoc.title}</h1>
      <!-- CRITICAL for future agents: keep the Markdown copyable verbatim and provide working guide links in the README view. -->
      {#if activeDoc.id === 'readme'}
        <nav id="workshop-readme-guides" aria-label="Agent guides" class="mb-4 flex flex-wrap gap-4">
          {#each docs.filter((doc) => doc.id !== 'readme') as guide (guide.id)}
            <a id={`workshop-readme-guide-${guide.id}`} class="link link-primary" href={docHash(guide.id)}>{guide.title}</a>
          {/each}
        </nav>
      {/if}
      <pre id="workshop-doc-source" class="whitespace-pre-wrap break-words rounded-box border border-base-300 bg-base-100 p-4 [font-size:inherit]">{activeDoc.source}</pre>
    {:else if grid}
      <h1 id="workshop-title" class="mb-4 font-semibold">Example grid</h1>
      <div id="workshop-grid" class="grid gap-4 xl:grid-cols-2">
        {#each matches as example (example.id)}
          <section id={`workshop-card-${example.id}`} class="min-w-0" aria-labelledby={`workshop-title-${example.id}`}>
            <h2 id={`workshop-title-${example.id}`} class="font-semibold">{example.title}</h2>
            {@render demo(example)}
          </section>
        {:else}
          <p id="workshop-grid-empty">No matching examples.</p>
        {/each}
      </div>
    {:else if selected}
      <h1 id="workshop-title" class="font-semibold">{selected.title}</h1>
      <!-- CRITICAL for future agents: grid and single view are mutually exclusive so each fixture and its portaled dialogs have unique IDs. Key the single fixture to reset its state on navigation. -->
      {#key selected.id}
        {@render demo(selected)}
      {/key}
    {/if}
  </main>
</div>
