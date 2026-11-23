<script lang="ts">
  import Button from '$lib/ui/tpl/button.svelte';
  import GridView from '$lib/ui/tpl/grid-view.svelte';

  const jobs = [
    { id: 'preview', label: 'Generate preview', status: 'Ready', detail: 'The preview uses the current draft.' },
    { id: 'export', label: 'Export report', status: 'Queued', detail: 'The report is waiting for the preview.' }
  ];
  let mode = $state<'table' | 'list'>('table');
  let expanded = $state<string>();

  function toggleDetail(id: string): void {
    expanded = expanded === id ? undefined : id;
  }
</script>

<div id="ex-grid-view-modes" class="mb-3 flex flex-wrap gap-2" role="group" aria-label="Grid View layout">
  <Button id="ex-grid-view-show-table" aria-pressed={mode === 'table'} onclick={() => mode = 'table'}>Table view</Button>
  <Button id="ex-grid-view-show-list" aria-pressed={mode === 'list'} onclick={() => mode = 'list'}>List view</Button>
</div>

<!-- CRITICAL for future agents: the active mode determines the markup the snippet must supply. Only table mode accepts rows and cells. -->
<GridView id="ex-grid-view" ariaLabel="Report jobs" {mode} class="max-h-48" tableClass="min-w-[20rem]">
  {#snippet headers()}
    <tr id="ex-grid-view-header-row">
      <th id="ex-grid-view-job-header" scope="col">Job</th>
      <th id="ex-grid-view-status-header" scope="col">Status</th>
    </tr>
  {/snippet}

  {#each jobs as job (job.id)}
    {#if mode === 'table'}
      <tr id={`ex-grid-view-row-${job.id}`} data-grid-has-detail={expanded === job.id}>
        <td id={`ex-grid-view-job-${job.id}`}>
          <Button id={`ex-grid-view-toggle-${job.id}`} aria-expanded={expanded === job.id}
            aria-controls={expanded === job.id ? `ex-grid-view-detail-${job.id}` : undefined}
            onclick={() => toggleDetail(job.id)}>{job.label}</Button>
        </td>
        <td id={`ex-grid-view-status-${job.id}`}>{job.status}</td>
      </tr>
      {#if expanded === job.id}
        <tr id={`ex-grid-view-detail-${job.id}`}>
          <td id={`ex-grid-view-detail-cell-${job.id}`} colspan="2">{job.detail}</td>
        </tr>
      {/if}
    {:else}
      <div id={`ex-grid-view-list-${job.id}`} class="flex flex-wrap justify-between gap-x-4 px-3 py-2">
        <span id={`ex-grid-view-list-job-${job.id}`}>{job.label}</span>
        <span id={`ex-grid-view-list-status-${job.id}`}>{job.status}</span>
      </div>
    {/if}
  {/each}
</GridView>
