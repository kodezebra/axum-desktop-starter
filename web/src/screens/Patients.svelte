<script lang="ts">
  import {
    createPatient,
    listPatients,
    patientEncounters,
    updatePatient,
    uuid,
    type Encounter,
    type Patient,
  } from '../lib/api';
  import { go, selectPatient, showToast, store } from '../lib/store.svelte';
  import Dialog from '../lib/components/ui/Dialog.svelte';

  let patients = $state<Patient[]>([]);
  let encounters = $state<Encounter[]>([]);
  let query = $state('');
  let editing = $state<Patient | null>(null);
  let dialogOpen = $state(false);
  let form = $state({
    first_name: '',
    middle_name: '',
    last_name: '',
    sex: 'F',
    date_of_birth: '',
    phone: '',
    address: '',
    next_of_kin: '',
    next_of_kin_phone: '',
    allergies: '',
    blood_group: '',
    chronic_conditions: '',
  });

  const opt = (v: string) => (v.trim() ? v.trim() : null);

  async function load() {
    try {
      patients = await listPatients(query);
    } catch (e) {
      showToast(e instanceof Error ? e.message : 'Load failed', 'err');
    }
  }
  $effect(() => {
    void store.refreshTick;
    void load();
  });

  async function loadEncounters(p: Patient) {
    selectPatient(p);
    try {
      encounters = await patientEncounters(p.id);
    } catch {
      encounters = [];
    }
  }

  function startNew() {
    editing = null;
    dialogOpen = true;
    form = {
      first_name: '', middle_name: '', last_name: '', sex: 'F', date_of_birth: '',
      phone: '', address: '', next_of_kin: '', next_of_kin_phone: '',
      allergies: '', blood_group: '', chronic_conditions: '',
    };
  }

  function startEdit(p: Patient) {
    editing = p;
    form = {
      first_name: p.first_name,
      middle_name: p.middle_name ?? '',
      last_name: p.last_name,
      sex: p.sex,
      date_of_birth: p.date_of_birth ?? '',
      phone: p.phone ?? '',
      address: p.address ?? '',
      next_of_kin: p.next_of_kin ?? '',
      next_of_kin_phone: p.next_of_kin_phone ?? '',
      allergies: p.allergies ?? '',
      blood_group: p.blood_group ?? '',
      chronic_conditions: p.chronic_conditions ?? '',
    };
    dialogOpen = true;
  }

  async function submit(ev: SubmitEvent) {
    ev.preventDefault();
    const input = {
      first_name: form.first_name,
      middle_name: opt(form.middle_name),
      last_name: form.last_name,
      sex: form.sex,
      date_of_birth: opt(form.date_of_birth),
      phone: opt(form.phone),
      address: opt(form.address),
      next_of_kin: opt(form.next_of_kin),
      next_of_kin_phone: opt(form.next_of_kin_phone),
      allergies: opt(form.allergies),
      blood_group: opt(form.blood_group),
      chronic_conditions: opt(form.chronic_conditions),
      billing_account_id: null,
    };
    try {
      if (editing) {
        const updated = await updatePatient(editing.id, input);
        showToast(`Patient ${updated.patient_number} updated`);
        editing = null;
      } else {
        const created = await createPatient(input, uuid());
        showToast(`Registered ${created.patient_number}`);
        startNew();
      }
      dialogOpen = false;
      await load();
    } catch (e) {
      showToast(e instanceof Error ? e.message : 'Save failed', 'err');
    }
  }
</script>

