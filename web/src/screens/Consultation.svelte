<script lang="ts">
  import { Card } from '../lib/components/ui/card/index.js';
  import { Label } from '../lib/components/ui/label/index.js';
  import {
    addDiagnosis,
    addVitals,
    closeEncounter,
    createClinicalNote,
    listNotePhrases,
    createPrescription,
    encounterDetail,
    getBillingMode,
    getEncounterBill,
    listDiagnosisCatalogue,
    listMedicines,
    patientEncounters,
    removeDiagnosis,
    signClinicalNote,
    suggestDose,
    updateClinicalNote,
    fmtDate,
    ugx,
    uuid,
    type ClinicalNote,
    type DiagnosisCatalogueEntry,
    type NotePhrase,
    type DoseSuggestion,
    type EncounterDetail,
    type LabOrderView,
    type LabResult,
    type LabTest,
    type MedicineStock,
    type FacilityProfile,
    type PrescriptionView,
  } from '../lib/api';
  import PatientPicker from '../lib/components/PatientPicker.svelte';
  import LabTestPicker from '../lib/components/LabTestPicker.svelte';
  import CommandPicker, { type CommandOption } from '../lib/components/CommandPicker.svelte';
  import { createPickerSearch } from '../lib/pickerSearch.svelte';
  import { buildPhraseMap, expandPhraseToken } from '../lib/phrases';
  import NameId from '../lib/components/NameId.svelte';
  import PatientVitalsStrip from '../lib/components/PatientVitalsStrip.svelte';
  import ReviewSection from './consultation/ReviewSection.svelte';
  import LabSection from './consultation/LabSection.svelte';
  import RxSection from './consultation/RxSection.svelte';
  import VitalsForm from '../lib/components/VitalsForm.svelte';
  import * as Sheet from '../lib/components/ui/sheet/index.js';
  import { Button } from '../lib/components/ui/button/index.js';
  import Field from '../lib/components/ui/Field.svelte';
  import EncounterPicker from '../lib/components/EncounterPicker.svelte';
  import * as ToggleGroup from '../lib/components/ui/toggle-group/index.js';
  import * as Tabs from '../lib/components/ui/tabs/index.js';
  import { go, roleCan, selectPatient, showToast, store } from '../lib/store.svelte';
  import { History, Pencil, Pill, Plus, Settings as SettingsIcon, Sparkles, X, TriangleAlert, LoaderCircle } from '@lucide/svelte';
  import * as AlertDialog from '../lib/components/ui/alert-dialog/index.js';
  import { badgeVariant } from '../lib/statusBadge.js';
