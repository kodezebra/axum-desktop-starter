<script lang="ts">
  import { Card } from '../lib/components/ui/card/index.js';
  import {
    addVitals,
    closeEncounter,
    encounterDetail,
    getEncounterBill,
    listMedicines,
    signClinicalNote,
    fmtDate,
    ugx,
    type ClinicalNote,
    type FacilityProfile,
    type PrescriptionView,
  } from '../lib/api';
  import PatientPicker from '../lib/components/PatientPicker.svelte';
  import NameId from '../lib/components/NameId.svelte';
  import PatientVitalsStrip from '../lib/components/PatientVitalsStrip.svelte';
  import ReviewSection from './consultation/ReviewSection.svelte';
  import LabSection from './consultation/LabSection.svelte';
  import RxSection from './consultation/RxSection.svelte';
  import NoteSection from './consultation/NoteSection.svelte';
  import VitalsForm from '../lib/components/VitalsForm.svelte';
  import * as Sheet from '../lib/components/ui/sheet/index.js';
  import { Button } from '../lib/components/ui/button/index.js';
  import EncounterPicker from '../lib/components/EncounterPicker.svelte';
  import * as Tabs from '../lib/components/ui/tabs/index.js';
  import { go, roleCan, selectPatient, showToast, store } from '../lib/store.svelte';
  import * as AlertDialog from '../lib/components/ui/alert-dialog/index.js';
  import PrintPreview from '../lib/components/PrintPreview.svelte';
  import { loadFacility, prescriptionBody, clinicalNoteBody } from '../lib/printReport';
  import { patientAge } from '../lib/patientAge';
  import { createQuery, useQueryClient } from '@tanstack/svelte-query';
  import { matchOrderSets } from '../lib/orderSetMatch';
  import { LoaderCircle, TriangleAlert } from '@lucide/svelte';

  const qc = useQueryClient();
  // Encounter detail is server-state: the query owns fetching,
  // caching and refetch-on-invalidation (mutations + SSE). Screens
  // read `detail` exactly as before.
  const detailQuery = createQuery(() => ({
    queryKey: ['encounter-detail', store.encounterId],
    queryFn: () => encounterDetail(store.encounterId),
    enabled: !!store.encounterId,
  }));
  const detail = $derived(detailQuery.data ?? null);
  const selectedPatientAge = $derived(patientAge(store.patient?.date_of_birth, store.patient?.dob_estimated));
  const latestVitals = $derived(detail?.vitals.at(-1) ?? null);
  let showVitalsForm = $state(false);
  let savingVitals = $state(false);
  $effect(() => {
    void store.encounterId;
    showVitalsForm = false;
  });
  // Read-only visit-bill pill (cashier collects; this screen never does).
  const billQuery = createQuery(() => ({
    queryKey: ['encounter-bill', store.encounterId],
    queryFn: () => getEncounterBill(store.encounterId),
    enabled: !!store.encounterId,
  }));
  const visitBill = $derived(billQuery.data ?? null);
  // Shared reference lists: cached across screens (Pharmacy and
  // Laboratory read the same keys) instead of refetched per mount.
  let error = $state('');

  let printOpen = $state(false);
  let printTitle = $state('');
  let printBody = $state('');
  let printFacility = $state<FacilityProfile | null>(null);
  async function printPrescriptionView(rxView: PrescriptionView) {
    const facility = await loadFacility().catch(() => null);
    const signed = detail?.notes.filter((n) => n.status === 'SIGNED').at(-1);
    printBody = prescriptionBody({
      rx: {
        prescription_number: rxView.prescription.prescription_number,
        created_at: rxView.prescription.created_at,
        prescribed_by_name: rxView.prescribed_by_name,
        patient_number: rxView.patient_number,
        patient_name: rxView.patient_name,
        patient: store.patient,
        allergies: rxView.allergies,
        encounter_number: rxView.encounter_number,
        items: rxView.items,
      },
      medicineName: medName,
      diagnoses: detail?.diagnoses.map((d) => d.description) ?? [],
      advice: signed?.plan ?? null,
      facility,
    });
    printTitle = `Prescription ${rxView.prescription.prescription_number}`;
    printFacility = facility;
    printOpen = true;
  }

  async function printNote(n: ClinicalNote) {
    const facility = await loadFacility().catch(() => null);
    printBody = clinicalNoteBody({
      patient: store.patient,
      encounterNumber: detail?.encounter.encounter_number ?? '',
      note: n,
      diagnoses: detail?.diagnoses.map((d) => d.description) ?? [],
      clinicianName: null,
      facility,
    });
    printTitle = `Clinical note ${detail?.encounter.encounter_number ?? ''}`;
    printFacility = facility;
    printOpen = true;
  }

  const canOrderLab = $derived(roleCan(store.user?.role, 'laboratory'));
  let labForEncounter = '';

  // Encounter workspace: one section at a time via the navigator.
  // Landing section auto-advances to the first incomplete step until
  // the clinician picks a tab manually (per encounter).
  const SECTIONS = [
    { id: 'note', label: 'Note' },
    { id: 'lab', label: 'Lab orders' },
    { id: 'rx', label: 'Prescriptions' },
    { id: 'review', label: 'Review' },
  ] as const;
  type SectionId = (typeof SECTIONS)[number]['id'];
  let section = $state<SectionId>('note');
  let sectionManual = $state(false);

  function goSection(id: SectionId) {
    section = id;
    sectionManual = true;
  }

  $effect(() => {
    if (!detail || sectionManual) return;
    section = !detail.notes.some((n) => n.status === 'SIGNED')
      ? 'note'
      : !detail.lab_orders.length
        ? 'lab'
        : !detail.prescriptions.length
          ? 'rx'
          : 'review';
  });

  $effect(() => {
    const id = store.encounterId;
    if (id && labForEncounter !== id) {
      labForEncounter = id;
      sectionManual = false;
    }
  });
  let closeConfirmOpen = $state(false);
  let closingEncounter = $state(false);

  // Detail refetch on SSE/mutation is handled centrally:
  // App.svelte invalidates ['encounter-detail'] by entity, and the
  // query above refetches. This effect only mirrors query status
  // into the screen-level error banner / patient selection.
  $effect(() => {
    if (detailQuery.isError) {
      error = detailQuery.error instanceof Error ? detailQuery.error.message : 'Could not load encounter';
    } else if (detailQuery.isSuccess) {
      error = '';
      if (!store.patient && detail) selectPatient(detail.patient);
    }
  });

  // Post-mutation refresh: invalidate the detail query (the query
  // refetches; overlapping invalidations dedupe in the client).
  async function loadDetail(id: string) {
    await qc.invalidateQueries({ queryKey: ['encounter-detail', id] });
  }




  // Vitals are captured at triage (Queue) and can be appended here
  // while the encounter is open; the strip above shows the latest.
  async function submitEncounterVitals(values: Record<string, unknown>) {
    if (!store.encounterId || savingVitals) return;
    if (detail && detail.encounter.status !== 'IN_PROGRESS') {
      showToast('Encounter is closed', 'err');
      throw new Error('Encounter is closed');
    }
    savingVitals = true;
    try {
      const vitals = { ...values };
      delete vitals.chief_complaint;
      await addVitals(store.encounterId, vitals);
      showToast('Vitals recorded');
      showVitalsForm = false;
      await qc.invalidateQueries({ queryKey: ['encounter-detail', store.encounterId] });
      await qc.invalidateQueries({ queryKey: ['queue'] });
    } catch (e) {
      showToast(e instanceof Error ? e.message : 'Recording vitals failed', 'err');
      throw e;
    } finally {
      savingVitals = false;
    }
  }

  const signedNote = $derived(detail?.notes.some((n) => n.status === 'SIGNED') ?? false);
  const unsignedNote = $derived(detail?.notes.find((n) => n.status !== 'SIGNED') ?? null);
  const readOnly = $derived(!!detail && detail.encounter.status !== 'IN_PROGRESS');
  const canBilling = $derived(roleCan(store.user?.role, 'billing'));
  const pendingLabOrders = $derived(detail?.lab_orders.filter((lo) => lo.order.status === 'ORDERED' || lo.order.status === 'IN_PROGRESS').length ?? 0);
  let signingNote = $state(false);
  async function signUnsignedNote() {
    if (!unsignedNote || signingNote) return;
    signingNote = true;
    try {
      await signClinicalNote(unsignedNote.id);
      showToast('Note signed');
      await loadDetail(store.encounterId);
      goSection('diagnoses');
    } catch (e) {
      showToast(e instanceof Error ? e.message : 'Sign failed', 'err');
    } finally {
      signingNote = false;
    }
  }
  const allMedsQuery = createQuery(() => ({
    queryKey: ['medicines-admin'],
    queryFn: () => listMedicines(false, '', 500),
    staleTime: 30_000,
  }));
  const medNameById = $derived(new Map((allMedsQuery.data ?? []).map((m) => [m.id, m.name])));
  let stagedCount = $state(0);
  let selectedMedInfo = $state<{ id: string; name: string } | null>(null);
  function medName(id: string) {
    return medNameById.get(id) ?? (selectedMedInfo?.id === id ? selectedMedInfo.name : 'Unknown medicine');
  }

  const latestVitalsText = $derived.by(() => {
    const v = detail?.vitals[detail.vitals.length - 1];
    if (!v) return '';
    const parts: string[] = [];
    if (v.temperature != null) parts.push(`Temp ${v.temperature}°C`);
    if (v.blood_pressure_systolic != null) parts.push(`BP ${v.blood_pressure_systolic}/${v.blood_pressure_diastolic ?? '—'}`);
    if (v.pulse != null) parts.push(`Pulse ${v.pulse}`);
    if (v.respiratory_rate != null) parts.push(`Resp ${v.respiratory_rate}`);
    if (v.spo2 != null) parts.push(`SpO₂ ${v.spo2}%`);
    if (v.weight != null) parts.push(`Wt ${v.weight} kg`);
    if (v.height != null) parts.push(`Ht ${v.height} cm`);
    if (v.blood_glucose != null) parts.push(`Glucose ${v.blood_glucose}`);
    if (v.pain_score != null) parts.push(`Pain ${v.pain_score}/10`);
    return parts.join(', ');
  });

  // Diagnosis-driven suggestions come from curated order sets grounded in
  // ICD-11/ICD-10, LOINC and sourced dose templates. Unpriced entries are
  // shown with a badge so the clinician can prefill them before the
  // facility prices or stocks them; submission still warns on zero stock.
  const activeSets = $derived(detail ? matchOrderSets(detail.diagnoses) : []);

  // Soft safety nudges for the prescription form.
  // Add the filled line to the basket; the basket is then sent to
  // pharmacy as one prescription. Staged lines can be edited in place.
  async function close() {
    if (!store.encounterId || closingEncounter) return;
    closingEncounter = true;
    try {
      await closeEncounter(store.encounterId);
      showToast('Encounter closed');
      await loadDetail(store.encounterId);
      go('queue');
    } catch (e) {
      showToast(e instanceof Error ? e.message : 'Close failed', 'err');
    } finally {
      closingEncounter = false;
    }
  }


  async function viewBill() {
    if (!store.encounterId) return;
    try {
      const bill = await getEncounterBill(store.encounterId);
      if (bill) {
        store.billingInvoiceId = bill.invoice.id;
        go('billing');
      } else {
        showToast('No bill yet — charges appear automatically as services are completed');
      }
    } catch (e) {
      showToast(e instanceof Error ? e.message : 'Could not load the visit bill', 'err');
    }
  }
