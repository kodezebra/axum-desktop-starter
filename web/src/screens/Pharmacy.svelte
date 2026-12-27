<script lang="ts">
  import {
    getPrescription,
    listMedicines,
    listPendingPrescriptions,
  } from '../lib/api';
  import { store } from '../lib/store.svelte';
  import * as Tabs from '../lib/components/ui/tabs/index.js';
  import { createQuery, useQueryClient } from '@tanstack/svelte-query';
  import PharmacyDispense from './pharmacy/PharmacyDispense.svelte';
  import PharmacyCatalogue from './pharmacy/PharmacyCatalogue.svelte';
  import PharmacyReceive from './pharmacy/PharmacyReceive.svelte';

  const qc = useQueryClient();

  // The admin catalogue loads every medicine (active + archived);
  // each panel slices what it needs from this one query.
  const medicinesQuery = createQuery(() => ({
    queryKey: ['medicines-admin'],
    queryFn: () => listMedicines(false, '', 500),
    staleTime: 30_000,
  }));
  const medicines = $derived(medicinesQuery.data ?? []);

  const pendingQuery = createQuery(() => ({
    queryKey: ['pending-prescriptions'],
    queryFn: () => listPendingPrescriptions(),
  }));
  const pending = $derived(pendingQuery.data ?? []);

  let selectedId = $state('');
  // The shell's live prescriptions pane can open an Rx directly.
  $effect(() => {
    const id = store.selectedPrescriptionId;
    if (id && id !== selectedId) selectedId = id;
  });
  const selectedQuery = createQuery(() => ({
    queryKey: ['prescription-detail', selectedId],
    queryFn: () => getPrescription(selectedId),
    enabled: !!selectedId,
  }));
  const selected = $derived(selectedQuery.data ?? null);

  let rxTab = $state('dispense');

  async function reloadAll() {
    await Promise.all([
      qc.invalidateQueries({ queryKey: ['medicines-admin'] }),
      qc.invalidateQueries({ queryKey: ['pending-prescriptions'] }),
    ]);
  }

  function openRx(id: string) {
    selectedId = id;
    store.selectedPrescriptionId = id;
  }

  function backToList() {
    selectedId = '';
    store.selectedPrescriptionId = '';
  }
</script>

{#snippet dispensePanel()}
  <PharmacyDispense
    {medicines}
    medicinesReady={medicinesQuery.isSuccess}
    {pending}
    pendingLoading={pendingQuery.isLoading}
    {selected}
    selectedReady={!selectedQuery.isFetching}
    onReload={reloadAll}
    onSelect={openRx}
    onBack={backToList}
  />
{/snippet}

{#snippet cataloguePanel()}
  <PharmacyCatalogue {medicines} onReload={reloadAll} />
{/snippet}

{#snippet receivePanel()}
  <PharmacyReceive {medicines} onReload={reloadAll} />
{/snippet}

<Tabs.Root bind:value={rxTab}>
  <Tabs.List variant="line" class="mb-5">
    <Tabs.Trigger value="dispense">Dispense queue</Tabs.Trigger>
    <Tabs.Trigger value="catalogue">Medicines &amp; stock</Tabs.Trigger>
    <Tabs.Trigger value="receive">Receive stock</Tabs.Trigger>
  </Tabs.List>
  <Tabs.Content value="dispense">{@render dispensePanel()}</Tabs.Content>
  <Tabs.Content value="catalogue">{@render cataloguePanel()}</Tabs.Content>
  <Tabs.Content value="receive">{@render receivePanel()}</Tabs.Content>
</Tabs.Root>
