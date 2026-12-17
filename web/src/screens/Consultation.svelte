<script lang="ts">
  import {
    addDiagnosis,
    addVitals,
    closeEncounter,
    createClinicalNote,
    createPrescription,
    encounterDetail,
    ensureInvoice,
    listDiagnosisCatalogue,
    listMedicines,
    signClinicalNote,
    updateClinicalNote,
    fmtDate,
    type DiagnosisCatalogueEntry,
    type EncounterDetail,
    type MedicineStock,
  } from '../lib/api';
  import PatientPicker from '../lib/components/PatientPicker.svelte';
  import Button from '../lib/components/ui/Button.svelte';
  import Field from '../lib/components/ui/Field.svelte';
  import EncounterPicker from '../lib/components/EncounterPicker.svelte';
  import Select from '../lib/components/ui/Select.svelte';
  import { go, selectPatient, showToast, store } from '../lib/store.svelte';
  import { Activity, Pill, Plus, Settings as SettingsIcon } from 'lucide-svelte';
  import Badge, { badgeVariant } from '../lib/components/ui/Badge.svelte';

  let detail = $state<EncounterDetail | null>(null);
  let medicines = $state<MedicineStock[]>([]);
  let catalogueHits = $state<DiagnosisCatalogueEntry[]>([]);
  let error = $state('');

  let vitals = $state({
    temperature: '', blood_pressure_systolic: '', blood_pressure_diastolic: '',
    pulse: '', respiratory_rate: '', spo2: '', weight: '', height: '', blood_glucose: '', pain_score: '',
  });
  let note = $state({ subjective: '', objective: '', assessment: '', plan: '' });
  let editingNoteId = $state('');
  let draftSavedAt = $state('');
  const noteDirty = $derived(Boolean(note.subjective || note.objective || note.assessment || note.plan));
  let diagnosis = $state({ icd10_code: '', description: '', diagnosis_type: 'PROVISIONAL', catalogue_id: '' });
  let rx = $state({ medicine_id: '', dose: '', route: 'oral', frequency: '', duration: '', quantity: '1', instructions: '' });

  $effect(() => {
    void store.refreshTick;
    const id = store.encounterId;
    if (!id) {
      detail = null;
      return;
    }
    void loadDetail(id);
    loadDraft(id);
  });
  $effect(() => {
    // Autosave the in-progress SOAP draft per encounter.
    if (store.encounterId && !editingNoteId) {
      const empty = !note.subjective && !note.objective && !note.assessment && !note.plan;
      if (empty) {
        localStorage.removeItem(`soap-draft-${store.encounterId}`);
        draftSavedAt = '';
      } else {
        localStorage.setItem(`soap-draft-${store.encounterId}`, JSON.stringify(note));
        draftSavedAt = new Date().toLocaleTimeString();
      }
    }
  });

  async function loadDetail(id: string) {
    try {
      detail = await encounterDetail(id);
      error = '';
      if (!store.patient && detail) selectPatient(detail.patient);
    } catch (e) {
      error = e instanceof Error ? e.message : 'Could not load encounter';
      detail = null;
    }
  }
  async function loadMedicines() {
    try {
      medicines = await listMedicines(true);
    } catch {
      medicines = [];
    }
  }
  void loadMedicines();

  function loadDraft(id: string) {
    try {
      const raw = localStorage.getItem(`soap-draft-${id}`);
      if (raw && !editingNoteId) note = { ...note, ...(JSON.parse(raw) as typeof note) };
    } catch {
      // ignore corrupt draft
    }
  }

  const num = (v: string) => (v.trim() === '' ? null : Number(v));

  async function submitVitals(ev: SubmitEvent) {
    ev.preventDefault();
    if (!store.encounterId) return;
    try {
      await addVitals(store.encounterId, {
        temperature: num(vitals.temperature),
        blood_pressure_systolic: num(vitals.blood_pressure_systolic),
        blood_pressure_diastolic: num(vitals.blood_pressure_diastolic),
        pulse: num(vitals.pulse),
        respiratory_rate: num(vitals.respiratory_rate),
        spo2: num(vitals.spo2),
        weight: num(vitals.weight),
        height: num(vitals.height),
        blood_glucose: num(vitals.blood_glucose),
        pain_score: num(vitals.pain_score),
      });
      showToast('Vitals recorded');
      await loadDetail(store.encounterId);
    } catch (e) {
      showToast(e instanceof Error ? e.message : 'Vitals failed', 'err');
    }
  }

  async function submitNote(ev: SubmitEvent) {
    ev.preventDefault();
    if (!store.encounterId) return;
    try {
      if (editingNoteId) {
        await updateClinicalNote(editingNoteId, note);
        showToast('Note updated');
        editingNoteId = '';
      } else {
        await createClinicalNote(store.encounterId, note);
        showToast('Note added');
        localStorage.removeItem(`soap-draft-${store.encounterId}`);
      }
      note = { subjective: '', objective: '', assessment: '', plan: '' };
      await loadDetail(store.encounterId);
    } catch (e) {
      showToast(e instanceof Error ? e.message : 'Note failed', 'err');
    }
  }

  async function searchCatalogue(q: string) {
    if (q.trim().length < 2) {
      catalogueHits = [];
      return;
    }
    try {
      catalogueHits = await listDiagnosisCatalogue(q);
    } catch {
      catalogueHits = [];
    }
  }

  async function submitDiagnosis(ev: SubmitEvent) {
    ev.preventDefault();
    if (!store.encounterId) return;
    try {
      await addDiagnosis(store.encounterId, {
        icd10_code: diagnosis.icd10_code.trim() || null,
        description: diagnosis.description,
        diagnosis_type: diagnosis.diagnosis_type || null,
        catalogue_id: diagnosis.catalogue_id || null,
        save_to_catalogue: false,
        category: null,
      });
      showToast('Diagnosis added');
      diagnosis = { icd10_code: '', description: '', diagnosis_type: 'PROVISIONAL', catalogue_id: '' };
      catalogueHits = [];
      await loadDetail(store.encounterId);
    } catch (e) {
      showToast(e instanceof Error ? e.message : 'Diagnosis failed', 'err');
    }
  }

  async function submitPrescription(ev: SubmitEvent) {
    ev.preventDefault();
    if (!store.encounterId || !rx.medicine_id) return showToast('Pick a medicine', 'err');
    try {
      await createPrescription(store.encounterId, {
        items: [{
          medicine_id: rx.medicine_id,
          dose: rx.dose,
          route: rx.route,
          frequency: rx.frequency,
          duration: rx.duration,
          quantity: Number(rx.quantity),
          instructions: rx.instructions || null,
        }],
      });
      showToast('Prescription created — send to pharmacy');
      rx = { medicine_id: '', dose: '', route: 'oral', frequency: '', duration: '', quantity: '1', instructions: '' };
      await loadDetail(store.encounterId);
    } catch (e) {
      showToast(e instanceof Error ? e.message : 'Prescription failed', 'err');
    }
  }

  async function close() {
    if (!store.encounterId) return;
    try {
      await closeEncounter(store.encounterId);
      showToast('Encounter closed');
      await loadDetail(store.encounterId);
    } catch (e) {
      showToast(e instanceof Error ? e.message : 'Close failed', 'err');
    }
  }

  async function invoice() {
    if (!store.encounterId) return;
    try {
      await ensureInvoice(store.encounterId);
      showToast('Invoice ready in Billing');
      go('billing');
    } catch (e) {
      showToast(e instanceof Error ? e.message : 'Invoice failed', 'err');
    }
  }
