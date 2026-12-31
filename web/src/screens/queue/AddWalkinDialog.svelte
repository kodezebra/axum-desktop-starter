<script lang="ts">
  import { Button } from '../../lib/components/ui/button/index.js';
  import { Input } from '../../lib/components/ui/input/index.js';
  import Field from '../../lib/components/ui/Field.svelte';
  import * as ToggleGroup from '../../lib/components/ui/toggle-group/index.js';
  import * as Dialog from '../../lib/components/ui/dialog/index.js';
  import * as AlertDialog from '../../lib/components/ui/alert-dialog/index.js';
  import PatientPicker from '../../lib/components/PatientPicker.svelte';
  import { LoaderCircle, Plus, TriangleAlert, X } from '@lucide/svelte';
  import { focusFirstField } from '../../lib/utils.js';
  import { selectPatient, store } from '../../lib/store.svelte';
  import type { QueueEntryView } from '../../lib/api';

  let {
    open = $bindable(false),
    existingEntry = null,
    busy = false,
    submitting = false,
    onsubmit,
    onOpenExisting,
  }: {
    open?: boolean;
    existingEntry?: QueueEntryView | null;
    busy?: boolean;
    submitting?: boolean;
    onsubmit: (department: string, priority: string) => Promise<void>;
    onOpenExisting: () => void;
  } = $props();

  let department = $state('General');
  let priority = $state('NORMAL');
  let patientError = $state('');
  let discardOpen = $state(false);

  function requirePatient(inputId: string): boolean {
    if (store.patient) {
      patientError = '';
      return true;
    }
    patientError = 'Pick a patient first';
    document.getElementById(inputId)?.focus();
    return false;
  }

  async function submitWalkin() {
    if (!requirePatient('qu-walkin-patient')) return;
    if (existingEntry) {
      patientError = `${store.patient?.first_name ?? 'This patient'} is already in today's queue (${existingEntry.status.replaceAll('_', ' ')}).`;
      return;
    }
    await onsubmit(department, priority);
    open = false;
  }
</script>

<Dialog.Root bind:open={open}>
  <Dialog.Portal>
    <Dialog.Overlay class="bg-black/50" />
    <Dialog.Content
      showCloseButton={false}
      onOpenAutoFocus={focusFirstField}
      onInteractOutside={(e) => {
        if (store.patient) {
          e.preventDefault();
          discardOpen = true;
        }
      }}
      onEscapeKeydown={(e) => {
        if (store.patient) {
          e.preventDefault();
          discardOpen = true;
        }
      }}
      class="bg-card text-card-foreground gap-0 p-0 max-w-none sm:max-w-none top-auto inset-x-0 bottom-0 flex max-h-[88vh] translate-x-0 translate-y-0 flex-col rounded-t-xl border-t border-border shadow-xl sm:top-0 sm:left-auto sm:h-full sm:max-h-none sm:w-[min(92vw,600px)] sm:rounded-none sm:border-t-0 sm:border-l"
    >
      <div class="flex shrink-0 items-start gap-3 px-5 pt-5 pb-4">
        <div class="min-w-0 flex-1">
          <Dialog.Title class="text-lg font-semibold">Add walk-in</Dialog.Title>
          <Dialog.Description class="sr-only">Add walk-in</Dialog.Description>
        </div>
        <Button
          variant="ghost"
          size="icon-sm"
          class="shrink-0"
          aria-label="Close"
          onclick={() => {
            if (store.patient) discardOpen = true;
            else open = false;
          }}><X size={16} /></Button
        >
      </div>
      <div class="min-h-0 flex-1 overflow-y-auto px-5 pb-5 @container">
  <div class="space-y-3">
    <PatientPicker
      inputId="qu-walkin-patient"
      initial={store.patient}
      onselect={(p) => {
        patientError = '';
        selectPatient(p);
      }}
      onclear={() => { patientError = ''; selectPatient(null); }}
    />
    {#if patientError}
      <p class="flex items-center gap-1 text-sm text-destructive" role="alert">
        <TriangleAlert size={14} aria-hidden="true" />{patientError}
      </p>
    {/if}
    {#if existingEntry}
      <div class="flex flex-wrap items-center gap-2 rounded-lg border border-warning bg-accent p-2 text-sm" role="alert">
        <TriangleAlert size={14} aria-hidden="true" />
        <span>Already in today's queue ({existingEntry.status.replaceAll('_', ' ')}).</span>
        <Button variant="secondary" size="sm" class="ml-auto" onclick={() => onOpenExisting()}>Open existing entry</Button>
      </div>
    {/if}
    <Field label="Department" forId="qu-department">
      <Input id="qu-department" list="qu-dept-list" bind:value={department} placeholder="General, Dental…" onkeydown={(e) => { if (e.key === 'Enter') { e.preventDefault(); void submitWalkin(); } }} />
      <span class="mt-1 flex flex-wrap gap-1">
        {#each ['General', 'Dental', 'Outpatient'] as d (d)}
          <button type="button" aria-pressed={department === d} class="min-h-7 rounded-full border border-border px-3 text-xs {department === d ? 'border-primary bg-primary text-primary-foreground' : ''}" onclick={() => (department = d)}>{d}</button>
        {/each}
      </span>
    </Field>
    <datalist id="qu-dept-list">
      {#each ['General', 'Dental', 'Outpatient'] as d (d)}<option value={d}></option>{/each}
    </datalist>
    <Field label="Priority">
      <ToggleGroup.Root
        type="single"
        value={priority}
        onValueChange={(v) => {
          if (v) priority = v;
        }}
        aria-label="Priority"
        class="flex flex-wrap gap-2"
      >
        {#each [
          { value: 'NORMAL', label: 'Normal' },
          { value: 'URGENT', label: 'Urgent' },
          { value: 'EMERGENCY', label: 'Emergency' },
        ] as opt (opt.value)}
          <ToggleGroup.Item value={opt.value}>{opt.label}</ToggleGroup.Item>
        {/each}
      </ToggleGroup.Root>
    </Field>
  </div>
      </div>
      <div class="shrink-0 border-t border-border bg-card px-5 py-3">
        <div class="flex justify-end gap-2">
          <Button variant="secondary" type="button" class="min-h-8" onclick={() => { if (store.patient) discardOpen = true; else open = false; }}>Cancel</Button>
          <Button variant="default" class="min-h-8" disabled={submitting || busy || !!existingEntry} onclick={() => void submitWalkin()} aria-busy={submitting || undefined}>{#if submitting}<LoaderCircle class="animate-spin" />{/if}<Plus size={14} aria-hidden="true" /> Add to queue</Button>
        </div>
      </div>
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
