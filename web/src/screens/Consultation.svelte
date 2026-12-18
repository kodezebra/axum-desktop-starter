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
  import { Activity, Pill, Plus, Settings as SettingsIcon, TriangleAlert, X } from 'lucide-svelte';
  import AlertDialog from '../lib/components/ui/AlertDialog.svelte';
  import Badge, { badgeVariant } from '../lib/components/ui/Badge.svelte';

  let detail = $state<EncounterDetail | null>(null);
  let medicines = $state<MedicineStock[]>([]);
  let catalogueHits = $state<DiagnosisCatalogueEntry[]>([]);
  let error = $state('');

  const blankVitals = () => ({
    temperature: '', blood_pressure_systolic: '', blood_pressure_diastolic: '',
    pulse: '', respiratory_rate: '', spo2: '', weight: '', height: '', blood_glucose: '', pain_score: '',
  });
  const blankNote = () => ({ subjective: '', objective: '', assessment: '', plan: '' });
  const blankRx = () => ({ medicine_id: '', dose: '', route: 'oral', frequency: '', duration: '', quantity: '1', instructions: '' });
  let vitals = $state(blankVitals());
  let savingVitals = $state(false);
  let vitalsSavedAt = $state('');
  // Weight/height are copy-forward stable fields, so "dirty" means a fresh reading exists.
  const vitalsCoreDirty = $derived(Boolean(
    vitals.temperature || vitals.blood_pressure_systolic || vitals.blood_pressure_diastolic ||
    vitals.pulse || vitals.respiratory_rate || vitals.spo2 || vitals.blood_glucose || vitals.pain_score,
  ));
  let note = $state(blankNote());
  let editingNoteId = $state('');
  let noteBackup = $state<{ subjective: string; objective: string; assessment: string; plan: string } | null>(null);
  let draftSavedAt = $state('');
  const noteDirty = $derived(Boolean(note.subjective || note.objective || note.assessment || note.plan));
  let diagnosis = $state({ icd10_code: '', description: '', diagnosis_type: 'PROVISIONAL', catalogue_id: '' });
  let rx = $state(blankRx());
  let savingRx = $state(false);
  let rxSavedAt = $state('');
  const rxDirty = $derived(Boolean(rx.medicine_id || rx.dose || rx.frequency || rx.duration || rx.instructions));
  let closeConfirmOpen = $state(false);
  let closingEncounter = $state(false);
  // Autosave effects must not clear drafts for an encounter loadDraft hasn't run for yet.
  let draftsLoadedFor = $state('');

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
    if (store.encounterId && !editingNoteId && draftsLoadedFor === store.encounterId) {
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

  $effect(() => {
    // Autosave vitals / prescription drafts per encounter, like the SOAP draft.
    if (store.encounterId && draftsLoadedFor === store.encounterId) {
      if (vitalsCoreDirty) {
        localStorage.setItem(`vitals-draft-${store.encounterId}`, JSON.stringify(vitals));
        vitalsSavedAt = new Date().toLocaleTimeString();
      } else {
        localStorage.removeItem(`vitals-draft-${store.encounterId}`);
        vitalsSavedAt = '';
      }
      if (rxDirty) {
        localStorage.setItem(`rx-draft-${store.encounterId}`, JSON.stringify(rx));
        rxSavedAt = new Date().toLocaleTimeString();
      } else {
        localStorage.removeItem(`rx-draft-${store.encounterId}`);
        rxSavedAt = '';
      }
    }
  });

  async function loadDetail(id: string) {
    try {
      detail = await encounterDetail(id);
      error = '';
      if (!store.patient && detail) selectPatient(detail.patient);
      // Copy forward stable measurements when the form is still blank.
      const last = detail?.vitals[detail.vitals.length - 1];
      if (last) {
        if (vitals.weight === '' && last.weight != null) vitals.weight = String(last.weight);
        if (vitals.height === '' && last.height != null) vitals.height = String(last.height);
      }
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
    draftsLoadedFor = id;
    try {
      const raw = localStorage.getItem(`soap-draft-${id}`);
      if (raw && !editingNoteId) note = { ...note, ...(JSON.parse(raw) as typeof note) };
    } catch {
      // ignore corrupt draft
    }
    try {
      const raw = localStorage.getItem(`vitals-draft-${id}`);
      if (raw) vitals = { ...blankVitals(), ...(JSON.parse(raw) as typeof vitals) };
    } catch {
      // ignore corrupt draft
    }
    try {
      const raw = localStorage.getItem(`rx-draft-${id}`);
      if (raw) rx = { ...blankRx(), ...(JSON.parse(raw) as typeof rx) };
    } catch {
      // ignore corrupt draft
    }
  }

  // Number-input bindings store numbers at runtime despite the string types above.
  const num = (v: unknown): number | null => {
    if (v == null || v === '') return null;
    const n = Number(v);
    return Number.isNaN(n) ? null : n;
  };

  const vitalsWarnings = $derived.by(() => {
    const w: string[] = [];
    const temp = num(vitals.temperature);
    if (temp != null && temp >= 38) w.push('Fever');
    const spo2 = num(vitals.spo2);
    if (spo2 != null && spo2 < 90) w.push('Low SpO₂');
    const pulse = num(vitals.pulse);
    if (pulse != null && (pulse > 120 || pulse < 50)) w.push('Pulse out of range');
    const resp = num(vitals.respiratory_rate);
    if (resp != null && resp > 24) w.push('High respiratory rate');
    const sys = num(vitals.blood_pressure_systolic);
    if (sys != null && sys >= 160) w.push('High systolic BP');
    const pain = num(vitals.pain_score);
    if (pain != null && pain >= 7) w.push('Severe pain');
    return w;
  });

  async function submitVitals(ev: SubmitEvent) {
    ev.preventDefault();
    if (!store.encounterId || savingVitals) return;
    if (!vitalsCoreDirty && !vitals.weight && !vitals.height) {
      showToast('Enter at least one vital sign', 'err');
      document.getElementById('co-temp-c')?.focus();
      return;
    }
    savingVitals = true;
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
      // Reset for the next reading cycle, keeping stable weight/height.
      vitals = { ...blankVitals(), weight: vitals.weight, height: vitals.height };
      await loadDetail(store.encounterId);
      document.getElementById('co-temp-c')?.focus();
    } catch (e) {
      showToast(e instanceof Error ? e.message : 'Vitals failed', 'err');
    } finally {
      savingVitals = false;
    }
  }

  function startEditNote(n: { id: string; subjective: string; objective: string; assessment: string; plan: string }) {
    // Preserve any in-progress new-note draft while editing a saved note.
    if (!editingNoteId && noteDirty) noteBackup = { ...note };
    editingNoteId = n.id;
    note = { subjective: n.subjective, objective: n.objective, assessment: n.assessment, plan: n.plan };
  }

  function cancelEditNote() {
    editingNoteId = '';
    note = noteBackup ?? blankNote();
    noteBackup = null;
  }

  async function submitNote(ev: SubmitEvent) {
    ev.preventDefault();
    if (!store.encounterId) return;
    try {
      if (editingNoteId) {
        await updateClinicalNote(editingNoteId, note);
        showToast('Note updated');
        editingNoteId = '';
        note = noteBackup ?? blankNote();
        noteBackup = null;
      } else {
        await createClinicalNote(store.encounterId, note);
        showToast('Note added');
        localStorage.removeItem(`soap-draft-${store.encounterId}`);
        note = blankNote();
      }
      await loadDetail(store.encounterId);
    } catch (e) {
      showToast(e instanceof Error ? e.message : 'Note failed', 'err');
    }
  }

  let diagHighlight = $state(0);

  async function searchCatalogue(q: string) {
    if (q.trim().length < 2) {
      catalogueHits = [];
      return;
    }
    try {
      catalogueHits = await listDiagnosisCatalogue(q);
      diagHighlight = 0;
    } catch {
      catalogueHits = [];
    }
  }

  function pickCatalogue(h: DiagnosisCatalogueEntry) {
    diagnosis.description = h.description;
    diagnosis.icd10_code = h.icd10_code ?? '';
    diagnosis.catalogue_id = h.id;
    catalogueHits = [];
  }

  function onDiagKeydown(e: KeyboardEvent) {
    const hits = catalogueHits.slice(0, 8);
    if (e.key === 'ArrowDown' && hits.length) {
      e.preventDefault();
      diagHighlight = Math.min(diagHighlight + 1, hits.length - 1);
    } else if (e.key === 'ArrowUp' && hits.length) {
      e.preventDefault();
      diagHighlight = Math.max(diagHighlight - 1, 0);
    } else if (e.key === 'Enter' && hits[diagHighlight]) {
      e.preventDefault();
      pickCatalogue(hits[diagHighlight]);
    } else if (e.key === 'Escape') {
      catalogueHits = [];
    }
  }

  // --- SOAP insert helpers: chips + catalogue search-insert, insert-only ---
  const SUBJECTIVE_CHIPS = ['Fever', 'Headache', 'Cough', 'Body weakness', 'Vomiting', 'Abdominal pain', 'No appetite'];
  const PLAN_CHIPS = ['Continue current medication', 'Review in 3 days', 'Return if worsening', 'Rest and fluids'];
  let assessQuery = $state('');
  let assessHits = $state<DiagnosisCatalogueEntry[]>([]);

  function appendNote(field: 'subjective' | 'objective' | 'assessment' | 'plan', text: string) {
    const cur = note[field];
    const sep = !cur ? '' : field === 'objective' || field === 'plan' ? '\n' : /[.,;]\s*$/.test(cur) ? ' ' : ', ';
    note = { ...note, [field]: cur + sep + text };
  }

  async function searchAssess(q: string) {
    if (q.trim().length < 2) {
      assessHits = [];
      return;
    }
    try {
      assessHits = await listDiagnosisCatalogue(q);
    } catch {
      assessHits = [];
    }
  }

  function insertAssessment(h: DiagnosisCatalogueEntry) {
    appendNote('assessment', h.icd10_code ? `${h.description} (${h.icd10_code})` : h.description);
    assessQuery = '';
    assessHits = [];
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

  // --- Medicine typeahead (replaces the long dropdown) ---
  let medQuery = $state('');
  let medOpen = $state(false);
  let medHighlight = $state(0);
  const filteredMeds = $derived.by(() => {
    const q = medQuery.trim().toLowerCase();
    const pool = q ? medicines.filter((m) => m.name.toLowerCase().includes(q) || m.code.toLowerCase().includes(q)) : medicines;
    return pool.slice(0, 8);
  });
  const selectedMed = $derived(medicines.find((m) => m.id === rx.medicine_id));

  // Friendly single-select chips over the free-text Rx fields: clicking
  // a chip fills the input, but the input (and datalists) stay editable
  // for anything the chips don't cover ("BD after food", "every 4h").
  const FREQ_CHIPS = ['OD', 'BD', 'TDS', 'QDS', 'Nocte', 'STAT', 'PRN'];
  const ROUTE_CHIPS = [
    { value: 'oral', label: 'Oral' },
    { value: 'IV', label: 'IV' },
    { value: 'IM', label: 'IM' },
    { value: 'SC', label: 'SC' },
    { value: 'topical', label: 'Topical' },
  ];
  const DURATION_CHIPS = ['3 days', '5 days', '7 days', '2 weeks', '1 month'];
  const INSTRUCTION_CHIPS = ['After food', 'Before food', 'At night', 'When in pain'];

  function appendInstruction(text: string) {
    const cur = rx.instructions.trim();
    const sep = !cur ? '' : /[.,;]\s*$/.test(cur) ? ' ' : ', ';
    rx = { ...rx, instructions: cur + sep + text };
  }

  function chooseMed(m: MedicineStock) {
    rx = { ...rx, medicine_id: m.id };
    medQuery = '';
    medOpen = false;
  }

  function clearMed() {
    rx = { ...rx, medicine_id: '' };
    requestAnimationFrame(() => document.getElementById('co-medicine')?.focus());
  }

  function onMedKeydown(e: KeyboardEvent) {
    if (e.key === 'ArrowDown' && filteredMeds.length) {
      e.preventDefault();
      medHighlight = Math.min(medHighlight + 1, filteredMeds.length - 1);
    } else if (e.key === 'ArrowUp' && filteredMeds.length) {
      e.preventDefault();
      medHighlight = Math.max(medHighlight - 1, 0);
    } else if (e.key === 'Enter') {
      const pick = filteredMeds[medHighlight];
      if (pick) {
        e.preventDefault();
        chooseMed(pick);
      }
    } else if (e.key === 'Escape') {
      medOpen = false;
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
    if (!store.encounterId || savingRx) return;
    if (!rx.medicine_id) return showToast('Pick a medicine', 'err');
    savingRx = true;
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
      rx = blankRx();
      await loadDetail(store.encounterId);
    } catch (e) {
      showToast(e instanceof Error ? e.message : 'Prescription failed', 'err');
    } finally {
      savingRx = false;
    }
  }

  async function close() {
    if (!store.encounterId || closingEncounter) return;
    closingEncounter = true;
    try {
      await closeEncounter(store.encounterId);
      showToast('Encounter closed');
      await loadDetail(store.encounterId);
    } catch (e) {
      showToast(e instanceof Error ? e.message : 'Close failed', 'err');
    } finally {
      closingEncounter = false;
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
    <PatientPicker onselect={(p) => selectPatient(p)} onclear={() => selectPatient(null)} />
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
      <PatientPicker label="Change patient" onselect={(p) => selectPatient(p)} onclear={() => selectPatient(null)} />
    </div>
    <div class="min-w-56">
      <EncounterPicker />
    </div>
    {#if detail?.encounter.status === 'IN_PROGRESS'}
      <Button onclick={invoice}>Generate invoice</Button>
      <Button variant="danger" loading={closingEncounter} onclick={() => (closeConfirmOpen = true)}>Close encounter</Button>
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
        {#if vitalsCoreDirty}
          <p class="muted mb-2 text-xs">Draft saved locally{vitalsSavedAt ? ` · ${vitalsSavedAt}` : ''} — restored if you leave and return.</p>
        {/if}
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
          <div class="flex items-end"><Button variant="primary" type="submit" loading={savingVitals}><Activity size={14} aria-hidden="true" /> {savingVitals ? 'Recording…' : 'Record vitals'}</Button></div>
        </form>
        {#if vitalsWarnings.length}
          <p class="mt-2 flex items-center gap-1 text-xs font-semibold text-danger"><TriangleAlert size={13} aria-hidden="true" /> Check: {vitalsWarnings.join(' · ')}</p>
        {/if}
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
            <input id="co-description" class="input" required bind:value={diagnosis.description} placeholder="Search or type e.g. malaria…" oninput={() => searchCatalogue(diagnosis.description)} onkeydown={onDiagKeydown} />
          </Field>
          {#if catalogueHits.length}
            <div class="max-h-40 overflow-auto rounded-lg border border-border" role="listbox" aria-label="Diagnosis catalogue">
              {#each catalogueHits.slice(0, 8) as h, i (h.id)}
                <button type="button" class="block w-full px-3 py-1.5 text-left hover:opacity-80 {i === diagHighlight ? 'bg-accent-soft' : ''}" onmouseenter={() => (diagHighlight = i)} onclick={() => pickCatalogue(h)}>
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
          <Field label="Subjective" forId="co-subjective">
            <textarea id="co-subjective" class="input" rows="2" bind:value={note.subjective}></textarea>
            <div class="mt-1 flex flex-wrap gap-1">
              {#each SUBJECTIVE_CHIPS as chip (chip)}
                <button type="button" class="rounded-full border border-border px-2 py-0.5 text-xs hover:bg-surface2" onclick={() => appendNote('subjective', chip)}>{chip}</button>
              {/each}
            </div>
          </Field>
          <Field label="Objective" forId="co-objective">
            <textarea id="co-objective" class="input" rows="2" bind:value={note.objective}></textarea>
            <div class="mt-1">
              <button type="button" class="rounded-full border border-border px-2 py-0.5 text-xs hover:bg-surface2 disabled:opacity-50" disabled={!latestVitalsText} onclick={() => appendNote('objective', latestVitalsText)}>Insert latest vitals</button>
            </div>
          </Field>
          <Field label="Assessment" forId="co-assessment">
            <textarea id="co-assessment" class="input" rows="2" bind:value={note.assessment}></textarea>
            <input class="input mt-1" placeholder="Search catalogue to insert…" aria-label="Search diagnosis catalogue to insert into assessment" bind:value={assessQuery} oninput={() => searchAssess(assessQuery)} />
            {#if assessHits.length}
              <div class="mt-1 flex flex-wrap gap-1">
                {#each assessHits.slice(0, 6) as h (h.id)}
                  <button type="button" class="rounded-full border border-border px-2 py-0.5 text-xs hover:bg-surface2" onclick={() => insertAssessment(h)}>{h.description}{h.icd10_code ? ` (${h.icd10_code})` : ''}</button>
                {/each}
              </div>
            {/if}
          </Field>
          <Field label="Plan" forId="co-plan">
            <textarea id="co-plan" class="input" rows="2" bind:value={note.plan}></textarea>
            <div class="mt-1 flex flex-wrap gap-1">
              {#each PLAN_CHIPS as chip (chip)}
                <button type="button" class="rounded-full border border-border px-2 py-0.5 text-xs hover:bg-surface2" onclick={() => appendNote('plan', chip)}>{chip}</button>
              {/each}
            </div>
          </Field>
          <Button variant="primary" type="submit">{editingNoteId ? 'Save note' : 'Add note'}</Button>
          {#if editingNoteId}<Button type="button" onclick={cancelEditNote}>Cancel edit</Button>{/if}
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
                <Button onclick={() => startEditNote(n)}><SettingsIcon size={13} aria-hidden="true" /> Edit</Button>
                <Button variant="primary" onclick={async () => { try { await signClinicalNote(n.id); showToast('Note signed'); await loadDetail(store.encounterId); } catch (e) { showToast(e instanceof Error ? e.message : 'Sign failed', 'err'); } }}>Sign</Button>
              </div>
            {/if}
          </div>
        {/each}
      </section>

      <section class="card">
        <h4 class="mb-2 font-semibold">Prescriptions</h4>
        {#if rxDirty}
          <p class="muted mb-2 text-xs">Draft saved locally{rxSavedAt ? ` · ${rxSavedAt}` : ''} — restored if you leave and return.</p>
        {/if}
        {#if detail.prescriptions.length}
          <ul class="mb-3 space-y-1 text-sm">
            {#each detail.prescriptions as p (p.id)}
              <li>{p.prescription_number} — <Badge variant={badgeVariant(p.status)}>{p.status}</Badge></li>
            {/each}
          </ul>
        {/if}
        <form class="space-y-2" onsubmit={submitPrescription}>
          <Field label="Medicine" class="relative">
            {#if rx.medicine_id}
              <div class="input flex items-center gap-2">
                <span class="min-w-0 truncate font-medium">{selectedMed?.name ?? 'Selected medicine'}</span>
                {#if selectedMed}<span class="muted shrink-0 text-xs">stock {selectedMed.quantity_remaining}</span>{/if}
                <button type="button" class="btn ml-auto shrink-0 px-1.5" aria-label="Clear medicine" onclick={clearMed}><X size={14} /></button>
              </div>
            {:else}
              <input id="co-medicine" class="input" placeholder="Search medicine or code…" autocomplete="off" aria-label="Medicine" bind:value={medQuery}
                oninput={() => { medOpen = true; medHighlight = 0; }} onfocus={() => (medOpen = true)} onkeydown={onMedKeydown} />
              {#if medOpen && filteredMeds.length}
                <div class="absolute top-full z-20 mt-1 max-h-56 w-full overflow-auto rounded-lg border border-border bg-surface shadow-lg" role="listbox" aria-label="Medicines">
                  {#each filteredMeds as m, i (m.id)}
                    <button type="button" class="flex w-full items-center gap-2 px-3 py-1.5 text-left text-sm hover:opacity-90 {i === medHighlight ? 'bg-accent-soft' : ''}" onmouseenter={() => (medHighlight = i)} onclick={() => chooseMed(m)}>
                      <span class="min-w-0 truncate">{m.name} <span class="muted">· {m.code}{#if m.strength} · {m.strength}{/if}</span></span>
                      <span class="muted ml-auto shrink-0 text-xs">stock {m.quantity_remaining}</span>
                    </button>
                  {/each}
                </div>
              {/if}
            {/if}
          </Field>
          <div class="grid grid-cols-3 gap-2">
            <Field label="Dose" forId="co-dose" required>
              <input id="co-dose" class="input" required bind:value={rx.dose} placeholder="500mg" />
              {#if selectedMed?.strength}
                <div class="mt-1 flex flex-wrap gap-1">
                  <button type="button" title="Use the medicine strength as the dose" class="rounded-full border border-border px-2 py-0.5 text-xs hover:bg-surface2 {rx.dose === selectedMed.strength ? 'bg-accent-soft font-semibold' : ''}" onclick={() => (rx.dose = selectedMed.strength ?? '')}>{selectedMed.strength}</button>
                </div>
              {/if}
            </Field>
            <Field label="Frequency" forId="co-frequency" required>
              <input id="co-frequency" class="input" list="rx-freq-list" required bind:value={rx.frequency} placeholder="BD" />
              <div class="mt-1 flex flex-wrap gap-1">
                {#each FREQ_CHIPS as f (f)}
                  <button type="button" class="rounded-full border border-border px-2 py-0.5 text-xs hover:bg-surface2 {rx.frequency === f ? 'bg-accent-soft font-semibold' : ''}" onclick={() => (rx.frequency = f)}>{f}</button>
                {/each}
              </div>
            </Field>
            <datalist id="rx-freq-list">
              {#each FREQ_CHIPS as f (f)}<option value={f}></option>{/each}
            </datalist>
            <Field label="Duration" forId="co-duration" required>
              <input id="co-duration" class="input" required bind:value={rx.duration} placeholder="3 days" />
              <div class="mt-1 flex flex-wrap gap-1">
                {#each DURATION_CHIPS as d (d)}
                  <button type="button" class="rounded-full border border-border px-2 py-0.5 text-xs hover:bg-surface2 {rx.duration === d ? 'bg-accent-soft font-semibold' : ''}" onclick={() => (rx.duration = d)}>{d}</button>
                {/each}
              </div>
            </Field>
            <Field label="Quantity" forId="co-quantity" required><input id="co-quantity" class="input" type="number" min="1" required bind:value={rx.quantity} /></Field>
            <Field label="Route" forId="co-route">
              <input id="co-route" class="input" list="rx-route-list" bind:value={rx.route} />
              <div class="mt-1 flex flex-wrap gap-1">
                {#each ROUTE_CHIPS as r (r.value)}
                  <button type="button" class="rounded-full border border-border px-2 py-0.5 text-xs hover:bg-surface2 {rx.route === r.value ? 'bg-accent-soft font-semibold' : ''}" onclick={() => (rx.route = r.value)}>{r.label}</button>
                {/each}
              </div>
            </Field>
            <datalist id="rx-route-list">
              {#each ROUTE_CHIPS as r (r.value)}<option value={r.value}></option>{/each}
            </datalist>
            <Field label="Instructions" forId="co-instructions">
              <input id="co-instructions" class="input" bind:value={rx.instructions} />
              <div class="mt-1 flex flex-wrap gap-1">
                {#each INSTRUCTION_CHIPS as chip (chip)}
                  <button type="button" class="rounded-full border border-border px-2 py-0.5 text-xs hover:bg-surface2" onclick={() => appendInstruction(chip)}>{chip}</button>
                {/each}
              </div>
            </Field>
          </div>
          <Button type="submit" loading={savingRx}><Pill size={14} aria-hidden="true" /> {savingRx ? 'Adding…' : 'Add prescription'}</Button>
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

{#if detail}
  <AlertDialog
    bind:open={closeConfirmOpen}
    title="Close encounter?"
    description={`Close encounter ${detail.encounter.encounter_number} for ${detail.patient.patient_number} ${detail.patient.first_name} ${detail.patient.last_name}?`}
    confirmLabel="Close encounter"
    danger
    onConfirm={() => void close()}
  />
{/if}
