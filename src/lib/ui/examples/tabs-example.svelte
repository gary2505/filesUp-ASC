<script lang="ts">
  import type { ComponentProps } from 'svelte';
  import Tabs from '$lib/ui/tpl/tabs.svelte';

  type Tab = ComponentProps<typeof Tabs>['tabs'][number];

  let tabs = $state<Tab[]>([
    { id: 'overview', label: 'Overview', closable: false },
    { id: 'notes', label: 'Notes' },
    { id: 'activity', label: 'Activity log' },
    { id: 'preview', label: 'Preview settings' }
  ]);
  let activeTabId = $state('overview');
  let sequence = 0;
  const activeTab = $derived(tabs.find((tab) => tab.id === activeTabId));

  function addTab(label: string): void {
    const id = `draft-${++sequence}`;
    tabs = [...tabs, { id, label }];
    activeTabId = id;
  }

  function closeTab(id: string): void {
    tabs = tabs.filter((tab) => tab.id !== id);
    if (activeTabId === id) activeTabId = 'overview';
  }

  function reorder(ids: string[]): void {
    tabs = ids.flatMap((id) => tabs.filter((tab) => tab.id === id));
  }
</script>

{#snippet addIcon()}
  <svg id="ex-tabs-plus" class="icon-app-md" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2" aria-hidden="true">
    <path id="ex-tabs-plus-path" d="M12 5v14M5 12h14" />
  </svg>
{/snippet}

<div id="ex-tabs-frame" class="min-w-0 max-w-sm rounded-box bg-base-200 p-1">
  <Tabs id="ex-tabs" {tabs} {activeTabId} addTabIcon={addIcon}
    onSelectTab={(id) => activeTabId = id}
    onAddTab={() => addTab('New draft')} onCloseTab={closeTab}
    onDuplicateTab={(id) => {
      const tab = tabs.find((item) => item.id === id);
      if (tab) addTab(`${tab.label} copy`);
    }} onReorderTabs={reorder} />
</div>
<p id="ex-tabs-panel" class="mt-2" aria-live="polite">Active tab: {activeTab?.label}</p>
