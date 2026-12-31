<script lang="ts">
  import { Button } from '../../lib/components/ui/button/index.js';
  import { Input } from '../../lib/components/ui/input/index.js';
  import Field from '../../lib/components/ui/Field.svelte';
  import * as Dialog from '../../lib/components/ui/dialog/index.js';
  import * as AlertDialog from '../../lib/components/ui/alert-dialog/index.js';
  import PatientPicker from '../../lib/components/PatientPicker.svelte';
  import DatePicker from '../../lib/components/ui/DatePicker.svelte';
  import { LoaderCircle, TriangleAlert, X } from '@lucide/svelte';
  import { focusFirstField } from '../../lib/utils.js';
  import { selectPatient, store } from '../../lib/store.svelte';

  let {
    open = $bindable(false),
    busy = false,
    submitting = false,
    onsave,
  }: {
    open?: boolean;
    busy?: boolean;
    submitting?: boolean;
    onsave: (input: { date: string; time: string; reason: string }) => Promise<void>;
  } = $props();

  const localISO = (d: Date) =>
    `${d.getFullYear()}-${String(d.getMonth() + 1).padStart(2, '0')}-${String(d.getDate()).padStart(2, '0')}`;
  const nextQuarter = (() => {
    const d = new Date();
    d.setMinutes(Math.ceil((d.getMinutes() + 1) / 15) * 15, 0, 0);
    return `${String(d.getHours()).padStart(2, '0')}:${String(d.getMinutes()).padStart(2, '0')}`;
  })();
  let apptDate = $state(localISO(new Date()));
  let apptTime = $state(nextQuarter);
  let apptReason = $state('');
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

  async function submitForm(ev: SubmitEvent) {
    ev.preventDefault();
    if (!requirePatient('qu-appt-patient')) return;
    await onsave({ date: apptDate, time: apptTime, reason: apptReason });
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
          <Dialog.Title class="text-lg font-semibold">Book appointment</Dialog.Title>
          <Dialog.Description class="sr-only">Book appointment</Dialog.Description>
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
  <form id="qu-book-form" class="space-y-3" onsubmit={submitForm}>
    <PatientPicker
      inputId="qu-appt-patient"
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
    <div class="grid grid-cols-1 gap-2 @sm:grid-cols-2">
      <Field label="Date"><DatePicker bind:value={apptDate} label="Appointment date" /></Field>
      <Field label="Time">
        <Input id="qu-appt-time" type="time" step="900" aria-label="Appointment time" bind:value={apptTime} />
        <span class="mt-1 flex flex-wrap gap-1">
          {#each ['09:00', '14:00'] as t (t)}
            <button type="button" aria-pressed={apptTime === t} class="min-h-7 rounded-full border border-border px-3 text-xs {apptTime === t ? 'border-primary bg-primary text-primary-foreground' : ''}" onclick={() => (apptTime = t)}>{t}</button>
          {/each}
        </span>
      </Field>
    </div>
    <Field label="Reason" forId="qu-reason">
      <Input id="qu-reason" list="qu-appt-reason-list" bind:value={apptReason} />
      <span class="mt-1 flex flex-wrap gap-1">
        {#each ['Follow-up', 'Review results', 'Medication refill', 'Consultation', 'Vaccination', 'Antenatal visit'] as r (r)}
          <button type="button" aria-pressed={apptReason === r} class="min-h-7 rounded-full border border-border px-3 text-xs {apptReason === r ? 'border-primary bg-primary text-primary-foreground' : ''}" onclick={() => (apptReason = r)}>{r}</button>
        {/each}
      </span>
    </Field>
    <datalist id="qu-appt-reason-list">
      {#each ['Follow-up', 'Review results', 'Medication refill', 'Consultation', 'Vaccination', 'Antenatal visit'] as r (r)}<option value={r}></option>{/each}
    </datalist>
  </form>
      </div>
      <div class="shrink-0 border-t border-border bg-card px-5 py-3">
        <div class="flex justify-end gap-2">
          <Button variant="secondary" type="button" class="min-h-8" onclick={() => { if (store.patient) discardOpen = true; else open = false; }}>Cancel</Button>
          <Button variant="default" class="min-h-8" type="submit" form="qu-book-form" disabled={submitting || busy} aria-busy={submitting || undefined}>{#if submitting}<LoaderCircle class="animate-spin" />{/if}Book appointment</Button>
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