import { Badge } from '../lib/components/ui/badge/index.js';
  import PrintPreview from '../lib/components/PrintPreview.svelte';
  import { loadFacility, prescriptionBody, clinicalNoteBody } from '../lib/printReport';
  import { ageMonthsFromDob, patientAge } from '../lib/patientAge';
  import {
    allergyTier,
    blankStruct,
    doseCapMessage,
    dosesPerDay,
    parseDurationDays,
    parseLeadingUnits,
    proposedQuantity,
    type RxStruct,
  } from '../lib/rxCalc';
  import { createQuery, createMutation, useQueryClient } from '@tanstack/svelte-query';
  import { matchOrderSets, resolveOrderSetLab, resolveOrderSetMed } from '../lib/orderSetMatch';
  import { Input } from '../lib/components/ui/input/index.js';
  import { Textarea } from '../lib/components/ui/textarea/index.js';

  const qc = useQueryClient();
  // Encounter detail is server-state: the query owns fetching,
  // caching and refetch-on-invalidation (mutations + SSE). Screens
  // read `detail` exactly as before.
  const detailQuery = createQuery(() => ({
    queryKey: ['encounter-detail', store.encounterId],
    queryFn: () => encounterDetail(store.encounterId),
    enabled: !!store.encounterId,
  }));
  const detail = $derived(detailQuery.data ?? null);
  const selectedPatientAge = $derived(patientAge(store.patient?.date_of_birth, store.patient?.dob_estimated));
  const selectedPatientAgeMonths = $derived(ageMonthsFromDob(store.patient?.date_of_birth));
  const latestWeightKg = $derived(detail?.vitals.at(-1)?.weight ?? null);
  const latestVitals = $derived(detail?.vitals.at(-1) ?? null);
  let showVitalsForm = $state(false);
  let savingVitals = $state(false);
  $effect(() => {
    void store.encounterId;
    showVitalsForm = false;
  });
  // Read-only visit-bill pill (cashier collects; this screen never does).
  const billQuery = createQuery(() => ({
    queryKey: ['encounter-bill', store.encounterId],
    queryFn: () => getEncounterBill(store.encounterId),
    enabled: !!store.encounterId,
  }));
  const visitBill = $derived(billQuery.data ?? null);
  // Shared reference lists: cached across screens (Pharmacy and
  // Laboratory read the same keys) instead of refetched per mount.
  // Diagnosis catalogue typeahead: shared debounced query search, inert below 2 chars.
  const catalogueSearch = createPickerSearch<DiagnosisCatalogueEntry>(
    'diagnosis-catalogue-search',
    (q) => listDiagnosisCatalogue(q),
    150,
    { minLength: 2 },
  );
  const catalogueHits = $derived(catalogueSearch.results);
  let error = $state('');

  const blankNote = () => ({
    chief_complaint: '',
    hpc: '',
    ros: '',
    exam_general: '',
    exam_local: '',
    assessment: '',
    plan: '',
  });
  type NoteForm = ReturnType<typeof blankNote>;
  // Compose structured sections into legacy subjective/objective so old
  // readers/exports keep working. Only filled sections are included.
  function composeNote(n: NoteForm) {
    const parts = (rows: [string, string][]) =>
      rows.filter(([, v]) => v.trim()).map(([label, v]) => `${label}:\n${v.trim()}`).join('\n\n');
    const subjective = parts([["Chief complaint", n.chief_complaint], ['History of presenting complaint (HPC)', n.hpc], ['Review of systems (ROS)', n.ros]]);
    const objective = parts([['General examination', n.exam_general], ['Local examination', n.exam_local]]);
    return { ...n, subjective, objective };
  }
  // Load a saved note into the form: prefer structured fields; fall back to
  // the legacy composed text so old notes remain editable/printable.
  function noteToForm(n: ClinicalNote): NoteForm {
    const hasStructured = [n.chief_complaint, n.hpc, n.ros, n.exam_general, n.exam_local].some((v) => (v ?? '').trim());
    if (hasStructured) {
      return {
        chief_complaint: n.chief_complaint ?? '',
        hpc: n.hpc ?? '',
        ros: n.ros ?? '',
        exam_general: n.exam_general ?? '',
        exam_local: n.exam_local ?? '',
        assessment: n.assessment ?? '',
        plan: n.plan ?? '',
      };
    }
    return {
      chief_complaint: '',
      hpc: n.subjective ?? '',
      ros: '',
      exam_general: n.objective ?? '',
      exam_local: '',
      assessment: n.assessment ?? '',
      plan: n.plan ?? '',
    };
  }
  let savingNote = $state(false);
  let note = $state<NoteForm>(blankNote());
  let editingNoteId = $state('');
  let noteBackup = $state<NoteForm | null>(null);
  let draftSavedAt = $state('');
  let allNotesShown = $state(false);
  const noteDirty = $derived(Boolean(note.chief_complaint || note.hpc || note.ros || note.exam_general || note.exam_local || note.assessment || note.plan));
  let diagnosis = $state({ icd10_code: '', description: '', diagnosis_type: 'PROVISIONAL', catalogue_id: '' });
  const diagnosisMutation = createMutation(() => ({
    mutationFn: (input: Parameters<typeof addDiagnosis>[1]) =>
      addDiagnosis(store.encounterId, input),
  }));
  let printOpen = $state(false);
  let printTitle = $state('');
  let printBody = $state('');
  let printFacility = $state<FacilityProfile | null>(null);
  async function printPrescriptionView(rxView: PrescriptionView) {
    const facility = await loadFacility().catch(() => null);
    const signed = detail?.notes.filter((n) => n.status === 'SIGNED').at(-1);
    printBody = prescriptionBody({
      rx: {
        prescription_number: rxView.prescription.prescription_number,
        created_at: rxView.prescription.created_at,
        prescribed_by_name: rxView.prescribed_by_name,
        patient_number: rxView.patient_number,
        patient_name: rxView.patient_name,
        patient: store.patient,
        allergies: rxView.allergies,
        encounter_number: rxView.encounter_number,
        items: rxView.items,
      },
      medicineName: medName,
      diagnoses: detail?.diagnoses.map((d) => d.description) ?? [],
      advice: signed?.plan ?? null,
      facility,
    });
    printTitle = `Prescription ${rxView.prescription.prescription_number}`;
    printFacility = facility;
    printOpen = true;
  }

  async function printNote(n: ClinicalNote) {
    const facility = await loadFacility().catch(() => null);
    printBody = clinicalNoteBody({
      patient: store.patient,
      encounterNumber: detail?.encounter.encounter_number ?? '',
      note: n,
      diagnoses: detail?.diagnoses.map((d) => d.description) ?? [],
      clinicianName: null,
      facility,
    });
    printTitle = `Clinical note ${detail?.encounter.encounter_number ?? ''}`;
    printFacility = facility;
    printOpen = true;
  }

  const canOrderLab = $derived(roleCan(store.user?.role, 'laboratory'));
  let labForEncounter = '';

  // Encounter workspace: one section at a time via the navigator.
  // Landing section auto-advances to the first incomplete step until
  // the clinician picks a tab manually (per encounter).
  const SECTIONS = [
    { id: 'note', label: 'Note' },
    { id: 'lab', label: 'Lab orders' },
    { id: 'rx', label: 'Prescriptions' },
    { id: 'review', label: 'Review' },
  ] as const;
  type SectionId = (typeof SECTIONS)[number]['id'];
  let section = $state<SectionId>('note');
  let sectionManual = $state(false);

  function goSection(id: SectionId) {
    section = id;
    sectionManual = true;
  }

  $effect(() => {
    if (!detail || sectionManual) return;
    section = !detail.notes.some((n) => n.status === 'SIGNED')
      ? 'note'
      : !detail.lab_orders.length
        ? 'lab'
        : !detail.prescriptions.length
          ? 'rx'
          : 'review';
  });

  $effect(() => {
    const id = store.encounterId;
    if (id && labForEncounter !== id) {
      labForEncounter = id;
      sectionManual = false;
      loadDraft(id);
    }
  });
  let closeConfirmOpen = $state(false);
  let clearRxConfirmOpen = $state(false);
  let diagRemoveConfirmOpen = $state(false);
  let diagRemoveTarget = $state<null | { id: string; description: string; icd10_code: string | null }>(null);
  let closingEncounter = $state(false);
  // Autosave effects must not clear drafts for an encounter loadDraft hasn't run for yet.
  let draftsLoadedFor = $state('');

  // Detail refetch on SSE/mutation is handled centrally:
  // App.svelte invalidates ['encounter-detail'] by entity, and the
  // query above refetches. This effect only mirrors query status
  // into the screen-level error banner / patient selection.
  $effect(() => {
    if (detailQuery.isError) {
      error = detailQuery.error instanceof Error ? detailQuery.error.message : 'Could not load encounter';
    } else if (detailQuery.isSuccess) {
      error = '';
      if (!store.patient && detail) selectPatient(detail.patient);
    }
  });
  $effect(() => {
    // Autosave the in-progress note draft per encounter.
    if (store.encounterId && !editingNoteId && draftsLoadedFor === store.encounterId) {
      if (!noteDirty) {
        localStorage.removeItem(`soap-draft-${store.encounterId}`);
        draftSavedAt = '';
      } else {
        localStorage.setItem(`soap-draft-${store.encounterId}`, JSON.stringify(note));
        draftSavedAt = new Date().toLocaleTimeString();
      }
    }
  });

  // Post-mutation refresh: invalidate the detail query (the query
  // refetches; overlapping invalidations dedupe in the client).
  async function loadDetail(id: string) {
    await qc.invalidateQueries({ queryKey: ['encounter-detail', id] });
  }


  let prefilledFor = '';
  $effect(() => {
    const d = detail;
    const encId = d?.encounter.id;
    if (!d || !encId || prefilledFor === encId || editingNoteId) return;
    prefilledFor = encId;
    const patch: Partial<NoteForm> = {};
    if (!note.chief_complaint && !note.hpc && d.triage_complaint) patch.chief_complaint = d.triage_complaint;
    if (!note.exam_general && latestVitalsText) patch.exam_general = latestVitalsText;
    if (!note.assessment && d.diagnoses.length) {
      patch.assessment = d.diagnoses.map((x) => x.description).join('\n');
    }
    if (Object.keys(patch).length) note = { ...note, ...patch };
  });

  function loadDraft(id: string) {
    draftsLoadedFor = id;
    try {
      const raw = localStorage.getItem(`soap-draft-${id}`);
      if (raw && !editingNoteId) {
        const parsed = JSON.parse(raw) as Record<string, string>;
        // Migrate old SOAP-shaped drafts into the structured form.
        if ('subjective' in parsed && !('chief_complaint' in parsed)) {
          note = { ...blankNote(), hpc: parsed.subjective ?? '', exam_general: parsed.objective ?? '', assessment: parsed.assessment ?? '', plan: parsed.plan ?? '' };
        } else {
          const restored = { ...blankNote(), ...parsed } as NoteForm;
          // Drafts saved before the hpi → hpc rename carry the old key.
          const legacyHpc = (parsed as { hpi?: string }).hpi;
          if (legacyHpc && !restored.hpc) restored.hpc = legacyHpc;
          note = restored;
        }
      }
    } catch {
      // ignore corrupt draft
    }
  }

  // Vitals are captured at triage (Queue) and can be appended here
  // while the encounter is open; the strip above shows the latest.
  async function submitEncounterVitals(values: Record<string, unknown>) {
    if (!store.encounterId || savingVitals) return;
    if (detail && detail.encounter.status !== 'IN_PROGRESS') {
      showToast('Encounter is closed', 'err');
      throw new Error('Encounter is closed');
    }
    savingVitals = true;
    try {
      const vitals = { ...values };
      delete vitals.chief_complaint;
      await addVitals(store.encounterId, vitals);
      showToast('Vitals recorded');
      showVitalsForm = false;
      await qc.invalidateQueries({ queryKey: ['encounter-detail', store.encounterId] });
      await qc.invalidateQueries({ queryKey: ['queue'] });
    } catch (e) {
      showToast(e instanceof Error ? e.message : 'Recording vitals failed', 'err');
      throw e;
    } finally {
      savingVitals = false;
    }
  }

  function startEditNote(n: ClinicalNote) {
    // Preserve any in-progress new-note draft while editing a saved note.
    if (!editingNoteId && noteDirty) noteBackup = { ...note };
    editingNoteId = n.id;
    note = noteToForm(n);
  }

  function cancelEditNote() {
    editingNoteId = '';
    note = noteBackup ?? blankNote();
    noteBackup = null;
  }

  async function submitNote(ev: SubmitEvent | null, signAfter = false) {
    ev?.preventDefault();
    if (!store.encounterId || savingNote) return;
    if (detail && detail.encounter.status !== 'IN_PROGRESS') return showToast('Encounter is closed', 'err');
    savingNote = true;
    const wasEditing = Boolean(editingNoteId);
    try {
      const base = {
        ...note,
        assessment: note.assessment.trim()
          ? note.assessment
          : (detail?.diagnoses.map((d) => d.description).join('\n') ?? ''),
      };
      const payload = composeNote(base);
      let noteId: string;
      if (editingNoteId) {
        noteId = editingNoteId;
        await updateClinicalNote(noteId, payload);
        editingNoteId = '';
        note = noteBackup ?? blankNote();
        noteBackup = null;
      } else {
        const created = await createClinicalNote(store.encounterId, payload);
        noteId = created.id;
        localStorage.removeItem(`soap-draft-${store.encounterId}`);
        note = blankNote();
      }
      if (signAfter) {
        await signClinicalNote(noteId);
        showToast('Note signed');
        await loadDetail(store.encounterId);
        goSection('lab');
        return;
      }
      showToast(wasEditing ? 'Note updated' : 'Note added');
      await loadDetail(store.encounterId);
    } catch (e) {
      showToast(e instanceof Error ? e.message : 'Note failed', 'err');
    } finally {
      savingNote = false;
    }
  }

  let diagHighlight = $state(0);
  let lastPickedText = $state('');

  function searchCatalogue(q: string) {
    catalogueSearch.search(q);
  }

  // Arrow-key highlight restarts at the first hit of each new result set.
  let lastCatalogueHits: DiagnosisCatalogueEntry[] | null = null;
  $effect(() => {
    if (catalogueHits !== lastCatalogueHits) {
      lastCatalogueHits = catalogueHits;
      diagHighlight = 0;
    }
  });

  async function addDiagnosisEntry(entry: {
    icd10_code: string | null;
    description: string;
    diagnosis_type: string | null;
    catalogue_id: string | null;
  }) {
    if (!store.encounterId) return;
    if (detail && detail.encounter.status !== 'IN_PROGRESS') return showToast('Encounter is closed', 'err');
    const text = entry.description.trim();
    if (!text) return;
    try {
      await diagnosisMutation.mutateAsync({
        icd10_code: entry.icd10_code,
        description: text,
        diagnosis_type: entry.diagnosis_type || 'PROVISIONAL',
        catalogue_id: entry.catalogue_id,
        save_to_catalogue: false,
        category: null,
      });
      showToast('Diagnosis added');
      diagnosis = { icd10_code: '', description: '', diagnosis_type: 'PROVISIONAL', catalogue_id: '' };
      catalogueSearch.invalidate();
      await loadDetail(store.encounterId);
    } catch (e) {
      showToast(e instanceof Error ? e.message : 'Diagnosis failed', 'err');
    }
  }

  function pickCatalogue(h: DiagnosisCatalogueEntry) {
    void addDiagnosisEntry({
      icd10_code: h.icd10_code ?? null,
      description: h.description,
      diagnosis_type: 'PROVISIONAL',
      catalogue_id: h.id,
    });
  }

  function onDiagKeydown(e: KeyboardEvent) {
    const hits = catalogueHits.slice(0, 8);
    if (e.key === 'ArrowDown' && hits.length) {
      e.preventDefault();
      diagHighlight = Math.min(diagHighlight + 1, hits.length - 1);
    } else if (e.key === 'ArrowUp' && hits.length) {
      e.preventDefault();
      diagHighlight = Math.max(diagHighlight - 1, 0);
    } else if (e.key === 'Enter') {
      e.preventDefault();
      if (hits[diagHighlight]) {
        pickCatalogue(hits[diagHighlight]);
      } else if (diagnosis.description.trim()) {
        void submitDiagnosis();
      }
    } else if (e.key === 'Escape') {
      catalogueSearch.invalidate();
    }
  }

  // --- Note insert helpers: chips, insert-only ---
  const COMPLAINT_CHIPS = ['Fever', 'Headache', 'Cough', 'Body weakness', 'Vomiting', 'Abdominal pain', 'No appetite'];
  const PLAN_CHIPS = ['Continue current medication', 'Review in 3 days', 'Return if worsening', 'Rest and fluids'];

  // SmartPhrase-lite: ".abbr" + Space/Enter expands in any note field.
  const phrasesQuery = createQuery(() => ({
    queryKey: ['note-phrases', store.user?.user_id ?? ''],
    queryFn: () => listNotePhrases(),
    enabled: !!store.user?.user_id,
    staleTime: 120_000,
  }));
  const personalPhrases = $derived(phrasesQuery.data ?? []);
  const phraseMap = $derived(buildPhraseMap(personalPhrases));

  type NoteField = keyof NoteForm;

  function onNoteKeydown(e: KeyboardEvent, field: NoteField) {
    if (e.key !== ' ' && e.key !== 'Enter') return;
    const el = e.currentTarget as HTMLTextAreaElement;
    const pos = el.selectionStart ?? (note[field] as string).length;
    const res = expandPhraseToken(note[field] as string, pos, phraseMap);
    if (!res) return;
    e.preventDefault();
    let text = res.text;
    let cursor = res.cursor;
    if (e.key === ' ') {
      text = text.slice(0, cursor) + ' ' + text.slice(cursor);
      cursor += 1;
    }
    note = { ...note, [field]: text };
    requestAnimationFrame(() => {
      el.focus();
      el.setSelectionRange(cursor, cursor);
    });
  }

  function appendNote(field: NoteField, text: string) {
    const cur = (note[field] as string) ?? '';
    const el = document.getElementById(`co-${field}`) as HTMLTextAreaElement | null;
    const pos = el?.selectionStart ?? cur.length;
    const before = cur.slice(0, pos);
    const after = cur.slice(pos);
    const listField = field === 'chief_complaint' || field === 'hpc' || field === 'assessment';
    const joinBefore = !before || /\s$/.test(before) ? '' : /[,.;]$/.test(before) ? ' ' : listField ? ', ' : '\n';
    const joinAfter = after && !/^\s/.test(after) ? ' ' : '';
    const inserted = joinBefore + text + joinAfter;
    note = { ...note, [field]: before + inserted + after };
    requestAnimationFrame(() => {
      el?.focus();
      el?.setSelectionRange(pos + inserted.length, pos + inserted.length);
    });
  }

  function canRemoveDiagnosis(d: { catalogue_id: string | null; diagnosis_type: string }) {
    return d.catalogue_id == null && d.diagnosis_type === 'PROVISIONAL';
  }

  async function confirmRemoveDiagnosis() {
    if (!store.encounterId || !diagRemoveTarget) return;
    try {
      await removeDiagnosis(store.encounterId, diagRemoveTarget.id);
      diagRemoveTarget = null;
      await loadDetail(store.encounterId);
    } catch (e) {
      showToast(e instanceof Error ? e.message : 'Remove failed', 'err');
    }
  }

  const signedNote = $derived(detail?.notes.some((n) => n.status === 'SIGNED') ?? false);
  const unsignedNote = $derived(detail?.notes.find((n) => n.status !== 'SIGNED') ?? null);
  const readOnly = $derived(!!detail && detail.encounter.status !== 'IN_PROGRESS');
  const canBilling = $derived(roleCan(store.user?.role, 'billing'));
  const pendingLabOrders = $derived(detail?.lab_orders.filter((lo) => lo.order.status === 'ORDERED' || lo.order.status === 'IN_PROGRESS').length ?? 0);
  let signingNote = $state(false);
  async function signUnsignedNote() {
    if (!unsignedNote || signingNote) return;
    signingNote = true;
    try {
      await signClinicalNote(unsignedNote.id);
      showToast('Note signed');
      await loadDetail(store.encounterId);
      goSection('diagnoses');
    } catch (e) {
      showToast(e instanceof Error ? e.message : 'Sign failed', 'err');
    } finally {
      signingNote = false;
    }
  }
  const allMedsQuery = createQuery(() => ({
    queryKey: ['medicines-admin'],
    queryFn: () => listMedicines(false, '', 500),
    staleTime: 30_000,
  }));
  const medNameById = $derived(new Map((allMedsQuery.data ?? []).map((m) => [m.id, m.name])));
  let stagedCount = $state(0);
  let selectedMedInfo = $state<{ id: string; name: string } | null>(null);
  function medName(id: string) {
    return medNameById.get(id) ?? (selectedMedInfo?.id === id ? selectedMedInfo.name : 'Unknown medicine');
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

  // Diagnosis-driven suggestions come from curated order sets grounded in
  // ICD-11/ICD-10, LOINC and sourced dose templates. Unpriced entries are
  // shown with a badge so the clinician can prefill them before the
  // facility prices or stocks them; submission still warns on zero stock.
  const activeSets = $derived(detail ? matchOrderSets(detail.diagnoses) : []);

  // Soft safety nudges for the prescription form.
  async function submitDiagnosis() {
    await addDiagnosisEntry({
      icd10_code: diagnosis.icd10_code.trim() || null,
      description: diagnosis.description,
      diagnosis_type: diagnosis.diagnosis_type || 'PROVISIONAL',
      catalogue_id: diagnosis.catalogue_id || null,
    });
  }

  // Add the filled line to the basket; the basket is then sent to
  // pharmacy as one prescription. Staged lines can be edited in place.
  async function close() {
    if (!store.encounterId || closingEncounter) return;
    closingEncounter = true;
    try {
      await closeEncounter(store.encounterId);
      showToast('Encounter closed');
      await loadDetail(store.encounterId);
      go('queue');
    } catch (e) {
      showToast(e instanceof Error ? e.message : 'Close failed', 'err');
    } finally {
      closingEncounter = false;
    }
  }


  async function viewBill() {
    if (!store.encounterId) return;
    try {
      const bill = await getEncounterBill(store.encounterId);
      if (bill) {
        store.billingInvoiceId = bill.invoice.id;
        go('billing');
      } else {
        showToast('No bill yet — charges appear automatically as services are completed');
      }
    } catch (e) {
      showToast(e instanceof Error ? e.message : 'Could not load the visit bill', 'err');
    }
  }
</script>

{#if !store.patient}
  <Card class="gap-0 p-4 max-w-xl">
    <h3 class="mb-3 font-semibold">Consultation</h3>
    <p class="text-muted-foreground mb-3">Pick a patient, or start from today's queue.</p>
    <PatientPicker onselect={(p) => selectPatient(p)} onclear={() => selectPatient(null)} />
    <Button variant="secondary" class="mt-3" onclick={() => go('queue')}>Open today's queue</Button>
  </Card>
{:else}
  <Card class="gap-0 p-4 mb-4 flex flex-wrap items-center gap-3">
    <div>
      <p class="text-lg font-semibold">
        <NameId
          name={`${store.patient.first_name} ${store.patient.last_name}`}
          id={store.patient.patient_number}
          facts={[
            `${store.patient.sex}${selectedPatientAge ? ` · Age ${selectedPatientAge}` : ''}`,
            store.patient.blood_group ? `Blood group ${store.patient.blood_group}` : null,
            store.patient.allergies ? `Allergy: ${store.patient.allergies}` : null,
            store.patient.chronic_conditions,
          ]}
        />
      </p>
      <p class="text-muted-foreground text-sm">
        {store.patient.sex} · {selectedPatientAge || 'Age —'} · {store.patient.blood_group ?? 'Blood group —'}

        {#if store.patient.chronic_conditions} · {store.patient.chronic_conditions}{/if}
      </p>
      {#if detail}
        <div class="mt-2"><PatientVitalsStrip vitals={detail.vitals} onRecordVitals={() => (showVitalsForm = true)} /></div>
      {/if}
      {#if detail?.encounter.status === 'IN_PROGRESS'}
        <div class="mt-2">
          <Button variant="secondary" class="min-h-8" aria-expanded={showVitalsForm} onclick={() => (showVitalsForm = true)}>
            Record vitals
          </Button>
        </div>
      {/if}
      <Sheet.Root bind:open={() => showVitalsForm, (v) => { if (!v && !savingVitals) showVitalsForm = false; }}>
        <Sheet.Content side="right" class="w-full gap-0 sm:max-w-md">
          <Sheet.Header class="border-b border-border">
            <Sheet.Title>Record vitals</Sheet.Title>
            <Sheet.Description>Saved into this encounter straight away — the latest readings are prefilled, so edit or add what changed.</Sheet.Description>
          </Sheet.Header>
          <div class="min-h-0 flex-1 overflow-y-auto px-4 pb-4">
            {#key store.encounterId}
              <VitalsForm
                idPrefix="co"
                draftKey={`encounter-vitals-draft-${store.encounterId}`}
                submitLabel="Record vitals"
                saving={savingVitals}
                initial={latestVitals}
                copyForward={{ weight: latestVitals?.weight ?? null, height: latestVitals?.height ?? null }}
                onsubmit={submitEncounterVitals}
              />
            {/key}
          </div>
        </Sheet.Content>
      </Sheet.Root>
      {#if detail}
        <p class="text-muted-foreground text-sm">
          {detail.encounter.status} · {fmtDate(detail.encounter.started_at)} · <span class="font-mono text-xs" title="Encounter number">{detail.encounter.encounter_number}</span>
          {#if visitBill} · Visit bill {ugx(visitBill.invoice.total)} · Balance <strong>{ugx(visitBill.balance)}</strong> (cashier){/if}
          {#if detail.triage_complaint} · Triage: “{detail.triage_complaint}”{/if}
        </p>
      {/if}
    </div>
    {#if store.patient?.allergies}
      <p class="mt-1 flex items-center gap-1.5 text-xs font-semibold text-destructive"><TriangleAlert size={14} aria-hidden="true" /> Allergy: {store.patient.allergies} — check before prescribing</p>
    {/if}
    {#if detail?.encounter.status === 'IN_PROGRESS' && canBilling}
      <Button variant="secondary" size="sm" onclick={viewBill}>Visit bill</Button>
    {/if}
  </Card>
  <details class="mb-3">
    <summary class="min-h-7 cursor-pointer text-xs font-semibold text-muted-foreground">Switch patient or encounter</summary>
    <div class="mt-2 flex flex-wrap gap-3 rounded-lg border border-border bg-card p-3">
      <div class="min-w-64 flex-1">
        <PatientPicker label="Change patient" onselect={(p) => selectPatient(p)} onclear={() => selectPatient(null)} />
      </div>
      <div class="min-w-56">
        <EncounterPicker />
      </div>
    </div>
  </details>
{/if}

{#if error}
  <Card class="gap-0 p-4">
    <p class="text-destructive">{error}</p>
    <div class="mt-2 flex flex-wrap gap-2">
      <Button variant="secondary" onclick={() => void detailQuery.refetch()}>Retry</Button>
      <Button variant="ghost" onclick={() => go('queue')}>Go to queue</Button>
    </div>
  </Card>
{:else if store.encounterId && detailQuery.isPending}
  <Card class="gap-0 p-4" role="status" aria-label="Loading encounter">
    <p class="text-muted-foreground text-sm">Loading encounter…</p>
    <div class="animate-pulse mt-3 space-y-2" aria-hidden="true">
      <div class="bg-secondary h-4 w-2/3 rounded"></div>
      <div class="bg-secondary h-4 w-1/2 rounded"></div>
      <div class="bg-secondary h-20 rounded"></div>
    </div>
  </Card>
{:else if detail}
  {#if readOnly}
    <Card class="gap-0 p-4 mb-4 flex flex-wrap items-center gap-2" role="status">
      <span class="text-sm"><strong>Encounter closed — read-only.</strong> <span class="text-muted-foreground">Start a new visit from the Queue for further changes.</span></span>
      <span class="ml-auto flex gap-2">
        {#if pendingLabOrders > 0 && canOrderLab}
          <Button variant="secondary" size="sm" onclick={() => go('laboratory')}>Pending labs ({pendingLabOrders})</Button>
        {/if}
        <Button variant="secondary" size="sm" onclick={() => go('queue')}>Today's queue</Button>
      </span>
    </Card>
  {/if}
  <Tabs.Root value={section} onValueChange={(v) => { section = v as SectionId; sectionManual = true; }} class="gap-0">
    <Tabs.List variant="line" class="sticky top-0 z-20 mb-5 overflow-x-auto bg-background" aria-label="Consultation sections">
      {#each SECTIONS as s, i (s.id)}
        {@const done =
          s.id === 'note'
            ? detail.notes.some((n) => n.status === 'SIGNED')
            : s.id === 'lab'
              ? detail.lab_orders.length > 0
              : s.id === 'rx'
                ? detail.prescriptions.length > 0
                : false}
        <Tabs.Trigger value={s.id} class="shrink-0">
          {#if s.id !== 'review'}
            <span class="h-2 w-2 shrink-0 rounded-full {done ? 'bg-success' : s.id === 'note' ? 'bg-warning' : 'bg-secondary'}" aria-hidden="true"></span>
          {/if}
          {#if done}<span aria-hidden="true">✓</span>{/if}{i + 1}. {s.label}
          {#if s.id === 'lab' && detail.lab_orders.length > 0}
            <span class="text-xs opacity-75">{detail.lab_orders.length}</span>
          {/if}
          {#if s.id === 'rx' && detail.prescriptions.length > 0}
            <span class="text-xs opacity-75">{detail.prescriptions.length}</span>
          {/if}
        </Tabs.Trigger>
      {/each}
    </Tabs.List>
  <div class="pb-16">
    <Tabs.Content value="note">
      <Card class="gap-0 p-4">
        <h4 class="mb-2 font-semibold">Clinical note {editingNoteId ? '(editing)' : ''}</h4>
        <div class="mb-2 rounded-lg border border-border bg-secondary px-3 py-2 text-xs">
          {#if latestVitalsText}<span class="text-muted-foreground">Triage vitals:</span> {latestVitalsText}{:else}<span class="text-muted-foreground">No vitals recorded at triage.</span>{/if}
        </div>
        <details class="mb-2">
          <summary class="text-muted-foreground cursor-pointer list-none text-xs underline decoration-dotted underline-offset-4">Phrase shortcuts (.code + space)</summary>
          <ul class="mt-1 max-h-40 space-y-0.5 overflow-y-auto text-xs">
            {#each [...phraseMap.entries()].sort(([a], [b]) => a.localeCompare(b)) as [abbr, expansion] (abbr)}
              <li><span class="font-mono font-semibold">.{abbr}</span> <span class="text-muted-foreground">— {expansion.length > 90 ? `${expansion.slice(0, 90)}…` : expansion}</span>{#if personalPhrases.some((x) => x.abbreviation === abbr)} <span class="text-accent-foreground">· yours</span>{/if}</li>
            {/each}
          </ul>
        </details>
        {#if editingNoteId}
          <p class="text-muted-foreground mb-2 text-xs">Editing a saved note — changes are not autosaved. Save or cancel to return to a draft.</p>
        {:else if noteDirty}
          <p class="text-muted-foreground mb-2 text-xs">Draft saved locally{draftSavedAt ? ` · ${draftSavedAt}` : ''} — restored if you leave and return.</p>
        {/if}
        {#if !readOnly}
        <form class="space-y-3" onsubmit={(e) => void submitNote(e, (e.submitter as HTMLButtonElement | null)?.value === 'sign')} onkeydown={(e) => { if (e.key === 'Enter' && (e.metaKey || e.ctrlKey)) { e.preventDefault(); void submitNote(null, true); } }}>
          <Field label="Pt's complaints (Chief complaint)" forId="co-chief_complaint" hint="Tap a chip or type .code + space.">
            <Textarea id="co-chief_complaint" class="min-h-8" rows={2} placeholder="Main complaint(s) and duration…" bind:value={note.chief_complaint} onkeydown={(e) => onNoteKeydown(e, 'chief_complaint')} />
            <div class="mt-1 flex flex-wrap gap-1">
              {#each COMPLAINT_CHIPS as chip (chip)}
                <button type="button" class="rounded-full border border-border min-h-7 px-3 text-xs hover:bg-secondary" onclick={() => appendNote('chief_complaint', chip)}>{chip}</button>
              {/each}
            </div>
          </Field>
          <Field label="History of presenting complaint (HPC)" forId="co-hpc">
            <Textarea id="co-hpc" class="min-h-8" rows={3} placeholder="Onset, course, severity, associated symptoms, what helps or worsens…" bind:value={note.hpc} onkeydown={(e) => onNoteKeydown(e, 'hpc')} />
          </Field>
          <Field label="Review of other systems (ROS)" forId="co-ros">
            <Textarea id="co-ros" class="min-h-8" rows={2} placeholder="Relevant positives/negatives from other systems…" bind:value={note.ros} onkeydown={(e) => onNoteKeydown(e, 'ros')} />
          </Field>

          <div class="space-y-2 rounded-lg border border-border px-3 py-2.5">
            <p class="text-sm font-semibold">On examination</p>
            <Field label="General" forId="co-exam_general">
              <Textarea id="co-exam_general" class="min-h-8" rows={2} placeholder="General appearance, vitals, condition…" bind:value={note.exam_general} onkeydown={(e) => onNoteKeydown(e, 'exam_general')} />
              <div class="mt-1">
                <button type="button" class="rounded-full border border-border min-h-7 px-3 text-xs hover:bg-secondary disabled:opacity-50" disabled={!latestVitalsText} onclick={() => appendNote('exam_general', latestVitalsText)}>Insert latest vitals</button>
              </div>
            </Field>
            <Field label="Local examination" forId="co-exam_local">
              <Textarea id="co-exam_local" class="min-h-8" rows={2} placeholder="System/local findings…" bind:value={note.exam_local} onkeydown={(e) => onNoteKeydown(e, 'exam_local')} />
            </Field>
          </div>

          <div class="space-y-2 rounded-lg border border-border px-3 py-2.5">
            <div class="flex items-center justify-between gap-2">
              <span class="text-sm font-semibold">Diagnosis</span>
              {#if !detail.diagnoses.length}<span class="text-muted-foreground text-xs">None recorded yet</span>{/if}
            </div>
            {#if detail.diagnoses.length}
              <div class="flex flex-wrap gap-1.5">
                {#each detail.diagnoses as d (d.id)}
                  <span class="inline-flex items-center gap-1.5 rounded-full border border-border bg-secondary px-2.5 py-1 text-xs">
                    <span class="font-medium">{d.description}</span>
                    <button
                      type="button"
                      class="text-muted-foreground hover:text-foreground cursor-pointer"
                      aria-label={`Remove ${d.description}`}
                      onclick={() => { diagRemoveTarget = { id: d.id, description: d.description, icd10_code: d.icd10_code }; diagRemoveConfirmOpen = true; }}
                      >×</button>
                  </span>
                {/each}
              </div>
            {/if}
            <div class="flex flex-wrap items-center gap-2">
              <Input
                id="co-description"
                class="min-h-8 min-w-[200px] flex-1"
                bind:value={diagnosis.description}
                placeholder="Search diagnosis or type custom (Enter to add)…"
                aria-label="Diagnosis"
                oninput={() => { if (diagnosis.catalogue_id && diagnosis.description !== lastPickedText) diagnosis.catalogue_id = ''; searchCatalogue(diagnosis.description); }}
                onkeydown={onDiagKeydown}
              />
              {#if diagnosis.description.trim()}
                <Button variant="secondary" size="sm" type="button" onclick={() => void submitDiagnosis()}>
                  <Plus size={14} aria-hidden="true" /> Add
                </Button>
              {/if}
            </div>
            {#if catalogueSearch.loading}
              <p class="text-muted-foreground text-xs" role="status">Searching catalogue…</p>
            {:else if catalogueSearch.error}
              <p class="flex flex-wrap items-center gap-2 text-xs text-destructive" role="alert">{catalogueSearch.error} <Button size="sm" variant="ghost" onclick={() => catalogueSearch.retry()}>Retry</Button></p>
            {:else if diagnosis.description.trim().length >= 2 && !catalogueHits.length}
              <p class="text-muted-foreground text-xs">No catalogue match — press Enter or click Add to save as typed.</p>
            {/if}
            {#if catalogueHits.length}
              <div class="max-h-40 overflow-auto rounded-lg border border-border" role="listbox" aria-label="Diagnosis catalogue">
                {#each catalogueHits.slice(0, 8) as h, i (h.id)}
                  <button type="button" class="block min-h-8 w-full px-3 py-2 text-left text-sm hover:opacity-80 {i === diagHighlight ? 'bg-accent' : ''}" onmouseenter={() => (diagHighlight = i)} onclick={() => pickCatalogue(h)}>
                    <span class="font-medium">{h.description}</span> <span class="text-muted-foreground text-xs">{h.category}</span>
                  </button>
                {/each}
              </div>
            {/if}
            <Field label="Clinical impression / notes (optional)" forId="co-assessment">
              <Textarea id="co-assessment" class="min-h-8" rows={2} placeholder="Optional reasoning or differentials beyond the diagnoses above…" bind:value={note.assessment} onkeydown={(e) => onNoteKeydown(e, 'assessment')} />
            </Field>
          </div>

          <Field label="Plan (start treatment)" forId="co-plan">
            <Textarea id="co-plan" class="min-h-8" rows={2} placeholder="Treatment, tests ordered, follow-up and safety-net advice…" bind:value={note.plan} onkeydown={(e) => onNoteKeydown(e, 'plan')} />
            <div class="mt-1 flex flex-wrap gap-1">
              {#each PLAN_CHIPS as chip (chip)}
                <button type="button" class="rounded-full border border-border min-h-7 px-3 text-xs hover:bg-secondary" onclick={() => appendNote('plan', chip)}>{chip}</button>
              {/each}
            </div>
          </Field>
          <div class="flex flex-wrap items-center gap-2">
            
            <Button type="submit" value="sign" variant="default" disabled={savingNote} aria-busy={savingNote || undefined}>{#if savingNote}<LoaderCircle class="animate-spin" />{/if}Sign note</Button>
            <span class="text-muted-foreground text-xs">Ctrl+Enter signs</span>
            {#if editingNoteId}<Button variant="secondary" type="button" onclick={cancelEditNote}>Cancel edit</Button>{/if}
          </div>
        </form>
        {:else}
          <p class="text-muted-foreground text-sm" role="status">Encounter closed — notes are read-only.</p>
          {#if detail.diagnoses.length}
            <div class="mt-2 flex flex-wrap gap-1.5">
              {#each detail.diagnoses as d (d.id)}
                <span class="inline-flex items-center rounded-full border border-border bg-secondary px-2.5 py-1 text-xs font-medium">{d.description}</span>
              {/each}
            </div>
          {/if}
        {/if}
        {#each (allNotesShown ? detail.notes : detail.notes.slice(-1)) as n (n.id)}
          {@const structured = [n.chief_complaint, n.hpc, n.ros, n.exam_general, n.exam_local].some((v) => (v ?? '').trim())}
          <div class="mt-3 border-t pt-2 border-border">
            <div class="flex flex-wrap items-center gap-2 text-sm">
              <Badge variant={badgeVariant(n.status)}>{n.status}</Badge>
              <span class="text-muted-foreground">{fmtDate(n.created_at)}</span>
              <Button variant="ghost" class="ml-auto min-h-7 px-2 text-xs" onclick={() => void printNote(n)}>Print</Button>
            </div>
            {#if structured}
              {#if n.chief_complaint}<p class="text-sm whitespace-pre-wrap"><strong>Chief complaint:</strong> {n.chief_complaint}</p>{/if}
              {#if n.hpc}<p class="text-sm whitespace-pre-wrap"><strong>HPC:</strong> {n.hpc}</p>{/if}
              {#if n.ros}<p class="text-sm whitespace-pre-wrap"><strong>ROS:</strong> {n.ros}</p>{/if}
              {#if n.exam_general || n.exam_local}
                <p class="text-sm font-semibold mt-1">On examination</p>
                {#if n.exam_general}<p class="text-sm whitespace-pre-wrap"><strong>General:</strong> {n.exam_general}</p>{/if}
                {#if n.exam_local}<p class="text-sm whitespace-pre-wrap"><strong>Local:</strong> {n.exam_local}</p>{/if}
              {/if}
            {:else}
              {#if n.subjective}<p class="text-sm whitespace-pre-wrap"><strong>History / complaints:</strong> {n.subjective}</p>{/if}
              {#if n.objective}<p class="text-sm whitespace-pre-wrap"><strong>Examination:</strong> {n.objective}</p>{/if}
            {/if}
            {#if n.assessment}<p class="text-sm whitespace-pre-wrap"><strong>Impression:</strong> {n.assessment}</p>{/if}
            {#if n.plan}<p class="text-sm whitespace-pre-wrap"><strong>Plan:</strong> {n.plan}</p>{/if}
            {#if n.status !== 'SIGNED' && !readOnly}
              <div class="mt-1 flex gap-2">
                <Button variant="secondary" class="min-h-8" onclick={() => startEditNote(n)}><SettingsIcon size={13} aria-hidden="true" /> Edit</Button>
                <Button variant="default" class="min-h-8" onclick={async () => { try { await signClinicalNote(n.id); showToast('Note signed'); await loadDetail(store.encounterId); } catch (e) { showToast(e instanceof Error ? e.message : 'Sign failed', 'err'); } }}>Sign</Button>
              </div>
            {/if}
          </div>
        {/each}
        {#if detail.notes.length > 1}
          <button type="button" class="text-muted-foreground mt-2 text-xs underline" onclick={() => (allNotesShown = !allNotesShown)}>
            {allNotesShown ? 'Show latest only' : `Show all ${detail.notes.length} notes`}
          </button>
        {/if}
      </Card>
    </Tabs.Content>

    <Tabs.Content value="lab">
<LabSection {detail} {activeSets} />
    </Tabs.Content>
    <Tabs.Content value="rx">
<RxSection {detail} {activeSets} allMedicines={allMedsQuery.data ?? []} {medName} bind:stagedCount bind:selectedMedInfo onPrintPrescription={printPrescriptionView} />
    </Tabs.Content>
  </div>

    <Tabs.Content value="review">
<ReviewSection {detail} {latestVitalsText} {signedNote} {pendingLabOrders} stagedCount={stagedCount} {visitBill} {canBilling} {medName} onOpenSection={goSection} onViewBill={viewBill} />
    </Tabs.Content>
  </Tabs.Root>

  {#if detail.encounter.status === 'IN_PROGRESS'}
    <div class="sticky bottom-0 z-10 mt-3 flex items-center gap-2 rounded-lg border border-border bg-card px-3 py-2 shadow-[0_-2px_8px_rgba(0,0,0,0.06)]" role="region" aria-label="Next step">
      <span class="min-w-0 flex-1 truncate text-sm">
        {#if section === 'note'}{#if signedNote}<strong>Note signed ✓</strong> <span class="text-muted-foreground">· next: lab orders</span>{:else if unsignedNote}<strong>Note saved — unsigned</strong> <span class="text-muted-foreground">· sign it to continue</span>{:else}<strong>Step 1 of 4 · Note</strong> <span class="text-muted-foreground">· assessment, diagnoses &amp; plan</span>{/if}
        {:else if section === 'lab'}<strong>Step 2 of 4 · Lab orders</strong> <span class="text-muted-foreground">· {detail.lab_orders.length ? `${detail.lab_orders.length} placed` : 'optional, order tests for this visit'}</span>
        {:else if section === 'rx'}<strong>Step 3 of 4 · Prescriptions</strong> <span class="text-muted-foreground">· {detail.prescriptions.length ? `${detail.prescriptions.length} sent` : 'optional, prescribe medicines for this visit'}</span>
        {:else}<strong>Step 4 of 4 · Review &amp; close</strong> <span class="text-muted-foreground">· {signedNote ? 'ready to close when you are' : 'sign a note before closing'}</span>{/if}
      </span>
      {#if section === 'note'}
        {#if unsignedNote && !signedNote}
          <Button variant="default" class="min-h-8 shrink-0" onclick={() => void signUnsignedNote()} disabled={signingNote} aria-busy={signingNote || undefined}>{#if signingNote}<LoaderCircle class="animate-spin" />{/if}Sign note</Button>
        {:else}
          <Button variant="default" class="min-h-8 shrink-0" onclick={() => goSection('lab')}>Next: Lab orders</Button>
        {/if}
      {:else if section === 'lab'}
        <Button variant="secondary" class="min-h-8 shrink-0" onclick={() => goSection('rx')}>Next: Prescriptions</Button>
      {:else if section === 'rx'}
        <Button variant="secondary" class="min-h-8 shrink-0" onclick={() => goSection('review')}>Next: Review &amp; close</Button>
      {:else}
        <Button variant="destructive" class="min-h-8 shrink-0" disabled={(closingEncounter) || (!signedNote)} onclick={() => (closeConfirmOpen = true)} aria-busy={closingEncounter || undefined}>{#if closingEncounter}<LoaderCircle class="animate-spin" />{/if}Close encounter</Button>
      {/if}
    </div>
  {/if}
{:else if store.patient}
  <Card class="gap-0 p-4">
    <p class="mb-3 text-sm">No open encounter for <strong>{store.patient.first_name} {store.patient.last_name}</strong>. Start a visit from the queue.</p>
    <Button variant="secondary" onclick={() => go('queue')}>Go to today's queue</Button>
  </Card>
{/if}

<PrintPreview bind:open={printOpen} title={printTitle} bodyHtml={printBody} docKind="invoice" facility={printFacility} />


{#if detail}
  <AlertDialog.Root bind:open={closeConfirmOpen}>
    <AlertDialog.Portal>
      <AlertDialog.Overlay class="bg-black/50" />
      <AlertDialog.Content class="w-[min(92vw,440px)] bg-card text-card-foreground p-5 gap-0 data-[size=default]:max-w-[440px] data-[size=default]:sm:max-w-[440px]">
        <AlertDialog.Header class="text-left place-items-start">
          <AlertDialog.Title class="text-lg font-semibold">Close encounter?</AlertDialog.Title>
          <AlertDialog.Description>Close encounter {detail.encounter.encounter_number} for {detail.patient.patient_number} {detail.patient.first_name} {detail.patient.last_name}?{pendingLabOrders > 0 ? ` ${pendingLabOrders} lab order${pendingLabOrders === 1 ? '' : 's'} still pending results.` : ''}{stagedCount ? ` ${stagedCount} staged medicine${stagedCount === 1 ? '' : 's'} not sent to pharmacy.` : ''}</AlertDialog.Description>
        </AlertDialog.Header>
        <AlertDialog.Footer class="mx-0 mb-0 mt-5 border-t-0 bg-transparent p-0 rounded-none flex-row justify-end">
          <AlertDialog.Cancel>Cancel</AlertDialog.Cancel>
          <AlertDialog.Action
            variant="destructive"
            onclick={() => {
              void close();
              closeConfirmOpen = false;
            }}>Close encounter</AlertDialog.Action
          >
        </AlertDialog.Footer>
      </AlertDialog.Content>
    </AlertDialog.Portal>
  </AlertDialog.Root>
  <AlertDialog.Root bind:open={diagRemoveConfirmOpen}>
    <AlertDialog.Portal>
      <AlertDialog.Overlay class="bg-black/50" />
      <AlertDialog.Content class="w-[min(92vw,440px)] bg-card text-card-foreground p-5 gap-0 data-[size=default]:max-w-[440px] data-[size=default]:sm:max-w-[440px]">
        <AlertDialog.Header class="text-left place-items-start">
          <AlertDialog.Title class="text-lg font-semibold">Remove diagnosis?</AlertDialog.Title>
          <AlertDialog.Description>Remove provisional diagnosis "{diagRemoveTarget?.description ?? ''}"?</AlertDialog.Description>
        </AlertDialog.Header>
        <AlertDialog.Footer class="mx-0 mb-0 mt-5 border-t-0 bg-transparent p-0 rounded-none flex-row justify-end">
          <AlertDialog.Cancel>Cancel</AlertDialog.Cancel>
          <AlertDialog.Action
            variant="destructive"
            onclick={() => {
              void confirmRemoveDiagnosis();
              diagRemoveConfirmOpen = false;
            }}>Remove</AlertDialog.Action
          >
        </AlertDialog.Footer>
      </AlertDialog.Content>
    </AlertDialog.Portal>
  </AlertDialog.Root>
{/if}
