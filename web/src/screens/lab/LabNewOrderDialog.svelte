<script lang="ts">
  import { Label } from '../../lib/components/ui/label/index.js';
  import { createMutation } from '@tanstack/svelte-query';
  import { createLabOrder, uuid } from '../../lib/api';
  import EncounterPicker from '../../lib/components/EncounterPicker.svelte';
  import LabTestPicker from '../../lib/components/LabTestPicker.svelte';
  import PatientPicker from '../../lib/components/PatientPicker.svelte';
  import { Button } from '../../lib/components/ui/button/index.js';
  import * as Dialog from '../../lib/components/ui/dialog/index.js';
  import * as AlertDialog from '../../lib/components/ui/alert-dialog/index.js';
  import { focusFirstField } from '../../lib/utils.js';
  let discardOpen = $state(false);
  import Field from '../../lib/components/ui/Field.svelte';
  import * as ToggleGroup from '../../lib/components/ui/toggle-group/index.js';
  import { selectPatient, showToast, store } from '../../lib/store.svelte';
  import { Plus, LoaderCircle, X } from '@lucide/svelte';
  import { Input } from '../../lib/components/ui/input/index.js';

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

<Dialog.Root bind:open>
  <Dialog.Portal>
    <Dialog.Overlay class="bg-black/50" />
    <Dialog.Content
      showCloseButton={false}
      onOpenAutoFocus={focusFirstField}
      onInteractOutside={(e) => {
        if (picked.length > 0 || reason.trim() !== '') {
          e.preventDefault();
          discardOpen = true;
        }
      }}
      onEscapeKeydown={(e) => {
        if (picked.length > 0 || reason.trim() !== '') {
          e.preventDefault();
          discardOpen = true;
        }
      }}
      class="bg-card text-card-foreground gap-0 p-0 max-w-none sm:max-w-none top-auto inset-x-0 bottom-0 flex max-h-[88vh] translate-x-0 translate-y-0 flex-col rounded-t-xl border-t border-border shadow-xl sm:top-0 sm:left-auto sm:h-full sm:max-h-none sm:w-[min(92vw,600px)] sm:rounded-none sm:border-t-0 sm:border-l"
    >
      <div class="flex shrink-0 items-start gap-3 px-5 pt-5 pb-4">
        <div class="min-w-0 flex-1">
          <Dialog.Title class="text-lg font-semibold">New lab / imaging order</Dialog.Title>
          <Dialog.Description class="sr-only">New lab / imaging order</Dialog.Description>
        </div>
        <Button
          variant="ghost"
          size="icon-sm"
          class="shrink-0"
          aria-label="Close"
          onclick={() => {
            if (picked.length > 0 || reason.trim() !== '') discardOpen = true;
            else open = false;
          }}><X size={16} /></Button
        >
      </div>
      <div class="min-h-0 flex-1 overflow-y-auto px-5 pb-5 @container">
  <form id="lab-order-form" onsubmit={(e) => { e.preventDefault(); void submitOrder(); }}>
    <PatientPicker onselect={(p) => selectPatient(p)} onclear={() => selectPatient(null)} />
    <div class="mt-2"><EncounterPicker /></div>
    <div class="mt-3 flex items-center justify-between gap-2">
      <Label>Tests</Label>
      <Button size="sm" variant="ghost" onclick={onAddNewTest}>
        <Plus size={14} aria-hidden="true" /> Add new test to catalogue
      </Button>
    </div>
    <LabTestPicker bind:picked inputId="la-order-search" pricedOnly />
    <div class="mt-3">
      <Label>Priority</Label>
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
        <Input id="la-order-reason" bind:value={reason} placeholder="e.g. fever workup" />
      </Field>
    </div>
  </form>
      </div>
      <div class="shrink-0 border-t border-border bg-card px-5 py-3">{@render orderFooter(() => { if (picked.length > 0 || reason.trim() !== '') discardOpen = true; else open = false; })}</div>
    </Dialog.Content>
  </Dialog.Portal>
</Dialog.Root>

<AlertDialog.Root bind:open={discardOpen}>
  <AlertDialog.Portal>
    <AlertDialog.Overlay class="bg-black/50" />
    <AlertDialog.Content class="w-[min(92vw,440px)] bg-card text-card-foreground p-5 gap-0 data-[size=default]:max-w-[440px] data-[size=default]:sm:max-w-[440px]">
      <AlertDialog.Header class="text-left place-items-start">
        <AlertDialog.Title class="text-lg font-semibold">Discard changes?</AlertDialog.Title>
        <AlertDialog.Description>You have unsaved changes. Discard them and close?</AlertDialog.Description>
      </AlertDialog.Header>
      <AlertDialog.Footer class="mx-0 mb-0 mt-5 border-t-0 bg-transparent p-0 rounded-none flex-row justify-end">
        <AlertDialog.Cancel>Keep editing</AlertDialog.Cancel>
        <AlertDialog.Action
          variant="destructive"
          onclick={() => {
            discardOpen = false;
            open = false;
          }}>Discard changes</AlertDialog.Action
        >
      </AlertDialog.Footer>
    </AlertDialog.Content>
  </AlertDialog.Portal>
</AlertDialog.Root>