</script>

{#if !store.patient}
  <Card class="gap-0 p-4 max-w-xl">
    <h3 class="mb-3 font-semibold">Consultation</h3>
    <p class="text-muted-foreground mb-3">Pick a patient, or start from today's queue.</p>
    <PatientPicker onselect={(p) => selectPatient(p)} onclear={() => selectPatient(null)} />
    <Button variant="secondary" class="mt-3" onclick={() => go('queue')}>Open today's queue</Button>
  </Card>
{:else}
  <Card class="gap-0 p-4 mb-4 flex flex-wrap items-center gap-3">
    <div>
      <p class="text-lg font-semibold">
        <NameId
          name={`${store.patient.first_name} ${store.patient.last_name}`}
          id={store.patient.patient_number}
          facts={[
            `${store.patient.sex}${selectedPatientAge ? ` · Age ${selectedPatientAge}` : ''}`,
            store.patient.blood_group ? `Blood group ${store.patient.blood_group}` : null,
            store.patient.allergies ? `Allergy: ${store.patient.allergies}` : null,
            store.patient.chronic_conditions,
          ]}
        />
      </p>
      <p class="text-muted-foreground text-sm">
        {store.patient.sex} · {selectedPatientAge || 'Age —'} · {store.patient.blood_group ?? 'Blood group —'}

        {#if store.patient.chronic_conditions} · {store.patient.chronic_conditions}{/if}
      </p>
      {#if detail}
        <div class="mt-2"><PatientVitalsStrip vitals={detail.vitals} onRecordVitals={() => (showVitalsForm = true)} /></div>
      {/if}
      {#if detail?.encounter.status === 'IN_PROGRESS'}
        <div class="mt-2">
          <Button variant="secondary" class="min-h-8" aria-expanded={showVitalsForm} onclick={() => (showVitalsForm = true)}>
            Record vitals
          </Button>
        </div>
      {/if}
      <Sheet.Root bind:open={() => showVitalsForm, (v) => { if (!v && !savingVitals) showVitalsForm = false; }}>
        <Sheet.Content side="right" class="w-full gap-0 sm:max-w-md">
          <Sheet.Header class="border-b border-border">
            <Sheet.Title>Record vitals</Sheet.Title>
            <Sheet.Description>Saved into this encounter straight away — the latest readings are prefilled, so edit or add what changed.</Sheet.Description>
          </Sheet.Header>
          <div class="min-h-0 flex-1 overflow-y-auto px-4 pb-4">
            {#key store.encounterId}
              <VitalsForm
                idPrefix="co"
                draftKey={`encounter-vitals-draft-${store.encounterId}`}
                submitLabel="Record vitals"
                saving={savingVitals}
                initial={latestVitals}
                copyForward={{ weight: latestVitals?.weight ?? null, height: latestVitals?.height ?? null }}
                onsubmit={submitEncounterVitals}
              />
            {/key}
          </div>
        </Sheet.Content>
      </Sheet.Root>
      {#if detail}
        <p class="text-muted-foreground text-sm">
          {detail.encounter.status} · {fmtDate(detail.encounter.started_at)} · <span class="font-mono text-xs" title="Encounter number">{detail.encounter.encounter_number}</span>
          {#if visitBill} · Visit bill {ugx(visitBill.invoice.total)} · Balance <strong>{ugx(visitBill.balance)}</strong> (cashier){/if}
          {#if detail.triage_complaint} · Triage: “{detail.triage_complaint}”{/if}
        </p>
      {/if}
    </div>
    {#if store.patient?.allergies}
      <p class="mt-1 flex items-center gap-1.5 text-xs font-semibold text-destructive"><TriangleAlert size={14} aria-hidden="true" /> Allergy: {store.patient.allergies} — check before prescribing</p>
    {/if}
    {#if detail?.encounter.status === 'IN_PROGRESS' && canBilling}
      <Button variant="secondary" size="sm" onclick={viewBill}>Visit bill</Button>
    {/if}
  </Card>
  <details class="mb-3">
    <summary class="min-h-7 cursor-pointer text-xs font-semibold text-muted-foreground">Switch patient or encounter</summary>
    <div class="mt-2 flex flex-wrap gap-3 rounded-lg border border-border bg-card p-3">
      <div class="min-w-64 flex-1">
        <PatientPicker label="Change patient" onselect={(p) => selectPatient(p)} onclear={() => selectPatient(null)} />
      </div>
      <div class="min-w-56">
        <EncounterPicker />
      </div>
    </div>
  </details>
{/if}

{#if error}
  <Card class="gap-0 p-4">
    <p class="text-destructive">{error}</p>
    <div class="mt-2 flex flex-wrap gap-2">
      <Button variant="secondary" onclick={() => void detailQuery.refetch()}>Retry</Button>
      <Button variant="ghost" onclick={() => go('queue')}>Go to queue</Button>
    </div>
  </Card>
{:else if store.encounterId && detailQuery.isPending}
  <Card class="gap-0 p-4" role="status" aria-label="Loading encounter">
    <p class="text-muted-foreground text-sm">Loading encounter…</p>
    <div class="animate-pulse mt-3 space-y-2" aria-hidden="true">
      <div class="bg-secondary h-4 w-2/3 rounded"></div>
      <div class="bg-secondary h-4 w-1/2 rounded"></div>
      <div class="bg-secondary h-20 rounded"></div>
    </div>
  </Card>
{:else if detail}
  {#if readOnly}
    <Card class="gap-0 p-4 mb-4 flex flex-wrap items-center gap-2" role="status">
      <span class="text-sm"><strong>Encounter closed — read-only.</strong> <span class="text-muted-foreground">Start a new visit from the Queue for further changes.</span></span>
      <span class="ml-auto flex gap-2">
        {#if pendingLabOrders > 0 && canOrderLab}
          <Button variant="secondary" size="sm" onclick={() => go('laboratory')}>Pending labs ({pendingLabOrders})</Button>
        {/if}
        <Button variant="secondary" size="sm" onclick={() => go('queue')}>Today's queue</Button>
      </span>
    </Card>
  {/if}
  <Tabs.Root value={section} onValueChange={(v) => { section = v as SectionId; sectionManual = true; }} class="gap-0">
    <Tabs.List variant="line" class="sticky top-0 z-20 mb-5 overflow-x-auto bg-background" aria-label="Consultation sections">
      {#each SECTIONS as s, i (s.id)}
        {@const done =
          s.id === 'note'
            ? detail.notes.some((n) => n.status === 'SIGNED')
            : s.id === 'lab'
              ? detail.lab_orders.length > 0
              : s.id === 'rx'
                ? detail.prescriptions.length > 0
                : false}
        <Tabs.Trigger value={s.id} class="shrink-0">
          {#if s.id !== 'review'}
            <span class="h-2 w-2 shrink-0 rounded-full {done ? 'bg-success' : s.id === 'note' ? 'bg-warning' : 'bg-secondary'}" aria-hidden="true"></span>
          {/if}
          {#if done}<span aria-hidden="true">✓</span>{/if}{i + 1}. {s.label}
          {#if s.id === 'lab' && detail.lab_orders.length > 0}
            <span class="text-xs opacity-75">{detail.lab_orders.length}</span>
          {/if}
          {#if s.id === 'rx' && detail.prescriptions.length > 0}
            <span class="text-xs opacity-75">{detail.prescriptions.length}</span>
          {/if}
        </Tabs.Trigger>
      {/each}
    </Tabs.List>
  <div class="pb-16">
    <Tabs.Content value="note">
<NoteSection {detail} {latestVitalsText} bind:signingNote onOpenSection={goSection} onPrintNote={printNote} />
    </Tabs.Content>

    <Tabs.Content value="lab">
<LabSection {detail} {activeSets} />
    </Tabs.Content>
    <Tabs.Content value="rx">
<RxSection {detail} {activeSets} allMedicines={allMedsQuery.data ?? []} {medName} bind:stagedCount bind:selectedMedInfo onPrintPrescription={printPrescriptionView} />
    </Tabs.Content>
  </div>

    <Tabs.Content value="review">
<ReviewSection {detail} {latestVitalsText} {signedNote} {pendingLabOrders} stagedCount={stagedCount} {visitBill} {canBilling} {medName} onOpenSection={goSection} onViewBill={viewBill} />
    </Tabs.Content>
  </Tabs.Root>

  {#if detail.encounter.status === 'IN_PROGRESS'}
    <div class="sticky bottom-0 z-10 mt-3 flex items-center gap-2 rounded-lg border border-border bg-card px-3 py-2 shadow-[0_-2px_8px_rgba(0,0,0,0.06)]" role="region" aria-label="Next step">
      <span class="min-w-0 flex-1 truncate text-sm">
        {#if section === 'note'}{#if signedNote}<strong>Note signed ✓</strong> <span class="text-muted-foreground">· next: lab orders</span>{:else if unsignedNote}<strong>Note saved — unsigned</strong> <span class="text-muted-foreground">· sign it to continue</span>{:else}<strong>Step 1 of 4 · Note</strong> <span class="text-muted-foreground">· assessment, diagnoses &amp; plan</span>{/if}
        {:else if section === 'lab'}<strong>Step 2 of 4 · Lab orders</strong> <span class="text-muted-foreground">· {detail.lab_orders.length ? `${detail.lab_orders.length} placed` : 'optional, order tests for this visit'}</span>
        {:else if section === 'rx'}<strong>Step 3 of 4 · Prescriptions</strong> <span class="text-muted-foreground">· {detail.prescriptions.length ? `${detail.prescriptions.length} sent` : 'optional, prescribe medicines for this visit'}</span>
        {:else}<strong>Step 4 of 4 · Review &amp; close</strong> <span class="text-muted-foreground">· {signedNote ? 'ready to close when you are' : 'sign a note before closing'}</span>{/if}
      </span>
      {#if section === 'note'}
        {#if unsignedNote && !signedNote}
          <Button variant="default" class="min-h-8 shrink-0" onclick={() => void signUnsignedNote()} disabled={signingNote} aria-busy={signingNote || undefined}>{#if signingNote}<LoaderCircle class="animate-spin" />{/if}Sign note</Button>
        {:else}
          <Button variant="default" class="min-h-8 shrink-0" onclick={() => goSection('lab')}>Next: Lab orders</Button>
        {/if}
      {:else if section === 'lab'}
        <Button variant="secondary" class="min-h-8 shrink-0" onclick={() => goSection('rx')}>Next: Prescriptions</Button>
      {:else if section === 'rx'}
        <Button variant="secondary" class="min-h-8 shrink-0" onclick={() => goSection('review')}>Next: Review &amp; close</Button>
      {:else}
        <Button variant="destructive" class="min-h-8 shrink-0" disabled={(closingEncounter) || (!signedNote)} onclick={() => (closeConfirmOpen = true)} aria-busy={closingEncounter || undefined}>{#if closingEncounter}<LoaderCircle class="animate-spin" />{/if}Close encounter</Button>
      {/if}
    </div>
  {/if}
{:else if store.patient}
  <Card class="gap-0 p-4">
    <p class="mb-3 text-sm">No open encounter for <strong>{store.patient.first_name} {store.patient.last_name}</strong>. Start a visit from the queue.</p>
    <Button variant="secondary" onclick={() => go('queue')}>Go to today's queue</Button>
  </Card>
{/if}

<PrintPreview bind:open={printOpen} title={printTitle} bodyHtml={printBody} docKind="invoice" facility={printFacility} />


{#if detail}
  <AlertDialog.Root bind:open={closeConfirmOpen}>
    <AlertDialog.Portal>
      <AlertDialog.Overlay class="bg-black/50" />
      <AlertDialog.Content class="w-[min(92vw,440px)] bg-card text-card-foreground p-5 gap-0 data-[size=default]:max-w-[440px] data-[size=default]:sm:max-w-[440px]">
        <AlertDialog.Header class="text-left place-items-start">
          <AlertDialog.Title class="text-lg font-semibold">Close encounter?</AlertDialog.Title>
          <AlertDialog.Description>Close encounter {detail.encounter.encounter_number} for {detail.patient.patient_number} {detail.patient.first_name} {detail.patient.last_name}?{pendingLabOrders > 0 ? ` ${pendingLabOrders} lab order${pendingLabOrders === 1 ? '' : 's'} still pending results.` : ''}{stagedCount ? ` ${stagedCount} staged medicine${stagedCount === 1 ? '' : 's'} not sent to pharmacy.` : ''}</AlertDialog.Description>
        </AlertDialog.Header>
        <AlertDialog.Footer class="mx-0 mb-0 mt-5 border-t-0 bg-transparent p-0 rounded-none flex-row justify-end">
          <AlertDialog.Cancel>Cancel</AlertDialog.Cancel>
          <AlertDialog.Action
            variant="destructive"
            onclick={() => {
              void close();
              closeConfirmOpen = false;
            }}>Close encounter</AlertDialog.Action
          >
        </AlertDialog.Footer>
      </AlertDialog.Content>
    </AlertDialog.Portal>
  </AlertDialog.Root>
{/if}
