<script lang="ts">
  import {
    cancelAppointment,
    cancelQueue,
    checkInAppointment,
    callQueue,
    createAppointment,
    createQueueEntry,
    fmtDate,
    listAppointments,
    listQueue,
    noShowQueue,
    recordTriageVitals,
    startQueue,
    type AppointmentView,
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
  import { Plus } from 'lucide-svelte';

  let tab = $state('queue');
  let appointments = $state<AppointmentView[]>([]);
  let queue = $state<QueueEntryView[]>([]);
  let pickedPatientId = $state('');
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
  let triageFor = $state<QueueEntryView | null>(null);
  let savingTriage = $state(false);

  async function load() {
    try {
      appointments = await listAppointments();
      queue = await listQueue();
    } catch (e) {
      showToast(e instanceof Error ? e.message : 'Load failed', 'err');
    }
  }
  $effect(() => {
    void store.refreshTick;
    void load();
  });

  async function run(fn: () => Promise<unknown>, ok: string) {
    try {
      await fn();
      showToast(ok);
      await load();
    } catch (e) {
      showToast(e instanceof Error ? e.message : 'Action failed', 'err');
    }
  }

  async function bookAppointment(ev: SubmitEvent) {
    ev.preventDefault();
    if (!pickedPatientId) return showToast('Pick a patient first', 'err');
    await run(
      () =>
        createAppointment({
          patient_id: pickedPatientId,
          appointment_date: apptDate,
          appointment_time: apptTime || null,
          reason: apptReason || null,
        }),
      'Appointment booked',
    );
  }

  async function walkIn() {
    if (!pickedPatientId) return showToast('Pick a patient first', 'err');
    await run(
      () =>
        createQueueEntry({
          patient_id: pickedPatientId,
          appointment_id: null,
          department: department || null,
          priority,
        }),
      'Added to queue',
    );
  }

  // Triage (reception/nurse station): vitals against the queue
  // entry. The encounter is only created when the clinician starts
  // the visit, which adopts these readings.
  async function submitTriage(values: Record<string, unknown>) {
    if (!triageFor || savingTriage) return;
    savingTriage = true;
    try {
      await recordTriageVitals(triageFor.id, values);
      showToast('Triaged — ready for clinician');
      triageFor = null;
      await load();
    } catch (e) {
      showToast(e instanceof Error ? e.message : 'Triage failed', 'err');
      throw e;
    } finally {
      savingTriage = false;
    }
  }

  async function start(entry: QueueEntryView) {
    try {
      const encounter = await startQueue(entry.id);
      store.encounterId = encounter.id;
      showToast(`Encounter ${encounter.encounter_number} started`);
      store.screen = 'consultation';
      await load();
    } catch (e) {
      showToast(e instanceof Error ? e.message : 'Start failed', 'err');
    }
  }
</script>

{#snippet queuePanel()}
    <div class="flex flex-col gap-4">
      <section class="card">
        <h3 class="mb-3 font-semibold">Today's queue</h3>
        <div class="overflow-x-auto">
        <table class="tbl">
          <thead><tr><th>Patient</th><th class="hidden md:table-cell">Dept</th><th>Priority</th><th class="hidden sm:table-cell">Triage vitals</th><th>Status</th><th><span class="sr-only">Actions</span></th></tr></thead>
          <tbody>
            {#each queue as q (q.id)}
              <tr>
                <td>{q.patient_number}<br /><span class="muted">{q.patient_name}</span>{#if q.chief_complaint}<br /><span class="muted">“{q.chief_complaint}”</span>{/if}</td>
                <td class="hidden md:table-cell">{q.department}</td>
                <td><Badge variant={badgeVariant(q.priority)}>{q.priority}</Badge></td>
                <td class="hidden sm:table-cell">
                  {#if q.vitals_summary}
                    <span class="font-medium">{q.vitals_summary}</span>
                    {#if q.vitals_recorded_at}<br /><span class="muted text-xs">{fmtDate(q.vitals_recorded_at)}</span>{/if}
                  {:else}
                    <span class="muted">—</span>
                  {/if}
                </td>
                <td><Badge variant={badgeVariant(q.status)}>{q.status}</Badge></td>
                <td>
                  <div class="ml-auto flex w-[132px] flex-col items-stretch gap-1">
                    {#if q.status === 'WAITING'}
                      <Button size="sm" onclick={() => run(() => callQueue(q.id), 'Called')}>Call</Button>
                    {/if}
                    {#if q.status === 'WAITING' || q.status === 'TRIAGED'}
                      <Button size="sm" onclick={() => (triageFor = q)}>{q.status === 'TRIAGED' ? 'Re-triage' : 'Triage'}</Button>
                    {/if}
                    {#if q.status === 'CALLED' || q.status === 'WAITING' || q.status === 'TRIAGED'}
                      <Button size="sm" variant="primary" onclick={() => start(q)}>Start</Button>
                      <Button size="sm" onclick={() => run(() => noShowQueue(q.id), 'Marked no-show')}>No-show</Button>
                      <Button size="sm" variant="danger" onclick={() => run(() => cancelQueue(q.id), 'Cancelled')}>Cancel</Button>
                    {/if}
                  </div>
                </td>
              </tr>
            {/each}
            {#if !queue.length}<tr><td colspan="6" class="muted">Queue is empty.</td></tr>{/if}
          </tbody>
        </table>
        </div>
      </section>

      <section class="card h-fit">
        <h3 class="mb-3 font-semibold">Add walk-in</h3>
        <PatientPicker
          onselect={(p) => {
            pickedPatientId = p.id;
            selectPatient(p);
          }}
          onclear={() => { pickedPatientId = ''; selectPatient(null); }}
        />
        <div class="mt-3 grid grid-cols-2 gap-2">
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
        <Button variant="primary" onclick={walkIn} class="mt-3"><Plus size={14} aria-hidden="true" /> Add to queue</Button>
      </section>
    </div>

    {#if triageFor}
      <section class="card mt-4">
        <div class="flex flex-wrap items-center gap-2">
          <h3 class="font-semibold">Triage — {triageFor.patient_number} {triageFor.patient_name}</h3>
          <span class="muted text-sm">{triageFor.department} · {triageFor.priority}</span>
          <Button variant="ghost" size="sm" class="ml-auto" onclick={() => (triageFor = null)}>Close</Button>
        </div>
        {#if triageFor.chief_complaint || triageFor.vitals_summary}
          <p class="muted mt-1 text-sm">
            {#if triageFor.chief_complaint}Complaint: “{triageFor.chief_complaint}”{/if}
            {#if triageFor.vitals_summary}
              {#if triageFor.chief_complaint} · {/if}Latest: {triageFor.vitals_summary}{#if triageFor.vitals_recorded_at} · {fmtDate(triageFor.vitals_recorded_at)}{/if}
            {/if}
          </p>
        {/if}
        <div class="mt-3">
          {#key triageFor.id}
            <VitalsForm
              idPrefix="tr"
              showComplaint
              draftKey={`triage-draft-${triageFor.id}`}
              submitLabel="Save triage vitals"
              saving={savingTriage}
              onsubmit={submitTriage}
            />
          {/key}
        </div>
        <p class="muted mt-2 text-xs">The clinician receives these vitals when they start the encounter. Triage is optional — Start works without them.</p>
      </section>
    {/if}
{/snippet}

{#snippet appointmentsPanel()}
    <div class="grid gap-4 xl:grid-cols-2">
      <section class="card h-fit">
        <h3 class="mb-3 font-semibold">Book appointment</h3>
        <PatientPicker
          onselect={(p) => {
            pickedPatientId = p.id;
            selectPatient(p);
          }}
          onclear={() => { pickedPatientId = ''; selectPatient(null); }}
        />
        <form class="mt-3" onsubmit={bookAppointment}>
          <div class="grid grid-cols-2 gap-2">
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
          <Button type="submit" class="mt-3">Book</Button>
        </form>
      </section>

      <section class="card">
        <h3 class="mb-3 font-semibold">Appointments</h3>
        <table class="tbl">
          <thead><tr><th>Date</th><th>Patient</th><th>Status</th><th></th></tr></thead>
          <tbody>
            {#each appointments as a (a.id)}
              <tr>
                <td>{a.appointment_date} {a.appointment_time ?? ''}</td>
                <td>{a.patient_number} {a.patient_name}{#if a.reason}<br /><span class="muted">{a.reason}</span>{/if}</td>
                <td><Badge variant={badgeVariant(a.status)}>{a.status}</Badge></td>
                <td>
                  <div class="ml-auto flex w-[120px] flex-col items-stretch gap-1">
                    {#if a.status === 'BOOKED'}
                      <Button size="sm" variant="primary" onclick={() => run(() => checkInAppointment(a.id), 'Checked in')}>Check in</Button>
                      <Button size="sm" variant="danger" onclick={() => run(() => cancelAppointment(a.id), 'Cancelled')}>Cancel</Button>
                    {/if}
                  </div>
                </td>
              </tr>
            {/each}
            {#if !appointments.length}<tr><td colspan="4" class="muted">No appointments.</td></tr>{/if}
          </tbody>
        </table>
      </section>
    </div>
{/snippet}

{#if store.patient}
  <div class="card mb-4 flex flex-wrap items-center gap-2">
    <p class="text-sm">
      <span class="font-semibold">{store.patient.patient_number}</span> {store.patient.first_name} {store.patient.last_name}
      {#if pickedPatientId === store.patient.id}
        <span class="font-semibold text-success">— in use below</span>
      {:else}
        <span class="muted">— selected from Patients</span>
      {/if}
    </p>
    {#if pickedPatientId === store.patient.id}
      <Button variant="ghost" size="sm" class="ml-auto" onclick={() => (pickedPatientId = '')}>Clear</Button>
    {:else}
      <Button size="sm" class="ml-auto" onclick={() => { pickedPatientId = store.patient!.id; showToast('Patient set for walk-in & booking'); }}>Use for walk-in & booking</Button>
    {/if}
  </div>
{/if}

<Tabs bind:value={tab} tabs={[{ value: 'queue', label: 'Queue' }, { value: 'appointments', label: 'Appointments' }]} panels={{ queue: queuePanel, appointments: appointmentsPanel }} />
