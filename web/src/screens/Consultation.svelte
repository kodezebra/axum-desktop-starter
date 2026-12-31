<script lang="ts">
  import { Card } from '../lib/components/ui/card/index.js';
  import { Label } from '../lib/components/ui/label/index.js';
  import {
    addDiagnosis,
    addVitals,
    closeEncounter,
    createClinicalNote,
    listNotePhrases,
    createLabOrder,
    createPrescription,
    encounterDetail,
    getBillingMode,
    getEncounterBill,
    listDiagnosisCatalogue,
    listLabTests,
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
  import VitalsForm from '../lib/components/VitalsForm.svelte';
  import * as Sheet from '../lib/components/ui/sheet/index.js';
  import { Button } from '../lib/components/ui/button/index.js';
  import Field from '../lib/components/ui/Field.svelte';
  import EncounterPicker from '../lib/components/EncounterPicker.svelte';
  import * as ToggleGroup from '../lib/components/ui/toggle-group/index.js';
  import * as Tabs from '../lib/components/ui/tabs/index.js';
  import { go, roleCan, selectPatient, showToast, store } from '../lib/store.svelte';
  import { FlaskConical, History, Pencil, Pill, Plus, Settings as SettingsIcon, Sparkles, X, TriangleAlert, LoaderCircle } from '@lucide/svelte';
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
  const modeQuery = createQuery(() => ({
    queryKey: ['billing-mode'],
    queryFn: () => getBillingMode(),
    staleTime: 120_000,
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
  const medicinesQuery = createQuery(() => ({
    queryKey: ['medicines-all'],
    queryFn: () => listMedicines(true, '', 500),
    staleTime: 120_000,
  }));
  const medicines = $derived(medicinesQuery.data ?? []);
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
  // Prescription line: the doctor's words stay editable text ("500 mg",
  // "BD after food"); chips and the on-demand dose guide only fill them.
  const blankRx = () => ({ medicine_id: '', dose: '', route: 'oral', frequency: '', duration: '', quantity: '1', instructions: '', units: '' });
  let savingNote = $state(false);
  let note = $state<NoteForm>(blankNote());
  let editingNoteId = $state('');
  let noteBackup = $state<NoteForm | null>(null);
  let draftSavedAt = $state('');
  let allNotesShown = $state(false);
  const noteDirty = $derived(Boolean(note.chief_complaint || note.hpc || note.ros || note.exam_general || note.exam_local || note.assessment || note.plan));
  let diagnosis = $state({ icd10_code: '', description: '', diagnosis_type: 'PROVISIONAL', catalogue_id: '' });
  let rx = $state(blankRx());
  const rxMutation = createMutation(() => ({
    mutationFn: (input: Parameters<typeof createPrescription>[1]) =>
      createPrescription(store.encounterId, input),
  }));
  const savingRx = $derived(rxMutation.isPending);
  const diagnosisMutation = createMutation(() => ({
    mutationFn: (input: Parameters<typeof addDiagnosis>[1]) =>
      addDiagnosis(store.encounterId, input),
  }));
  let rxSavedAt = $state('');
  // Staged prescription lines (multi-item basket): lines are collected
  // first, then sent as ONE prescription with all items.
  type RxLine = {
    medicine_id: string;
    medicine_name: string;
    dose: string;
    route: string;
    frequency: string;
    duration: string;
    quantity: string;
    instructions?: string;
    units_per_dose?: number | null;
    // Structured dosing from an applied suggestion / chips (optional;
    // server re-validates caps). Manual text edits clear these.
    dose_amount?: number | null;
    dose_unit?: string | null;
    frequency_code?: string | null;
    interval_hours?: number | null;
    duration_days?: number | null;
    route_code?: string | null;
    prn?: boolean;
    max_single_dose_mg?: number | null;
    max_daily_dose_mg?: number | null;
    dose_calculation?: string | null;
    dose_warnings?: string[];
  };
  let stagedRxLines = $state<RxLine[]>([]);
  // Composer state: structured shadow of the text fields, the on-demand
  // dose guide (never auto-applied), and basket-edit tracking.
  let rxStruct = $state<RxStruct>(blankStruct());
  let appliedSuggestionFor = $state('');
  let guide = $state<{ medicineId: string; suggestion: DoseSuggestion | null } | null>(null);
  // Pre-suggestion form snapshot so "Clear suggestion" is a true undo.
  let preGuideSnapshot = $state<{ rx: typeof rx; struct: RxStruct } | null>(null);
  let guideLoading = $state(false);
  let editLineIdx = $state<number | null>(null);
  let repeatLoading = $state(false);
  let repeatNote = $state('');
  let dismissedRxSets = $state<string[]>([]);
  // Safety gate at Send: issues found across the basket, plus the
  // clinician's reason where one is required (allergy-exact / over-max).
  type SafetyIssue = { kind: 'allergy-exact' | 'allergy-fuzzy' | 'duplicate' | 'over-max'; lineIdx: number; medicine_name: string; detail: string };
  let safetyOpen = $state(false);
  let safetyIssues = $state<SafetyIssue[]>([]);
  let safetyReason = $state('');
  const safetyReasonRequired = $derived(safetyIssues.some((i) => i.kind === 'allergy-exact' || i.kind === 'over-max'));
  // Transparent quantity proposal: sourced guide quantity when a guide
  // was applied, else units × doses/day × days from the chips/typed dose.
  const parsedUnits = $derived.by(() => {
    const n = Number(rx.units);
    return rx.units.trim() !== '' && Number.isFinite(n) && n > 0 ? n : null;
  });
  const rxProposal = $derived.by(() => {
    const units = parsedUnits ?? rxStruct.units_per_dose ?? parseLeadingUnits(rx.dose);
    const perDay = dosesPerDay(rxStruct.interval_hours, rxStruct.frequency_code);
    const computed = proposedQuantity(units, perDay, rxStruct.duration_days);
    const qty = rxStruct.suggested_quantity ?? computed;
    if (qty == null) return null;
    const formula =
      units != null && perDay != null && rxStruct.duration_days != null
        ? `${units} × ${perDay}/day × ${rxStruct.duration_days} days = ${qty}`
        : `guide quantity = ${qty}`;
    return { qty, formula };
  });
  // Dose in mg for cap checks: units field × stocked strength when known.
  const rxDoseMg = $derived.by(() => {
    if (rxStruct.dose_unit?.trim().toLowerCase() === 'mg' && rxStruct.dose_amount != null) return rxStruct.dose_amount;
    const u = parsedUnits ?? rxStruct.units_per_dose;
    const strengthMg = selectedMed?.strength_mg ?? null;
    return u != null && strengthMg != null && strengthMg > 0 ? u * strengthMg : null;
  });
  const rxCapMessage = $derived(
    doseCapMessage({
      dose_amount: rxDoseMg,
      dose_unit: rxDoseMg != null ? 'mg' : rxStruct.dose_unit,
      interval_hours: rxStruct.interval_hours,
      frequency_code: rxStruct.frequency_code,
      max_single_dose_mg: rxStruct.max_single_dose_mg,
      max_daily_dose_mg: rxStruct.max_daily_dose_mg,
    }),
  );
  // Estimated basket total at current prices (billed at dispense time).
  const basketTotal = $derived.by(() => {
    let total = 0;
    let priced = 0;
    for (const l of stagedRxLines) {
      const p = medForId(l.medicine_id)?.selling_price;
      if (p != null && p > 0) {
        total += p * (Number(l.quantity) || 0);
        priced += 1;
      }
    }
    return priced ? { total, priced } : null;
  });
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
  const rxDirty = $derived(Boolean(rx.medicine_id || rx.dose || rx.frequency || rx.duration || rx.instructions));

  // Lab ordering from the consultation (clinician workspace).
  // Ordering itself is gated server-side by the laboratory area,
  // which CLINICIAN/ADMIN hold; other consultation roles (NURSE)
  // see the orders already placed but no form.
  const labTestsQuery = createQuery(() => ({
    queryKey: ['lab-tests-all'],
    queryFn: () => listLabTests(''),
    staleTime: 120_000,
  }));
  const labTests = $derived(labTestsQuery.data ?? []);
  let pickedLabTests = $state<string[]>([]);
  let labPriority = $state('ROUTINE');
  let labReason = $state('');
  const labOrderMutation = createMutation(() => ({
    mutationFn: (v: { input: Parameters<typeof createLabOrder>[0]; key: string }) =>
      createLabOrder(v.input, v.key),
  }));
  const savingLabOrder = $derived(labOrderMutation.isPending);
  let labOrderKey = $state(uuid());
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
      pickedLabTests = [];
      labReason = '';
      labPriority = 'ROUTINE';
      labOrderKey = uuid();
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

  $effect(() => {
    // Autosave the prescription draft per encounter, like the SOAP draft.
    // (Triage vitals drafts are owned by VitalsForm on the Queue screen.)
    if (store.encounterId && draftsLoadedFor === store.encounterId) {
      if (rxDirty) {
        localStorage.setItem(`rx-draft-${store.encounterId}`, JSON.stringify(rx));
        rxSavedAt = new Date().toLocaleTimeString();
      } else {
        localStorage.removeItem(`rx-draft-${store.encounterId}`);
        rxSavedAt = '';
      }
    }
  });

  $effect(() => {
    // Autosave staged prescription lines per encounter, like the Rx draft.
    if (store.encounterId && draftsLoadedFor === store.encounterId) {
      if (stagedRxLines.length) {
        localStorage.setItem(`rx-lines-draft-${store.encounterId}`, JSON.stringify(stagedRxLines));
      } else {
        localStorage.removeItem(`rx-lines-draft-${store.encounterId}`);
      }
    }
  });

  // Post-mutation refresh: invalidate the detail query (the query
  // refetches; overlapping invalidations dedupe in the client).
  async function loadDetail(id: string) {
    await qc.invalidateQueries({ queryKey: ['encounter-detail', id] });
  }

  async function submitLabOrder(ev: SubmitEvent) {
    ev.preventDefault();
    if (!detail || savingLabOrder) return;
    if (!pickedLabTests.length) return showToast('Search and add at least one lab test', 'err');
    try {
      const order = await labOrderMutation.mutateAsync({
        input: {
          patient_id: detail.patient.id,
          encounter_id: detail.encounter.id,
          test_ids: pickedLabTests,
          priority: labPriority,
          reason: labReason.trim() || null,
        },
        key: labOrderKey,
      });
      showToast(modeQuery.data?.billing_mode === 'checkout' ? 'Lab order created' : 'Lab order created — sent to billing & lab');
      pickedLabTests = [];
      labReason = '';
      labPriority = 'ROUTINE';
      labOrderKey = uuid();
      await loadDetail(detail.encounter.id);
    } catch (e) {
      showToast(e instanceof Error ? e.message : 'Lab order failed', 'err');
    }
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
    try {
      const raw = localStorage.getItem(`rx-draft-${id}`);
      if (raw) rx = { ...blankRx(), ...(JSON.parse(raw) as typeof rx) };
    } catch {
      // ignore corrupt draft
    }
    try {
      const raw = localStorage.getItem(`rx-lines-draft-${id}`);
      const parsed = raw ? (JSON.parse(raw) as unknown) : null;
      stagedRxLines = Array.isArray(parsed) ? (parsed as RxLine[]) : [];
    } catch {
      stagedRxLines = [];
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
  function medName(id: string) {
    return medNameById.get(id) ?? (selectedMed?.id === id ? selectedMed.name : 'Unknown medicine');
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
  // Server-side search (50/page, debounced): rendering every medicine as a
  // picker item froze typing on large catalogues. `medicines` (full
  // list, lazy-loaded for suggestion rules) and `medResults` back the
  // selectedMed/stock displays.
  // Clinician-facing search offers only priced medicines (what the
  // clinic actually sells); catalogue screens keep the full list.
  const medSearch = createPickerSearch<MedicineStock>('medicines-search', (q) => listMedicines(true, q, 50, true));
  const medResults = $derived(medSearch.results);
  const medLoading = $derived(medSearch.loading);
  const medError = $derived(medSearch.error);
  const searchMedicines = (q: string) => medSearch.search(q);
  const medOptions = $derived<CommandOption[]>(
    medResults.map((m) => ({
      id: m.id,
      label: m.name,
      detail: `${m.code}${m.generic_name ? ` · ${m.generic_name}` : ''}${m.strength ? ` · ${m.strength}` : ''} · stock ${m.quantity_remaining} · ${m.selling_price > 0 ? ugx(m.selling_price) : 'no price'}`,
      keywords: [m.name, m.code, m.generic_name ?? '', m.strength ?? '', m.dosage_form ?? ''],
    })),
  );
  const selectedMed = $derived(medicines.find((m) => m.id === rx.medicine_id) ?? medResults.find((m) => m.id === rx.medicine_id));

  // Bahmni-style form defaults: route/dose prefilled from the drug form,
  // always editable afterwards.
  function routeForForm(form: string | null | undefined): string | null {
    const f = (form ?? '').toLowerCase();
    if (!f) return null;
    if (f.includes('inject') || f.includes('infus')) return 'IV';
    if (f.includes('cream') || f.includes('ointment') || f.includes('gel') || f.includes('lotion') || f.includes('drop')) return 'topical';
    if (f.includes('tablet') || f.includes('capsule') || f.includes('syrup') || f.includes('liquid') || f.includes('sachet') || f.includes('oral')) return 'oral';
    return null;
  }
  function chooseMedWithDefaults(option: { id: string }) {
    medSearch.invalidate();
    const med = medResults.find((m) => m.id === option.id) ?? medicines.find((m) => m.id === option.id);
    // A new medicine starts a fresh prescription line: never carry over
    // dose, frequency, duration or quantity from the previous drug.
    rx = {
      ...blankRx(),
      medicine_id: option.id,
      route: med ? routeForForm(med.dosage_form) ?? 'oral' : 'oral',
    };
    // A new medicine starts clean: no guide, no structured shadow.
    rxStruct = blankStruct();
    appliedSuggestionFor = '';
    guide = null;
  }

  // Diagnosis-driven suggestions come from curated order sets grounded in
  // ICD-11/ICD-10, LOINC and sourced dose templates. Unpriced entries are
  // shown with a badge so the clinician can prefill them before the
  // facility prices or stocks them; submission still warns on zero stock.
  const activeSets = $derived(detail ? matchOrderSets(detail.diagnoses) : []);
  const resolveLab = (loinc: string) => resolveOrderSetLab(loinc, labTests);
  let dismissedSets = $state<string[]>([]);
  $effect(() => {
    void store.encounterId;
    dismissedSets = [];
    dismissedRxSets = [];
    repeatNote = '';
  });

  // Soft safety nudges for the prescription form.
  const allergyMatch = $derived.by(() => {
    const med = selectedMed;
    const allergies = store.patient?.allergies;
    if (!med || !allergies) return null;
    const hay = `${med.name} ${med.code} ${med.generic_name ?? ''}`.toLowerCase();
    const tokens = allergies.toLowerCase().split(/[^a-z0-9]+/).filter((t) => t.length > 3);
    const hit = tokens.find((t) => hay.includes(t));
    return hit ? allergies : null;
  });

  function clearMed() {
    medSearch.invalidate();
    rx = { ...blankRx() };
    rxStruct = blankStruct();
    appliedSuggestionFor = '';
    guide = null;
    requestAnimationFrame(() => document.getElementById('co-medicine')?.focus());
  }


  function medForId(id: string) {
    return medicines.find((m) => m.id === id) ?? medResults.find((m) => m.id === id) ?? (allMedsQuery.data ?? []).find((m) => m.id === id);
  }

  // Typing over dose/frequency/duration drops the structured shadow (and
  // any guide quantity) so a stale proposal can never survive an edit.
  function clearStructOnManualEdit() {
    rxStruct = blankStruct();
    appliedSuggestionFor = '';
    rx.units = '';
  }

  // "Tablets per dose" label from the medicine form/unit (0.5 steps allowed).
  function unitLabelForMed(m: { dosage_form?: string | null; unit?: string | null } | null | undefined): string {
    const f = (m?.dosage_form ?? '').toLowerCase();
    if (f.includes('tab')) return 'Tablets';
    if (f.includes('cap')) return 'Capsules';
    if (f.includes('syrup') || f.includes('liquid') || f.includes('suspension') || f.includes('solution')) return 'ml';
    if (f.includes('inhal') || f.includes('puff')) return 'Puffs';
    const u = (m?.unit ?? '').trim();
    return u ? `${u.charAt(0).toUpperCase()}${u.slice(1)}s` : 'Units';
  }
  const unitsLabel = $derived(`${unitLabelForMed(selectedMed)} per dose`);

  // Typing units composes the dose text ("2 × 500mg"); the text stays editable.
  function composeDoseFromUnits() {
    const u = Number(rx.units);
    if (rx.units.trim() === '' || !Number.isFinite(u) || u <= 0) {
      rxStruct = { ...rxStruct, units_per_dose: null };
      return;
    }
    rxStruct = { ...rxStruct, units_per_dose: u };
    const strength = selectedMed?.strength_mg ? `${selectedMed.strength_mg}mg` : (selectedMed?.strength ?? '').trim();
    rx.dose = strength ? `${u} × ${strength}` : `${u} ${unitLabelForMed(selectedMed).toLowerCase()}`;
  }

  // On-demand sourced dose guide: fetched only when asked; that one tap
  // applies it (one click total), shown with calculation/source, undoable.
  async function requestGuide() {
    if (!rx.medicine_id || guideLoading) return;
    guideLoading = true;
    try {
      const suggestion = await suggestDose({
        medicineId: rx.medicine_id,
        weightKg: latestWeightKg,
        ageMonths: selectedPatientAgeMonths,
        icd10: (detail?.diagnoses ?? []).map((d) => d.icd10_code).filter((c): c is string => !!c),
      });
      guide = { medicineId: rx.medicine_id, suggestion };
      // One tap total: asking for the guide applies it (working shown,
      // undo available) — no second "Use this" click.
      if (suggestion) applyGuide();
    } catch (e) {
      guide = { medicineId: rx.medicine_id, suggestion: null };
      showToast(e instanceof Error ? e.message : 'Dose guide unavailable', 'err');
    } finally {
      guideLoading = false;
    }
  }

  const codeForInterval = (h: number | null) =>
    h === 24 ? 'OD' : h === 12 ? 'BD' : h === 8 ? 'TDS' : h === 6 ? 'QDS' : h === 168 ? 'WEEKLY' : null;

  function applyGuide() {
    const s = guide?.suggestion;
    if (!s || !guide || guide.medicineId !== rx.medicine_id) return;
    preGuideSnapshot = { rx: { ...rx }, struct: { ...rxStruct } };
    rx = {
      ...rx,
      dose: s.dose_text,
      route: s.route,
      frequency: s.frequency,
      duration: s.duration_text,
      quantity: s.quantity != null ? String(s.quantity) : rx.quantity,
      instructions: s.instructions || rx.instructions,
      units: s.units_per_dose != null ? String(s.units_per_dose) : rx.units,
    };
    rxStruct = {
      dose_amount: s.dose_amount,
      dose_unit: s.dose_unit,
      frequency_code: codeForInterval(s.interval_hours),
      interval_hours: s.interval_hours,
      duration_days: parseDurationDays(s.duration_text),
      route_code: s.route,
      prn: s.prn,
      max_single_dose_mg: s.max_single_dose_mg,
      max_daily_dose_mg: s.max_daily_dose_mg,
      units_per_dose: s.units_per_dose,
      suggested_quantity: s.quantity,
    };
    appliedSuggestionFor = rx.medicine_id;
  }

  function clearSuggestion() {
    if (preGuideSnapshot) {
      rx = { ...preGuideSnapshot.rx };
      rxStruct = { ...preGuideSnapshot.struct };
    }
    preGuideSnapshot = null;
    appliedSuggestionFor = '';
  }

  // Chips fill the editable text fields (and their structured shadow);
  // typing over a field afterwards clears the shadow, never the text.
  const FREQ_CHIPS = [
    { label: 'Once daily', text: 'OD', code: 'OD', interval: 24 },
    { label: 'Twice daily', text: 'BD', code: 'BD', interval: 12 },
    { label: 'Three times daily', text: 'TDS', code: 'TDS', interval: 8 },
    { label: 'Four times daily', text: 'QDS', code: 'QDS', interval: 6 },
    { label: 'Weekly', text: 'Weekly', code: 'WEEKLY', interval: 168 },
  ];
  function setFrequencyChip(c: (typeof FREQ_CHIPS)[number]) {
    rx.frequency = c.text;
    rxStruct = { ...rxStruct, frequency_code: c.code, interval_hours: c.interval, suggested_quantity: null };
    appliedSuggestionFor = '';
  }
  function setDurationChip(days: number | null) {
    rx.duration = days != null ? `${days} days` : 'Ongoing';
    rxStruct = { ...rxStruct, duration_days: days, suggested_quantity: null };
    appliedSuggestionFor = '';
  }
  function setRouteChip(r: string) {
    rx.route = r;
    rxStruct = { ...rxStruct, route_code: r };
  }
  function appendInstruction(t: string) {
    const cur = rx.instructions.trim();
    rx.instructions = !cur ? t : cur.toLowerCase().includes(t.toLowerCase()) ? cur : `${cur.replace(/;?\s*$/, '')}; ${t}`;
  }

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
  function submitPrescription(ev: SubmitEvent) {
    ev.preventDefault();
    if (detail && detail.encounter.status !== 'IN_PROGRESS') return showToast('Encounter is closed', 'err');
    if (!rx.medicine_id) return showToast('Pick a medicine', 'err');
    if (!rx.dose.trim()) return showToast('Enter the dose', 'err');
    if (!rx.route.trim()) return showToast('Enter the route', 'err');
    if (!rx.frequency.trim()) return showToast('Enter how often it is taken', 'err');
    if (!rx.duration.trim()) return showToast('Enter how long it is taken', 'err');
    const qty = Number(rx.quantity);
    if (!Number.isInteger(qty) || qty <= 0) return showToast('Quantity must be a whole number above 0', 'err');
    if (selectedMed?.quantity_remaining === 0) {
      showToast(`No stock recorded for ${selectedMed.name} — pharmacy may not be able to dispense it`, 'err');
    }
    const guideApplied = appliedSuggestionFor === rx.medicine_id && guide?.suggestion ? guide.suggestion : null;
    const line: RxLine = {
      medicine_id: rx.medicine_id,
      medicine_name: selectedMed?.name ?? medName(rx.medicine_id),
      dose: rx.dose.trim(),
      route: rx.route.trim(),
      frequency: rx.frequency.trim(),
      duration: rx.duration.trim(),
      quantity: rx.quantity,
      instructions: rx.instructions.trim() || undefined,
      units_per_dose: parsedUnits ?? rxStruct.units_per_dose ?? null,
      dose_amount: rxDoseMg,
      dose_unit: rxDoseMg != null ? 'mg' : rxStruct.dose_unit,
      frequency_code: rxStruct.frequency_code,
      interval_hours: rxStruct.interval_hours,
      duration_days: rxStruct.duration_days,
      route_code: rxStruct.route_code,
      prn: rxStruct.prn,
      max_single_dose_mg: rxStruct.max_single_dose_mg,
      max_daily_dose_mg: rxStruct.max_daily_dose_mg,
      dose_calculation: guideApplied?.calculation ?? null,
      dose_warnings: guideApplied?.warnings ?? undefined,
    };
    if (editLineIdx != null) {
      stagedRxLines = stagedRxLines.map((l, i) => (i === editLineIdx ? line : l));
      editLineIdx = null;
      showToast(`Updated ${line.medicine_name} in the basket`);
    } else {
      stagedRxLines = [...stagedRxLines, line];
    }
    rx = blankRx();
    rxStruct = blankStruct();
    appliedSuggestionFor = '';
    guide = null;
    requestAnimationFrame(() => document.getElementById('co-medicine')?.focus());
  }

  function removeRxLine(idx: number) {
    stagedRxLines = stagedRxLines.filter((_, i) => i !== idx);
    if (editLineIdx === idx) {
      editLineIdx = null;
      rx = blankRx();
      rxStruct = blankStruct();
      appliedSuggestionFor = '';
      guide = null;
    } else if (editLineIdx != null && editLineIdx > idx) {
      editLineIdx -= 1;
    }
  }

  // Edit a staged line in place: it stays in the basket (marked editing)
  // until submitted back or cancelled — nothing is lost by abandoning.
  function startEditLine(idx: number) {
    const l = stagedRxLines[idx];
    if (!l) return;
    editLineIdx = idx;
    rx = {
      medicine_id: l.medicine_id,
      dose: l.dose,
      route: l.route,
      frequency: l.frequency,
      duration: l.duration,
      quantity: l.quantity,
      instructions: l.instructions ?? '',
      units: l.units_per_dose != null ? String(l.units_per_dose) : parseLeadingUnits(l.dose) != null ? String(parseLeadingUnits(l.dose)) : '',
    };
    rxStruct = {
      dose_amount: l.dose_amount ?? null,
      dose_unit: l.dose_unit ?? null,
      frequency_code: l.frequency_code ?? null,
      interval_hours: l.interval_hours ?? null,
      duration_days: l.duration_days ?? null,
      route_code: l.route_code ?? null,
      prn: l.prn ?? false,
      max_single_dose_mg: l.max_single_dose_mg ?? null,
      max_daily_dose_mg: l.max_daily_dose_mg ?? null,
      units_per_dose: null,
      suggested_quantity: null,
    };
    appliedSuggestionFor = '';
    guide = null;
    requestAnimationFrame(() => document.getElementById('co-dose')?.focus());
  }

  function cancelEditLine() {
    editLineIdx = null;
    rx = blankRx();
    rxStruct = blankStruct();
    appliedSuggestionFor = '';
    guide = null;
  }

  // Repeat the patient's most recent earlier prescription as an editable
  // draft basket — review every line before sending (chronic refills).
  async function repeatLastPrescription() {
    repeatNote = '';
    if (!store.patient || !store.encounterId || repeatLoading) return;
    repeatLoading = true;
    try {
      const encounters = await patientEncounters(store.patient.id);
      const prior = encounters
        .filter((e) => e.id !== store.encounterId)
        .sort((a, b) => b.started_at.localeCompare(a.started_at))
        .slice(0, 5);
      for (const enc of prior) {
        const d = await encounterDetail(enc.id).catch(() => null);
        const rxView = [...(d?.prescriptions ?? [])].sort((a, b) => b.prescription.created_at.localeCompare(a.prescription.created_at))[0];
        if (!rxView?.items.length) continue;
        stagedRxLines = [
          ...stagedRxLines,
          ...rxView.items.map((it) => ({
            medicine_id: it.medicine_id,
            medicine_name: it.medicine_name_snapshot ?? medName(it.medicine_id),
            dose: it.dose,
            route: it.route,
            frequency: it.frequency,
            duration: it.duration,
            quantity: String(it.quantity),
            instructions: it.instructions ?? undefined,
            units_per_dose: parseLeadingUnits(it.dose),
            dose_amount: it.dose_amount ?? null,
            dose_unit: it.dose_unit ?? null,
            frequency_code: it.frequency_code ?? null,
            interval_hours: it.interval_hours ?? null,
            duration_days: it.duration_days ?? null,
            route_code: it.route_code ?? null,
            prn: it.prn ?? false,
            max_single_dose_mg: it.max_single_dose_mg ?? null,
            max_daily_dose_mg: it.max_daily_dose_mg ?? null,
            dose_calculation: it.dose_calculation ?? null,
            dose_warnings: it.dose_warnings ?? undefined,
          })),
        ];
        repeatNote = `Copied ${rxView.prescription.prescription_number} from ${fmtDate(rxView.prescription.created_at)} as a draft — check each line before sending.`;
        showToast(repeatNote);
        return;
      }
      showToast('No previous prescription found for this patient', 'err');
    } catch (e) {
      showToast(e instanceof Error ? e.message : 'Could not load previous prescription', 'err');
    } finally {
      repeatLoading = false;
    }
  }

  // Basket-wide safety check at Send (the moment that matters): allergy
  // tier per line, duplicates, and structured dose caps. Exact-allergy
  // and over-max issues need the clinician's reason to proceed.
  function collectSafetyIssues(lines: RxLine[]): SafetyIssue[] {
    const issues: SafetyIssue[] = [];
    const seen = new Map<string, number>();
    lines.forEach((l, i) => {
      const count = (seen.get(l.medicine_id) ?? 0) + 1;
      seen.set(l.medicine_id, count);
      if (count > 1) {
        issues.push({ kind: 'duplicate', lineIdx: i, medicine_name: l.medicine_name, detail: 'This medicine appears more than once in this prescription' });
      }
      const med = medForId(l.medicine_id);
      const tier = allergyTier(med ?? { name: l.medicine_name }, store.patient?.allergies);
      if (tier === 'exact') {
        issues.push({ kind: 'allergy-exact', lineIdx: i, medicine_name: l.medicine_name, detail: `Allergy on record matches this medicine's ingredient (${store.patient?.allergies})` });
      } else if (tier === 'fuzzy') {
        issues.push({ kind: 'allergy-fuzzy', lineIdx: i, medicine_name: l.medicine_name, detail: `Possible allergy resemblance (${store.patient?.allergies}) — check the ingredient` });
      }
      const cap = doseCapMessage({
        dose_amount: l.dose_amount ?? null,
        dose_unit: l.dose_unit ?? null,
        interval_hours: l.interval_hours ?? null,
        frequency_code: l.frequency_code ?? null,
        max_single_dose_mg: l.max_single_dose_mg ?? null,
        max_daily_dose_mg: l.max_daily_dose_mg ?? null,
      });
      if (cap) issues.push({ kind: 'over-max', lineIdx: i, medicine_name: l.medicine_name, detail: cap });
    });
    return issues;
  }

  // Send the whole basket as ONE multi-item prescription. Printing is
  // an explicit action on the sent list — never an auto-opened modal.
  async function doSendPrescription(lines: RxLine[], overridesByIdx: Record<number, string>) {
    if (!store.encounterId || savingRx || !lines.length) return;
    if (detail && detail.encounter.status !== 'IN_PROGRESS') return showToast('Encounter is closed', 'err');
    try {
      const created = await rxMutation.mutateAsync({
        items: lines.map((l, i) => {
          const hasCapIssue = safetyIssues.some((s) => s.lineIdx === i && s.kind === 'over-max');
          const hasAllergyIssue = safetyIssues.some((s) => s.lineIdx === i && s.kind === 'allergy-exact');
          const reason = overridesByIdx[i];
          return {
            medicine_id: l.medicine_id,
            dose: l.dose,
            route: l.route,
            frequency: l.frequency,
            duration: l.duration,
            quantity: Number(l.quantity),
            instructions: l.instructions?.trim() ? l.instructions.trim() : null,
            dose_amount: l.dose_amount ?? null,
            dose_unit: l.dose_unit ?? null,
            frequency_code: l.frequency_code ?? null,
            interval_hours: l.interval_hours ?? null,
            duration_days: l.duration_days ?? null,
            route_code: l.route_code ?? null,
            prn: l.prn ?? false,
            max_single_dose_mg: l.max_single_dose_mg ?? null,
            max_daily_dose_mg: l.max_daily_dose_mg ?? null,
            dose_calculation: l.dose_calculation ?? null,
            dose_warnings: [
              ...(l.dose_warnings ?? []),
              ...(hasAllergyIssue && reason ? [`Allergy match checked by prescriber: ${reason}`] : []),
            ],
            override_reason: hasCapIssue && reason ? reason : null,
          };
        }),
      });
      showToast(
        `Prescription ${created.prescription_number} sent to pharmacy (${lines.length} medicine${lines.length === 1 ? '' : 's'})`,
      );
      stagedRxLines = [];
      editLineIdx = null;
      rx = blankRx();
      rxStruct = blankStruct();
      appliedSuggestionFor = '';
      guide = null;
      await loadDetail(store.encounterId);
    } catch (e) {
      showToast(e instanceof Error ? e.message : 'Prescription failed', 'err');
    }
  }

  async function sendPrescription(lines: RxLine[] = stagedRxLines) {
    if (!store.encounterId || savingRx || !lines.length) return;
    if (detail && detail.encounter.status !== 'IN_PROGRESS') return showToast('Encounter is closed', 'err');
    const issues = collectSafetyIssues(lines);
    if (issues.length) {
      safetyIssues = issues;
      safetyReason = '';
      safetyOpen = true;
      return;
    }
    safetyIssues = [];
    await doSendPrescription(lines, {});
  }

  async function confirmSafetySend() {
    if (safetyReasonRequired && safetyReason.trim().length < 3) return;
    const overrides: Record<number, string> = {};
    if (safetyReasonRequired) {
      for (const i of new Set(safetyIssues.filter((s) => s.kind === 'allergy-exact' || s.kind === 'over-max').map((s) => s.lineIdx))) {
        overrides[i] = safetyReason.trim();
      }
    }
    safetyOpen = false;
    await doSendPrescription(stagedRxLines, overrides);
    safetyIssues = [];
  }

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

  // Latest verified result per component for an order (results are
  // already in the encounter-detail payload — show them here instead
  // of sending the clinician hunting through Laboratory).
  function verifiedResults(lo: LabOrderView): LabResult[] {
    const byComponent = new Map<string, LabResult>();
    for (const r of lo.results) {
      if (r.status === 'VERIFIED') byComponent.set(r.component_test_id, r);
    }
    return [...byComponent.values()];
  }
  function formatResult(r: LabResult): string {
    if (r.value_numeric != null) return `${r.value_numeric}${r.unit_snapshot ? ` ${r.unit_snapshot}` : ''}`;
    const parts = [r.value_code, r.value_text].filter(Boolean);
    return parts.length ? parts.join(' — ') : '—';
  }
  function openLabOrder(id: string) {
    store.selectedLabOrderId = id;
    go('laboratory');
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
      <div class="space-y-4">
      {#if activeSets.some((s) => !dismissedSets.includes(s.id))}
        <Card class="gap-0 p-4" aria-label="Suggested orders">
          <h4 class="mb-1 font-semibold">Suggested for your diagnoses</h4>
          <p class="text-muted-foreground mb-2 text-xs">Tap to add to the form below — check and edit before ordering. Guide only; the prescriber's decision prevails.</p>
          {#each activeSets.filter((s) => !dismissedSets.includes(s.id)) as set (set.id)}
            <div class="mb-2 flex flex-wrap items-center gap-1.5">
              <span class="text-sm font-medium">{set.label}:</span>
              {#each set.labs as loinc (loinc)}
                {@const lab = resolveLab(loinc)}
                {#if lab}
                  <button
                    type="button"
                    class="rounded-full border border-border min-h-7 px-3 text-xs hover:bg-secondary {pickedLabTests.includes(lab.id) ? 'bg-accent font-semibold' : ''}"
                    aria-label={`Add ${lab.display_name} to lab order`}
                    onclick={() => {
                      if (!pickedLabTests.includes(lab.id)) pickedLabTests = [...pickedLabTests, lab.id];
                    }}
                  >
                    + {lab.display_name}{#if !(lab.price_ugx > 0)} <span class="text-muted-foreground">(no price)</span>{/if}
                  </button>
                {/if}
              {/each}
              <Button variant="secondary" type="button" class="min-h-8 min-w-8 ml-auto px-2" aria-label={`Hide ${set.label} suggestions`} onclick={() => (dismissedSets = [...dismissedSets, set.id])}>
                <X size={13} aria-hidden="true" />
              </Button>
            </div>
          {/each}
        </Card>
      {/if}
      {#if dismissedSets.filter((id) => activeSets.some((s) => s.id === id)).length}
        <p class="text-muted-foreground text-xs">
          Hidden: {#each dismissedSets.filter((id) => activeSets.some((s) => s.id === id)) as id (id)}
            <button type="button" class="mr-2 underline" onclick={() => (dismissedSets = dismissedSets.filter((x) => x !== id))}>Show {activeSets.find((s) => s.id === id)?.label}</button>
          {/each}
        </p>
      {/if}
      <Card class="gap-0 p-4">
        <h4 class="mb-2 font-semibold">Lab orders</h4>
        {#if detail.lab_orders.length}
          <ul class="mb-3 space-y-1.5 text-sm">
            {#each detail.lab_orders as lo (lo.order.id)}
              {@const results = verifiedResults(lo)}
              <li>
                <span class="font-mono text-xs text-muted-foreground">{lo.order.order_number}</span> <Badge variant={badgeVariant(lo.order.status)}>{lo.order.status}</Badge>
                <span class="block font-medium">{lo.items.map((x) => x.display_name_snapshot).join(' · ')}</span>
                <span class="text-muted-foreground block text-xs">{lo.order.priority}{#if lo.order.reason} · {lo.order.reason}{/if}</span>
                {#if results.length}
                  <ul class="mt-1 space-y-0.5 text-xs">
                    {#each results as r (r.id)}
                      <li><span class="font-medium">{r.display_name_snapshot}:</span> {formatResult(r)}{#if r.flag_label} <Badge variant={badgeVariant(r.flag)}>{r.flag_label}</Badge>{/if}</li>
                    {/each}
                  </ul>
                {/if}
                {#if canOrderLab}
                  <Button size="sm" variant="ghost" class="mt-1" onclick={() => openLabOrder(lo.order.id)}>Open in Laboratory</Button>
                {/if}
              </li>
            {/each}
          </ul>
        {/if}
        {#if canOrderLab && detail.encounter.status === 'IN_PROGRESS'}
          <form onsubmit={submitLabOrder} class="space-y-2">
            {#key detail.encounter.id}
              <LabTestPicker bind:picked={pickedLabTests} inputId="co-lab-search" pricedOnly />
            {/key}
            <div>
              <Label>Priority</Label>
              <ToggleGroup.Root
                type="single"
                size="sm"
                value={labPriority}
                onValueChange={(v) => {
                  if (v) labPriority = v;
                }}
                aria-label="Lab priority"
                class="flex flex-wrap gap-2"
              >
                {#each [
                  { value: 'ROUTINE', label: 'Routine' },
                  { value: 'STAT', label: 'Stat' },
                  { value: 'URGENT', label: 'Urgent' },
                ] as opt (opt.value)}
                  <ToggleGroup.Item value={opt.value}>{opt.label}</ToggleGroup.Item>
                {/each}
              </ToggleGroup.Root>
            </div>
            <Field label="Reason (optional)" forId="co-lab-reason"><Input id="co-lab-reason" class="min-h-8" bind:value={labReason} placeholder="e.g. fever workup" /></Field>
            <Button variant="default" type="submit" disabled={savingLabOrder} aria-busy={savingLabOrder || undefined}>{#if savingLabOrder}<LoaderCircle class="animate-spin" />{/if}<FlaskConical size={14} aria-hidden="true" /> {savingLabOrder ? 'Ordering…' : 'Order lab tests'}</Button>
          </form>
        {:else if detail.encounter.status !== 'IN_PROGRESS'}
          <p class="text-muted-foreground text-sm">Encounter closed — lab orders can only be added while it is open.</p>
        {:else}
          <p class="text-muted-foreground text-sm">A clinician adds lab orders for this encounter.</p>
        {/if}
      </Card>
      </div>
    </Tabs.Content>
    <Tabs.Content value="rx">
      <Card class="gap-0 p-4">
        <div class="mb-2 flex flex-wrap items-center gap-2">
          <h4 class="font-semibold">Prescriptions</h4>
          {#if !readOnly}
            <Button variant="secondary" type="button" class="ml-auto min-h-8" disabled={repeatLoading} onclick={() => void repeatLastPrescription()} aria-busy={repeatLoading || undefined}>
              <History size={14} aria-hidden="true" /> {repeatLoading ? 'Loading previous…' : 'Repeat last prescription'}
            </Button>
          {/if}
        </div>
        <p class="text-muted-foreground mb-2 text-xs">
          {store.patient ? `${selectedPatientAge || 'Age —'} · ` : ''}{latestWeightKg != null ? `Weight ${latestWeightKg} kg` : 'No weight recorded'} — check the dose against these.
        </p>
        {#if repeatNote}
          <p class="mb-2 text-xs" role="status">{repeatNote}</p>
        {/if}
        {#if activeSets.some((s) => s.meds.length && !dismissedRxSets.includes(s.id))}
          <p class="mb-1 block text-[11px] font-semibold uppercase tracking-[0.04em] text-muted-foreground">Suggested for your diagnoses — tap a medicine</p>
          {#each activeSets.filter((s) => s.meds.length && !dismissedRxSets.includes(s.id)) as set (set.id)}
            <div class="mb-2 flex flex-wrap items-center gap-1.5">
              <span class="text-sm font-medium">{set.label}:</span>
              {#each set.meds as spec (spec.ingredientId)}
                {@const med = resolveOrderSetMed(spec, medicines)}
                {#if med}
                  <button
                    type="button"
                    class="rounded-full border border-border min-h-7 px-3 text-xs hover:bg-secondary {rx.medicine_id === med.id ? 'bg-accent font-semibold' : ''}"
                    aria-label={`Select ${med.name} from ${set.label}`}
                    onclick={() => chooseMedWithDefaults({ id: med.id })}
                  >
                    + {med.name}{#if !(med.selling_price > 0)} <span class="text-muted-foreground">(no price)</span>{/if}
                  </button>
                {/if}
              {/each}
              <Button variant="secondary" type="button" class="min-h-8 min-w-8 ml-auto px-2" aria-label={`Hide ${set.label} medicine suggestions`} onclick={() => (dismissedRxSets = [...dismissedRxSets, set.id])}>
                <X size={13} aria-hidden="true" />
              </Button>
            </div>
          {/each}
        {/if}
        {#if rxDirty}
          <p class="text-muted-foreground mb-2 text-xs">Draft saved locally{rxSavedAt ? ` · ${rxSavedAt}` : ''} — restored if you leave and return.</p>
        {/if}
        {#if detail.prescriptions.length}
          <ul class="mb-3 space-y-1.5 text-sm">
            {#each detail.prescriptions as p (p.prescription.id)}
              <li>
                <span class="font-mono text-xs text-muted-foreground">{p.prescription.prescription_number}</span> <Badge variant={badgeVariant(p.prescription.status)}>{p.prescription.status}</Badge> <Button class="min-h-8" variant="ghost" onclick={() => void printPrescriptionView(p)}>Print</Button>
                {#each p.items as it (it.id)}<span class="block"><strong>{it.medicine_name_snapshot ?? medName(it.medicine_id)}</strong> {it.dose} · {it.frequency} · qty {it.quantity} <span class="text-muted-foreground">({it.quantity_dispensed} given)</span></span>{/each}
              </li>
            {/each}
          </ul>
        {/if}
        {#if stagedRxLines.length}
          <div class="mb-3 rounded-lg border border-border p-2">
            <div class="flex flex-wrap items-center gap-2">
              <p class="mb-1 block text-[11px] font-semibold uppercase tracking-[0.04em] text-muted-foreground flex-1">Prescription for pharmacy — not sent yet</p>
              <Button variant="ghost" size="sm" disabled={readOnly} onclick={() => (clearRxConfirmOpen = true)}>Clear basket</Button>
            </div>
            <ul class="space-y-1.5 text-sm">
              {#each stagedRxLines as line, i (i)}
                <li class="flex flex-wrap items-center gap-2">
                  <span class="min-w-0 flex-1">
                    <strong>{line.medicine_name}</strong> {line.dose} · {line.route} · {line.frequency} · {line.duration} · qty {line.quantity}{#if line.instructions} · <span class="text-muted-foreground">{line.instructions}</span>{/if}
                    {#if editLineIdx === i} <span class="font-semibold">— editing below</span>{/if}
                  </span>
                  <Button variant="secondary" type="button" class="min-h-8 min-w-8 px-2" aria-label={`Edit ${line.medicine_name}`} disabled={readOnly} onclick={() => startEditLine(i)}><Pencil size={16} aria-hidden="true" /></Button>
                  <Button variant="secondary" type="button" class="min-h-8 min-w-8 px-2" aria-label={`Remove ${line.medicine_name}`} disabled={readOnly} onclick={() => removeRxLine(i)}><X size={16} aria-hidden="true" /></Button>
                </li>
              {/each}
            </ul>
            {#if basketTotal}
              <p class="text-muted-foreground mt-1 text-xs">Estimated {basketTotal.priced} priced item{basketTotal.priced === 1 ? '' : 's'}: {ugx(basketTotal.total)} (billed at dispense)</p>
            {/if}
            <Button variant="default" class="mt-2 min-h-8 w-full justify-center" disabled={(savingRx) || (readOnly)} onclick={() => void sendPrescription()} aria-busy={savingRx || undefined}>{#if savingRx}<LoaderCircle class="animate-spin" />{/if}
              <Pill size={14} aria-hidden="true" /> Send to pharmacy ({stagedRxLines.length} medicine{stagedRxLines.length === 1 ? '' : 's'})
            </Button>
          </div>
        {/if}
        {#if !readOnly}
        <form class="space-y-2" onsubmit={submitPrescription}>
          <Field label="Medicine" class="relative">
            {#if rx.medicine_id}
              <div class="input flex items-center gap-2">
                <span class="min-w-0 truncate font-medium">{selectedMed?.name ?? medName(rx.medicine_id)}</span>
                {#if selectedMed}<span class={`shrink-0 text-xs ${selectedMed.quantity_remaining === 0 ? 'font-semibold text-destructive' : 'text-muted-foreground'}`}>stock {selectedMed.quantity_remaining} · {selectedMed.selling_price > 0 ? ugx(selectedMed.selling_price) : 'no price'}</span>{/if}
                <Button variant="secondary" type="button" class="min-h-8 min-w-8 ml-auto shrink-0 px-2" aria-label="Clear medicine" onclick={clearMed}><X size={14} /></Button>
              </div>
            {:else}
              <CommandPicker
                options={medOptions}
                inputId="co-medicine"
                placeholder="Search medicine or code…"
                ariaLabel="Medicine"
                asyncSearch
                loading={medLoading}
                error={medError}
                onRetry={() => medSearch.retry()}
                emptyText="No priced medicines match — medicines at UGX 0 must be priced in Pharmacy first."
                onQueryChange={(q) => searchMedicines(q)}
                onFocusInput={() => searchMedicines('')}
                onSelectOption={chooseMedWithDefaults}
              />
            {/if}
          </Field>
          {#if allergyMatch}
            <p class="flex items-center gap-1 text-sm font-semibold text-destructive" role="alert">
              <TriangleAlert size={14} aria-hidden="true" /> Possible allergy match ({allergyMatch}) — check before prescribing {selectedMed?.name}.
            </p>
          {/if}
          {#if rx.medicine_id}
            <div class="flex flex-wrap items-center gap-2">
              <Button variant="secondary" type="button" class="min-h-8" disabled={guideLoading || appliedSuggestionFor === rx.medicine_id} onclick={() => void requestGuide()} aria-busy={guideLoading || undefined}>
                <Sparkles size={14} aria-hidden="true" /> {guideLoading ? 'Checking guide…' : appliedSuggestionFor === rx.medicine_id ? 'Suggestion applied' : 'Suggest dose'}
              </Button>
              <span class="text-muted-foreground text-xs">Sourced guide for this patient — one tap fills the dose below, with its working shown.</span>
            </div>
          {/if}
          {#if guide && guide.medicineId === rx.medicine_id}
            {#if guide.suggestion}
              {@const s = guide.suggestion}
              <div class="rounded-lg border border-border p-2 text-sm">
                <p>
                  <strong>{s.indication}:</strong> {s.dose_text} · {s.route} · {s.frequency} · {s.duration_text}{#if s.quantity != null} · qty {s.quantity}{/if}
                  {#if s.aware_class} <span class="text-muted-foreground">({s.aware_class} antibiotic)</span>{/if}
                </p>
                <p class="text-muted-foreground text-xs">{s.calculation}</p>
                {#each s.warnings as w (w)}
                  <p class="flex items-center gap-1 text-xs font-semibold text-warning"><TriangleAlert size={13} aria-hidden="true" /> {w}</p>
                {/each}
                {#if latestWeightKg == null}
                  <p class="text-xs">No weight recorded — any weight-based check was skipped.</p>
                {/if}
                <p class="text-muted-foreground text-xs">Source: {s.source}</p>
                <div class="mt-1 flex flex-wrap items-center gap-2">
                  {#if appliedSuggestionFor === rx.medicine_id}
                    <span class="text-xs font-semibold">Applied to the form — edit any field; typing over dose/frequency/duration clears the suggestion link.</span>
                    <Button variant="ghost" type="button" class="min-h-7 px-2 text-xs" onclick={clearSuggestion}>Clear suggestion</Button>
                  {/if}
                </div>
              </div>
            {:else if !guideLoading}
              <p class="text-muted-foreground text-xs" role="status">No sourced suggestion for this medicine and patient — prescribe as usual.</p>
            {/if}
          {/if}
          <div class="grid grid-cols-1 @md:grid-cols-3 gap-2">
            <Field label="Dose" forId="co-dose" required>
              <div class="flex items-center gap-1.5">
                <Input id="co-units" class="min-h-8 w-16 shrink-0 text-center font-mono" type="text" inputmode="decimal" bind:value={rx.units} placeholder="2" aria-label={unitsLabel} oninput={() => composeDoseFromUnits()} />
                <span aria-hidden="true" class="text-muted-foreground">×</span>
                <Input id="co-dose" class="min-h-8 flex-1" required bind:value={rx.dose} placeholder="e.g. 1 tablet, 500 mg" oninput={() => clearStructOnManualEdit()} />
              </div>
              {#if rxCapMessage}
                <p class="mt-1 flex items-center gap-1 text-xs font-semibold text-warning" role="alert"><TriangleAlert size={13} aria-hidden="true" /> {rxCapMessage} — a reason will be asked at Send.</p>
              {/if}
            </Field>
            <Field label="Route" forId="co-route" required>
              <Input id="co-route" class="min-h-8" required bind:value={rx.route} placeholder="oral" oninput={() => (rxStruct = { ...rxStruct, route_code: null })} />
              <div class="mt-1 flex flex-wrap gap-1">
                {#each ['oral', 'IV', 'IM', 'topical', 'inhaled'] as r (r)}
                  <button type="button" class="rounded-full border border-border min-h-6 px-2 text-[11px] hover:bg-secondary {rx.route === r ? 'bg-accent font-semibold' : ''}" aria-pressed={rx.route === r} onclick={() => setRouteChip(r)}>{r}</button>
                {/each}
              </div>
            </Field>
            <Field label="How often" forId="co-frequency" required>
              <Input id="co-frequency" class="min-h-8" required bind:value={rx.frequency} placeholder="e.g. BD, TDS, every 6 hours" oninput={() => clearStructOnManualEdit()} />
              <div class="mt-1 flex flex-wrap gap-1">
                {#each FREQ_CHIPS as c (c.label)}
                  <button type="button" class="rounded-full border border-border min-h-6 px-2 text-[11px] hover:bg-secondary {rx.frequency === c.text ? 'bg-accent font-semibold' : ''}" aria-pressed={rx.frequency === c.text} onclick={() => setFrequencyChip(c)}>{c.label}</button>
                {/each}
              </div>
            </Field>
            <Field label="For how long" forId="co-duration" required>
              <Input id="co-duration" class="min-h-8" required bind:value={rx.duration} placeholder="e.g. 3 days" oninput={() => clearStructOnManualEdit()} />
              <div class="mt-1 flex flex-wrap gap-1">
                {#each [3, 5, 7, 10, 14, 28] as d (d)}
                  <button type="button" class="rounded-full border border-border min-h-6 px-2 text-[11px] hover:bg-secondary {rx.duration === `${d} days` ? 'bg-accent font-semibold' : ''}" aria-pressed={rx.duration === `${d} days`} onclick={() => setDurationChip(d)}>{d} days</button>
                {/each}
                <button type="button" class="rounded-full border border-border min-h-6 px-2 text-[11px] hover:bg-secondary {rx.duration === 'Ongoing' ? 'bg-accent font-semibold' : ''}" aria-pressed={rx.duration === 'Ongoing'} onclick={() => setDurationChip(null)}>Ongoing</button>
              </div>
            </Field>
            <Field label="Quantity" forId="co-quantity" required>
              <Input id="co-quantity" class="min-h-8 font-mono" type="text" inputmode="numeric" required bind:value={rx.quantity} />
              {#if rxProposal}
                <p class="mt-1 text-xs">
                  Quantity calculation: {rxProposal.formula}
                  {#if String(rxProposal.qty) !== rx.quantity.trim()}
                    <button type="button" class="ml-1 underline font-semibold" onclick={() => (rx.quantity = String(rxProposal.qty))}>Use {rxProposal.qty}</button>
                  {:else}
                    <span class="text-muted-foreground">— matches</span>
                  {/if}
                </p>
              {/if}
            </Field>
            <Field label="Instructions (optional)" forId="co-instructions">
              <Input id="co-instructions" class="min-h-8" bind:value={rx.instructions} placeholder="e.g. after food" />
              <div class="mt-1 flex flex-wrap gap-1">
                {#each ['After food', 'Before food', 'With food', 'At night', 'Whole — do not crush', 'Complete the course'] as t (t)}
                  <button type="button" class="rounded-full border border-border min-h-6 px-2 text-[11px] hover:bg-secondary" onclick={() => appendInstruction(t)}>{t}</button>
                {/each}
              </div>
            </Field>
          </div>
          <div class="flex flex-wrap items-center gap-2">
            <Button type="submit" variant="default" class="min-h-8"><Pill size={14} aria-hidden="true" /> {editLineIdx != null ? 'Update in prescription' : 'Add to prescription'}</Button>
            {#if editLineIdx != null}
              <Button variant="secondary" type="button" class="min-h-8" onclick={cancelEditLine}>Cancel edit</Button>
            {/if}
          </div>
        </form>
        {:else}
          <p class="text-muted-foreground text-sm" role="status">Encounter closed — prescriptions are read-only.</p>
        {/if}
      </Card>
    </Tabs.Content>
  </div>

    <Tabs.Content value="review">
      <Card class="gap-0 p-4">
        <h4 class="mb-3 font-semibold">Review & close</h4>
        <div class="space-y-2.5 text-sm">
          <div class="flex flex-wrap items-center gap-2">
            <strong class="w-28 shrink-0">Vitals</strong>
            <span class="min-w-0 flex-1">{latestVitalsText || 'Not recorded'}</span>
          </div>
          <div class="flex flex-wrap items-center gap-2">
            <strong class="w-28 shrink-0">Note</strong>
            <span class="min-w-0 flex-1">{signedNote ? 'Signed note on file' : detail.notes.length ? 'Draft note — not signed' : 'No note yet'}</span>
            <Button class="min-h-8" variant="ghost" onclick={() => goSection('note')}>Open</Button>
          </div>
          <div class="flex flex-wrap items-center gap-2">
            <strong class="w-28 shrink-0">Diagnoses</strong>
            <span class="min-w-0 flex-1">
              {#if detail.diagnoses.length}
                {#each detail.diagnoses as d, i (d.id)}{#if i > 0}, {/if}{d.description} <span class="text-muted-foreground">({d.diagnosis_type})</span>{/each}
              {:else}None recorded{/if}
            </span>
            <Button class="min-h-8" variant="ghost" onclick={() => goSection('note')}>Open</Button>
          </div>
          <div class="flex flex-wrap items-center gap-2">
            <strong class="w-28 shrink-0">Lab orders</strong>
            <span class="min-w-0 flex-1">
              {#if detail.lab_orders.length}
                {#each detail.lab_orders as lo, i (lo.order.id)}{#if i > 0}, {/if}<span class="font-mono text-xs text-muted-foreground">{lo.order.order_number}</span> {lo.items.map((x) => x.display_name_snapshot).join(', ')} <span class="text-muted-foreground">({lo.order.status})</span>{/each}
              {:else}None ordered{/if}
            </span>
            <Button class="min-h-8" variant="ghost" onclick={() => goSection('lab')}>Open</Button>
          </div>
          <div class="flex flex-wrap items-center gap-2">
            <strong class="w-28 shrink-0">Prescriptions</strong>
            <span class="min-w-0 flex-1">
              {#if detail.prescriptions.length}
                {#each detail.prescriptions as p, i (p.prescription.id)}{#if i > 0}, {/if}<span class="font-mono text-xs text-muted-foreground">{p.prescription.prescription_number}</span> {p.items.map((it) => `${medName(it.medicine_id)} ${it.dose}`).join(', ')} <span class="text-muted-foreground">({p.prescription.status})</span>{/each}
              {:else}None prescribed{/if}
            </span>
            <Button class="min-h-8" variant="ghost" onclick={() => goSection('rx')}>Open</Button>
          </div>
          <div class="flex flex-wrap items-center gap-2">
            <strong class="w-28 shrink-0">Visit bill</strong>
            <span class="min-w-0 flex-1">
              {#if visitBill}
                Total {ugx(visitBill.invoice.total)} · Paid {ugx(visitBill.paid_total)} · Balance <strong>{ugx(visitBill.balance)}</strong> <span class="text-muted-foreground">(cashier collects)</span>
              {:else}No charges yet{/if}
            </span>
            {#if canBilling}
              <Button class="min-h-8" variant="ghost" onclick={viewBill}>Open billing</Button>
            {/if}
          </div>
        </div>

        <div class="mt-4 border-t pt-3 border-border">
          <p class="font-semibold">Close readiness</p>
          <ul class="mt-1 space-y-1 text-sm">
            <li>{signedNote ? '✓ Signed note on file' : '✗ Sign a note before closing'}</li>
            <li class:text-warning={!detail.diagnoses.length}>{detail.diagnoses.length ? '✓ Diagnoses recorded' : '! No diagnoses recorded'}</li>
            {#if stagedRxLines.length}
              <li class="text-warning">! {stagedRxLines.length} staged medicine{stagedRxLines.length === 1 ? '' : 's'} not sent to pharmacy yet</li>
            {/if}
            {#if pendingLabOrders > 0}
              <li class="text-muted-foreground">{pendingLabOrders} lab order{pendingLabOrders === 1 ? '' : 's'} still pending results</li>
            {/if}
            <li>{detail.encounter.status === 'IN_PROGRESS' ? `Encounter ${detail.encounter.encounter_number} is open` : `Encounter ${detail.encounter.encounter_number} is ${detail.encounter.status}`}</li>
          </ul>

        </div>
      </Card>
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
          <AlertDialog.Description>Close encounter {detail.encounter.encounter_number} for {detail.patient.patient_number} {detail.patient.first_name} {detail.patient.last_name}?{pendingLabOrders > 0 ? ` ${pendingLabOrders} lab order${pendingLabOrders === 1 ? '' : 's'} still pending results.` : ''}{stagedRxLines.length ? ` ${stagedRxLines.length} staged medicine${stagedRxLines.length === 1 ? '' : 's'} not sent to pharmacy.` : ''}</AlertDialog.Description>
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
  <AlertDialog.Root bind:open={safetyOpen}>
    <AlertDialog.Portal>
      <AlertDialog.Overlay class="bg-black/50" />
      <AlertDialog.Content class="w-[min(92vw,540px)] bg-card text-card-foreground p-5 gap-0 data-[size=default]:max-w-[540px] data-[size=default]:sm:max-w-[540px]">
        <AlertDialog.Header class="text-left place-items-start">
          <AlertDialog.Title class="text-lg font-semibold">Check before sending to pharmacy</AlertDialog.Title>
          <AlertDialog.Description>These lines need your check before pharmacy sees them.</AlertDialog.Description>
            <div class="space-y-1.5 text-sm">
              {#each safetyIssues as issue (issue.lineIdx + issue.kind)}
                <p class={issue.kind.startsWith('allergy-exact') || issue.kind === 'over-max' ? 'flex items-start gap-1.5 font-semibold text-destructive' : 'flex items-start gap-1.5'}>
                  <TriangleAlert size={15} class="mt-0.5 shrink-0" aria-hidden="true" />
                  <span><strong>{issue.medicine_name}:</strong> {issue.detail}</span>
                </p>
              {/each}
              {#if safetyReasonRequired}
                <div class="pt-1">
                  <Label for="rx-safety-reason">Reason to proceed (required, saved with the prescription)</Label>
                  <Input id="rx-safety-reason" class="mt-1" bind:value={safetyReason} placeholder="e.g. allergy was to a different drug; consultant approved" />
                </div>
              {:else}
                <p>You can send as-is, or cancel and edit the basket lines.</p>
              {/if}
            </div>
        </AlertDialog.Header>
        <AlertDialog.Footer class="mx-0 mb-0 mt-5 border-t-0 bg-transparent p-0 rounded-none flex-row justify-end">
          <AlertDialog.Cancel>Back to basket</AlertDialog.Cancel>
          <AlertDialog.Action disabled={safetyReasonRequired && safetyReason.trim().length < 3} onclick={() => void confirmSafetySend()}>Send prescription</AlertDialog.Action>
        </AlertDialog.Footer>
      </AlertDialog.Content>
    </AlertDialog.Portal>
  </AlertDialog.Root>
  <AlertDialog.Root bind:open={clearRxConfirmOpen}>
    <AlertDialog.Portal>
      <AlertDialog.Overlay class="bg-black/50" />
      <AlertDialog.Content class="w-[min(92vw,440px)] bg-card text-card-foreground p-5 gap-0 data-[size=default]:max-w-[440px] data-[size=default]:sm:max-w-[440px]">
        <AlertDialog.Header class="text-left place-items-start">
          <AlertDialog.Title class="text-lg font-semibold">Clear staged prescriptions?</AlertDialog.Title>
          <AlertDialog.Description>Remove all medicines staged in the basket for this visit? Prescriptions already sent to pharmacy are not affected.</AlertDialog.Description>
        </AlertDialog.Header>
        <AlertDialog.Footer class="mx-0 mb-0 mt-5 border-t-0 bg-transparent p-0 rounded-none flex-row justify-end">
          <AlertDialog.Cancel>Cancel</AlertDialog.Cancel>
          <AlertDialog.Action
            variant="destructive"
            onclick={() => {
              stagedRxLines = [];
              editLineIdx = null;
              rx = blankRx();
              rxStruct = blankStruct();
              appliedSuggestionFor = '';
              guide = null;
              if (store.encounterId) localStorage.removeItem(`rx-lines-draft-${store.encounterId}`);
              clearRxConfirmOpen = false;
            }}>Clear basket</AlertDialog.Action
          >
        </AlertDialog.Footer>
      </AlertDialog.Content>
    </AlertDialog.Portal>
  </AlertDialog.Root>
{/if}
