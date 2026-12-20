<script lang="ts">
  import {
    archivePatient,
    createPatient,
    fmtDate,
    listPatients,
    patientEncounters,
    restorePatient,
    updatePatient,
    uuid,
    type Encounter,
    type Patient,
  } from '../lib/api';
  import { go, selectPatient, showToast, store } from '../lib/store.svelte';
  import Dialog from '../lib/components/ui/Dialog.svelte';
  import { Plus, Settings as SettingsIcon } from 'lucide-svelte';
  import DatePicker from '../lib/components/ui/DatePicker.svelte';
  import Select from '../lib/components/ui/Select.svelte';
  import AlertDialog from '../lib/components/ui/AlertDialog.svelte';
  import Button from '../lib/components/ui/Button.svelte';
  import Field from '../lib/components/ui/Field.svelte';
  import NameId from '../lib/components/NameId.svelte';

  // Common allergens for the allergies typeahead (free text still allowed;
  // comma-separate multiples, e.g. "Penicillin, Septrin").
  const ALLERGENS = [
    'Penicillin', 'Amoxicillin', 'Ampicillin', 'Benzylpenicillin', 'Cloxacillin', 'Flucloxacillin',
    'Ceftriaxone', 'Cefotaxime', 'Cephalexin', 'Co-trimoxazole (Septrin)', 'Sulphonamides',
    'Metronidazole', 'Ibuprofen', 'Diclofenac', 'Aspirin', 'Naproxen', 'Paracetamol', 'Quinine',
    'Chloroquine', 'Doxycycline', 'Tetracycline', 'Erythromycin', 'Azithromycin', 'Gentamicin',
    'Ciprofloxacin', 'Lignocaine', 'Insulin', 'Contrast dye', 'Latex', 'Peanuts', 'Eggs', 'Milk',
    'Fish', 'Shellfish', 'Soy', 'Wheat', 'Sesame',
  ];

  // Common chronic conditions for the typeahead (free text still allowed).
  const CHRONIC_CONDITIONS = [
    'Hypertension', 'Diabetes mellitus', 'Asthma', 'HIV/AIDS', 'Tuberculosis', 'Epilepsy',
    'Arthritis', 'Heart failure', 'Chronic kidney disease', 'Peptic ulcer', 'Sickle cell disease',
    'Mental illness', 'Thyroid disorder', 'Cancer', 'Stroke (previous)',
  ];

  let patients = $state<Patient[]>([]);
  let encounters = $state<Encounter[]>([]);
  let query = $state('');
  let editing = $state<Patient | null>(null);
  let dialogOpen = $state(false);
  let saving = $state(false);
  let showArchived = $state(false);
  let archiveFor = $state<Patient | null>(null);
  let archiveOpen = $state(false);
  let archiving = $state(false);
  const blankForm = () => ({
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
  let form = $state(blankForm());
  let initialForm = $state(blankForm());
  const isDirty = $derived(JSON.stringify(form) !== JSON.stringify(initialForm));

  const opt = (v: string) => (v.trim() ? v.trim() : null);

  async function load() {
    try {
      patients = await listPatients(query, showArchived);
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
    form = blankForm();
    initialForm = blankForm();
    dialogOpen = true;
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
    initialForm = { ...form };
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
    saving = true;
    try {
      if (editing) {
        const updated = await updatePatient(editing.id, input);
        showToast(`Patient ${updated.first_name} ${updated.last_name} updated`);
        editing = null;
      } else {
        const created = await createPatient(input, uuid());
        selectPatient(created);
        showToast(`Registered ${created.first_name} ${created.last_name} — patient selected`);
      }
      dialogOpen = false;
      await load();
    } catch (e) {
      showToast(e instanceof Error ? e.message : 'Save failed', 'err');
    } finally {
      saving = false;
    }
  }

  // Archive = soft-hide (standard EMR practice): the record and its
  // history stay intact; the patient leaves lists/pickers and cannot
  // be queued until restored. Records are never hard-deleted.
  async function submitArchive() {
    if (!archiveFor || archiving) return;
    const target = archiveFor;
    archiving = true;
    try {
      await archivePatient(target.id);
      showToast(`Patient ${target.first_name} ${target.last_name} archived — record kept, hidden from lists`);
      if (store.patient?.id === target.id) {
        selectPatient(null);
        encounters = [];
      }
      archiveFor = null;
      await load();
    } catch (e) {
      showToast(e instanceof Error ? e.message : 'Archive failed', 'err');
    } finally {
      archiving = false;
    }
  }

  async function submitRestore(p: Patient) {
    try {
      await restorePatient(p.id);
      showToast(`Patient ${p.first_name} ${p.last_name} restored`);
      await load();
    } catch (e) {
      showToast(e instanceof Error ? e.message : 'Restore failed', 'err');
    }
  }
</script>

<div>
  <div class="card">
    <div class="mb-3 flex items-center gap-2">
      <input class="input" placeholder="Search name or patient number (e.g. PT-000124)…" bind:value={query} oninput={load} />
      <label class="flex shrink-0 items-center gap-1.5 text-sm"><input type="checkbox" bind:checked={showArchived} onchange={() => void load()} /> Show archived</label>
      <Button onclick={startNew}><Plus size={14} aria-hidden="true" /> New patient</Button>
    </div>
    <div class="table-wrap table-wrap-sticky max-h-[60vh] overflow-auto">
      <table class="tbl">
        <thead><tr><th>Name</th><th>Sex</th><th>DOB</th><th>Phone</th><th>Blood</th><th></th></tr></thead>
        <tbody>
          {#each patients as p (p.id)}
            <tr class:font-semibold={store.patient?.id === p.id} class:opacity-60={Boolean(p.archived_at)}>
              <td>
                <NameId
                  name={`${p.first_name} ${p.middle_name ?? ''} ${p.last_name}`}
                  id={p.patient_number}
                  facts={[
                    `${p.sex}${p.date_of_birth ? ` · DOB ${p.date_of_birth}` : ''}`,
                    p.phone ? `Phone ${p.phone}` : null,
                    p.blood_group ? `Blood group ${p.blood_group}` : null,
                    p.allergies ? `Allergy: ${p.allergies}` : null,
                  ]}
                />
              </td>
              <td>{p.sex}</td>
              <td>{p.date_of_birth ?? '—'}</td>
              <td>{p.phone ?? '—'}</td>
              <td>{p.blood_group ?? '—'}</td>
              <td class="whitespace-nowrap">
                {#if p.archived_at}
                  <span class="muted mr-1 text-xs font-semibold">Archived</span>
                  <Button size="sm" onclick={() => void submitRestore(p)}>Restore</Button>
                {:else}
                  <Button onclick={() => loadEncounters(p)}>Open</Button>
                  <Button size="sm" onclick={() => startEdit(p)}><SettingsIcon size={13} aria-hidden="true" /> Edit</Button>
                  <Button size="sm" variant="ghost" onclick={() => { archiveFor = p; archiveOpen = true; }}>Archive</Button>
                {/if}
              </td>
            </tr>
            {#if p.allergies}<tr><td class="text-danger" colspan="6">Allergy: {p.allergies}</td></tr>{/if}
          {/each}
          {#if !patients.length}<tr><td colspan="6" class="muted">No patients found.</td></tr>{/if}
        </tbody>
      </table>
    </div>

    {#if store.patient}
      <div class="mt-4 border-t pt-3 border-border">
        <h4 class="font-semibold">
          <NameId
            name={`${store.patient.first_name} ${store.patient.last_name}`}
            id={store.patient.patient_number}
            facts={[
              store.patient.blood_group ? `Blood group ${store.patient.blood_group}` : null,
              store.patient.allergies ? `Allergy: ${store.patient.allergies}` : null,
              store.patient.chronic_conditions,
            ]}
          />
        </h4>
        <p class="muted text-sm">
          {store.patient.blood_group ?? 'Blood group not recorded'}
          {#if store.patient.allergies} · <span class="text-danger">Allergy: {store.patient.allergies}</span>{/if}
          {#if store.patient.chronic_conditions} · {store.patient.chronic_conditions}{/if}
        </p>
        <p class="label mt-2">Past encounters</p>
        {#if encounters.length}
          <ul class="space-y-1 text-sm">
            {#each encounters as e (e.id)}
              <li>
                <Button onclick={() => { store.encounterId = e.id; go('consultation'); }}>
                  {fmtDate(e.started_at)} · {e.status}
                </Button>
              </li>
            {/each}
          </ul>
        {:else}
          <p class="muted text-sm">No encounters yet. Add the patient to the queue to start one.</p>
        {/if}
      </div>
    {/if}
  </div>

  {#snippet patientFooter(requestClose: () => void)}
    <div class="flex justify-end gap-2">
      <Button type="button" onclick={() => requestClose()}>Cancel</Button>
      <Button type="submit" form="patient-form" variant="primary" loading={saving}>{saving ? 'Saving…' : editing ? 'Save changes' : 'Register'}</Button>
    </div>
  {/snippet}

  <Dialog bind:open={dialogOpen} placement="right" dirty={isDirty} title={editing ? `Edit ${editing.first_name} ${editing.last_name}` : 'Register patient'} footer={patientFooter}>
  <form id="patient-form" onsubmit={submit}>
    <div class="space-y-4">
      <section>
        <h4 class="mb-2 font-semibold">Identity</h4>
        <div class="space-y-2">
          <div class="grid grid-cols-1 @sm:grid-cols-2 gap-2">
            <Field label="First name" forId="pf-first-name" required><input id="pf-first-name" class="input" required bind:value={form.first_name} /></Field>
            <Field label="Middle name" forId="pf-middle-name"><input id="pf-middle-name" class="input" bind:value={form.middle_name} /></Field>
          </div>
          <div class="grid grid-cols-1 @sm:grid-cols-2 gap-2">
            <Field label="Last name" forId="pf-last-name" required><input id="pf-last-name" class="input" required bind:value={form.last_name} /></Field>
            <Field label="Sex" required><Select ariaLabel="Sex" bind:value={form.sex} options={['F', 'M', 'U'].map((v) => ({ value: v, label: v }))} /></Field>
          </div>
          <div class="grid grid-cols-1 @sm:grid-cols-2 gap-2">
            <Field label="Date of birth"><DatePicker bind:value={form.date_of_birth} label="Date of birth" maxValue={new Date().toISOString().slice(0, 10)} /></Field>
            <Field label="Phone" forId="pf-phone"><input id="pf-phone" class="input" bind:value={form.phone} /></Field>
          </div>
        </div>
      </section>
      <section>
        <h4 class="mb-2 font-semibold">Clinical safety</h4>
        <div class="space-y-2">
          <Field label="Allergies" forId="pf-allergies" hint="Shown in red on the patient banner everywhere"><input id="pf-allergies" class="input" list="pf-allergies-list" bind:value={form.allergies} placeholder="e.g. penicillin" /></Field>
          <datalist id="pf-allergies-list">
            {#each ALLERGENS as a (a)}<option value={a}></option>{/each}
          </datalist>
          <div class="grid grid-cols-1 @sm:grid-cols-2 gap-2">
            <Field label="Blood group"><Select allowEmpty ariaLabel="Blood group" bind:value={form.blood_group} options={[{ value: '', label: '—' }, ...['O+', 'O-', 'A+', 'A-', 'B+', 'B-', 'AB+', 'AB-'].map((v) => ({ value: v, label: v }))]} /></Field>
            <Field label="Chronic conditions" forId="pf-chronic"><input id="pf-chronic" class="input" list="pf-chronic-list" bind:value={form.chronic_conditions} /></Field>
            <datalist id="pf-chronic-list">
              {#each CHRONIC_CONDITIONS as c (c)}<option value={c}></option>{/each}
            </datalist>
          </div>
        </div>
      </section>
      <section>
        <h4 class="mb-2 font-semibold">Contact & next of kin</h4>
        <div class="space-y-2">
          <Field label="Address" forId="pf-address"><input id="pf-address" class="input" bind:value={form.address} /></Field>
          <div class="grid grid-cols-1 @sm:grid-cols-2 gap-2">
            <Field label="Next of kin" forId="pf-next-of-kin"><input id="pf-next-of-kin" class="input" bind:value={form.next_of_kin} /></Field>
            <Field label="Kin phone" forId="pf-next-of-kin-phone"><input id="pf-next-of-kin-phone" class="input" bind:value={form.next_of_kin_phone} /></Field>
          </div>
        </div>
      </section>
    </div>
  </form>
  </Dialog>

  {#if archiveFor}
    <AlertDialog
      bind:open={archiveOpen}
      title="Archive this patient?"
      description={`${archiveFor.first_name} ${archiveFor.last_name} (${archiveFor.patient_number}) will be hidden from patient lists and pickers and cannot be queued for visits. The record and its history are kept intact and the patient can be restored later — records are never deleted.`}
      confirmLabel={archiving ? 'Archiving…' : 'Archive patient'}
      danger
      onConfirm={() => void submitArchive()}
    />
  {/if}
</div>
