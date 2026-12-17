<script lang="ts">
  import {
    cancelAppointment,
    cancelQueue,
    checkInAppointment,
    callQueue,
    createAppointment,
    createQueueEntry,
    listAppointments,
    listQueue,
    noShowQueue,
    startQueue,
    type Appointment,
    type QueueEntryView,
  } from '../lib/api';
  import PatientPicker from '../lib/components/PatientPicker.svelte';
  import { Tabs } from 'bits-ui';
  import { selectPatient, showToast, store } from '../lib/store.svelte';

  let tab = $state('queue');
  let appointments = $state<Appointment[]>([]);
  let queue = $state<QueueEntryView[]>([]);
  let pickedPatientId = $state('');
  let apptDate = $state(new Date().toISOString().slice(0, 10));
  let apptTime = $state('');
  let apptReason = $state('');
  let department = $state('');
  let priority = $state('NORMAL');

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

  async function start(entry: QueueEntryView) {
    try {
      const encounter = await startQueue(entry.entry.id);
      store.encounterId = encounter.id;
      showToast(`Encounter ${encounter.encounter_number} started`);
      store.screen = 'consultation';
      await load();
    } catch (e) {
      showToast(e instanceof Error ? e.message : 'Start failed', 'err');
    }
  }
</script>

<Tabs.Root bind:value={tab}>
  <Tabs.List class="bits-tabs-list mb-4">
    <Tabs.Trigger value="queue" class="bits-tabs-trigger">Queue</Tabs.Trigger>
    <Tabs.Trigger value="appointments" class="bits-tabs-trigger">Appointments</Tabs.Trigger>
  </Tabs.List>

  <Tabs.Content value="queue">
    <div class="grid gap-4 xl:grid-cols-2">
      <section class="card">
        <h3 class="mb-3 font-semibold">Today's queue</h3>
        <table class="tbl">
          <thead><tr><th>Patient</th><th>Dept</th><th>Priority</th><th>Status</th><th></th></tr></thead>
          <tbody>
            {#each queue as q (q.entry.id)}
              <tr>
                <td>{q.patient_number}<br /><span class="muted">{q.patient_name}</span></td>
                <td>{q.entry.department}</td>
                <td><span class="badge">{q.entry.priority}</span></td>
                <td><span class="badge" class:badge-ok={q.entry.status === 'IN_PROGRESS'}>{q.entry.status}</span></td>
                <td class="whitespace-nowrap">
                  {#if q.entry.status === 'WAITING'}
                    <button class="btn" onclick={() => run(() => callQueue(q.entry.id), 'Called')}>Call</button>
                  {/if}
                  {#if q.entry.status === 'CALLED' || q.entry.status === 'WAITING'}
                    <button class="btn btn-primary" onclick={() => start(q)}>Start</button>
                    <button class="btn" onclick={() => run(() => noShowQueue(q.entry.id), 'Marked no-show')}>No-show</button>
                    <button class="btn btn-danger" onclick={() => run(() => cancelQueue(q.entry.id), 'Cancelled')}>Cancel</button>
                  {/if}
                </td>
              </tr>
            {/each}
            {#if !queue.length}<tr><td colspan="5" class="muted">Queue is empty.</td></tr>{/if}
          </tbody>
        </table>
      </section>

      <section class="card h-fit">
        <h3 class="mb-3 font-semibold">Add walk-in</h3>
        <PatientPicker
          onselect={(p) => {
            pickedPatientId = p.id;
            selectPatient(p);
          }}
        />
        <div class="mt-3 grid grid-cols-2 gap-2">
          <label class="field"><span class="label">Department</span><input class="input" bind:value={department} placeholder="General, Dental…" /></label>
          <label class="field"><span class="label">Priority</span>
            <select class="input" bind:value={priority}><option>NORMAL</option><option>URGENT</option><option>EMERGENCY</option></select>
          </label>
        </div>
        <button class="btn btn-primary mt-3" onclick={walkIn}>Add to queue</button>
      </section>
    </div>
  </Tabs.Content>

  <Tabs.Content value="appointments">
    <div class="grid gap-4 xl:grid-cols-2">
      <section class="card h-fit">
        <h3 class="mb-3 font-semibold">Book appointment</h3>
        <PatientPicker
          onselect={(p) => {
            pickedPatientId = p.id;
            selectPatient(p);
          }}
        />
        <form class="mt-3" onsubmit={bookAppointment}>
          <div class="grid grid-cols-2 gap-2">
            <label class="field"><span class="label">Date</span><input class="input" type="date" required bind:value={apptDate} /></label>
            <label class="field"><span class="label">Time</span><input class="input" type="time" bind:value={apptTime} /></label>
          </div>
          <label class="field mt-2"><span class="label">Reason</span><input class="input" bind:value={apptReason} /></label>
          <button class="btn mt-3" type="submit">Book</button>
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
                <td>{a.patient_id.slice(0, 8)}…{#if a.reason}<br /><span class="muted">{a.reason}</span>{/if}</td>
                <td><span class="badge">{a.status}</span></td>
                <td class="whitespace-nowrap">
                  {#if a.status === 'BOOKED'}
                    <button class="btn btn-primary" onclick={() => run(() => checkInAppointment(a.id), 'Checked in')}>Check in</button>
                    <button class="btn btn-danger" onclick={() => run(() => cancelAppointment(a.id), 'Cancelled')}>Cancel</button>
                  {/if}
                </td>
              </tr>
            {/each}
            {#if !appointments.length}<tr><td colspan="4" class="muted">No appointments.</td></tr>{/if}
          </tbody>
        </table>
      </section>
    </div>
  </Tabs.Content>
</Tabs.Root>
