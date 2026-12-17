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
  import EncounterPicker from '../lib/components/EncounterPicker.svelte';
  import Select from '../lib/components/ui/Select.svelte';
  import { go, selectPatient, showToast, store } from '../lib/store.svelte';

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
      localStorage.setItem(`soap-draft-${store.encounterId}`, JSON.stringify(note));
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
        {#if store.patient.allergies}<span style="color:var(--danger)"> · Allergy: {store.patient.allergies}</span>{/if}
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
      <button class="btn" onclick={invoice}>Generate invoice</button>
      <button class="btn btn-danger" onclick={close}>Close encounter</button>
    {/if}
  </div>
{/if}

{#if error}
  <div class="card" style="color:var(--danger)">{error}</div>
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
          <label class="field"><span class="label">Temp °C</span><input class="input" type="number" step="0.1" bind:value={vitals.temperature} /></label>
          <label class="field"><span class="label">Systolic</span><input class="input" type="number" bind:value={vitals.blood_pressure_systolic} /></label>
          <label class="field"><span class="label">Diastolic</span><input class="input" type="number" bind:value={vitals.blood_pressure_diastolic} /></label>
          <label class="field"><span class="label">Pulse</span><input class="input" type="number" bind:value={vitals.pulse} /></label>
          <label class="field"><span class="label">Resp rate</span><input class="input" type="number" bind:value={vitals.respiratory_rate} /></label>
          <label class="field"><span class="label">SpO₂ %</span><input class="input" type="number" bind:value={vitals.spo2} /></label>
          <label class="field"><span class="label">Weight kg</span><input class="input" type="number" step="0.1" bind:value={vitals.weight} /></label>
          <label class="field"><span class="label">Height cm</span><input class="input" type="number" step="0.1" bind:value={vitals.height} /></label>
          <label class="field"><span class="label">Glucose</span><input class="input" type="number" step="0.1" bind:value={vitals.blood_glucose} /></label>
          <label class="field"><span class="label">Pain 0–10</span><input class="input" type="number" bind:value={vitals.pain_score} /></label>
          <div class="flex items-end"><button class="btn btn-primary" type="submit">Record vitals</button></div>
        </form>
      </section>

      <section class="card">
        <h4 class="mb-2 font-semibold">Diagnoses</h4>
        {#if detail.diagnoses.length}
          <ul class="mb-3 space-y-1 text-sm">
            {#each detail.diagnoses as d (d.id)}
              <li><span class="badge">{d.icd10_code ?? 'uncoded'}</span> {d.description} <span class="muted">({d.diagnosis_type})</span></li>
            {/each}
          </ul>
        {/if}
        <form onsubmit={submitDiagnosis} class="space-y-2">
          <label class="field"><span class="label">Description *</span>
            <input class="input" required bind:value={diagnosis.description} placeholder="Search or type e.g. malaria…" oninput={() => searchCatalogue(diagnosis.description)} />
          </label>
          {#if catalogueHits.length}
            <div class="max-h-40 overflow-auto rounded-lg border" style="border-color:var(--border)">
              {#each catalogueHits.slice(0, 8) as h (h.id)}
                <button type="button" class="block w-full px-3 py-1.5 text-left hover:opacity-80" onclick={() => { diagnosis.description = h.description; diagnosis.icd10_code = h.icd10_code ?? ''; diagnosis.catalogue_id = h.id; catalogueHits = []; }}>
                  <span class="badge">{h.icd10_code ?? '—'}</span> {h.description} <span class="muted">{h.category}</span>
                </button>
              {/each}
            </div>
          {/if}
          <div class="grid grid-cols-2 gap-2">
            <label class="field"><span class="label">ICD-10 code</span><input class="input" bind:value={diagnosis.icd10_code} /></label>
            <label class="field"><span class="label">Type</span>
              <select class="input" bind:value={diagnosis.diagnosis_type}><option>PROVISIONAL</option><option>CONFIRMED</option><option>DIFFERENTIAL</option></select>
            </label>
          </div>
          <button class="btn" type="submit">Add diagnosis</button>
        </form>
      </section>
    </div>

    <div class="space-y-4">
      <section class="card">
        <h4 class="mb-2 font-semibold">SOAP note {editingNoteId ? '(editing)' : ''}</h4>
        <form class="space-y-2" onsubmit={submitNote}>
          <label class="field"><span class="label">Subjective</span><textarea class="input" rows="2" bind:value={note.subjective}></textarea></label>
          <label class="field"><span class="label">Objective</span><textarea class="input" rows="2" bind:value={note.objective}></textarea></label>
          <label class="field"><span class="label">Assessment</span><textarea class="input" rows="2" bind:value={note.assessment}></textarea></label>
          <label class="field"><span class="label">Plan</span><textarea class="input" rows="2" bind:value={note.plan}></textarea></label>
          <button class="btn btn-primary" type="submit">{editingNoteId ? 'Save note' : 'Add note'}</button>
          {#if editingNoteId}<button class="btn" type="button" onclick={() => { editingNoteId = ''; note = { subjective: '', objective: '', assessment: '', plan: '' }; }}>Cancel edit</button>{/if}
        </form>
        {#each detail.notes as n (n.id)}
          <div class="mt-3 border-t pt-2" style="border-color:var(--border)">
            <p class="text-sm">
              <span class="badge" class:badge-ok={n.status === 'SIGNED'}>{n.status}</span>
              <span class="muted">{fmtDate(n.created_at)}</span>
            </p>
            {#if n.subjective}<p class="text-sm"><strong>S:</strong> {n.subjective}</p>{/if}
            {#if n.objective}<p class="text-sm"><strong>O:</strong> {n.objective}</p>{/if}
            {#if n.assessment}<p class="text-sm"><strong>A:</strong> {n.assessment}</p>{/if}
            {#if n.plan}<p class="text-sm"><strong>P:</strong> {n.plan}</p>{/if}
            {#if n.status !== 'SIGNED'}
              <div class="mt-1 flex gap-2">
                <button class="btn" onclick={() => { editingNoteId = n.id; note = { subjective: n.subjective, objective: n.objective, assessment: n.assessment, plan: n.plan }; }}>Edit</button>
                <button class="btn btn-primary" onclick={async () => { try { await signClinicalNote(n.id); showToast('Note signed'); await loadDetail(store.encounterId); } catch (e) { showToast(e instanceof Error ? e.message : 'Sign failed', 'err'); } }}>Sign</button>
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
              <li>{p.prescription_number} — <span class="badge">{p.status}</span></li>
            {/each}
          </ul>
        {/if}
        <form class="space-y-2" onsubmit={submitPrescription}>
          <div class="field"><span class="label">Medicine</span>
            <Select
              options={medicines.map((m) => ({ value: m.medicine.id, label: `${m.medicine.name} (stock ${m.quantity_remaining})` }))}
              bind:value={rx.medicine_id}
              placeholder="— select medicine —"
            />
          </div>
          <div class="grid grid-cols-3 gap-2">
            <label class="field"><span class="label">Dose</span><input class="input" required bind:value={rx.dose} placeholder="500mg" /></label>
            <label class="field"><span class="label">Frequency</span><input class="input" required bind:value={rx.frequency} placeholder="BD" /></label>
            <label class="field"><span class="label">Duration</span><input class="input" required bind:value={rx.duration} placeholder="3 days" /></label>
            <label class="field"><span class="label">Quantity</span><input class="input" type="number" min="1" required bind:value={rx.quantity} /></label>
            <label class="field"><span class="label">Route</span><input class="input" bind:value={rx.route} /></label>
            <label class="field"><span class="label">Instructions</span><input class="input" bind:value={rx.instructions} /></label>
          </div>
          <button class="btn" type="submit">Add prescription</button>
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
