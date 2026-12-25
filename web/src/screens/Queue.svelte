<script lang="ts">
  import {
    cancelAppointment,
    cancelQueue,
    checkInAppointment,
    callQueue,
    createAppointment,
    createQueueEntry,
    fmtDate,
    getBillingMode,
    getEncounterBill,
    listAppointments,
    listQueue,
    noShowQueue,
    recordInvoicePayment,
    recordTriageVitals,
    startQueue,
    updateQueueEntry,
    ugx,
    uuid,
    type AppointmentView,
    type QueueEntry,
    type QueueEntryView,
  } from '../lib/api';
  import PatientPicker from '../lib/components/PatientPicker.svelte';
  import Button from '../lib/components/ui/Button.svelte';
  import Field from '../lib/components/ui/Field.svelte';
  import Tabs from '../lib/components/ui/Tabs.svelte';
  import DatePicker from '../lib/components/ui/DatePicker.svelte';
  import Badge, { badgeVariant } from '../lib/components/ui/Badge.svelte';
  import SegmentedControl from '../lib/components/ui/SegmentedControl.svelte';
  import NativeSelect from '../lib/components/ui/NativeSelect.svelte';
  import VitalsForm from '../lib/components/VitalsForm.svelte';
  import { selectPatient, showToast, store } from '../lib/store.svelte';
  import SearchInput from '../lib/components/ui/SearchInput.svelte';
  import { createQuery, useQueryClient } from '@tanstack/svelte-query';
  import { ArrowLeft, Plus, TriangleAlert } from 'lucide-svelte';
  import Dialog from '../lib/components/ui/Dialog.svelte';

  let tab = $state('queue');
  const qc = useQueryClient();
  const appointmentsQuery = createQuery(() => ({
    queryKey: ['appointments'],
    queryFn: () => listAppointments(),
  }));
  const appointments = $derived(appointmentsQuery.data ?? []);
  const queueQuery = createQuery(() => ({
    queryKey: ['queue'],
    queryFn: () => listQueue(),
  }));
  const queue = $derived(queueQuery.data ?? []);
  const loaded = $derived(!queueQuery.isPending && !appointmentsQuery.isPending);
  let pickedPatientId = $state('');
  // Bumped to remount pickers when the banner above changes the patient.
  let pickerEpoch = $state(0);
  let patientError = $state('');
  let apptDate = $state(new Date().toISOString().slice(0, 10));
  let apptTime = $state('');
  const HOURS = Array.from({ length: 24 }, (_, i) => ({ value: String(i).padStart(2, '0'), label: String(i).padStart(2, '0') }));
  const MINUTES = ['00', '15', '30', '45'].map((m) => ({ value: m, label: m }));
  const apptHour = $derived(apptTime ? apptTime.slice(0, 2) : '');
  const apptMinute = $derived(apptTime ? apptTime.slice(3, 5) : '');
  function setApptTime(hour: string, minute: string) {
    apptTime = `${hour || '09'}:${minute || '00'}`;
  }
  let apptReason = $state('');
  let department = $state('');
  let priority = $state('NORMAL');

  // Pending action key (e.g. "call:<id>", "walkin"); guards double-submit
  // and drives Button loading/disabled while a mutation is in flight.
  let pendingKey = $state('');
  const anyPending = $derived(pendingKey !== '');

  let statusFilter = $state('ALL');
  let queueSearch = $state('');
  const FILTERS = [
    { value: 'ALL', label: 'All' },
    { value: 'WAITING', label: 'Waiting' },
    { value: 'TRIAGED', label: 'Triaged' },
    { value: 'CALLED', label: 'Called' },
    { value: 'IN_PROGRESS', label: 'In progress' },
    { value: 'URGENT', label: 'Urgent/ER' },
  ];
  const counts = $derived({
    ALL: queue.length,
    WAITING: queue.filter((q) => q.status === 'WAITING').length,
    TRIAGED: queue.filter((q) => q.status === 'TRIAGED').length,
    CALLED: queue.filter((q) => q.status === 'CALLED').length,
    IN_PROGRESS: queue.filter((q) => q.status === 'IN_PROGRESS').length,
    URGENT: queue.filter((q) => q.priority === 'URGENT' || q.priority === 'EMERGENCY').length,
  });
  const filteredQueue = $derived.by(() => {
    const q = queueSearch.trim().toLowerCase();
    return queue.filter(
      (entry) =>
        (statusFilter === 'ALL'
          ? true
          : statusFilter === 'URGENT'
            ? entry.priority === 'URGENT' || entry.priority === 'EMERGENCY'
            : entry.status === statusFilter) &&
        (!q || `${entry.patient_name} ${entry.patient_number}`.toLowerCase().includes(q)),
    );
  });

  // Elapsed-wait display ticks so waits stay honest between SSE refreshes.
  let now = $state(Date.now());
  $effect(() => {
    const t = setInterval(() => (now = Date.now()), 30000);
    return () => clearInterval(t);
  });
  const WAIT_TARGET_MIN = 30;
  function waitInfo(q: QueueEntryView) {
    const since = q.status === 'CALLED' && q.called_at ? q.called_at : q.created_at;
    const mins = Math.max(0, Math.floor((now - new Date(since).getTime()) / 60000));
    return {
      mins,
      over: mins >= WAIT_TARGET_MIN,
      pct: Math.min(100, Math.round((mins / WAIT_TARGET_MIN) * 100)),
    };
  }

  // Triage panel: kept by id so SSE reloads refresh the header instead of
  // stranding a stale snapshot; the vitals draft lives in VitalsForm.
  let triageId = $state('');
  // The shell's live queue pane can open a patient directly.
  $effect(() => {
    const id = store.selectedQueueId;
    if (id && id !== triageId) triageId = id;
  });
  const triageEntry = $derived(queue.find((q) => q.id === triageId) ?? null);
  let triageHeading = $state<HTMLHeadingElement | null>(null);
  let listEl = $state<HTMLElement | null>(null);
  let detailEl = $state<HTMLElement | null>(null);
  let addWalkinOpen = $state(false);
  let bookApptOpen = $state(false);
  let apptFilter = $state('upcoming');
  let apptSearch = $state('');
  const filteredAppointments = $derived.by(() => {
    const q = apptSearch.trim().toLowerCase();
    return appointments.filter(
      (a) =>
        (apptFilter === 'all' ? true : apptFilter === 'upcoming' ? a.status === 'BOOKED' : a.status !== 'BOOKED') &&
        (!q || `${a.patient_name} ${a.patient_number}`.toLowerCase().includes(q)),
    );
  });
  let triageReturn: HTMLElement | null = null;
  let savingTriage = $state(false);

  // Inline confirms for destructive row actions (misclicks on dense rows).
  let confirmQueue = $state<{ id: string; action: 'cancel' | 'noshow' } | null>(null);
  let confirmApptId = $state('');

  async function load() {
    await Promise.all([
      qc.invalidateQueries({ queryKey: ['appointments'] }),
      qc.invalidateQueries({ queryKey: ['queue'] }),
    ]);
  }

  // Prepaid consultation prompt: after check-in in step-by-step
  // mode, when a fee was set the bill already exists — collect it
  // here before the patient joins the doctor's queue.
  const modeQuery = createQuery(() => ({
    queryKey: ['billing-mode'],
    queryFn: () => getBillingMode(),
  }));
  let prepaid = $state<{ invoiceId: string; amount: string; label: string } | null>(null);
  let prepaidMethod = $state('CASH');
  let prepaidRef = $state('');
  let prepaidKey = $state('');
  let payingPrepaid = $state(false);

  async function checkIn(fn: () => Promise<QueueEntry>, ok: string, key: string, label: string) {
    if (pendingKey) return;
    pendingKey = key;
    try {
      const entry = await fn();
      showToast(ok);
      await load();
      prepaid = null;
      if (entry.encounter_id && modeQuery.data?.billing_mode !== 'checkout') {
        const bill = await getEncounterBill(entry.encounter_id).catch(() => null);
        if (bill && bill.balance > 0 && !bill.invoice.billing_account_id) {
          prepaid = { invoiceId: bill.invoice.id, amount: String(bill.balance), label };
          prepaidRef = '';
          prepaidKey = uuid();
        }
      }
    } catch (e) {
      showToast(e instanceof Error ? e.message : 'Check-in failed', 'err');
    } finally {
      pendingKey = '';
    }
  }

  async function collectPrepaid(ev: SubmitEvent) {
    ev.preventDefault();
    if (!prepaid || payingPrepaid) return;
    payingPrepaid = true;
    try {
      const p = await recordInvoicePayment(
        prepaid.invoiceId,
        { amount: Number(prepaid.amount), payment_method: prepaidMethod, reference_number: prepaidRef.trim() || null },
        prepaidKey,
      );
      showToast(`Consultation fee collected — ${p.receipt_number}`);
      prepaid = null;
      prepaidRef = '';
      await qc.invalidateQueries({ queryKey: ['invoices'] });
      await load();
    } catch (e) {
      showToast(e instanceof Error ? e.message : 'Could not collect fee', 'err');
    } finally {
      payingPrepaid = false;
    }
  }

  async function run(fn: () => Promise<unknown>, ok: string, key = '') {
    if (pendingKey) return;
    pendingKey = key;
    try {
      await fn();
      showToast(ok);
      await load();
    } catch (e) {
      showToast(e instanceof Error ? e.message : 'Action failed', 'err');
    } finally {
      pendingKey = '';
    }
  }

  function requirePatient(inputId: string): boolean {
    if (pickedPatientId) {
      patientError = '';
      return true;
    }
    patientError = 'Pick a patient first';
    document.getElementById(inputId)?.focus();
    return false;
  }

  async function bookAppointment(ev: SubmitEvent) {
    ev.preventDefault();
    if (!requirePatient('qu-appt-patient')) return;
    await run(
      () =>
        createAppointment({
          patient_id: pickedPatientId,
          appointment_date: apptDate,
          appointment_time: apptTime || null,
          reason: apptReason || null,
        }),
      'Appointment booked',
      'book',
    );
    bookApptOpen = false;
  }

  async function walkIn() {
    if (!requirePatient('qu-walkin-patient')) return;
    await checkIn(
      () =>
        createQueueEntry({
          patient_id: pickedPatientId,
          appointment_id: null,
          department: department || null,
          priority,
        }),
      'Added to queue',
      'walkin',
      'walk-in patient',
    );
    addWalkinOpen = false;
  }

  function openTriage(entry: QueueEntryView, e: MouseEvent) {
    triageReturn = e.currentTarget as HTMLElement;
    triageId = entry.id;
    store.selectedQueueId = entry.id;
    requestAnimationFrame(() => triageHeading?.focus());
  }

  function closeTriage() {
    triageId = '';
    store.selectedQueueId = '';
    requestAnimationFrame(() => listEl?.scrollIntoView({ block: 'start' }));
  }

  // Triage (reception/nurse station): vitals against the queue
  // entry. The encounter is only created when the clinician starts
  // the visit, which adopts these readings.
  async function submitTriage(values: Record<string, unknown>) {
    if (!triageEntry || savingTriage) return;
    savingTriage = true;
    try {
      await recordTriageVitals(triageEntry.id, values);
      showToast('Triaged — ready. Next: Start encounter');
      await load();
    } catch (e) {
      showToast(e instanceof Error ? e.message : 'Triage failed', 'err');
      throw e;
    } finally {
      savingTriage = false;
    }
  }

  async function start(entry: QueueEntryView) {
    const key = `start:${entry.id}`;
    if (pendingKey) return;
    pendingKey = key;
    try {
      const encounter = await startQueue(entry.id);
      store.encounterId = encounter.id;
      showToast(`Encounter started — ${entry.patient_name}`);
      store.screen = 'consultation';
      await load();
    } catch (e) {
      showToast(e instanceof Error ? e.message : 'Start failed', 'err');
    } finally {
      pendingKey = '';
    }
  }

  async function confirmQueueRun() {
    const c = confirmQueue;
    if (!c) return;
    confirmQueue = null;
    const entry = queue.find((q) => q.id === c.id);
    const who = entry ? ` for ${entry.patient_name}` : '';
    if (c.action === 'cancel') {
      await run(() => cancelQueue(c.id), `Cancelled${who}`, `cancel:${c.id}`);
    } else {
      await run(() => noShowQueue(c.id), `Marked no-show${who}`, `noshow:${c.id}`);
    }
  }

  const isActive = (q: QueueEntryView) => q.status === 'WAITING' || q.status === 'TRIAGED' || q.status === 'CALLED';

  // Edit priority / department while a patient is still in the queue.
  let editQueueFor = $state<QueueEntryView | null>(null);
  let editQueueOpen = $state(false);
  let editPriority = $state('NORMAL');
  let editDepartment = $state('');
  let savingQueueEdit = $state(false);

  function openQueueEdit(q: QueueEntryView) {
    editQueueFor = q;
    editQueueOpen = true;
    editPriority = q.priority;
    editDepartment = q.department;
  }

  async function submitQueueEdit() {
    const q = editQueueFor;
    if (!q || savingQueueEdit) return;
    savingQueueEdit = true;
    try {
      await updateQueueEntry(q.id, { priority: editPriority, department: editDepartment });
      editQueueFor = null;
      editQueueOpen = false;
      showToast(`Updated ${who(q)}`);
      await load();
    } catch (e) {
      showToast(e instanceof Error ? e.message : 'Could not update queue entry', 'err');
    } finally {
      savingQueueEdit = false;
    }
  }
  const who = (q: QueueEntryView) => q.patient_name;
  // Everything not shown in the row lives in the name tooltip.
  const detailTip = (q: QueueEntryView) =>
    [
      q.patient_number,
      q.department || null,
      q.priority,
      q.status,
      q.chief_complaint ? `\u201c${q.chief_complaint}\u201d` : null,
      q.vitals_summary
        ? `${q.vitals_summary}${q.vitals_recorded_at ? ` \u00b7 ${fmtDate(q.vitals_recorded_at)}` : ''}`
        : null,
      q.allergies ? `Allergy: ${q.allergies}` : null,
      `Added ${fmtDate(q.created_at)}`,
    ]
      .filter(Boolean)
      .join(' \u00b7 ');
