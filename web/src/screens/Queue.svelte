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
  import { createQuery, useQueryClient } from '@tanstack/svelte-query';
  import { Plus, TriangleAlert } from 'lucide-svelte';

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
  const FILTERS = [
    { value: 'ALL', label: 'All' },
    { value: 'WAITING', label: 'Waiting' },
    { value: 'TRIAGED', label: 'Triaged' },
    { value: 'CALLED', label: 'Called' },
    { value: 'URGENT', label: 'Urgent/ER' },
  ];
  const counts = $derived({
    ALL: queue.length,
    WAITING: queue.filter((q) => q.status === 'WAITING').length,
    TRIAGED: queue.filter((q) => q.status === 'TRIAGED').length,
    CALLED: queue.filter((q) => q.status === 'CALLED').length,
    URGENT: queue.filter((q) => q.priority === 'URGENT' || q.priority === 'EMERGENCY').length,
  });
  const filteredQueue = $derived(
    statusFilter === 'ALL'
      ? queue
      : statusFilter === 'URGENT'
        ? queue.filter((q) => q.priority === 'URGENT' || q.priority === 'EMERGENCY')
        : queue.filter((q) => q.status === statusFilter),
  );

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
  const triageEntry = $derived(queue.find((q) => q.id === triageId) ?? null);
  let triageHeading = $state<HTMLHeadingElement | null>(null);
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
        { amount: Number(prepaid.amount), payment_method: prepaidMethod, reference_number: null },
        prepaidKey,
      );
      showToast(`Consultation fee collected — ${p.receipt_number}`);
      prepaid = null;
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
  }

  function openTriage(entry: QueueEntryView, e: MouseEvent) {
    triageReturn = e.currentTarget as HTMLElement;
    triageId = entry.id;
    requestAnimationFrame(() => triageHeading?.focus());
  }

  function restoreTriageFocus() {
    requestAnimationFrame(() => {
      if (triageReturn && document.contains(triageReturn)) triageReturn.focus();
    });
  }

  function closeTriage() {
    triageId = '';
    restoreTriageFocus();
  }

  // Triage (reception/nurse station): vitals against the queue
  // entry. The encounter is only created when the clinician starts
  // the visit, which adopts these readings.
  async function submitTriage(values: Record<string, unknown>) {
    if (!triageEntry || savingTriage) return;
    savingTriage = true;
    try {
      await recordTriageVitals(triageEntry.id, values);
      showToast('Triaged — ready for clinician');
      triageId = '';
      await load();
      restoreTriageFocus();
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

{#snippet queueActions(q: QueueEntryView)}
  {#if confirmQueue?.id === q.id}
    <div class="rounded-lg border border-danger/50 bg-accent-soft p-2">
      <p class="text-sm font-medium">
        {confirmQueue.action === 'cancel' ? 'Cancel' : 'Mark no-show'} {who(q)}?
      </p>
      <div class="mt-2 flex gap-2">
        <Button size="sm" class="flex-1 justify-center" autofocus onclick={() => (confirmQueue = null)}>Keep</Button>
        <Button
          size="sm"
          variant="danger"
          class="flex-1 justify-center"
          loading={anyPending}
          label={`${confirmQueue.action === 'cancel' ? 'Yes, cancel visit' : 'Yes, mark no-show'} for ${who(q)}`}
          onclick={confirmQueueRun}
        >
          Yes, {confirmQueue.action === 'cancel' ? 'cancel' : 'no-show'}
        </Button>
      </div>
    </div>
  {:else if isActive(q)}
    <div class="flex flex-row flex-wrap items-center gap-2">
      {#if q.status === 'WAITING'}
        <Button
          size="sm"
          loading={pendingKey === `call:${q.id}`}
          disabled={anyPending}
          label={`Call ${who(q)}`}
          onclick={() => run(() => callQueue(q.id), `Called ${who(q)}`, `call:${q.id}`)}
        >
          Call
        </Button>
      {/if}
      {#if q.status === 'WAITING' || q.status === 'TRIAGED'}
        <Button
          size="sm"
          disabled={anyPending}
          label={`${q.status === 'TRIAGED' ? 'Re-triage' : 'Triage'} ${who(q)}`}
          onclick={(e) => openTriage(q, e)}
        >
          {q.status === 'TRIAGED' ? 'Re-triage' : 'Triage'}
        </Button>
      {/if}
      <Button
        size="sm"
        variant="primary"
        loading={pendingKey === `start:${q.id}`}
        disabled={anyPending}
        label={`Start encounter for ${who(q)}`}
        onclick={() => start(q)}
      >
        Start
      </Button>
      <Button
        size="sm"
        disabled={anyPending}
        label={`Mark no-show for ${who(q)}`}
        onclick={() => (confirmQueue = { id: q.id, action: 'noshow' })}
      >
        No-show
      </Button>
      <Button
        size="sm"
        variant="danger"
        disabled={anyPending}
        label={`Cancel visit for ${who(q)}`}
        onclick={() => (confirmQueue = { id: q.id, action: 'cancel' })}
      >
        Cancel
      </Button>
    </div>
  {:else if q.status === 'IN_PROGRESS'}
    <div class="flex flex-row flex-wrap items-center gap-2">
      <span class="muted text-sm">In encounter — started, not yet closed</span>
      <Button size="sm" variant="primary" label={`Open encounter for ${who(q)}`} onclick={() => { if (q.encounter_id) { store.encounterId = q.encounter_id; store.screen = 'consultation'; } }}>Open encounter</Button>
    </div>
  {:else}
    <span class="muted text-sm">—</span>
  {/if}
{/snippet}

{#snippet queuePanel()}
  <div class="grid items-start gap-4 @4xl:grid-cols-[minmax(0,1fr)_360px]">
    <section class="card min-w-0">
      <div class="mb-1 flex flex-wrap items-baseline gap-x-3 gap-y-1">
        <h2 class="font-semibold">Today's queue</h2>
        <span class="muted text-xs">Called first, then EMERGENCY &gt; URGENT &gt; arrival</span>
        <span class="muted ml-auto text-xs">Auto-updates</span>
      </div>
      {#if prepaid}
        <form class="mb-3 rounded-lg border border-warning bg-accent-soft p-3" onsubmit={collectPrepaid}>
          <p class="font-semibold">
            Collect consultation fee — {prepaid.label} · {ugx(Number(prepaid.amount) || 0)}
          </p>
          <div class="mt-2 flex flex-wrap items-end gap-2">
            <Field label="Amount UGX" forId="qu-prepaid-amount" required>
              <input id="qu-prepaid-amount" class="input" type="text" inputmode="numeric" required bind:value={prepaid.amount} />
            </Field>
            <div>
              <span class="label">Method</span>
              <SegmentedControl
                ariaLabel="Prepaid fee method"
                size="sm"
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
            <Button variant="primary" type="submit" loading={payingPrepaid}>Collect fee</Button>
            <Button variant="ghost" type="button" onclick={() => (prepaid = null)}>Later — collect at billing</Button>
          </div>
        </form>
      {/if}
      <div class="mb-3 flex flex-wrap gap-2" role="group" aria-label="Filter queue by status">
        {#each FILTERS as f (f.value)}
          <Button size="sm" variant={statusFilter === f.value ? 'primary' : 'secondary'} pressed={statusFilter === f.value} onclick={() => (statusFilter = f.value)}>
            {f.label} · {counts[f.value as keyof typeof counts]}
          </Button>
        {/each}
      </div>

      <!-- Mobile: one card per patient, full-width action groups -->
      <div class="flex flex-col gap-3 md:hidden">
        {#each filteredQueue as q (q.id)}
          {@const w = waitInfo(q)}
          <article class="rounded-lg border border-border p-3">
            <div class="flex flex-wrap items-center gap-2">
              <span class="font-semibold" title={detailTip(q)} aria-label={`${q.patient_name}. ${detailTip(q)}`}>
                {q.patient_name}
              </span>
              {@render allergyBadge(q)}
              {@render priorityBadge(q)}
              <span class="ml-auto text-right">{@render waitBar(w)}</span>
            </div>
            <div class="mt-3">{@render queueActions(q)}</div>
          </article>
        {:else}
          {#if !loaded}
            {#each [1, 2, 3] as i (i)}
              <div class="animate-pulse rounded-lg border border-border p-3" aria-hidden="true">
                <div class="bg-surface-2 h-4 w-2/3 rounded"></div>
                <div class="bg-surface-2 mt-2 h-4 w-1/2 rounded"></div>
                <div class="bg-surface-2 mt-3 h-10 rounded"></div>
              </div>
            {/each}
            <span class="sr-only">Loading queue…</span>
          {:else if !queue.length}
            <p class="muted">Queue is empty. Add a walk-in to get started.</p>
          {:else}
            <p class="muted">No patients in this group.</p>
          {/if}
        {/each}
      </div>

      <!-- Desktop/tablet: table -->
      <div class="hidden overflow-x-auto md:block">
        <table class="tbl">
          <thead>
            <tr>
              <th scope="col">Patient</th>
              <th scope="col">Wait</th>
              <th scope="col"><span class="sr-only">Actions</span></th>
            </tr>
          </thead>
          <tbody>
            {#if !loaded}
              {#each [1, 2, 3] as i (i)}
                <tr aria-hidden="true">
                  <td colspan="3">
                    <div class="animate-pulse bg-surface-2 h-4 w-full rounded"></div>
                  </td>
                </tr>
              {/each}
              <tr class="sr-only"><td colspan="3">Loading queue…</td></tr>
            {:else}
              {#each filteredQueue as q (q.id)}
                {@const w = waitInfo(q)}
                <tr>
                  <td>
                    <span class="font-semibold" title={detailTip(q)} aria-label={`${q.patient_name}. ${detailTip(q)}`}>
                      {q.patient_name}
                    </span>
                    {@render allergyBadge(q)}
                    {@render priorityBadge(q)}
                  </td>
                  <td>{@render waitBar(w)}</td>
                  <td class="w-[320px]">{@render queueActions(q)}</td>
                </tr>
              {:else}
                <tr>
                  <td colspan="3" class="muted">
                    {!queue.length ? 'Queue is empty. Add a walk-in to get started.' : 'No patients in this group.'}
                  </td>
                </tr>
              {/each}
            {/if}
          </tbody>
        </table>
      </div>
    </section>

    <div class="flex flex-col gap-4 @4xl:sticky @4xl:top-4">
      {#if triageEntry}
        <section class="card" aria-labelledby="qu-triage-heading">
          <div class="flex flex-wrap items-center gap-2">
            <h2 id="qu-triage-heading" tabindex="-1" bind:this={triageHeading} class="font-semibold">
              Triage — {triageEntry.patient_name} <span class="muted text-sm font-normal">{triageEntry.patient_number}</span>
            </h2>
            {@render allergyBadge(triageEntry)}
            <Button variant="ghost" size="sm" class="ml-auto" label="Close triage panel" onclick={closeTriage}>Close</Button>
          </div>
          <p class="muted mt-1 text-sm">
            {triageEntry.department || '—'} · {triageEntry.priority} · {triageEntry.status}
          </p>
          {#if triageEntry.chief_complaint || triageEntry.vitals_summary}
            <p class="muted mt-1 text-sm">
              {#if triageEntry.chief_complaint}Complaint: “{triageEntry.chief_complaint}”{/if}
              {#if triageEntry.vitals_summary}
                {#if triageEntry.chief_complaint} · {/if}Latest: {triageEntry.vitals_summary}{#if triageEntry.vitals_recorded_at} · {fmtDate(triageEntry.vitals_recorded_at)}{/if}
              {/if}
            </p>
          {/if}
          <div class="mt-3">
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
        </section>
      {:else}
        <section class="card h-fit" aria-labelledby="qu-add-heading">
          <h2 id="qu-add-heading" class="mb-3 font-semibold">Add walk-in</h2>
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
            <p class="mt-1 flex items-center gap-1 text-sm text-danger" role="alert">
              <TriangleAlert size={13} aria-hidden="true" />{patientError}
            </p>
          {/if}
          <div class="mt-3 grid grid-cols-1 @sm:grid-cols-2 gap-2">
            <Field label="Department" forId="qu-department"><input id="qu-department" class="input" list="qu-dept-list" bind:value={department} placeholder="General, Dental…" onkeydown={(e) => { if (e.key === 'Enter') { e.preventDefault(); void walkIn(); } }} /></Field>
            <datalist id="qu-dept-list">
              {#each ['General', 'Dental', 'Outpatient'] as d (d)}<option value={d}></option>{/each}
            </datalist>
            <Field label="Priority">
              <SegmentedControl ariaLabel="Priority" size="sm" bind:value={priority} options={[
                { value: 'NORMAL', label: 'Normal' },
                { value: 'URGENT', label: 'Urgent' },
                { value: 'EMERGENCY', label: 'Emergency' },
              ]} />
            </Field>
          </div>
          <Button variant="primary" class="mt-3 w-full justify-center" loading={pendingKey === 'walkin'} disabled={anyPending} onclick={walkIn}>
            <Plus size={14} aria-hidden="true" /> Add to queue
          </Button>
        </section>
      {/if}
    </div>
  </div>
{/snippet}

{#snippet appointmentsPanel()}
  <div class="grid gap-4 @4xl:grid-cols-2">
    <section class="card h-fit">
      <h2 class="mb-3 font-semibold">Book appointment</h2>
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
        <p class="mt-1 flex items-center gap-1 text-sm text-danger" role="alert">
          <TriangleAlert size={13} aria-hidden="true" />{patientError}
        </p>
      {/if}
      <form class="mt-3" onsubmit={bookAppointment}>
        <div class="grid grid-cols-1 @sm:grid-cols-2 gap-2">
          <Field label="Date"><DatePicker bind:value={apptDate} label="Appointment date" /></Field>
          <Field label="Time">
            <div class="flex gap-2">
              <NativeSelect ariaLabel="Appointment hour" placeholder="--" options={HOURS} value={apptHour} onchange={(v) => setApptTime(v, apptMinute)} />
              <NativeSelect ariaLabel="Appointment minute" placeholder="--" options={MINUTES} value={apptMinute} onchange={(v) => setApptTime(apptHour, v)} />
            </div>
          </Field>
        </div>
        <Field label="Reason" forId="qu-reason" class="mt-2"><input id="qu-reason" class="input" list="qu-appt-reason-list" bind:value={apptReason} /></Field>
        <datalist id="qu-appt-reason-list">
          {#each ['Follow-up', 'Review results', 'Medication refill', 'Consultation', 'Vaccination', 'Antenatal visit'] as r (r)}<option value={r}></option>{/each}
        </datalist>
        <Button type="submit" variant="primary" class="mt-3" loading={pendingKey === 'book'} disabled={anyPending}>Book</Button>
      </form>
    </section>

    <section class="card">
      <h2 class="mb-3 font-semibold">Appointments</h2>
      <div class="overflow-x-auto">
        <table class="tbl">
          <thead>
            <tr><th scope="col">Date</th><th scope="col">Patient</th><th scope="col">Status</th><th scope="col"><span class="sr-only">Actions</span></th></tr>
          </thead>
          <tbody>
            {#if !loaded}
              <tr aria-hidden="true"><td colspan="4"><div class="animate-pulse bg-surface-2 h-4 w-full rounded"></div></td></tr>
              <tr class="sr-only"><td colspan="4">Loading appointments…</td></tr>
            {:else}
              {#each appointments as a (a.id)}
                <tr>
                  <td>{a.appointment_date} {a.appointment_time ?? ''}</td>
                  <td><span class="font-medium">{a.patient_name}</span> <span class="muted font-mono text-xs" title={a.patient_number}>{a.patient_number}</span>{#if a.reason}<br /><span class="muted">{a.reason}</span>{/if}</td>
                  <td><Badge variant={badgeVariant(a.status)}>{a.status}</Badge></td>
                  <td class="w-[176px]">
                    {#if a.status === 'BOOKED'}
                      {#if confirmApptId === a.id}
                        <div class="rounded-lg border border-danger/50 bg-accent-soft p-2">
                          <p class="text-sm font-medium">Cancel appointment for {a.patient_name}?</p>
                          <div class="mt-2 flex gap-2">
                            <Button size="sm" class="flex-1 justify-center" autofocus onclick={() => (confirmApptId = '')}>Keep</Button>
                            <Button
                              size="sm"
                              variant="danger"
                              class="flex-1 justify-center"
                              loading={pendingKey === `appt-cancel:${a.id}`}
                              label={`Yes, cancel appointment for ${a.patient_name}`}
                              onclick={() => { confirmApptId = ''; void run(() => cancelAppointment(a.id), `Cancelled for ${a.patient_name}`, `appt-cancel:${a.id}`); }}
                            >
                              Yes, cancel
                            </Button>
                          </div>
                        </div>
                      {:else}
                        <div class="flex flex-row gap-2">
                          <Button
                            size="sm"
                            variant="primary"
                            class="flex-1 justify-center"
                            loading={pendingKey === `appt-checkin:${a.id}`}
                            disabled={anyPending}
                            label={`Check in ${a.patient_name}`}
                            onclick={() => checkIn(() => checkInAppointment(a.id), `Checked in ${a.patient_name}`, `appt-checkin:${a.id}`, a.patient_name)}
                          >
                            Check in
                          </Button>
                          <Button
                            size="sm"
                            variant="danger"
                            class="flex-1 justify-center"
                            disabled={anyPending}
                            label={`Cancel appointment for ${a.patient_name}`}
                            onclick={() => (confirmApptId = a.id)}
                          >
                            Cancel
                          </Button>
                        </div>
                      {/if}
                    {/if}
                  </td>
                </tr>
              {:else}
                <tr><td colspan="4" class="muted">No appointments.</td></tr>
              {/each}
            {/if}
          </tbody>
        </table>
      </div>
    </section>
  </div>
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

<Tabs bind:value={tab} tabs={[{ value: 'queue', label: 'Queue' }, { value: 'appointments', label: 'Appointments' }]} panels={{ queue: queuePanel, appointments: appointmentsPanel }} />
