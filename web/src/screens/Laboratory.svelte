<script lang="ts">
  import { createQuery, useQueryClient } from '@tanstack/svelte-query';
  import { getLabOrder, listLabOrders, listLabTests, type LabTest } from '../lib/api';
  import { Button } from '../lib/components/ui/button/index.js';
  import * as Tabs from '../lib/components/ui/tabs/index.js';
  import { showToast, store } from '../lib/store.svelte';
  import { Plus } from '@lucide/svelte';
  import LabCatalogue from './lab/LabCatalogue.svelte';
  import LabNewOrderDialog from './lab/LabNewOrderDialog.svelte';
  import LabOrderDetail from './lab/LabOrderDetail.svelte';
  import LabPatientResults from './lab/LabPatientResults.svelte';
  import LabTestFormDialog from './lab/LabTestFormDialog.svelte';
  import LabWorklist from './lab/LabWorklist.svelte';

  const qc = useQueryClient();

  let catalogueFilter = $state('active');
  let labTab = $state('worklist');
  let viewId = $state('');
  let newOrderOpen = $state(false);
  let pickedTests = $state<string[]>([]);
  let testFormOpen = $state(false);
  let editFor = $state<LabTest | null>(null);
  let addForOrder = $state(false);
  let catalogueRef = $state<ReturnType<typeof LabCatalogue> | null>(null);

  const testsQuery = createQuery(() => ({
    queryKey: ['lab-tests-all', catalogueFilter],
    queryFn: () => listLabTests('', catalogueFilter === 'archived' ? 'false' : ''),
    staleTime: 120_000,
  }));
  const tests = $derived(testsQuery.data ?? []);

  const ordersQuery = createQuery(() => ({
    queryKey: ['lab-orders'],
    queryFn: () => listLabOrders(''),
  }));
  const orders = $derived(ordersQuery.data ?? []);

  $effect(() => {
    const id = store.selectedLabOrderId;
    if (id && id !== viewId) viewId = id;
  });

  const viewQuery = createQuery(() => ({
    queryKey: ['lab-order-detail', viewId],
    queryFn: () => getLabOrder(viewId),
    enabled: !!viewId,
  }));
  const view = $derived(viewQuery.data ?? null);

  let viewErrorFor = '';
  $effect(() => {
    if (viewQuery.isError && viewId && viewErrorFor !== viewId) {
      viewErrorFor = viewId;
      showToast(viewQuery.error instanceof Error ? viewQuery.error.message : 'Load failed', 'err');
    }
  });

  async function reloadAll() {
    await Promise.all([
      qc.invalidateQueries({ queryKey: ['lab-tests-all'] }),
      qc.invalidateQueries({ queryKey: ['lab-tests-search'] }),
      qc.invalidateQueries({ queryKey: ['lab-orders'] }),
    ]);
  }

  function openOrder(id: string) {
    viewId = id;
    store.selectedLabOrderId = id;
  }

  function backToOrders() {
    viewId = '';
    store.selectedLabOrderId = '';
  }
</script>

{#if !(labTab === 'worklist' && view)}
  <div class="mb-4 flex flex-wrap items-center gap-3">
    <div>
      <h3 class="font-semibold">Orders worklist</h3>
      <p class="text-muted-foreground text-sm">Pick an order to confirm sample, enter results, and release.</p>
    </div>
    <Button variant="default" class="ml-auto min-h-8" onclick={() => (newOrderOpen = true)}>
      <Plus size={14} aria-hidden="true" /> New order
    </Button>
  </div>
{/if}

{#snippet worklistPanel()}
  {#if view}
    <LabOrderDetail {view} {tests} onBack={backToOrders} onReloadOrders={reloadAll} />
  {:else}
    <LabWorklist
      {orders}
      loading={ordersQuery.isLoading}
      onopen={openOrder}
      onneworder={() => (newOrderOpen = true)}
    />
  {/if}
{/snippet}

{#snippet patientResultsPanel()}
  <LabPatientResults {tests} />
{/snippet}

{#snippet cataloguePanel()}
  <LabCatalogue
    bind:this={catalogueRef}
    {tests}
    bind:catalogueFilter
    onReload={reloadAll}
    onAdd={() => { editFor = null; addForOrder = false; testFormOpen = true; }}
    onEdit={(t) => { editFor = t; addForOrder = false; testFormOpen = true; }}
  />
{/snippet}

<Tabs.Root bind:value={labTab}>
  <Tabs.List variant="line" class="mb-5">
    <Tabs.Trigger value="worklist">Worklist</Tabs.Trigger>
    <Tabs.Trigger value="results">Patient results</Tabs.Trigger>
    <Tabs.Trigger value="catalogue">Catalogue &amp; prices</Tabs.Trigger>
  </Tabs.List>
  <Tabs.Content value="worklist">{@render worklistPanel()}</Tabs.Content>
  <Tabs.Content value="results">{@render patientResultsPanel()}</Tabs.Content>
  <Tabs.Content value="catalogue">{@render cataloguePanel()}</Tabs.Content>
</Tabs.Root>

<LabNewOrderDialog
  bind:open={newOrderOpen}
  bind:picked={pickedTests}
  onCreated={async (id) => {
    await reloadAll();
    openOrder(id);
  }}
  onAddNewTest={() => {
    editFor = null;
    addForOrder = true;
    testFormOpen = true;
  }}
/>

<LabTestFormDialog
  bind:open={testFormOpen}
  bind:editFor
  {tests}
  onSaved={async (saved) => {
    await reloadAll();
    if (addForOrder && !pickedTests.includes(saved.id)) {
      pickedTests = [...pickedTests, saved.id];
    }
    addForOrder = false;
  }}
  onArchive={(t) => catalogueRef?.promptArchive(t)}
/>