</script>

{#if !store.patient}
  <div class="card max-w-xl">
    <h3 class="mb-3 font-semibold">Consultation</h3>
    <p class="muted mb-3">Pick a patient, then an encounter (start one from the Queue if needed).</p>
    <PatientPicker onselect={(p) => selectPatient(p)} />
  </div>
{:else}
  <div class="card mb-4 flex flex-wrap items-end gap-3">
    <div>
      <p class="text-lg font-semibold">
        {store.patient.patient_number} — {store.patient.first_name} {store.patient.last_name}
      </p>
      <p class="muted text-sm">
        {store.patient.sex} · {store.patient.date_of_birth ?? 'DOB —'} · {store.patient.blood_group ?? 'Blood group —'}
        {#if store.patient.allergies}<span class="text-danger"> · Allergy: {store.patient.allergies}</span>{/if}
        {#if store.patient.chronic_conditions} · {store.patient.chronic_conditions}{/if}
      </p>
    </div>
    <div class="min-w-64 flex-1">
      <PatientPicker label="Change patient" onselect={(p) => selectPatient(p)} />
    </div>
    <div class="min-w-56">
      <EncounterPicker />
    </div>
    {#if detail?.encounter.status === 'IN_PROGRESS'}
      <Button onclick={invoice}>Generate invoice</Button>
      <Button variant="danger" onclick={close}>Close encounter</Button>
    {/if}
  </div>
{/if}

{#if error}
  <div class="card text-danger">{error}</div>
{:else if detail}
  <div class="grid gap-4 xl:grid-cols-2">
    <div class="space-y-4">
      <section class="card">
        <h4 class="mb-2 font-semibold">Vitals</h4>
        {#if detail.vitals.length}
          <table class="tbl mb-3">
            <thead><tr><th>Time</th><th>Temp</th><th>BP</th><th>Pulse</th><th>SpO₂</th><th>Wt</th></tr></thead>
            <tbody>
              {#each detail.vitals as v (v.id)}
                <tr>
                  <td>{fmtDate(v.recorded_at)}</td><td>{v.temperature ?? '—'}</td>
                  <td>{v.blood_pressure_systolic ?? '—'}/{v.blood_pressure_diastolic ?? '—'}</td>
                  <td>{v.pulse ?? '—'}</td><td>{v.spo2 ?? '—'}</td><td>{v.weight ?? '—'}</td>
                </tr>
              {/each}
            </tbody>
          </table>
        {/if}
        <form class="grid grid-cols-3 gap-2" onsubmit={submitVitals}>
          <Field label="Temp °C" forId="co-temp-c"><input id="co-temp-c" class="input" type="number" step="0.1" bind:value={vitals.temperature} /></Field>
          <Field label="Systolic" forId="co-systolic"><input id="co-systolic" class="input" type="number" bind:value={vitals.blood_pressure_systolic} /></Field>
          <Field label="Diastolic" forId="co-diastolic"><input id="co-diastolic" class="input" type="number" bind:value={vitals.blood_pressure_diastolic} /></Field>
          <Field label="Pulse" forId="co-pulse"><input id="co-pulse" class="input" type="number" bind:value={vitals.pulse} /></Field>
          <Field label="Resp rate" forId="co-resp-rate"><input id="co-resp-rate" class="input" type="number" bind:value={vitals.respiratory_rate} /></Field>
          <Field label="SpO₂ %" forId="co-spo"><input id="co-spo" class="input" type="number" bind:value={vitals.spo2} /></Field>
          <Field label="Weight kg" forId="co-weight-kg"><input id="co-weight-kg" class="input" type="number" step="0.1" bind:value={vitals.weight} /></Field>
          <Field label="Height cm" forId="co-height-cm"><input id="co-height-cm" class="input" type="number" step="0.1" bind:value={vitals.height} /></Field>
          <Field label="Glucose" forId="co-glucose"><input id="co-glucose" class="input" type="number" step="0.1" bind:value={vitals.blood_glucose} /></Field>
          <Field label="Pain 0–10" forId="co-pain-0-10"><input id="co-pain-0-10" class="input" type="number" bind:value={vitals.pain_score} /></Field>
          <div class="flex items-end"><Button variant="primary" type="submit"><Activity size={14} aria-hidden="true" /> Record vitals</Button></div>
        </form>
      </section>

      <section class="card">
        <h4 class="mb-2 font-semibold">Diagnoses</h4>
        {#if detail.diagnoses.length}
          <ul class="mb-3 space-y-1 text-sm">
            {#each detail.diagnoses as d (d.id)}
              <li><Badge>{d.icd10_code ?? 'uncoded'}</Badge> {d.description} <span class="muted">({d.diagnosis_type})</span></li>
            {/each}
          </ul>
        {/if}
        <form onsubmit={submitDiagnosis} class="space-y-2">
          <Field label="Description" forId="co-description" required>
            <input id="co-description" class="input" required bind:value={diagnosis.description} placeholder="Search or type e.g. malaria…" oninput={() => searchCatalogue(diagnosis.description)} />
          </Field>
          {#if catalogueHits.length}
            <div class="max-h-40 overflow-auto rounded-lg border border-border">
              {#each catalogueHits.slice(0, 8) as h (h.id)}
                <button type="button" class="block w-full px-3 py-1.5 text-left hover:opacity-80" onclick={() => { diagnosis.description = h.description; diagnosis.icd10_code = h.icd10_code ?? ''; diagnosis.catalogue_id = h.id; catalogueHits = []; }}>
                  <Badge>{h.icd10_code ?? '—'}</Badge> {h.description} <span class="muted">{h.category}</span>
                </button>
              {/each}
            </div>
          {/if}
          <div class="grid grid-cols-2 gap-2">
            <Field label="ICD-10 code" forId="co-icd-10-code"><input id="co-icd-10-code" class="input" bind:value={diagnosis.icd10_code} /></Field>
            <Field label="Type">
              <Select ariaLabel="Type" bind:value={diagnosis.diagnosis_type} options={['PROVISIONAL', 'CONFIRMED', 'DIFFERENTIAL'].map((v) => ({ value: v, label: v }))} />
            </Field>
          </div>
          <Button type="submit"><Plus size={14} aria-hidden="true" /> Add diagnosis</Button>
        </form>
      </section>
    </div>

    <div class="space-y-4">
      <section class="card">
        <h4 class="mb-2 font-semibold">SOAP note {editingNoteId ? '(editing)' : ''}</h4>
        {#if editingNoteId}
          <p class="muted mb-2 text-xs">Editing a saved note — changes are not autosaved. Save or cancel to return to a draft.</p>
        {:else if noteDirty}
          <p class="muted mb-2 text-xs">Draft saved locally{draftSavedAt ? ` · ${draftSavedAt}` : ''} — restored if you leave and return.</p>
        {/if}
        <form class="space-y-2" onsubmit={submitNote}>
          <Field label="Subjective" forId="co-subjective"><textarea id="co-subjective" class="input" rows="2" bind:value={note.subjective}></textarea></Field>
          <Field label="Objective" forId="co-objective"><textarea id="co-objective" class="input" rows="2" bind:value={note.objective}></textarea></Field>
          <Field label="Assessment" forId="co-assessment"><textarea id="co-assessment" class="input" rows="2" bind:value={note.assessment}></textarea></Field>
          <Field label="Plan" forId="co-plan"><textarea id="co-plan" class="input" rows="2" bind:value={note.plan}></textarea></Field>
          <Button variant="primary" type="submit">{editingNoteId ? 'Save note' : 'Add note'}</Button>
          {#if editingNoteId}<Button type="button" onclick={() => { editingNoteId = ''; note = { subjective: '', objective: '', assessment: '', plan: '' }; }}>Cancel edit</Button>{/if}
        </form>
        {#each detail.notes as n (n.id)}
          <div class="mt-3 border-t pt-2 border-border">
            <p class="text-sm">
              <Badge variant={badgeVariant(n.status)}>{n.status}</Badge>
              <span class="muted">{fmtDate(n.created_at)}</span>
            </p>
            {#if n.subjective}<p class="text-sm"><strong>S:</strong> {n.subjective}</p>{/if}
            {#if n.objective}<p class="text-sm"><strong>O:</strong> {n.objective}</p>{/if}
            {#if n.assessment}<p class="text-sm"><strong>A:</strong> {n.assessment}</p>{/if}
            {#if n.plan}<p class="text-sm"><strong>P:</strong> {n.plan}</p>{/if}
            {#if n.status !== 'SIGNED'}
              <div class="mt-1 flex gap-2">
                <Button onclick={() => { editingNoteId = n.id; note = { subjective: n.subjective, objective: n.objective, assessment: n.assessment, plan: n.plan }; }}><SettingsIcon size={13} aria-hidden="true" /> Edit</Button>
                <Button variant="primary" onclick={async () => { try { await signClinicalNote(n.id); showToast('Note signed'); await loadDetail(store.encounterId); } catch (e) { showToast(e instanceof Error ? e.message : 'Sign failed', 'err'); } }}>Sign</Button>
              </div>
            {/if}
          </div>
        {/each}
      </section>

      <section class="card">
        <h4 class="mb-2 font-semibold">Prescriptions</h4>
        {#if detail.prescriptions.length}
          <ul class="mb-3 space-y-1 text-sm">
            {#each detail.prescriptions as p (p.id)}
              <li>{p.prescription_number} — <Badge variant={badgeVariant(p.status)}>{p.status}</Badge></li>
            {/each}
          </ul>
        {/if}
        <form class="space-y-2" onsubmit={submitPrescription}>
          <Field label="Medicine">
            <Select ariaLabel="Medicine"
              options={medicines.map((m) => ({ value: m.id, label: `${m.name} (stock ${m.quantity_remaining})` }))}
              bind:value={rx.medicine_id}
              placeholder="— select medicine —"
            />
          </Field>
          <div class="grid grid-cols-3 gap-2">
            <Field label="Dose" forId="co-dose" required><input id="co-dose" class="input" required bind:value={rx.dose} placeholder="500mg" /></Field>
            <Field label="Frequency" forId="co-frequency" required><input id="co-frequency" class="input" required bind:value={rx.frequency} placeholder="BD" /></Field>
            <Field label="Duration" forId="co-duration" required><input id="co-duration" class="input" required bind:value={rx.duration} placeholder="3 days" /></Field>
            <Field label="Quantity" forId="co-quantity" required><input id="co-quantity" class="input" type="number" min="1" required bind:value={rx.quantity} /></Field>
            <Field label="Route" forId="co-route"><input id="co-route" class="input" bind:value={rx.route} /></Field>
            <Field label="Instructions" forId="co-instructions"><input id="co-instructions" class="input" bind:value={rx.instructions} /></Field>
          </div>
          <Button type="submit"><Pill size={14} aria-hidden="true" /> Add prescription</Button>
        </form>
        {#if detail.lab_orders.length}
          <p class="label mt-4">Lab orders on this encounter</p>
          <ul class="text-sm">{#each detail.lab_orders as lo (lo.id)}<li>{lo.order_number} · {lo.status}</li>{/each}</ul>
        {/if}
      </section>
    </div>
  </div>
{:else if store.patient}
  <p class="muted">Start an encounter from the Queue (Call → Start), then it appears here.</p>
{/if}