<div>
  <div class="card">
    <div class="mb-3 flex items-center gap-2">
      <input class="input" placeholder="Search name or patient number (e.g. PT-000124)…" bind:value={query} oninput={load} />
      <button class="btn" onclick={startNew}>New patient</button>
    </div>
    <div class="max-h-[60vh] overflow-auto">
      <table class="tbl">
        <thead><tr><th>Number</th><th>Name</th><th>Sex</th><th>DOB</th><th>Phone</th><th>Blood</th><th></th></tr></thead>
        <tbody>
          {#each patients as p (p.id)}
            <tr class:font-semibold={store.patient?.id === p.id}>
              <td>{p.patient_number}</td>
              <td>{p.first_name} {p.middle_name ?? ''} {p.last_name}</td>
              <td>{p.sex}</td>
              <td>{p.date_of_birth ?? '—'}</td>
              <td>{p.phone ?? '—'}</td>
              <td>{p.blood_group ?? '—'}</td>
              <td class="whitespace-nowrap">
                <button class="btn" onclick={() => loadEncounters(p)}>Open</button>
                <button class="btn" onclick={() => startEdit(p)}>Edit</button>
              </td>
            </tr>
            {#if p.allergies}<tr><td colspan="7" style="color:var(--danger)">Allergy: {p.allergies}</td></tr>{/if}
          {/each}
          {#if !patients.length}<tr><td colspan="7" class="muted">No patients found.</td></tr>{/if}
        </tbody>
      </table>
    </div>

    {#if store.patient}
      <div class="mt-4 border-t pt-3" style="border-color:var(--border)">
        <h4 class="font-semibold">
          {store.patient.patient_number} — {store.patient.first_name} {store.patient.last_name}
        </h4>
        <p class="muted text-sm">
          {store.patient.blood_group ?? 'Blood group not recorded'}
          {#if store.patient.allergies} · <span style="color:var(--danger)">Allergy: {store.patient.allergies}</span>{/if}
          {#if store.patient.chronic_conditions} · {store.patient.chronic_conditions}{/if}
        </p>
        <p class="label mt-2">Past encounters</p>
        {#if encounters.length}
          <ul class="space-y-1 text-sm">
            {#each encounters as e (e.id)}
              <li>
                <button class="btn" onclick={() => { store.encounterId = e.id; go('consultation'); }}>
                  {e.encounter_number} · {e.status}
                </button>
              </li>
            {/each}
          </ul>
        {:else}
          <p class="muted text-sm">No encounters yet. Add the patient to the queue to start one.</p>
        {/if}
      </div>
    {/if}
  </div>

  <Dialog bind:open={dialogOpen} title={editing ? `Edit ${editing.patient_number}` : 'Register patient'}>
  <form onsubmit={submit}>
    <div class="space-y-2">
      <div class="grid grid-cols-2 gap-2">
        <label class="field"><span class="label">First name *</span><input class="input" required bind:value={form.first_name} /></label>
        <label class="field"><span class="label">Middle name</span><input class="input" bind:value={form.middle_name} /></label>
      </div>
      <div class="grid grid-cols-2 gap-2">
        <label class="field"><span class="label">Last name *</span><input class="input" required bind:value={form.last_name} /></label>
        <label class="field"><span class="label">Sex *</span>
          <select class="input" bind:value={form.sex}><option>F</option><option>M</option><option>U</option></select>
        </label>
      </div>
      <div class="grid grid-cols-2 gap-2">
        <label class="field"><span class="label">Date of birth</span><input class="input" type="date" bind:value={form.date_of_birth} /></label>
        <label class="field"><span class="label">Phone</span><input class="input" bind:value={form.phone} /></label>
      </div>
      <label class="field"><span class="label">Address</span><input class="input" bind:value={form.address} /></label>
      <div class="grid grid-cols-2 gap-2">
        <label class="field"><span class="label">Next of kin</span><input class="input" bind:value={form.next_of_kin} /></label>
        <label class="field"><span class="label">Kin phone</span><input class="input" bind:value={form.next_of_kin_phone} /></label>
      </div>
      <label class="field"><span class="label">Allergies</span><input class="input" bind:value={form.allergies} placeholder="e.g. penicillin" /></label>
      <div class="grid grid-cols-2 gap-2">
        <label class="field"><span class="label">Blood group</span>
          <select class="input" bind:value={form.blood_group}>
            <option value="">—</option><option>O+</option><option>O-</option><option>A+</option>
            <option>A-</option><option>B+</option><option>B-</option><option>AB+</option><option>AB-</option>
          </select>
        </label>
        <label class="field"><span class="label">Chronic conditions</span><input class="input" bind:value={form.chronic_conditions} /></label>
      </div>
    </div>
    <div class="mt-3">
      <button class="btn btn-primary" type="submit">{editing ? 'Save changes' : 'Register'}</button>
    </div>
  </form>
  </Dialog>
</div>