</script>

{#snippet allergyBadge(q: QueueEntryView)}
  {#if q.allergies}
    <span
      class="inline-flex items-center gap-1 rounded-full border border-danger px-1.5 py-0.5 text-[11px] font-semibold text-danger"
      title={q.allergies}
    >
      <TriangleAlert size={11} aria-hidden="true" /> Allergy<span class="sr-only">: {q.allergies}</span>
    </span>
  {/if}
{/snippet}

{#snippet priorityBadge(q: QueueEntryView)}
  {#if q.priority === 'URGENT' || q.priority === 'EMERGENCY'}
    <Badge variant={badgeVariant(q.priority)}>{q.priority}</Badge>
  {/if}
{/snippet}

{#snippet waitBar(w: { mins: number; over: boolean; pct: number })}
  <span class={`font-mono tabular-nums ${w.over ? 'font-semibold text-danger' : ''}`}>
    {w.mins}m{#if w.over} <span class="text-xs font-semibold">over {WAIT_TARGET_MIN} min</span>{/if}
  </span>
  <span class="mt-1 block h-1.5 w-16 overflow-hidden rounded bg-surface-2" aria-hidden="true">
    <span class="block h-full {w.over ? 'bg-danger' : 'bg-accent'}" style="width:{w.pct}%"></span>
  </span>
{/snippet}


{#snippet queuePanel()}
  {#if triageEntry}
    <section class="card scroll-mt-2" bind:this={detailEl}>
      <div class="sticky top-0 z-10 -mx-4 -mt-4 mb-3 flex flex-wrap items-center gap-2 border-b border-border bg-surface px-4 pt-4 pb-3">
        <Button class="min-h-11" onclick={closeTriage}><ArrowLeft size={14} aria-hidden="true" /> Queue</Button>
        <h2 id="qu-triage-heading" tabindex="-1" bind:this={triageHeading} class="font-semibold">
          {triageEntry.patient_name} <span class="muted text-sm font-normal">{triageEntry.patient_number}</span>
        </h2>
        {@render allergyBadge(triageEntry)}
        {@render priorityBadge(triageEntry)}
        <span class="ml-auto text-right">{@render waitBar(waitInfo(triageEntry))}</span>
      </div>
      <p class="muted text-sm">
        {triageEntry.department || 'General'} · {triageEntry.priority} · {triageEntry.status.replaceAll('_', ' ')}
      </p>
      {#if triageEntry.chief_complaint || triageEntry.vitals_summary}
        <p class="muted mt-1 text-sm">
          {#if triageEntry.chief_complaint}Complaint: “{triageEntry.chief_complaint}”{/if}
          {#if triageEntry.vitals_summary}
            {#if triageEntry.chief_complaint} · {/if}Latest: {triageEntry.vitals_summary}{#if triageEntry.vitals_recorded_at} · {fmtDate(triageEntry.vitals_recorded_at)}{/if}
          {/if}
        </p>
      {/if}
      {#if triageEntry.status === 'IN_PROGRESS'}
        <p class="label mt-3">Triage</p>
        <p class="muted text-sm">
          {#if triageEntry.vitals_summary}Vitals recorded at triage are shown above and handed to the clinician.{:else}No vitals were recorded for this visit.{/if}
        </p>
      {:else}
        <p class="label mt-3">Triage vitals</p>
        <div class="mt-1">
          {#key triageEntry.id}
            <VitalsForm
              idPrefix="tr"
              showComplaint
              draftKey={`triage-draft-${triageEntry.id}`}
              submitLabel="Save triage vitals"
              saving={savingTriage}
              onsubmit={submitTriage}
            />
          {/key}
        </div>
        <p class="muted mt-2 text-xs">The clinician receives these vitals when they start the encounter. Triage is optional — Start works without them.</p>
      {/if}
      {#if isActive(triageEntry)}
        {#if confirmQueue?.id === triageEntry.id}
          <div class="mt-3 rounded-lg border border-danger/50 bg-accent-soft p-2">
            <p class="text-sm font-medium">
              {confirmQueue.action === 'cancel' ? 'Cancel' : 'Mark no-show'} {who(triageEntry)}?
            </p>
            <div class="mt-2 flex gap-2">
              <Button class="min-h-10 flex-1 justify-center" autofocus onclick={() => (confirmQueue = null)}>Keep</Button>
              <Button
                class="min-h-10 flex-1 justify-center"
                variant="danger"
                loading={anyPending}
                label={`${confirmQueue.action === 'cancel' ? 'Yes, cancel visit' : 'Yes, mark no-show'} for ${who(triageEntry)}`}
                onclick={confirmQueueRun}
              >
                Yes, {confirmQueue.action === 'cancel' ? 'cancel' : 'no-show'}
              </Button>
            </div>
          </div>
        {:else}
          <div class="mt-3 flex flex-wrap gap-2">
            <Button class="min-h-10" variant="ghost" disabled={anyPending} onclick={() => openQueueEdit(triageEntry)}>Edit priority / department</Button>
            <Button class="min-h-10" variant="ghost" disabled={anyPending} onclick={() => (confirmQueue = { id: triageEntry.id, action: 'noshow' })}>Mark no-show</Button>
            <Button class="min-h-10" variant="danger" disabled={anyPending} onclick={() => (confirmQueue = { id: triageEntry.id, action: 'cancel' })}>Cancel visit</Button>
          </div>
        {/if}
      {/if}
      <div class="sticky bottom-0 z-10 -mx-4 mt-3 flex flex-wrap items-center gap-2 border-t border-border bg-surface px-4 py-3">
        {#if triageEntry.status === 'IN_PROGRESS'}
          <span class="text-sm"><strong>In encounter</strong> <span class="muted">· started, not yet closed</span></span>
          <Button variant="primary" class="ml-auto min-h-11" onclick={() => { if (triageEntry.encounter_id) { store.encounterId = triageEntry.encounter_id; store.screen = 'consultation'; } }}>Open encounter</Button>
        {:else}
          <span class="text-sm">
            {#if triageEntry.status === 'TRIAGED'}<strong>Triaged ✓</strong> <span class="muted">· next: start the encounter</span>
            {:else if triageEntry.status === 'CALLED'}<strong>Patient called</strong> <span class="muted">· next: start the encounter</span>
            {:else}<strong>Step 1: triage (optional)</strong> <span class="muted">· or start right away below</span>{/if}
          </span>
          <span class="ml-auto flex gap-2">
            {#if triageEntry.status === 'WAITING'}
              <Button class="min-h-11" loading={pendingKey === `call:${triageEntry.id}`} disabled={anyPending} label={`Call ${who(triageEntry)}`} onclick={() => run(() => callQueue(triageEntry.id), `Called ${who(triageEntry)}`, `call:${triageEntry.id}`)}>Call</Button>
            {:else if triageEntry.status === 'CALLED'}
              <Button class="min-h-11" loading={pendingKey === `call:${triageEntry.id}`} disabled={anyPending} label={`Re-call ${who(triageEntry)}`} onclick={() => run(() => callQueue(triageEntry.id), `Called ${who(triageEntry)} again`, `call:${triageEntry.id}`)}>Re-call</Button>
            {/if}
            <Button variant="primary" class="min-h-11" loading={pendingKey === `start:${triageEntry.id}`} disabled={anyPending} label={`Start encounter for ${who(triageEntry)}`} onclick={() => start(triageEntry)}>Start encounter</Button>
          </span>
        {/if}
      </div>
    </section>
  {:else}
    <section class="card" bind:this={listEl}>
      <div class="mb-3 flex flex-wrap items-center gap-2">
        <h2 class="font-semibold">Today's queue</h2>
        <span class="muted text-sm">{filteredQueue.length} shown</span>
        <span class="muted hidden text-xs lg:inline">Called first, then EMERGENCY &gt; URGENT &gt; arrival · Auto-updates</span>
        <SearchInput cell class="ml-auto w-full sm:w-64" placeholder="Search patient…" aria-label="Search queue" clearLabel="Clear queue search" bind:value={queueSearch} />
        <Button variant="primary" class="min-h-11" onclick={() => (addWalkinOpen = true)}><Plus size={14} aria-hidden="true" /> Add walk-in</Button>
      </div>
      {#if prepaid}
        <form class="mb-3 space-y-3 rounded-lg border border-warning bg-accent-soft p-3" onsubmit={collectPrepaid}>
          <p class="font-semibold">
            Collect consultation fee — {prepaid.label} · {ugx(Number(prepaid.amount) || 0)}
          </p>
          <div>
            <span class="label">Method</span>
            <SegmentedControl
              ariaLabel="Prepaid fee method"
              bind:value={prepaidMethod}
              options={[
                { value: 'CASH', label: 'Cash' },
                { value: 'MTN_MOMO', label: 'MTN MoMo' },
                { value: 'AIRTEL_MONEY', label: 'Airtel Money' },
                { value: 'BANK', label: 'Bank' },
                { value: 'CARD', label: 'Card' },
              ]}
            />
          </div>
          <div class="grid grid-cols-1 gap-2 @md:grid-cols-2">
            <Field label="Amount UGX" forId="qu-prepaid-amount" required>
              <input id="qu-prepaid-amount" class="input cell-input text-right font-mono" type="text" inputmode="numeric" required bind:value={prepaid.amount} onfocus={(e) => e.currentTarget.select()} />
            </Field>
            {#if prepaidMethod !== 'CASH'}
              <Field label="Reference" forId="qu-prepaid-ref" required hint="MoMo / bank transaction reference">
                <input id="qu-prepaid-ref" class="input cell-input" required bind:value={prepaidRef} />
              </Field>
            {/if}
          </div>
          <div class="flex flex-wrap gap-2">
            <Button variant="primary" class="min-h-11" type="submit" loading={payingPrepaid}>Collect fee</Button>
            <Button variant="ghost" class="min-h-10" type="button" onclick={() => (prepaid = null)}>Later — collect at billing</Button>
          </div>
        </form>
      {/if}
      <div class="mb-3 flex flex-wrap gap-2" role="group" aria-label="Filter queue by status">
        {#each FILTERS as f (f.value)}
          <Button class="min-h-11" variant={statusFilter === f.value ? 'primary' : 'secondary'} pressed={statusFilter === f.value} onclick={() => (statusFilter = f.value)}>
            {f.label} · {counts[f.value as keyof typeof counts]}
          </Button>
        {/each}
      </div>
      <div class="flex flex-col gap-2" aria-label="Today's queue">
        {#each filteredQueue as q (q.id)}
          {@const w = waitInfo(q)}
          <div class="flex min-h-[60px] flex-wrap items-center gap-3 rounded-lg border border-border px-4 py-2">
            <button type="button" class="min-w-0 flex-1 text-left" title={detailTip(q)} onclick={(e) => openTriage(q, e)}>
              <span class="flex flex-wrap items-center gap-2">
                <span class="truncate text-[15px] font-semibold">{q.patient_name}</span>
                {@render allergyBadge(q)}
                {@render priorityBadge(q)}
              </span>
              <span class="muted block font-mono text-xs">{q.patient_number}{#if q.department} · {q.department}{/if}</span>
              {#if q.chief_complaint}<span class="block truncate text-sm">“{q.chief_complaint}”</span>{/if}
              {#if q.vitals_summary}<span class="muted block truncate text-xs">Latest: {q.vitals_summary}{#if q.vitals_recorded_at} · {fmtDate(q.vitals_recorded_at)}{/if}</span>{/if}
            </button>
            <span class="shrink-0 text-right">{@render waitBar(w)}</span>
            {#if confirmQueue?.id === q.id}
              <div class="w-full rounded-lg border border-danger/50 bg-accent-soft p-2 sm:w-auto">
                <p class="text-sm font-medium">
                  {confirmQueue.action === 'cancel' ? 'Cancel visit' : 'Mark no-show'} for {q.patient_name}?
                </p>
                <div class="mt-2 flex gap-2">
                  <Button class="min-h-10 flex-1 justify-center" autofocus onclick={() => (confirmQueue = null)}>Keep</Button>
                  <Button
                    class="min-h-10 flex-1 justify-center"
                    variant="danger"
                    loading={anyPending}
                    label={`Yes, ${confirmQueue.action === 'cancel' ? 'cancel visit' : 'mark no-show'} for ${q.patient_name}`}
                    onclick={confirmQueueRun}
                  >
                    Yes, {confirmQueue.action === 'cancel' ? 'cancel' : 'no-show'}
                  </Button>
                </div>
              </div>
            {:else}
              <span class="flex shrink-0 flex-wrap items-center gap-1.5">
                {#if q.status === 'WAITING'}
                  <Button class="min-h-10" loading={pendingKey === `call:${q.id}`} disabled={anyPending} label={`Call ${who(q)}`} onclick={() => run(() => callQueue(q.id), `Called ${who(q)}`, `call:${q.id}`)}>Call</Button>
                {:else if q.status === 'CALLED'}
                  <Button class="min-h-10" loading={pendingKey === `call:${q.id}`} disabled={anyPending} label={`Re-call ${who(q)}`} onclick={() => run(() => callQueue(q.id), `Called ${who(q)} again`, `call:${q.id}`)}>Re-call</Button>
                {/if}
                {#if isActive(q)}
                  <Button class="min-h-10" variant="ghost" disabled={anyPending} label={`Edit priority or department for ${who(q)}`} onclick={() => openQueueEdit(q)}>Edit</Button>
                  <Button class="min-h-10" variant="ghost" disabled={anyPending} label={`Mark ${who(q)} no-show`} onclick={() => (confirmQueue = { id: q.id, action: 'noshow' })}>No-show</Button>
                  <Button class="min-h-10" variant="danger" disabled={anyPending} label={`Cancel visit for ${who(q)}`} onclick={() => (confirmQueue = { id: q.id, action: 'cancel' })}>Cancel</Button>
                {/if}
              </span>
            {/if}
          </div>
        {:else}
          {#if !loaded}
            {#each [1, 2, 3] as i (i)}
              <div class="animate-pulse rounded-lg border border-border p-3" aria-hidden="true">
                <div class="bg-surface-2 h-4 w-2/3 rounded"></div>
                <div class="bg-surface-2 mt-2 h-4 w-1/2 rounded"></div>
              </div>
            {/each}
            <span class="sr-only">Loading queue…</span>
          {:else if !queue.length}
            <p class="muted py-6 text-center text-sm">Queue is empty. Add a walk-in to get started.</p>
          {:else}
            <p class="muted py-6 text-center text-sm">No patients in this group.</p>
          {/if}
        {/each}
      </div>
    </section>
  {/if}
{/snippet}

{#snippet appointmentsPanel()}
  <section class="card">
    <div class="mb-3 flex flex-wrap items-center gap-2">
      <h2 class="font-semibold">Appointments</h2>
      <span class="muted text-sm">{filteredAppointments.length} shown</span>
      <SearchInput cell class="ml-auto w-full sm:w-64" placeholder="Search patient…" aria-label="Search appointments" clearLabel="Clear appointment search" bind:value={apptSearch} />
      <Button variant="primary" class="min-h-11" onclick={() => (bookApptOpen = true)}><Plus size={14} aria-hidden="true" /> Book appointment</Button>
    </div>
    <div class="mb-3">
      <SegmentedControl ariaLabel="Appointment filter" bind:value={apptFilter} options={[{ value: 'upcoming', label: 'Upcoming' }, { value: 'past', label: 'Past' }, { value: 'all', label: 'All' }]} />
    </div>
    <div class="flex flex-col gap-2" aria-label="Appointments">
      {#each filteredAppointments as a (a.id)}
        <div class="flex min-h-[60px] flex-wrap items-center gap-3 rounded-lg border border-border px-4 py-2">
          <div class="min-w-0 flex-1">
            <span class="flex flex-wrap items-center gap-2">
              <span class="font-mono font-semibold">{a.appointment_date}{a.appointment_time ? ` ${a.appointment_time}` : ''}</span>
              <Badge variant={badgeVariant(a.status)}>{a.status}</Badge>
            </span>
            <span class="block truncate text-[15px] font-semibold">{a.patient_name} <span class="muted font-mono text-xs">{a.patient_number}</span></span>
            {#if a.reason}<span class="muted block truncate text-sm">{a.reason}</span>{/if}
          </div>
          {#if a.status === 'BOOKED'}
            {#if confirmApptId === a.id}
              <div class="w-full rounded-lg border border-danger/50 bg-accent-soft p-2 sm:w-auto">
                <p class="text-sm font-medium">Cancel appointment for {a.patient_name}?</p>
                <div class="mt-2 flex gap-2">
                  <Button class="min-h-10 flex-1 justify-center" autofocus onclick={() => (confirmApptId = '')}>Keep</Button>
                  <Button
                    class="min-h-10 flex-1 justify-center"
                    variant="danger"
                    loading={pendingKey === `appt-cancel:${a.id}`}
                    label={`Yes, cancel appointment for ${a.patient_name}`}
                    onclick={() => { confirmApptId = ''; void run(() => cancelAppointment(a.id), `Cancelled for ${a.patient_name}`, `appt-cancel:${a.id}`); }}
                  >
                    Yes, cancel
                  </Button>
                </div>
              </div>
            {:else}
              <span class="flex shrink-0 gap-2">
                <Button variant="primary" class="min-h-10" loading={pendingKey === `appt-checkin:${a.id}`} disabled={anyPending} label={`Check in ${a.patient_name}`} onclick={() => checkIn(() => checkInAppointment(a.id), `Checked in ${a.patient_name}`, `appt-checkin:${a.id}`, a.patient_name)}>Check in</Button>
                <Button variant="danger" class="min-h-10" disabled={anyPending} label={`Cancel appointment for ${a.patient_name}`} onclick={() => (confirmApptId = a.id)}>Cancel</Button>
              </span>
            {/if}
          {/if}
        </div>
      {:else}
        {#if !loaded}
          <p class="muted py-6 text-center text-sm">Loading appointments…</p>
        {:else}
          <p class="muted py-6 text-center text-sm">No appointments match this view.</p>
        {/if}
      {/each}
    </div>
  </section>
{/snippet}

{#if store.patient}
  <div class="card mb-4 flex flex-wrap items-center gap-2">
    <p class="text-sm">
      <span class="font-semibold">{store.patient.first_name} {store.patient.last_name}</span> <span class="muted font-mono text-xs">{store.patient.patient_number}</span>
      {#if pickedPatientId === store.patient.id}
        <span class="font-semibold text-success">— in use below</span>
      {:else}
        <span class="muted">— selected from Patients</span>
      {/if}
    </p>
    {#if pickedPatientId === store.patient.id}
      <Button variant="ghost" size="sm" class="ml-auto" onclick={() => { pickedPatientId = ''; selectPatient(null); pickerEpoch++; }}>Clear</Button>
    {:else}
      <Button size="sm" class="ml-auto" onclick={() => { pickedPatientId = store.patient!.id; pickerEpoch++; showToast('Patient set for walk-in & booking'); }}>Use for walk-in & booking</Button>
    {/if}
  </div>
{/if}

{#snippet walkinFooter(requestClose: () => void)}
  <div class="flex justify-end gap-2">
    <Button type="button" class="min-h-11" onclick={requestClose}>Cancel</Button>
    <Button variant="primary" class="min-h-11" loading={pendingKey === 'walkin'} disabled={anyPending} onclick={() => void walkIn()}><Plus size={14} aria-hidden="true" /> Add to queue</Button>
  </div>
{/snippet}

{#snippet bookApptFooter(requestClose: () => void)}
  <div class="flex justify-end gap-2">
    <Button type="button" class="min-h-11" onclick={requestClose}>Cancel</Button>
    <Button variant="primary" class="min-h-11" type="submit" form="qu-book-form" loading={pendingKey === 'book'} disabled={anyPending}>Book appointment</Button>
  </div>
{/snippet}

<Dialog bind:open={addWalkinOpen} placement="right" title="Add walk-in" footer={walkinFooter} dirty={pickedPatientId !== ''}>
  <div class="space-y-3">
    {#key pickerEpoch}
      <PatientPicker
        inputId="qu-walkin-patient"
        initial={store.patient}
        onselect={(p) => {
          pickedPatientId = p.id;
          patientError = '';
          selectPatient(p);
        }}
        onclear={() => { pickedPatientId = ''; patientError = ''; selectPatient(null); }}
      />
    {/key}
    {#if patientError}
      <p class="flex items-center gap-1 text-sm text-danger" role="alert">
        <TriangleAlert size={14} aria-hidden="true" />{patientError}
      </p>
    {/if}
    <Field label="Department" forId="qu-department">
      <input id="qu-department" class="input" list="qu-dept-list" bind:value={department} placeholder="General, Dental…" onkeydown={(e) => { if (e.key === 'Enter') { e.preventDefault(); void walkIn(); } }} />
      <span class="mt-1 flex flex-wrap gap-1">
        {#each ['General', 'Dental', 'Outpatient'] as d (d)}
          <button type="button" aria-pressed={department === d} class="min-h-9 rounded-full border border-border px-3 text-xs {department === d ? 'border-accent bg-accent text-accent-ink' : ''}" onclick={() => (department = d)}>{d}</button>
        {/each}
      </span>
    </Field>
    <datalist id="qu-dept-list">
      {#each ['General', 'Dental', 'Outpatient'] as d (d)}<option value={d}></option>{/each}
    </datalist>
    <Field label="Priority">
      <SegmentedControl ariaLabel="Priority" bind:value={priority} options={[
        { value: 'NORMAL', label: 'Normal' },
        { value: 'URGENT', label: 'Urgent' },
        { value: 'EMERGENCY', label: 'Emergency' },
      ]} />
    </Field>
  </div>
</Dialog>

<Dialog bind:open={bookApptOpen} placement="right" title="Book appointment" footer={bookApptFooter} dirty={pickedPatientId !== ''}>
  <form id="qu-book-form" class="space-y-3" onsubmit={bookAppointment}>
    {#key pickerEpoch}
      <PatientPicker
        inputId="qu-appt-patient"
        initial={store.patient}
        onselect={(p) => {
          pickedPatientId = p.id;
          patientError = '';
          selectPatient(p);
        }}
        onclear={() => { pickedPatientId = ''; patientError = ''; selectPatient(null); }}
      />
    {/key}
    {#if patientError}
      <p class="flex items-center gap-1 text-sm text-danger" role="alert">
        <TriangleAlert size={14} aria-hidden="true" />{patientError}
      </p>
    {/if}
    <div class="grid grid-cols-1 gap-2 @sm:grid-cols-2">
      <Field label="Date"><DatePicker bind:value={apptDate} label="Appointment date" /></Field>
      <Field label="Time">
        <div class="flex gap-2">
          <NativeSelect ariaLabel="Appointment hour" placeholder="--" options={HOURS} value={apptHour} onchange={(v) => setApptTime(v, apptMinute)} />
          <NativeSelect ariaLabel="Appointment minute" placeholder="--" options={MINUTES} value={apptMinute} onchange={(v) => setApptTime(apptHour, v)} />
        </div>
      </Field>
    </div>
    <Field label="Reason" forId="qu-reason">
      <input id="qu-reason" class="input" list="qu-appt-reason-list" bind:value={apptReason} />
      <span class="mt-1 flex flex-wrap gap-1">
        {#each ['Follow-up', 'Review results', 'Medication refill', 'Consultation', 'Vaccination', 'Antenatal visit'] as r (r)}
          <button type="button" aria-pressed={apptReason === r} class="min-h-9 rounded-full border border-border px-3 text-xs {apptReason === r ? 'border-accent bg-accent text-accent-ink' : ''}" onclick={() => (apptReason = r)}>{r}</button>
        {/each}
      </span>
    </Field>
    <datalist id="qu-appt-reason-list">
      {#each ['Follow-up', 'Review results', 'Medication refill', 'Consultation', 'Vaccination', 'Antenatal visit'] as r (r)}<option value={r}></option>{/each}
    </datalist>
  </form>
</Dialog>

{#snippet queueEditFooter(requestClose: () => void)}
  <div class="flex justify-end gap-2">
    <Button onclick={requestClose}>Cancel</Button>
    <Button variant="primary" loading={savingQueueEdit} onclick={() => void submitQueueEdit()}>Save changes</Button>
  </div>
{/snippet}

<Dialog bind:open={editQueueOpen} title={editQueueFor ? `Edit queue entry — ${who(editQueueFor)}` : 'Edit queue entry'} footer={queueEditFooter}>
  <div class="space-y-3">
    <div>
      <span class="label">Priority</span>
      <SegmentedControl
        ariaLabel="Queue priority"
        bind:value={editPriority}
        options={[
          { value: 'NORMAL', label: 'Normal' },
          { value: 'URGENT', label: 'Urgent' },
          { value: 'EMERGENCY', label: 'Emergency' },
        ]}
      />
    </div>
    <Field label="Department" forId="qu-edit-department">
      <input id="qu-edit-department" class="input cell-input" list="qu-dept-list" maxlength="80" bind:value={editDepartment} placeholder="General, Dental…" />
    </Field>
  </div>
</Dialog>

<Tabs bind:value={tab} tabs={[{ value: 'queue', label: 'Queue' }, { value: 'appointments', label: 'Appointments' }]} panels={{ queue: queuePanel, appointments: appointmentsPanel }} />
