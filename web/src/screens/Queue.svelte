<script lang="ts">
  import { Card } from '../lib/components/ui/card/index.js';
  import { Label } from '../lib/components/ui/label/index.js';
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
    getTriageVitals,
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
  import { Button } from '../lib/components/ui/button/index.js';
  import Field from '../lib/components/ui/Field.svelte';
  import * as Tabs from '../lib/components/ui/tabs/index.js';
  import DatePicker from '../lib/components/ui/DatePicker.svelte';
  import { badgeVariant } from '../lib/statusBadge.js';
import { Badge } from '../lib/components/ui/badge/index.js';
  import * as ToggleGroup from '../lib/components/ui/toggle-group/index.js';
  import VitalsForm from '../lib/components/VitalsForm.svelte';
  import { roleCan, selectPatient, showToast, store } from '../lib/store.svelte';
  import { Input } from '../lib/components/ui/input/index.js';
  let searchRef = $state<HTMLInputElement | null>(null);
  let searchRef2 = $state<HTMLInputElement | null>(null);
  import { createQuery, useQueryClient } from '@tanstack/svelte-query';
  import { ChevronRight, MoreHorizontal, Plus, TriangleAlert, LoaderCircle, X } from '@lucide/svelte';
  import * as Dialog from '../lib/components/ui/dialog/index.js';
  import * as Sheet from '../lib/components/ui/sheet/index.js';
  import * as AlertDialog from '../lib/components/ui/alert-dialog/index.js';
  import { focusFirstField } from '../lib/utils.js';
  let discardWalkin = $state(false);
  let discardAppt = $state(false);
  import * as DropdownMenu from '../lib/components/ui/dropdown-menu/index.js';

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
  const ACTIVE_QUEUE_STATUSES = ['WAITING', 'TRIAGED', 'CALLED', 'IN_PROGRESS'];
  // The shell's selected patient is the single source of truth for the
  // walk-in and booking dialogs — no second "pickedPatientId" to fall out of sync.
  const pickedPatientId = $derived(store.patient?.id ?? '');
  const existingQueueEntry = $derived(
    pickedPatientId
      ? (queue.find((q) => q.patient_id === pickedPatientId && ACTIVE_QUEUE_STATUSES.includes(q.status)) ?? null)
      : null,
  );
  const canOpenConsultation = $derived(roleCan(store.user?.role, 'consultation'));
  const canCollectPayment = $derived(roleCan(store.user?.role, 'billing'));
  let patientError = $state('');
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
  let department = $state('General');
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
  // Saved vitals for this visit: populate the form so readings stay visible
  // and can be corrected instead of looking empty after each save.
  const triageVitalsQuery = createQuery(() => ({
    queryKey: ['triage-vitals', triageId],
    queryFn: () => getTriageVitals(triageId),
    enabled: !!triageId,
  }));
  let triageHeading = $state<HTMLElement | null>(null);
  let addWalkinOpen = $state(false);
  let bookApptOpen = $state(false);
  // Patients / sidebar can hand a selected patient straight to Add walk-in.
  $effect(() => {
    if (store.walkinOpen) {
      addWalkinOpen = true;
      store.walkinOpen = false;
    }
  });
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
  let showPrepaidForm = $state(false);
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
      showPrepaidForm = false;
      if (entry.encounter_id && modeQuery.data?.billing_mode !== 'checkout') {
        const bill = await getEncounterBill(entry.encounter_id).catch(() => null);
        if (bill && bill.balance > 0 && !bill.invoice.billing_account_id) {
          prepaid = { invoiceId: bill.invoice.id, amount: String(bill.balance), label };
          showPrepaidForm = false;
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

  let collectOpen = $state(false);
  let collectTarget = $state<{ invoiceId: string; amount: string; label: string } | null>(null);

  function openCollectPayment(q: QueueEntryView) {
    if (!q.invoice_id || (q.invoice_balance ?? 0) <= 0) return;
    collectTarget = {
      invoiceId: q.invoice_id,
      amount: String(q.invoice_balance),
      label: q.patient_name,
    };
    prepaidMethod = 'CASH';
    prepaidRef = '';
    prepaidKey = uuid();
    collectOpen = true;
  }

  async function submitPaymentFor(target: { invoiceId: string; amount: string; label: string } | null, onDone: () => void, toastPrefix: string) {
    if (!target || payingPrepaid) return;
    payingPrepaid = true;
    try {
      const p = await recordInvoicePayment(
        target.invoiceId,
        { amount: Number(target.amount), payment_method: prepaidMethod, reference_number: prepaidRef.trim() || null },
        prepaidKey,
      );
      showToast(`${toastPrefix} — ${p.receipt_number}`);
      prepaidRef = '';
      onDone();
      await qc.invalidateQueries({ queryKey: ['invoices'] });
      await load();
    } catch (e) {
      showToast(e instanceof Error ? e.message : 'Could not collect payment', 'err');
    } finally {
      payingPrepaid = false;
    }
  }

  function collectPrepaid(ev: SubmitEvent) {
    ev.preventDefault();
    void submitPaymentFor(prepaid, () => { prepaid = null; }, 'Consultation fee collected');
  }

  function collectQueuePayment(ev: SubmitEvent) {
    ev.preventDefault();
    void submitPaymentFor(collectTarget, () => { collectOpen = false; collectTarget = null; }, 'Payment collected');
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
    if (store.patient) {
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

  function openExistingQueueEntry() {
    if (!existingQueueEntry) return;
    const id = existingQueueEntry.id;
    addWalkinOpen = false;
    triageId = id;
    store.selectedQueueId = id;
    requestAnimationFrame(() => triageHeading?.focus());
  }

  async function walkIn() {
    if (!requirePatient('qu-walkin-patient')) return;
    if (existingQueueEntry) {
      patientError = `${store.patient?.first_name ?? 'This patient'} is already in today's queue (${existingQueueEntry.status.replaceAll('_', ' ')}).`;
      return;
    }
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
    if (savingTriage) return;
    triageId = '';
    store.selectedQueueId = '';
    const back = triageReturn;
    requestAnimationFrame(() => back?.focus());
  }

  // Triage (reception/nurse station): vitals against the queue
  // entry. The encounter is only created when the clinician starts
  // the visit, which adopts these readings.
  async function submitTriage(values: Record<string, unknown>) {
    if (!triageEntry || savingTriage) return;
    if (!canRecordVitals(triageEntry)) {
      showToast('This visit is closed — vitals can no longer be edited', 'err');
      return;
    }
    savingTriage = true;
    try {
      const saved = await recordTriageVitals(triageEntry.id, values);
      showToast(
        saved.encounter_id
          ? 'Vitals recorded — the clinician sees them now'
          : canOpenConsultation
            ? 'Triage saved — ready. Next: Start encounter'
            : 'Triage saved — ready for the clinician',
      );
      await qc.invalidateQueries({ queryKey: ['triage-vitals', triageEntry.id] });
      await load();
    } catch (e) {
      showToast(e instanceof Error ? e.message : 'Triage failed', 'err');
      throw e;
    } finally {
      savingTriage = false;
    }
  }

  async function start(entry: QueueEntryView) {
    if (!canOpenConsultation) return;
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
  // Vitals stay recordable for reception/nurse after the encounter
  // starts, until the visit is closed (entry leaves today's list).
  const canRecordVitals = (q: QueueEntryView) => isActive(q) || q.status === 'IN_PROGRESS';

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
      'Click to open triage details',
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
      class="inline-flex items-center gap-1 rounded-full border border-destructive px-1.5 py-0.5 text-[11px] font-semibold text-destructive"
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
  <span class={`font-mono tabular-nums ${w.over ? 'font-semibold text-destructive' : ''}`}>
    {w.mins}m{#if w.over} <span class="text-xs font-semibold">over {WAIT_TARGET_MIN} min</span>{/if}
  </span>
  <span class="mt-1 block h-1.5 w-16 overflow-hidden rounded bg-secondary" aria-hidden="true">
    <span class="block h-full {w.over ? 'bg-destructive' : 'bg-primary'}" style="width:{w.pct}%"></span>
  </span>
{/snippet}


{#snippet queuePanel()}
    <Card class="gap-0 p-4">
      <div class="mb-3 flex flex-wrap items-center gap-2">
        <h2 class="font-semibold">Today's queue</h2>
        <span class="text-muted-foreground text-sm">{filteredQueue.length} shown</span>
        <span class="text-muted-foreground hidden text-xs lg:inline">Called first, then EMERGENCY &gt; URGENT &gt; arrival · Auto-updates</span>
        <div class="relative ml-auto flex w-full items-center sm:w-64">
          <Input bind:ref={searchRef} bind:value={queueSearch} class="min-h-8 pr-8" placeholder="Search patient…" aria-label="Search queue" />
          {#if queueSearch}
            <button type="button" class="absolute right-1 flex h-7 w-7 items-center justify-center rounded-md text-muted-foreground hover:bg-accent hover:text-foreground" aria-label="Clear queue search" title="Clear queue search" onclick={() => { queueSearch = ''; searchRef?.focus(); }}>
              <X size={14} aria-hidden="true" />
            </button>
          {/if}
        </div>
        <Button variant="default" class="min-h-8" onclick={() => (addWalkinOpen = true)}><Plus size={14} aria-hidden="true" /> Add walk-in</Button>
      </div>
      {#if prepaid}
        <div class="mb-3 rounded-lg border border-warning bg-accent p-3">
          <div class="flex flex-wrap items-center gap-2">
            <p class="font-semibold">Consultation fee — {prepaid.label} · {ugx(Number(prepaid.amount) || 0)}</p>
            {#if !showPrepaidForm}
              <Button variant="default" class="ml-auto min-h-8" onclick={() => (showPrepaidForm = true)}>Collect fee</Button>
              <Button variant="ghost" class="min-h-8" onclick={() => (prepaid = null)}>Later — collect at billing</Button>
            {/if}
          </div>
          {#if showPrepaidForm}
            <form class="mt-3 space-y-3" onsubmit={collectPrepaid}>
              <div>
                <Label>Method</Label>
                <ToggleGroup.Root
                  type="single"
                  value={prepaidMethod}
                  onValueChange={(v) => {
                    if (v) prepaidMethod = v;
                  }}
                  aria-label="Prepaid fee method"
                  class="flex flex-wrap gap-2"
                >
                  {#each [
                    { value: 'CASH', label: 'Cash' },
                    { value: 'MTN_MOMO', label: 'MTN MoMo' },
                    { value: 'AIRTEL_MONEY', label: 'Airtel Money' },
                    { value: 'BANK', label: 'Bank' },
                    { value: 'CARD', label: 'Card' },
                  ] as opt (opt.value)}
                    <ToggleGroup.Item value={opt.value}>{opt.label}</ToggleGroup.Item>
                  {/each}
                </ToggleGroup.Root>
              </div>
              <div class="grid grid-cols-1 gap-2 @md:grid-cols-2">
                <Field label="Amount UGX" forId="qu-prepaid-amount" required>
                  <Input id="qu-prepaid-amount" class="min-h-8 text-right font-mono" type="text" inputmode="numeric" required bind:value={prepaid.amount} onfocus={(e) => e.currentTarget.select()} />
                </Field>
                {#if prepaidMethod !== 'CASH'}
                  <Field label="Reference" forId="qu-prepaid-ref" required hint="MoMo / bank transaction reference">
                    <Input id="qu-prepaid-ref" class="min-h-8" required bind:value={prepaidRef} />
                  </Field>
                {/if}
              </div>
              <div class="flex flex-wrap gap-2">
                <Button variant="default" class="min-h-8" type="submit" disabled={payingPrepaid} aria-busy={payingPrepaid || undefined}>{#if payingPrepaid}<LoaderCircle class="animate-spin" />{/if}Collect fee</Button>
                <Button variant="ghost" class="min-h-8" type="button" onclick={() => { prepaid = null; showPrepaidForm = false; }}>Later — collect at billing</Button>
              </div>
            </form>
          {/if}
        </div>
      {/if}
      <div class="mb-3 flex flex-wrap gap-2" role="group" aria-label="Filter queue by status">
        {#each FILTERS as f (f.value)}
          <Button class="min-h-8" variant={statusFilter === f.value ? 'default' : 'secondary'} aria-pressed={statusFilter === f.value} onclick={() => (statusFilter = f.value)}>
            {f.label} · {counts[f.value as keyof typeof counts]}
          </Button>
        {/each}
      </div>
      <div class="flex flex-col gap-2" aria-label="Today's queue">
        {#each filteredQueue as q (q.id)}
          {@const w = waitInfo(q)}
          <div class="flex min-h-[60px] flex-wrap items-center gap-3 rounded-lg border border-border px-4 py-2">
            <button
              type="button"
              class="min-w-0 flex-1 rounded-md text-left transition-colors hover:bg-accent"
              title={detailTip(q)}
              aria-label={`Open triage details for ${q.patient_name}`}
              onclick={(e) => openTriage(q, e)}
            >
              <span class="flex flex-wrap items-center gap-2">
                <span class="truncate font-semibold underline decoration-dotted underline-offset-4">{q.patient_name}</span>
                <ChevronRight size={14} class="text-muted-foreground shrink-0" aria-hidden="true" />
                {@render allergyBadge(q)}
                {@render priorityBadge(q)}
              </span>
              <span class="text-muted-foreground block font-mono text-xs">{q.patient_number}{#if q.department} · {q.department}{/if}</span>
              {#if q.chief_complaint}<span class="block truncate text-sm">“{q.chief_complaint}”</span>{/if}
              {#if q.vitals_summary}<span class="text-muted-foreground block truncate text-xs">Latest: {q.vitals_summary}{#if q.vitals_recorded_at} · {fmtDate(q.vitals_recorded_at)}{/if}</span>{/if}
              {#if q.pending_lab_count > 0 || q.completed_lab_count > 0 || q.invoice_id}
                <span class="mt-1 flex flex-wrap items-center gap-1.5">
                  {#if q.pending_lab_count > 0}
                    <Badge variant="warning">{q.pending_lab_count} lab{q.pending_lab_count === 1 ? '' : 's'} pending</Badge>
                  {/if}
                  {#if q.completed_lab_count > 0}
                    <Badge variant="success">{q.completed_lab_count} lab{q.completed_lab_count === 1 ? '' : 's'} ready</Badge>
                  {/if}
                  {#if q.invoice_id}
                    {#if q.has_billing_account}
                      <Badge variant="outline">Account</Badge>
                    {:else if (q.invoice_balance ?? 0) > 0}
                      <Badge variant="warning">Unpaid {ugx(q.invoice_balance!)}</Badge>
                    {:else if q.invoice_status === 'PAID'}
                      <Badge variant="success">Paid</Badge>
                    {/if}
                  {/if}
                </span>
              {/if}
            </button>
            <span class="shrink-0 text-right">{@render waitBar(w)}</span>
            {#if confirmQueue?.id === q.id}
              <div class="w-full rounded-lg border border-destructive/50 bg-accent p-2 sm:w-auto">
                <p class="text-sm font-medium">
                  {confirmQueue.action === 'cancel' ? 'Cancel visit' : 'Mark no-show'} for {q.patient_name}?
                </p>
                <div class="mt-2 flex gap-2">
                  <Button variant="secondary" class="min-h-8 flex-1 justify-center" autofocus onclick={() => (confirmQueue = null)}>Keep</Button>
                  <Button class="min-h-8 flex-1 justify-center" variant="destructive" aria-label={`Yes, ${confirmQueue.action === 'cancel' ? 'cancel visit' : 'mark no-show'} for ${q.patient_name}`} onclick={confirmQueueRun} disabled={anyPending} aria-busy={anyPending || undefined}>{#if anyPending}<LoaderCircle class="animate-spin" />{/if}
                    Yes, {confirmQueue.action === 'cancel' ? 'cancel' : 'no-show'}
                  </Button>
                </div>
              </div>
            {:else}
              <span class="flex shrink-0 flex-wrap items-center gap-1.5">
                {#if canRecordVitals(q)}
                  <Button variant="secondary" class="min-h-8" aria-label={q.status === 'IN_PROGRESS' ? `Record vitals for ${who(q)}` : `Triage ${who(q)}`} onclick={(e) => openTriage(q, e)}>{q.status === 'IN_PROGRESS' ? 'Vitals' : 'Triage'}</Button>
                {/if}
                {#if canCollectPayment && q.invoice_id && (q.invoice_balance ?? 0) > 0 && !q.has_billing_account}
                  <Button variant="secondary" class="min-h-8" onclick={() => openCollectPayment(q)}>Collect payment</Button>
                {/if}
                {#if canOpenConsultation && q.status === 'IN_PROGRESS'}
                  <Button variant="default" class="min-h-8" disabled={anyPending || !q.encounter_id} aria-label={`Open encounter for ${who(q)}`} onclick={() => { if (q.encounter_id) { store.encounterId = q.encounter_id; store.screen = 'consultation'; } }}>Open encounter</Button>
                {:else if canOpenConsultation && isActive(q)}
                  <Button variant="default" class="min-h-8" disabled={(pendingKey === `start:${q.id}`) || (anyPending)} aria-label={`Start encounter for ${who(q)}`} onclick={() => start(q)} aria-busy={pendingKey === `start:${q.id}` || undefined}>{#if pendingKey === `start:${q.id}`}<LoaderCircle class="animate-spin" />{/if}Start encounter</Button>
                {/if}
                {#if q.status === 'WAITING'}
                  <Button variant="secondary" class="min-h-8" disabled={(pendingKey === `call:${q.id}`) || (anyPending)} aria-label={`Call ${who(q)}`} onclick={() => run(() => callQueue(q.id), `Called ${who(q)}`, `call:${q.id}`)} aria-busy={pendingKey === `call:${q.id}` || undefined}>{#if pendingKey === `call:${q.id}`}<LoaderCircle class="animate-spin" />{/if}Call</Button>
                {:else if q.status === 'CALLED'}
                  <Button variant="secondary" class="min-h-8" disabled={(pendingKey === `call:${q.id}`) || (anyPending)} aria-label={`Re-call ${who(q)}`} onclick={() => run(() => callQueue(q.id), `Called ${who(q)} again`, `call:${q.id}`)} aria-busy={pendingKey === `call:${q.id}` || undefined}>{#if pendingKey === `call:${q.id}`}<LoaderCircle class="animate-spin" />{/if}Re-call</Button>
                {/if}
                {#if isActive(q)}
                  <DropdownMenu.Root>
                    <DropdownMenu.Trigger>
                      {#snippet child({ props })}
                        <Button variant="secondary" type="button" class="min-h-8 px-2" aria-label={`More actions for ${who(q)}`} title="More actions" disabled={anyPending} {...props}>
                          <MoreHorizontal size={17} aria-hidden="true" />
                        </Button>
                      {/snippet}
                    </DropdownMenu.Trigger>
                    <DropdownMenu.Content class="w-60 rounded-lg" align="end">
                      <DropdownMenu.Item onSelect={() => openQueueEdit(q)}>
                        Edit priority / department
                      </DropdownMenu.Item>
                      <DropdownMenu.Item onSelect={() => (confirmQueue = { id: q.id, action: 'noshow' })}>
                        Mark no-show
                      </DropdownMenu.Item>
                      <DropdownMenu.Separator />
                      <DropdownMenu.Item class="text-destructive" onSelect={() => (confirmQueue = { id: q.id, action: 'cancel' })}>
                        Cancel visit
                      </DropdownMenu.Item>
                    </DropdownMenu.Content>
                  </DropdownMenu.Root>
                {/if}
              </span>
            {/if}
          </div>
        {:else}
          {#if !loaded}
            {#each [1, 2, 3] as i (i)}
              <div class="animate-pulse rounded-lg border border-border p-3" aria-hidden="true">
                <div class="bg-secondary h-4 w-2/3 rounded"></div>
                <div class="bg-secondary mt-2 h-4 w-1/2 rounded"></div>
              </div>
            {/each}
            <span class="sr-only">Loading queue…</span>
          {:else if !queue.length}
            <p class="text-muted-foreground py-6 text-center text-sm">Queue is empty. Add a walk-in to get started.</p>
          {:else}
            <p class="text-muted-foreground py-6 text-center text-sm">No patients in this group.</p>
          {/if}
        {/each}
      </div>
    </Card>
  <Sheet.Root bind:open={() => !!triageEntry, (v) => { if (!v) closeTriage(); }}>
    {#if triageEntry}
      <Sheet.Content side="right" class="w-full gap-0 sm:max-w-md">
        <Sheet.Header class="border-b border-border">
          <div class="flex flex-wrap items-center gap-2 pr-10">
            <Sheet.Title id="qu-triage-heading" class="text-base font-semibold">
              <span tabindex="-1" bind:this={triageHeading} class="outline-none">{triageEntry.patient_name} <span class="text-muted-foreground text-sm font-normal">{triageEntry.patient_number}</span></span>
            </Sheet.Title>
            {@render allergyBadge(triageEntry)}
            {@render priorityBadge(triageEntry)}
            <span class="ml-auto text-right">{@render waitBar(waitInfo(triageEntry))}</span>
          </div>
          <Sheet.Description>{triageEntry.department || 'General'} · {triageEntry.priority} · {triageEntry.status.replaceAll('_', ' ')}</Sheet.Description>
        </Sheet.Header>
        <div class="min-h-0 flex-1 overflow-y-auto px-4 pb-4">
      {#if triageEntry.chief_complaint || triageEntry.vitals_summary}
        <p class="text-muted-foreground mt-1 text-sm">
          {#if triageEntry.chief_complaint}Complaint: “{triageEntry.chief_complaint}”{/if}
          {#if triageEntry.vitals_summary}
            {#if triageEntry.chief_complaint} · {/if}Latest: {triageEntry.vitals_summary}{#if triageEntry.vitals_recorded_at} · {fmtDate(triageEntry.vitals_recorded_at)}{/if}
          {/if}
        </p>
      {/if}
      {#if triageEntry.status === 'IN_PROGRESS'}
        <div class="mt-3 flex flex-wrap items-center gap-2">
          <p class="text-sm"><strong>In encounter</strong> <span class="text-muted-foreground">· started, not yet closed</span></p>
          {#if canOpenConsultation}
            <Button variant="default" class="ml-auto min-h-8" onclick={() => { if (triageEntry.encounter_id) { store.encounterId = triageEntry.encounter_id; store.screen = 'consultation'; } }}>Open encounter</Button>
          {/if}
        </div>
      {:else}
        <div class="mt-3 flex flex-wrap items-center gap-2 rounded-lg border border-border px-3 py-2">
          <span class="text-sm">
            {#if triageEntry.status === 'TRIAGED'}<strong>Triaged ✓</strong> <span class="text-muted-foreground">· {canOpenConsultation ? 'next: start the encounter' : 'ready for the clinician'}</span>
            {:else if triageEntry.status === 'CALLED'}<strong>Patient called</strong> <span class="text-muted-foreground">· {canOpenConsultation ? 'next: start the encounter' : 'waiting for the clinician'}</span>
            {:else}<strong>Waiting</strong> <span class="text-muted-foreground">· triage is optional</span>{/if}
          </span>
          <span class="ml-auto flex gap-2">
            {#if triageEntry.status === 'WAITING'}
              <Button variant="secondary" class="min-h-8" disabled={(pendingKey === `call:${triageEntry.id}`) || (anyPending)} aria-label={`Call ${who(triageEntry)}`} onclick={() => run(() => callQueue(triageEntry.id), `Called ${who(triageEntry)}`, `call:${triageEntry.id}`)} aria-busy={pendingKey === `call:${triageEntry.id}` || undefined}>{#if pendingKey === `call:${triageEntry.id}`}<LoaderCircle class="animate-spin" />{/if}Call</Button>
            {:else if triageEntry.status === 'CALLED'}
              <Button variant="secondary" class="min-h-8" disabled={(pendingKey === `call:${triageEntry.id}`) || (anyPending)} aria-label={`Re-call ${who(triageEntry)}`} onclick={() => run(() => callQueue(triageEntry.id), `Called ${who(triageEntry)} again`, `call:${triageEntry.id}`)} aria-busy={pendingKey === `call:${triageEntry.id}` || undefined}>{#if pendingKey === `call:${triageEntry.id}`}<LoaderCircle class="animate-spin" />{/if}Re-call</Button>
            {/if}
            {#if canOpenConsultation}
              <Button variant="default" class="min-h-8" disabled={(pendingKey === `start:${triageEntry.id}`) || (anyPending)} aria-label={`Start encounter for ${who(triageEntry)}`} onclick={() => start(triageEntry)} aria-busy={pendingKey === `start:${triageEntry.id}` || undefined}>{#if pendingKey === `start:${triageEntry.id}`}<LoaderCircle class="animate-spin" />{/if}Start encounter</Button>
            {/if}
          </span>
        </div>
      {/if}
      <section class="mt-3 rounded-lg border border-border">
          <h3 class="border-b border-border px-3 py-2 text-sm font-semibold">
            {#if triageEntry.status === 'IN_PROGRESS'}
              Vitals <span class="text-muted-foreground font-normal">· recorded in this encounter</span>
            {:else if triageEntry.vitals_summary || triageEntry.chief_complaint}
              Triage vitals <span class="text-muted-foreground font-normal">· recorded for this visit</span>
            {:else}
              Triage vitals <span class="text-muted-foreground font-normal">(optional)</span>
            {/if}
          </h3>
          <div class="p-3">
            {#if triageVitalsQuery.isSuccess || triageVitalsQuery.isError}
              {#key triageEntry.id}
                <VitalsForm
                  idPrefix="tr"
                  showComplaint
                  draftKey={`triage-draft-${triageEntry.id}`}
                  submitLabel={triageEntry.status === 'IN_PROGRESS' ? 'Record vitals' : triageVitalsQuery.data ? 'Update triage vitals' : 'Save triage vitals'}
                  saving={savingTriage}
                  initial={triageVitalsQuery.data ?? null}
                  keepValuesAfterSubmit
                  onsubmit={submitTriage}
                />
              {/key}
            {:else}
              <p class="text-muted-foreground text-sm">Loading recorded vitals…</p>
            {/if}
            <p class="text-muted-foreground mt-2 text-xs">{triageEntry.status === 'IN_PROGRESS' ? 'Saved straight into the open encounter — the clinician sees new readings right away. Leave anything you did not measure blank.' : 'The clinician receives these vitals when they start the encounter. Leave anything you did not measure blank.'}</p>
          </div>
        </section>
      {#if isActive(triageEntry)}
        {#if confirmQueue?.id === triageEntry.id}
          <div class="mt-3 rounded-lg border border-destructive/50 bg-accent p-2">
            <p class="text-sm font-medium">
              {confirmQueue.action === 'cancel' ? 'Cancel' : 'Mark no-show'} {who(triageEntry)}?
            </p>
            <div class="mt-2 flex gap-2">
              <Button variant="secondary" class="min-h-8 flex-1 justify-center" autofocus onclick={() => (confirmQueue = null)}>Keep</Button>
              <Button class="min-h-8 flex-1 justify-center" variant="destructive" aria-label={`${confirmQueue.action === 'cancel' ? 'Yes, cancel visit' : 'Yes, mark no-show'} for ${who(triageEntry)}`} onclick={confirmQueueRun} disabled={anyPending} aria-busy={anyPending || undefined}>{#if anyPending}<LoaderCircle class="animate-spin" />{/if}
                Yes, {confirmQueue.action === 'cancel' ? 'cancel' : 'no-show'}
              </Button>
            </div>
          </div>
        {:else}
          <div class="mt-3 flex flex-wrap gap-2">
            <Button class="min-h-8" variant="ghost" disabled={anyPending} onclick={() => openQueueEdit(triageEntry)}>Edit priority / department</Button>
            <Button class="min-h-8" variant="ghost" disabled={anyPending} onclick={() => (confirmQueue = { id: triageEntry.id, action: 'noshow' })}>Mark no-show</Button>
            <Button class="min-h-8" variant="destructive" disabled={anyPending} onclick={() => (confirmQueue = { id: triageEntry.id, action: 'cancel' })}>Cancel visit</Button>
          </div>
        {/if}
      {/if}
        </div>
      </Sheet.Content>
    {/if}
  </Sheet.Root>
{/snippet}

{#snippet appointmentsPanel()}
  <Card class="gap-0 p-4">
    <div class="mb-3 flex flex-wrap items-center gap-2">
      <h2 class="font-semibold">Appointments</h2>
      <span class="text-muted-foreground text-sm">{filteredAppointments.length} shown</span>
      <div class="relative ml-auto flex w-full items-center sm:w-64">
          <Input bind:ref={searchRef2} bind:value={apptSearch} class="min-h-8 pr-8" placeholder="Search patient…" aria-label="Search appointments" />
          {#if apptSearch}
            <button type="button" class="absolute right-1 flex h-7 w-7 items-center justify-center rounded-md text-muted-foreground hover:bg-accent hover:text-foreground" aria-label="Clear appointment search" title="Clear appointment search" onclick={() => { apptSearch = ''; searchRef2?.focus(); }}>
              <X size={14} aria-hidden="true" />
            </button>
          {/if}
        </div>
      <Button variant="default" class="min-h-8" onclick={() => (bookApptOpen = true)}><Plus size={14} aria-hidden="true" /> Book appointment</Button>
    </div>
    <div class="mb-3">
      <ToggleGroup.Root
        type="single"
        value={apptFilter}
        onValueChange={(v) => {
          if (v) apptFilter = v;
        }}
        aria-label="Appointment filter"
        class="flex flex-wrap gap-2"
      >
        {#each [
          { value: 'upcoming', label: 'Upcoming' },
          { value: 'past', label: 'Past' },
          { value: 'all', label: 'All' },
        ] as opt (opt.value)}
          <ToggleGroup.Item value={opt.value}>{opt.label}</ToggleGroup.Item>
        {/each}
      </ToggleGroup.Root>
    </div>
    <div class="flex flex-col gap-2" aria-label="Appointments">
      {#each filteredAppointments as a (a.id)}
        <div class="flex min-h-[60px] flex-wrap items-center gap-3 rounded-lg border border-border px-4 py-2">
          <div class="min-w-0 flex-1">
            <span class="flex flex-wrap items-center gap-2">
              <span class="font-mono font-semibold">{a.appointment_date}{a.appointment_time ? ` ${a.appointment_time}` : ''}</span>
              <Badge variant={badgeVariant(a.status)}>{a.status}</Badge>
            </span>
            <span class="block truncate font-semibold">{a.patient_name} <span class="text-muted-foreground font-mono text-xs">{a.patient_number}</span></span>
            {#if a.reason}<span class="text-muted-foreground block truncate text-sm">{a.reason}</span>{/if}
          </div>
          {#if a.status === 'BOOKED'}
            {#if confirmApptId === a.id}
              <div class="w-full rounded-lg border border-destructive/50 bg-accent p-2 sm:w-auto">
                <p class="text-sm font-medium">Cancel appointment for {a.patient_name}?</p>
                <div class="mt-2 flex gap-2">
                  <Button variant="secondary" class="min-h-8 flex-1 justify-center" autofocus onclick={() => (confirmApptId = '')}>Keep</Button>
                  <Button class="min-h-8 flex-1 justify-center" variant="destructive" aria-label={`Yes, cancel appointment for ${a.patient_name}`} onclick={() => { confirmApptId = ''; void run(() => cancelAppointment(a.id), `Cancelled for ${a.patient_name}`, `appt-cancel:${a.id}`); }} disabled={pendingKey === `appt-cancel:${a.id}`} aria-busy={pendingKey === `appt-cancel:${a.id}` || undefined}>{#if pendingKey === `appt-cancel:${a.id}`}<LoaderCircle class="animate-spin" />{/if}
                    Yes, cancel
                  </Button>
                </div>
              </div>
            {:else}
              <span class="flex shrink-0 gap-2">
                <Button variant="default" class="min-h-8" disabled={(pendingKey === `appt-checkin:${a.id}`) || (anyPending)} aria-label={`Check in ${a.patient_name}`} onclick={() => checkIn(() => checkInAppointment(a.id), `Checked in ${a.patient_name}`, `appt-checkin:${a.id}`, a.patient_name)} aria-busy={pendingKey === `appt-checkin:${a.id}` || undefined}>{#if pendingKey === `appt-checkin:${a.id}`}<LoaderCircle class="animate-spin" />{/if}Check in</Button>
                <Button variant="destructive" class="min-h-8" disabled={anyPending} aria-label={`Cancel appointment for ${a.patient_name}`} onclick={() => (confirmApptId = a.id)}>Cancel</Button>
              </span>
            {/if}
          {/if}
        </div>
      {:else}
        {#if !loaded}
          <p class="text-muted-foreground py-6 text-center text-sm">Loading appointments…</p>
        {:else}
          <p class="text-muted-foreground py-6 text-center text-sm">No appointments match this view.</p>
        {/if}
      {/each}
    </div>
  </Card>
{/snippet}

{#if store.patient}
  <Card class="gap-0 p-4 mb-4 flex flex-wrap items-center gap-2">
    <p class="text-sm">
      <span class="font-semibold">{store.patient.first_name} {store.patient.last_name}</span> <span class="text-muted-foreground font-mono text-xs">{store.patient.patient_number}</span>
      <span class="font-semibold text-success">— selected for walk-in &amp; booking</span>
    </p>
    <Button variant="ghost" size="sm" class="ml-auto" onclick={() => selectPatient(null)}>Clear</Button>
  </Card>
{/if}

{#snippet walkinFooter(requestClose: () => void)}
  <div class="flex justify-end gap-2">
    <Button variant="secondary" type="button" class="min-h-8" onclick={requestClose}>Cancel</Button>
    <Button variant="default" class="min-h-8" disabled={(pendingKey === 'walkin') || (anyPending || !!existingQueueEntry)} onclick={() => void walkIn()} aria-busy={pendingKey === 'walkin' || undefined}>{#if pendingKey === 'walkin'}<LoaderCircle class="animate-spin" />{/if}<Plus size={14} aria-hidden="true" /> Add to queue</Button>
  </div>
{/snippet}

{#snippet bookApptFooter(requestClose: () => void)}
  <div class="flex justify-end gap-2">
    <Button variant="secondary" type="button" class="min-h-8" onclick={requestClose}>Cancel</Button>
    <Button variant="default" class="min-h-8" type="submit" form="qu-book-form" disabled={(pendingKey === 'book') || (anyPending)} aria-busy={pendingKey === 'book' || undefined}>{#if pendingKey === 'book'}<LoaderCircle class="animate-spin" />{/if}Book appointment</Button>
  </div>
{/snippet}

<Dialog.Root bind:open={addWalkinOpen}>
  <Dialog.Portal>
    <Dialog.Overlay class="bg-black/50" />
    <Dialog.Content
      showCloseButton={false}
      onOpenAutoFocus={focusFirstField}
      onInteractOutside={(e) => {
        if (store.patient) {
          e.preventDefault();
          discardWalkin = true;
        }
      }}
      onEscapeKeydown={(e) => {
        if (store.patient) {
          e.preventDefault();
          discardWalkin = true;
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
            if (store.patient) discardWalkin = true;
            else addWalkinOpen = false;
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
    {#if existingQueueEntry}
      <div class="flex flex-wrap items-center gap-2 rounded-lg border border-warning bg-accent p-2 text-sm" role="alert">
        <TriangleAlert size={14} aria-hidden="true" />
        <span>Already in today's queue ({existingQueueEntry.status.replaceAll('_', ' ')}).</span>
        <Button variant="secondary" size="sm" class="ml-auto" onclick={openExistingQueueEntry}>Open existing entry</Button>
      </div>
    {/if}
    <Field label="Department" forId="qu-department">
      <Input id="qu-department" list="qu-dept-list" bind:value={department} placeholder="General, Dental…" onkeydown={(e) => { if (e.key === 'Enter') { e.preventDefault(); void walkIn(); } }} />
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
      <div class="shrink-0 border-t border-border bg-card px-5 py-3">{@render walkinFooter(() => { if (store.patient) discardWalkin = true; else addWalkinOpen = false; })}</div>
    </Dialog.Content>
  </Dialog.Portal>
</Dialog.Root>

<AlertDialog.Root bind:open={discardWalkin}>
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
            discardWalkin = false;
            addWalkinOpen = false;
          }}>Discard changes</AlertDialog.Action
        >
      </AlertDialog.Footer>
    </AlertDialog.Content>
  </AlertDialog.Portal>
</AlertDialog.Root>

<Dialog.Root bind:open={bookApptOpen}>
  <Dialog.Portal>
    <Dialog.Overlay class="bg-black/50" />
    <Dialog.Content
      showCloseButton={false}
      onOpenAutoFocus={focusFirstField}
      onInteractOutside={(e) => {
        if (store.patient) {
          e.preventDefault();
          discardAppt = true;
        }
      }}
      onEscapeKeydown={(e) => {
        if (store.patient) {
          e.preventDefault();
          discardAppt = true;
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
            if (store.patient) discardAppt = true;
            else bookApptOpen = false;
          }}><X size={16} /></Button
        >
      </div>
      <div class="min-h-0 flex-1 overflow-y-auto px-5 pb-5 @container">
  <form id="qu-book-form" class="space-y-3" onsubmit={bookAppointment}>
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
      <div class="shrink-0 border-t border-border bg-card px-5 py-3">{@render bookApptFooter(() => { if (store.patient) discardAppt = true; else bookApptOpen = false; })}</div>
    </Dialog.Content>
  </Dialog.Portal>
</Dialog.Root>

<AlertDialog.Root bind:open={discardAppt}>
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
            discardAppt = false;
            bookApptOpen = false;
          }}>Discard changes</AlertDialog.Action
        >
      </AlertDialog.Footer>
    </AlertDialog.Content>
  </AlertDialog.Portal>
</AlertDialog.Root>

<Dialog.Root bind:open={collectOpen}>
  <Dialog.Portal>
    <Dialog.Overlay class="bg-black/50" />
    <Dialog.Content
      showCloseButton={false}
      onOpenAutoFocus={focusFirstField}
      class="bg-card text-card-foreground gap-0 p-0 max-w-none sm:max-w-none flex max-h-[88vh] w-[min(92vw,580px)] flex-col overflow-hidden rounded-xl border border-border shadow-xl"
    >
      <div class="flex shrink-0 items-start gap-3 px-5 pt-5 pb-4">
        <div class="min-w-0 flex-1">
          <Dialog.Title class="text-lg font-semibold">{collectTarget ? `Collect payment — ${collectTarget.label}` : 'Collect payment'}</Dialog.Title>
          <Dialog.Description class="sr-only">{collectTarget ? `Collect payment — ${collectTarget.label}` : 'Collect payment'}</Dialog.Description>
        </div>
        <Button variant="ghost" size="icon-sm" class="shrink-0" aria-label="Close" onclick={() => (collectOpen = false)}><X size={16} /></Button>
      </div>
      <div class="min-h-0 flex-1 overflow-y-auto px-5 pb-5 @container">
  {#if collectTarget}
    <form class="space-y-3" onsubmit={collectQueuePayment}>
      <div>
        <Label>Method</Label>
        <ToggleGroup.Root
          type="single"
          value={prepaidMethod}
          onValueChange={(v) => {
            if (v) prepaidMethod = v;
          }}
          aria-label="Payment method"
          class="flex flex-wrap gap-2"
        >
          {#each [
            { value: 'CASH', label: 'Cash' },
            { value: 'MOBILE_MONEY', label: 'MoMo' },
            { value: 'CARD', label: 'Card' },
            { value: 'BANK_TRANSFER', label: 'Bank' },
          ] as opt (opt.value)}
            <ToggleGroup.Item value={opt.value}>{opt.label}</ToggleGroup.Item>
          {/each}
        </ToggleGroup.Root>
      </div>
      <Field label="Amount UGX" forId="qu-collect-amount" required>
        <Input id="qu-collect-amount" class="min-h-8 text-right font-mono" type="text" inputmode="numeric" required bind:value={collectTarget.amount} onfocus={(e) => e.currentTarget.select()} />
      </Field>
      {#if prepaidMethod !== 'CASH'}
        <Field label="Reference" forId="qu-collect-ref" required hint="MoMo / bank transaction reference">
          <Input id="qu-collect-ref" class="min-h-8" required bind:value={prepaidRef} />
        </Field>
      {/if}
      <div class="flex gap-2">
        <Button variant="default" class="min-h-8" type="submit" disabled={payingPrepaid} aria-busy={payingPrepaid || undefined}>{#if payingPrepaid}<LoaderCircle class="animate-spin" />{/if}Collect payment</Button>
        <Button variant="ghost" class="min-h-8" type="button" onclick={() => { collectOpen = false; collectTarget = null; }}>Cancel</Button>
      </div>
    </form>
  {/if}
      </div>
    </Dialog.Content>
  </Dialog.Portal>
</Dialog.Root>

{#snippet queueEditFooter(requestClose: () => void)}
  <div class="flex justify-end gap-2">
    <Button variant="secondary" onclick={requestClose}>Cancel</Button>
    <Button variant="default" onclick={() => void submitQueueEdit()} disabled={savingQueueEdit} aria-busy={savingQueueEdit || undefined}>{#if savingQueueEdit}<LoaderCircle class="animate-spin" />{/if}Save changes</Button>
  </div>
{/snippet}

<Dialog.Root bind:open={editQueueOpen}>
  <Dialog.Portal>
    <Dialog.Overlay class="bg-black/50" />
    <Dialog.Content
      showCloseButton={false}
      onOpenAutoFocus={focusFirstField}
      class="bg-card text-card-foreground gap-0 p-0 max-w-none sm:max-w-none flex max-h-[88vh] w-[min(92vw,580px)] flex-col overflow-hidden rounded-xl border border-border shadow-xl z-[60]"
    >
      <div class="flex shrink-0 items-start gap-3 px-5 pt-5 pb-4">
        <div class="min-w-0 flex-1">
          <Dialog.Title class="text-lg font-semibold">{editQueueFor ? `Edit queue entry — ${who(editQueueFor)}` : 'Edit queue entry'}</Dialog.Title>
          <Dialog.Description class="sr-only">{editQueueFor ? `Edit queue entry — ${who(editQueueFor)}` : 'Edit queue entry'}</Dialog.Description>
        </div>
        <Button variant="ghost" size="icon-sm" class="shrink-0" aria-label="Close" onclick={() => (editQueueOpen = false)}><X size={16} /></Button>
      </div>
      <div class="min-h-0 flex-1 overflow-y-auto px-5 pb-5 @container">
  <div class="space-y-3">
    <div>
      <Label>Priority</Label>
      <ToggleGroup.Root
        type="single"
        value={editPriority}
        onValueChange={(v) => {
          if (v) editPriority = v;
        }}
        aria-label="Queue priority"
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
    </div>
    <Field label="Department" forId="qu-edit-department">
      <Input id="qu-edit-department" class="min-h-8" list="qu-dept-list" maxlength={80} bind:value={editDepartment} placeholder="General, Dental…" />
    </Field>
  </div>
      </div>
      <div class="shrink-0 border-t border-border bg-card px-5 py-3">{@render queueEditFooter(() => (editQueueOpen = false))}</div>
    </Dialog.Content>
  </Dialog.Portal>
</Dialog.Root>

<Tabs.Root bind:value={tab}>
  <Tabs.List variant="line" class="mb-5">
    <Tabs.Trigger value="queue">Queue</Tabs.Trigger>
    <Tabs.Trigger value="appointments">Appointments</Tabs.Trigger>
  </Tabs.List>
  <Tabs.Content value="queue">{@render queuePanel()}</Tabs.Content>
  <Tabs.Content value="appointments">{@render appointmentsPanel()}</Tabs.Content>
</Tabs.Root>
