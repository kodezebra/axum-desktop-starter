<script lang="ts">
  import { createMutation } from '@tanstack/svelte-query';
  import { createLabOrder, uuid } from '../../lib/api';
  import EncounterPicker from '../../lib/components/EncounterPicker.svelte';
  import LabTestPicker from '../../lib/components/LabTestPicker.svelte';
  import PatientPicker from '../../lib/components/PatientPicker.svelte';
  import { Button } from '../../lib/components/ui/button/index.js';
  import Dialog from '../../lib/components/ui/Dialog.svelte';
  import Field from '../../lib/components/ui/Field.svelte';
  import * as ToggleGroup from '../../lib/components/ui/toggle-group/index.js';
  import { selectPatient, showToast, store } from '../../lib/store.svelte';
  import { Plus, LoaderCircle } from '@lucide/svelte';

  let {
    open = $bindable(false),
    picked = $bindable<string[]>([]),
    onCreated,
    onAddNewTest,
  }: {
    open?: boolean;
    picked?: string[];
    onCreated: (orderId: string) => Promise<void> | void;
    onAddNewTest: () => void;
  } = $props();

  let priority = $state('ROUTINE');
  let reason = $state('');

  const orderMutation = createMutation(() => ({
    mutationFn: (v: { input: Parameters<typeof createLabOrder>[0]; key: string }) => createLabOrder(v.input, v.key),
  }));
  const saving = $derived(orderMutation.isPending);

  async function submitOrder() {
    if (saving) return;
    if (!store.patient) return showToast('Pick a patient first', 'err');
    if (!picked.length) return showToast('Search and pick at least one test', 'err');
    try {
      const order = await orderMutation.mutateAsync({
        input: {
          patient_id: store.patient.id,
          encounter_id: store.encounterId || null,
          test_ids: picked,
          priority,
          reason: reason.trim() || null,
        },
        key: uuid(),
      });
      showToast('Lab order created');
      picked = [];
      priority = 'ROUTINE';
      reason = '';
      open = false;
      await onCreated(order.id);
    } catch (e) {
      showToast(e instanceof Error ? e.message : 'Order failed', 'err');
    }
  }
</script>

{#snippet orderFooter(requestClose: () => void)}
  <div class="flex justify-end gap-2">
    <Button variant="secondary" type="button" class="min-h-11" onclick={requestClose}>Cancel</Button>
    <Button variant="default" class="min-h-11" type="submit" form="lab-order-form" disabled={saving} aria-busy={saving || undefined}>{#if saving}<LoaderCircle class="animate-spin" />{/if}
      {saving ? 'Creating…' : 'Create order'}
    </Button>
  </div>
{/snippet}

<Dialog bind:open placement="right" dirty={picked.length > 0 || reason.trim() !== ''} title="New lab / imaging order" footer={orderFooter}>
  <form id="lab-order-form" onsubmit={(e) => { e.preventDefault(); void submitOrder(); }}>
    <PatientPicker onselect={(p) => selectPatient(p)} onclear={() => selectPatient(null)} />
    <div class="mt-2"><EncounterPicker /></div>
    <div class="mt-3 flex items-center justify-between gap-2">
      <span class="label">Tests</span>
      <Button size="sm" variant="ghost" onclick={onAddNewTest}>
        <Plus size={14} aria-hidden="true" /> Add new test to catalogue
      </Button>
    </div>
    <LabTestPicker bind:picked inputId="la-order-search" pricedOnly />
    <div class="mt-3">
      <span class="label">Priority</span>
      <ToggleGroup.Root
        type="single"
        size="sm"
        value={priority}
        onValueChange={(v) => {
          if (v) priority = v;
        }}
        aria-label="Lab priority"
        class="flex flex-wrap gap-2"
      >
        {#each [
          { value: 'ROUTINE', label: 'Routine' },
          { value: 'STAT', label: 'Stat' },
          { value: 'URGENT', label: 'Urgent' },
        ] as opt (opt.value)}
          <ToggleGroup.Item value={opt.value}>{opt.label}</ToggleGroup.Item>
        {/each}
      </ToggleGroup.Root>
    </div>
    <div class="mt-2">
      <Field label="Reason (optional)" forId="la-order-reason">
        <input id="la-order-reason" class="input" bind:value={reason} placeholder="e.g. fever workup" />
      </Field>
    </div>
  </form>
</Dialog>
