<script lang="ts">
  import { Card } from '../lib/components/ui/card/index.js';
  import { Label } from '../lib/components/ui/label/index.js';
  import {
    addDiagnosis,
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
    removeDiagnosis,
    signClinicalNote,
    suggestDose,
    updateClinicalNote,
    fmtDate,
    getFacility,
    ugx,
    uuid,
    type DiagnosisCatalogueEntry,
    type NotePhrase,
    type EncounterDetail,
    type LabOrderView,
    type LabResult,
    type LabTest,
    type MedicineStock,
    type DoseSuggestion,
    type FacilityProfile,
    type PrescriptionView,
  } from '../lib/api';
  import PatientPicker from '../lib/components/PatientPicker.svelte';
  import LabTestPicker from '../lib/components/LabTestPicker.svelte';
  import CommandPicker, { type CommandOption } from '../lib/components/CommandPicker.svelte';
  import { createPickerSearch } from '../lib/pickerSearch.svelte';
  import { buildPhraseMap, expandPhraseToken } from '../lib/phrases';
  import NameId from '../lib/components/NameId.svelte';
  import { Button } from '../lib/components/ui/button/index.js';
  import Field from '../lib/components/ui/Field.svelte';
  import EncounterPicker from '../lib/components/EncounterPicker.svelte';
  import * as Select from '../lib/components/ui/select/index.js';
  import * as ToggleGroup from '../lib/components/ui/toggle-group/index.js';
  import * as Tabs from '../lib/components/ui/tabs/index.js';
  import { go, roleCan, selectPatient, showToast, store } from '../lib/store.svelte';
  import { FlaskConical, Pill, Plus, Settings as SettingsIcon, X, TriangleAlert, LoaderCircle } from '@lucide/svelte';
  import * as AlertDialog from '../lib/components/ui/alert-dialog/index.js';
  import { badgeVariant } from '../lib/statusBadge.js';
import { Badge } from '../lib/components/ui/badge/index.js';
  import PrintPreview from '../lib/components/PrintPreview.svelte';
  import { loadFacility, prescriptionBody } from '../lib/printReport';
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
  // Diagnosis catalogue typeaheads (diagnosis field + assessment
  // insert): shared debounced query search, inert below 2 chars.
  const catalogueSearch = createPickerSearch<DiagnosisCatalogueEntry>(
    'diagnosis-catalogue-search',
    (q) => listDiagnosisCatalogue(q),
    150,
    { minLength: 2 },
  );
  const catalogueHits = $derived(catalogueSearch.results);
  const assessSearch = createPickerSearch<DiagnosisCatalogueEntry>(
    'diagnosis-catalogue-search',
    (q) => listDiagnosisCatalogue(q),
    150,
    { minLength: 2 },
  );
  const assessHits = $derived(assessSearch.results);
  let error = $state('');

  const blankNote = () => ({ subjective: '', objective: '', assessment: '', plan: '' });
  const blankRx = () => ({ medicine_id: '', dose: '', doseUnit: 'tablet', route: 'oral', frequency: '', duration: '', quantity: '1', instructions: '', maxPerDay: '' });
  const DOSE_UNITS = ['tablet', 'capsule', 'ml', 'mg', 'sachet', 'puff', 'drop', 'unit'] as const;
  const unitForMed = (m: { unit?: string; dosage_form?: string | null }): string => {
    // The dosage form wins over the stock unit: a capsule medicine must
    // never read "tablets" just because its unit field says tablet.
    const f = (m.dosage_form ?? '').toLowerCase();
    if (f.includes('tablet')) return 'tablet';
    if (f.includes('capsule')) return 'capsule';
    if (f.includes('sachet')) return 'sachet';
    if (f.includes('inhal')) return 'puff';
    if (f.includes('drop')) return 'drop';
    const u = (m.unit ?? '').toLowerCase();
    if ((DOSE_UNITS as readonly string[]).includes(u)) return u;
    if (f.includes('syrup') || f.includes('liquid') || f.includes('susp')) return 'ml';
    return 'unit';
  };
  const pluralUnit = (u: string) => (u === 'ml' || u === 'mg' ? u : u === 'unit' ? 'units' : `${u}s`);
  const parseDose = (s: string): { amount: string; unit: string } => {
    const m = s.trim().match(/^([\d.]+)\s*(.*)$/);
    if (!m) return { amount: '', unit: 'tablet' };
    const rest = m[2].toLowerCase();
    const unit = rest.startsWith('tab')
      ? 'tablet'
      : rest.startsWith('cap')
        ? 'capsule'
        : rest.startsWith('sachet')
          ? 'sachet'
          : rest.startsWith('puff')
            ? 'puff'
            : rest.startsWith('drop')
              ? 'drop'
              : rest.startsWith('ml')
                ? 'ml'
                : rest.startsWith('mg')
                  ? 'mg'
                  : (DOSE_UNITS as readonly string[]).find((u) => rest.startsWith(u)) ?? 'unit';
    return { amount: m[1], unit };
  };
  let savingNote = $state(false);
  let note = $state(blankNote());
  let editingNoteId = $state('');
  let noteBackup = $state<{ subjective: string; objective: string; assessment: string; plan: string } | null>(null);
  let draftSavedAt = $state('');
  let allNotesShown = $state(false);
  const noteDirty = $derived(Boolean(note.subjective || note.objective || note.assessment || note.plan));
  let diagnosis = $state({ icd10_code: '', description: '', diagnosis_type: 'PROVISIONAL', catalogue_id: '' });
  let rx = $state(blankRx());
  // Key of the sourced dose suggestion currently applied to the Rx form.
  // Changing the medicine clears it so "Use this" is always offered again.
  let appliedDoseKey = $state('');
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
    instructions: string;
  };
  let stagedRxLines = $state<RxLine[]>([]);
  let editingRxIndex = $state<number | null>(null);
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
    { id: 'diagnoses', label: 'Diagnoses' },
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
      : !detail.diagnoses.length
        ? 'diagnoses'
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
    const patch: Partial<typeof note> = {};
    if (!note.subjective && d.triage_complaint) patch.subjective = d.triage_complaint;
    if (!note.objective && latestVitalsText) patch.objective = latestVitalsText;
    if (!note.assessment && d.diagnoses.length) {
      patch.assessment = d.diagnoses.map((x) => x.description).join('\n');
    }
    if (Object.keys(patch).length) note = { ...note, ...patch };
  });

  function loadDraft(id: string) {
    draftsLoadedFor = id;
    try {
      const raw = localStorage.getItem(`soap-draft-${id}`);
      if (raw && !editingNoteId) note = { ...note, ...(JSON.parse(raw) as typeof note) };
    } catch {
      // ignore corrupt draft
    }
    try {
      const raw = localStorage.getItem(`rx-draft-${id}`);
      if (raw) rx = { ...blankRx(), ...(JSON.parse(raw) as typeof rx) };
    } catch {
      // ignore corrupt draft
    }
    editingRxIndex = null;
    try {
      const raw = localStorage.getItem(`rx-lines-draft-${id}`);
      const parsed = raw ? (JSON.parse(raw) as unknown) : null;
      stagedRxLines = Array.isArray(parsed) ? (parsed as RxLine[]) : [];
    } catch {
      stagedRxLines = [];
    }
  }

  // Vitals are captured at triage (Queue); the consultation page only
  // displays them.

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

  async function submitNote(ev: SubmitEvent | null, signAfter = false) {
    ev?.preventDefault();
    if (!store.encounterId || savingNote) return;
    if (detail && detail.encounter.status !== 'IN_PROGRESS') return showToast('Encounter is closed', 'err');
    savingNote = true;
    const wasEditing = Boolean(editingNoteId);
    try {
      let noteId: string;
      if (editingNoteId) {
        noteId = editingNoteId;
        await updateClinicalNote(noteId, note);
        editingNoteId = '';
        note = noteBackup ?? blankNote();
        noteBackup = null;
      } else {
        const created = await createClinicalNote(store.encounterId, note);
        noteId = created.id;
        localStorage.removeItem(`soap-draft-${store.encounterId}`);
        note = blankNote();
      }
      if (signAfter) {
        await signClinicalNote(noteId);
        showToast('Note signed');
        await loadDetail(store.encounterId);
        goSection('diagnoses');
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

  function pickCatalogue(h: DiagnosisCatalogueEntry) {
    diagnosis.description = h.description;
    diagnosis.icd10_code = h.icd10_code ?? '';
    diagnosis.catalogue_id = h.id;
    lastPickedText = h.description;
    catalogueSearch.invalidate();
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
      catalogueSearch.invalidate();
    }
  }

  // --- SOAP insert helpers: chips + catalogue search-insert, insert-only ---
  const SUBJECTIVE_CHIPS = ['Fever', 'Headache', 'Cough', 'Body weakness', 'Vomiting', 'Abdominal pain', 'No appetite'];
  const PLAN_CHIPS = ['Continue current medication', 'Review in 3 days', 'Return if worsening', 'Rest and fluids'];
  let assessQuery = $state('');

  // SmartPhrase-lite: ".abbr" + Space/Enter expands in any SOAP field.
  const phrasesQuery = createQuery(() => ({
    queryKey: ['note-phrases', store.user?.user_id ?? ''],
    queryFn: () => listNotePhrases(),
    enabled: !!store.user?.user_id,
    staleTime: 120_000,
  }));
  const personalPhrases = $derived(phrasesQuery.data ?? []);
  const phraseMap = $derived(buildPhraseMap(personalPhrases));

  function onNoteKeydown(e: KeyboardEvent, field: 'subjective' | 'objective' | 'assessment' | 'plan') {
    if (e.key !== ' ' && e.key !== 'Enter') return;
    const el = e.currentTarget as HTMLTextAreaElement;
    const pos = el.selectionStart ?? note[field].length;
    const res = expandPhraseToken(note[field], pos, phraseMap);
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

  function appendNote(field: 'subjective' | 'objective' | 'assessment' | 'plan', text: string) {
    const cur = note[field] ?? '';
    const el = document.getElementById(`co-${field}`) as HTMLTextAreaElement | null;
    const pos = el?.selectionStart ?? cur.length;
    const before = cur.slice(0, pos);
    const after = cur.slice(pos);
    const listField = field === 'subjective' || field === 'assessment';
    const joinBefore = !before || /\s$/.test(before) ? '' : /[,.;]$/.test(before) ? ' ' : listField ? ', ' : '\n';
    const joinAfter = after && !/^\s/.test(after) ? ' ' : '';
    const inserted = joinBefore + text + joinAfter;
    note = { ...note, [field]: before + inserted + after };
    requestAnimationFrame(() => {
      el?.focus();
      el?.setSelectionRange(pos + inserted.length, pos + inserted.length);
    });
  }

  function searchAssess(q: string) {
    assessSearch.search(q);
  }

  // Inserting a catalogue diagnosis into Assessment also records it
  // structured — one pick, one action (no duplicate entry on the
  // Diagnoses tab). Free-text assessment mentions stay text-only.
  async function insertAssessment(h: DiagnosisCatalogueEntry) {
    appendNote('assessment', showIcdRefs && h.icd10_code ? `${h.description} (${h.icd10_code})` : h.description);
    assessQuery = '';
    assessSearch.invalidate();
    if (!store.encounterId || detail?.diagnoses.some((d) => d.description.toLowerCase() === h.description.toLowerCase())) return;
    try {
      await diagnosisMutation.mutateAsync({
        icd10_code: h.icd10_code ?? null,
        description: h.description,
        diagnosis_type: 'PROVISIONAL',
        catalogue_id: h.id,
        save_to_catalogue: false,
        category: null,
      });
      await loadDetail(store.encounterId);
    } catch (e) {
      showToast(e instanceof Error ? e.message : 'Diagnosis failed', 'err');
    }
  }

  function canRemoveDiagnosis(d: { catalogue_id: string | null; diagnosis_type: string }) {
    return d.catalogue_id == null && d.diagnosis_type === 'PROVISIONAL';
  }

  // The draft note's assessment lines are the ones insertAssessment appends
  // (plain description, or "description (icd10)" when showIcdRefs) — strip
  // those. Saved notes are not rewritten.
  function stripAssessmentLinesForDescription(description: string, icd10_code: string | null) {
    const wanted = new Set<string>([description]);
    if (showIcdRefs && icd10_code) wanted.add(`${description} (${icd10_code})`);
    note = { ...note, assessment: note.assessment.split('\n').filter((l) => !wanted.has(l.trim())).join('\n') };
  }

  async function confirmRemoveDiagnosis() {
    if (!store.encounterId || !diagRemoveTarget) return;
    try {
      await removeDiagnosis(store.encounterId, diagRemoveTarget.id);
      stripAssessmentLinesForDescription(diagRemoveTarget.description, diagRemoveTarget.icd10_code);
      diagRemoveTarget = null;
      await loadDetail(store.encounterId);
    } catch (e) {
      showToast(e instanceof Error ? e.message : 'Remove failed', 'err');
    }
  }

  const facilityQuery = createQuery(() => ({
    queryKey: ['facility'],
    queryFn: () => getFacility(),
    staleTime: 120_000,
  }));
  const showIcdRefs = $derived(facilityQuery.data?.show_icd_refs ?? true);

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
      detail: `${m.code}${m.generic_name ? ` · ${m.generic_name}` : ''}${m.strength ? ` · ${m.strength}` : ''} · stock ${m.quantity_remaining}`,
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
      doseUnit: med ? unitForMed(med) : 'tablet',
    };
    appliedDoseKey = '';
    qtyPinned = false;
    qtyEditable = false;
  }

  // Quantity maths: frequency text → doses per day, duration text →
  // days, then qty = units per dose × doses/day × days (PRN uses the
  // stated daily maximum). Anything unparsed yields no suggestion
  // instead of a wrong one.
  function dosesPerDay(freq: string): number | null {
    const f = freq.trim().toLowerCase();
    if (!f || /prn|as needed/.test(f)) return null;
    const direct: Record<string, number> = {
      od: 1, 'once daily': 1, bd: 2, bid: 2, 'twice daily': 2,
      tds: 3, tid: 3, 'three times daily': 3, qds: 4, qid: 4, 'four times daily': 4,
      nocte: 1, qhs: 1, hs: 1, stat: 1,
    };
    if (direct[f]) return direct[f];
    const qh = f.match(/q\s*(\d+)\s*h/);
    if (qh) return 24 / Number(qh[1]);
    const every = f.match(/every\s*(\d+)\s*(?:h|hr|hrs|hours?)/);
    if (every) return 24 / Number(every[1]);
    const times = f.match(/(\d+)\s*(?:x|times)\s*(?:a\s*)?(?:day|daily)/);
    if (times) return Number(times[1]);
    return null;
  }
  function durationDays(text: string): number | null {
    const m = text.trim().match(/^(?:x\s*)?(\d+(?:\.\d+)?)\s*(day|days|d|week|weeks|wk|w|month|months|mo)?$/i);
    if (!m) return null;
    const n = Number(m[1]);
    if (!Number.isFinite(n) || n <= 0) return null;
    const u = (m[2] ?? 'day').toLowerCase();
    return u.startsWith('w') ? n * 7 : u.startsWith('mo') ? n * 30 : n;
  }
  const isPrn = $derived(/prn|as needed/i.test(rx.frequency));
  // Normalize the dose to dispensable units: a mg dose on a medicine
  // with a known strength converts to tablets ("1,000 mg → 2 tablets"),
  // so quantity maths and the printed slip agree.
  const normalizedDose = $derived.by(() => {
    const raw = rx.dose.trim();
    if (!raw) return { amount: '', unit: rx.doseUnit };
    const mgInText = raw.match(/^([\d.]+)\s*mg$/i);
    if (mgInText && selectedMed?.strength_mg) {
      const units = Math.round((Number(mgInText[1]) / selectedMed.strength_mg) * 100) / 100;
      return { amount: String(units), unit: unitForMed(selectedMed) };
    }
    if (!Number.isFinite(Number(raw))) return { amount: raw, unit: '' };
    if (rx.doseUnit === 'mg' && selectedMed?.strength_mg) {
      const units = Math.round((Number(raw) / selectedMed.strength_mg) * 100) / 100;
      return { amount: String(units), unit: unitForMed(selectedMed) };
    }
    return { amount: raw, unit: rx.doseUnit };
  });
  // "1,000 mg" typed in the dose box (or unit mg) reads back as tablets.
  const doseConversionHint = $derived.by(() => {
    if (!selectedMed?.strength_mg) return null;
    const raw = rx.dose.trim();
    const m = raw.match(/^([\d.]+)\s*mg$/i);
    const mg = m ? Number(m[1]) : rx.doseUnit === 'mg' ? Number(raw) : null;
    if (mg == null || !Number.isFinite(mg) || mg <= 0) return null;
    const units = Math.round((mg / selectedMed.strength_mg) * 100) / 100;
    return `= ${units} ${pluralUnit(unitForMed(selectedMed))} (${mg.toLocaleString('en-US')} mg)`;
  });
  const qtyUnit = $derived(normalizedDose.unit || rx.doseUnit);
  const suggestedQty = $derived.by(() => {
    const days = durationDays(rx.duration);
    const perDose = Number(normalizedDose.amount) || 1;
    const perDay = isPrn ? Number(rx.maxPerDay) || null : dosesPerDay(rx.frequency);
    if (!days || !perDay) return null;
    return Math.ceil(perDose * perDay * days);
  });
  // Quantity is never silently overwritten: the clinician explicitly
  // applies a sourced dose or the calculated dispense quantity via the
  // "Use this" control, so a medicine change cannot lose a typed value
  // or make the suggestion button vanish.
  let qtyPinned = $state(false);
  let qtyEditable = $state(false);

  // Friendly single-select chips over the free-text Rx fields: clicking
  // a chip fills the input, but the input (and datalists) stay editable
  // for anything the chips don't cover ("BD after food", "every 4h").
  const FREQ_CHIPS = [
    { value: 'OD', label: 'Once daily' },
    { value: 'BD', label: 'Twice daily' },
    { value: 'TDS', label: 'Three times daily' },
    { value: 'QDS', label: 'Four times daily' },
    { value: 'q6h', label: 'Every 6 hours' },
    { value: 'q8h', label: 'Every 8 hours' },
    { value: 'Nocte', label: 'At night' },
    { value: 'STAT', label: 'Stat' },
    { value: 'PRN', label: 'As needed' },
  ];
  const ROUTE_CHIPS = [
    { value: 'oral', label: 'Oral' },
    { value: 'IV', label: 'IV' },
    { value: 'IM', label: 'IM' },
    { value: 'SC', label: 'SC' },
    { value: 'topical', label: 'Topical' },
  ];
  const DURATION_CHIPS = ['1 day', '3 days', '5 days', '7 days', '2 weeks', '1 month'];
  const INSTRUCTION_CHIPS = ['After food', 'Before food', 'At night', 'When in pain'];
  // Custom (non-chip) frequency/duration/route values live in "More
  // details" — open it automatically when any are present.
  const rxHasCustomDetails = $derived(Boolean(
    (rx.frequency && !FREQ_CHIPS.some((f) => f.value === rx.frequency)) ||
    (rx.duration && !DURATION_CHIPS.includes(rx.duration)) ||
    (rx.route && !ROUTE_CHIPS.some((r) => r.value === rx.route)),
  ));

  // Diagnosis-driven suggestions come from curated order sets grounded in
  // ICD-11/ICD-10, LOINC and sourced dose templates. Unpriced entries are
  // shown with a badge so the clinician can prefill them before the
  // facility prices or stocks them; submission still warns on zero stock.
  const activeSets = $derived(detail ? matchOrderSets(detail.diagnoses) : []);
  const resolveLab = (loinc: string) => resolveOrderSetLab(loinc, labTests);
  const resolveMed = (spec: Parameters<typeof resolveOrderSetMed>[0]) => resolveOrderSetMed(spec, medicines);

  let dismissedSets = $state<string[]>([]);
  $effect(() => {
    void store.encounterId;
    dismissedSets = [];
  });

  // Sourced dose suggestion for the currently selected medicine. The
  // query key includes the whole clinical context so switching medicine,
  // age, weight or diagnoses can never paint a stale suggestion.
  const latestWeightKg = $derived(detail?.vitals.at(-1)?.weight ?? null);
  const patientAgeMonths = $derived.by(() => {
    const dob = store.patient?.date_of_birth;
    if (!dob) return null;
    const ms = Date.now() - new Date(dob).getTime();
    return Number.isFinite(ms) ? Math.max(0, Math.floor(ms / (30.4375 * 86_400_000))) : null;
  });
  const diagnosisCodes = $derived(
    (detail?.diagnoses ?? []).map((d) => d.icd10_code ?? '').filter(Boolean),
  );
  const doseQuery = createQuery(() => ({
    queryKey: ['dose-suggest', rx.medicine_id, latestWeightKg, patientAgeMonths, diagnosisCodes.join(',')],
    queryFn: () => suggestDose({
      medicineId: rx.medicine_id,
      weightKg: latestWeightKg,
      ageMonths: patientAgeMonths,
      icd10: diagnosisCodes,
    }),
    enabled: !!rx.medicine_id,
    staleTime: 60_000,
  }));
  const doseSuggestion = $derived<DoseSuggestion | null>(doseQuery.data ?? null);
  const doseKey = $derived(doseSuggestion
    ? `${rx.medicine_id}|${doseSuggestion.dose_text}|${doseSuggestion.frequency}|${doseSuggestion.duration_text}|${doseSuggestion.quantity ?? ''}`
    : '');

  function applyDoseSuggestion(s: DoseSuggestion) {
    const doseAmount = s.dose_amount != null
      ? String(s.dose_amount)
      : (s.dose_text.match(/^([\d.]+)/)?.[1] ?? '');
    const suggestedUnit = s.dose_unit ?? '';
    const doseUnit = (DOSE_UNITS as readonly string[]).includes(suggestedUnit)
      ? suggestedUnit
      : unitForMed(selectedMed ?? { unit: '', dosage_form: null });
    rx = {
      ...rx,
      dose: doseAmount,
      doseUnit,
      route: s.route || rx.route,
      frequency: s.frequency || rx.frequency,
      duration: s.duration_text || rx.duration,
      quantity: s.quantity != null ? String(s.quantity) : rx.quantity,
      instructions: s.instructions || rx.instructions,
    };
    appliedDoseKey = doseKey;
    qtyPinned = true;
    qtyEditable = false;
    requestAnimationFrame(() => document.getElementById('co-dose')?.focus());
  }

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

  function appendInstruction(text: string) {
    const cur = rx.instructions.trim();
    const sep = !cur ? '' : /[.,;]\s*$/.test(cur) ? ' ' : ', ';
    rx = { ...rx, instructions: cur + sep + text };
  }


  function clearMed() {
    medSearch.invalidate();
    rx = { ...blankRx() };
    appliedDoseKey = '';
    qtyPinned = false;
    qtyEditable = false;
    requestAnimationFrame(() => document.getElementById('co-medicine')?.focus());
  }


  async function submitDiagnosis(ev: SubmitEvent) {
    ev.preventDefault();
    if (!store.encounterId) return;
    if (detail && detail.encounter.status !== 'IN_PROGRESS') return showToast('Encounter is closed', 'err');
    try {
      await diagnosisMutation.mutateAsync({
        icd10_code: diagnosis.icd10_code.trim() || null,
        description: diagnosis.description,
        diagnosis_type: diagnosis.diagnosis_type || null,
        catalogue_id: diagnosis.catalogue_id || null,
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

  // Stage the form line into the basket (or save it back over the line
  // being edited). "Add & send" skips the basket hop for single lines.
  function submitPrescription(ev: SubmitEvent) {
    ev.preventDefault();
    if (detail && detail.encounter.status !== 'IN_PROGRESS') return showToast('Encounter is closed', 'err');
    if (!rx.medicine_id) return showToast('Pick a medicine', 'err');
    if (!rx.frequency.trim()) return showToast('Pick how often it is taken', 'err');
    if (!rx.duration.trim()) return showToast('Pick how long it is taken', 'err');
    const qty = Number(rx.quantity);
    if (!Number.isInteger(qty) || qty <= 0) return showToast('Quantity must be a whole number above 0', 'err');
    if (selectedMed?.quantity_remaining === 0) {
      showToast(`No stock recorded for ${selectedMed.name} — pharmacy may not be able to dispense it`, 'err');
    }
    const line: RxLine = {
      medicine_id: rx.medicine_id,
      medicine_name: selectedMed?.name ?? medName(rx.medicine_id),
      dose: rx.dose.trim() ? `${normalizedDose.amount} ${normalizedDose.unit}`.trim() : '',
      route: rx.route,
      frequency: rx.frequency,
      duration: rx.duration,
      quantity: rx.quantity,
      instructions: rx.instructions,
    };
    const nextLines =
      editingRxIndex === null ? [...stagedRxLines, line] : stagedRxLines.map((l, i) => (i === editingRxIndex ? line : l));
    stagedRxLines = nextLines;
    editingRxIndex = null;
    rx = blankRx();
    appliedDoseKey = '';
    qtyPinned = false;
    qtyEditable = false;
    if ((ev.submitter as HTMLButtonElement | null)?.value === 'send') {
      void sendPrescription(nextLines);
      return;
    }
    requestAnimationFrame(() => document.getElementById('co-medicine')?.focus());
  }

  function editRxLine(idx: number) {
    const line = stagedRxLines[idx];
    if (!line || editingRxIndex !== null) return;
    editingRxIndex = idx;
    const parsedDose = parseDose(line.dose);
    rx = {
      medicine_id: line.medicine_id,
      dose: parsedDose.amount,
      doseUnit: parsedDose.unit,
      route: line.route,
      frequency: line.frequency,
      duration: line.duration,
      quantity: line.quantity,
      instructions: line.instructions,
      maxPerDay: '',
    };
    appliedDoseKey = '';
    qtyPinned = true;
    qtyEditable = true;
    requestAnimationFrame(() => document.getElementById('co-dose')?.focus());
  }

  function cancelEditRxLine() {
    editingRxIndex = null;
    rx = blankRx();
    qtyPinned = false;
    requestAnimationFrame(() => document.getElementById('co-medicine')?.focus());
  }

  function removeRxLine(idx: number) {
    stagedRxLines = stagedRxLines.filter((_, i) => i !== idx);
    if (editingRxIndex === idx) {
      editingRxIndex = null;
      rx = blankRx();
    } else if (editingRxIndex !== null && idx < editingRxIndex) {
      editingRxIndex -= 1;
    }
  }

  // Send the whole basket as ONE multi-item prescription. Printing is
  // an explicit action on the sent list — never an auto-opened modal.
  async function sendPrescription(lines: RxLine[] = stagedRxLines) {
    if (!store.encounterId || savingRx || !lines.length) return;
    if (detail && detail.encounter.status !== 'IN_PROGRESS') return showToast('Encounter is closed', 'err');
    try {
      const created = await rxMutation.mutateAsync({
        items: lines.map((l) => ({
          medicine_id: l.medicine_id,
          dose: l.dose,
          route: l.route,
          frequency: l.frequency,
          duration: l.duration,
          quantity: Number(l.quantity),
          instructions: l.instructions || null,
        })),
      });
      showToast(
        `Prescription ${created.prescription_number} sent to pharmacy (${lines.length} medicine${lines.length === 1 ? '' : 's'})`,
      );
      stagedRxLines = [];
      editingRxIndex = null;
      rx = blankRx();
      await loadDetail(store.encounterId);
    } catch (e) {
      showToast(e instanceof Error ? e.message : 'Prescription failed', 'err');
    }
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
            `${store.patient.sex}${store.patient.date_of_birth ? ` · DOB ${store.patient.date_of_birth}` : ''}`,
            store.patient.blood_group ? `Blood group ${store.patient.blood_group}` : null,
            store.patient.allergies ? `Allergy: ${store.patient.allergies}` : null,
            store.patient.chronic_conditions,
          ]}
        />
      </p>
      <p class="text-muted-foreground text-sm">
        {store.patient.sex} · {store.patient.date_of_birth ?? 'DOB —'} · {store.patient.blood_group ?? 'Blood group —'}

        {#if store.patient.chronic_conditions} · {store.patient.chronic_conditions}{/if}
      </p>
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
            : s.id === 'diagnoses'
              ? detail.diagnoses.length > 0
              : s.id === 'lab'
                ? detail.lab_orders.length > 0
                : s.id === 'rx'
                  ? detail.prescriptions.length > 0
                  : false}
        <Tabs.Trigger value={s.id} class="shrink-0">
          {#if s.id !== 'review'}
            <span class="h-2 w-2 shrink-0 rounded-full {done ? 'bg-success' : s.id === 'note' || s.id === 'diagnoses' ? 'bg-warning' : 'bg-secondary'}" aria-hidden="true"></span>
          {/if}
          {#if done}<span aria-hidden="true">✓</span>{/if}{i + 1}. {s.label}
          {#if s.id === 'diagnoses' && detail.diagnoses.length}
            <span class="text-xs opacity-75">{detail.diagnoses.length}</span>
          {/if}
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
    <Tabs.Content value="diagnoses">
      <Card class="gap-0 p-4">
        <h4 class="mb-2 font-semibold">Diagnoses</h4>
        {#if detail.diagnoses.length}
          <ul class="mb-3 space-y-1 text-sm">
            {#each detail.diagnoses as d (d.id)}
              <li><span class="font-medium">{d.description}</span>{#if showIcdRefs} <span class="text-muted-foreground font-mono text-xs">{d.icd10_code ?? 'uncoded'}</span>{/if} <span class="text-muted-foreground">({d.diagnosis_type})</span>{#if canRemoveDiagnosis(d) && !readOnly}<Button size="sm" variant="ghost" onclick={() => { diagRemoveTarget = { id: d.id, description: d.description, icd10_code: d.icd10_code }; diagRemoveConfirmOpen = true; }}>Remove</Button>{/if}</li>
            {/each}
          </ul>
        {:else}
          <p class="text-muted-foreground mb-3 text-sm">No diagnoses recorded yet.</p>
        {/if}
        {#if !readOnly}
        <form onsubmit={submitDiagnosis} class="space-y-2">
          <Field label="Diagnosis" forId="co-description" required>
            <Input id="co-description" class="min-h-8" required bind:value={diagnosis.description} placeholder="Search or type e.g. malaria…" oninput={() => { if (diagnosis.catalogue_id && diagnosis.description !== lastPickedText) diagnosis.catalogue_id = ''; searchCatalogue(diagnosis.description); }} onkeydown={onDiagKeydown} />
          </Field>
          {#if diagnosis.description.trim().length === 1}
            <p class="text-muted-foreground text-xs">Type at least 2 characters to search the catalogue — or just type the wording and add it as-is.</p>
          {:else if catalogueSearch.loading}
            <p class="text-muted-foreground text-xs" role="status">Searching catalogue…</p>
          {:else if catalogueSearch.error}
            <p class="flex flex-wrap items-center gap-2 text-xs text-destructive" role="alert">{catalogueSearch.error} <Button size="sm" variant="ghost" onclick={() => catalogueSearch.retry()}>Retry</Button></p>
          {:else if diagnosis.description.trim().length >= 2 && !catalogueHits.length}
            <p class="text-muted-foreground text-xs">No catalogue matches — “Add diagnosis” saves the wording as typed.</p>
          {/if}
          {#if catalogueHits.length}
            <div class="max-h-40 overflow-auto rounded-lg border border-border" role="listbox" aria-label="Diagnosis catalogue">
              {#each catalogueHits.slice(0, 8) as h, i (h.id)}
                <button type="button" class="block min-h-8 w-full px-3 py-2 text-left hover:opacity-80 {i === diagHighlight ? 'bg-accent' : ''}" onmouseenter={() => (diagHighlight = i)} onclick={() => pickCatalogue(h)}>
                  <span class="font-medium">{h.description}</span>{#if showIcdRefs} <span class="text-muted-foreground font-mono text-xs">{h.icd10_code ?? '—'}</span>{/if} <span class="text-muted-foreground">{h.category}</span>
                </button>
              {/each}
            </div>
          {/if}
          <div class="grid grid-cols-1 @sm:grid-cols-2 gap-2">
            {#if showIcdRefs}
              <Field label="ICD-10 code" forId="co-icd-10-code" hint={diagnosis.catalogue_id ? 'Auto-filled from catalogue — wording above stays editable' : 'Optional — fills in when you pick a catalogue match'}><Input id="co-icd-10-code" class="min-h-8 font-mono" bind:value={diagnosis.icd10_code} /></Field>
            {/if}
            <Field label="Type">
              <Select.Root type="single" bind:value={diagnosis.diagnosis_type}>
                <Select.Trigger aria-label="Type" class="w-full">
                  <Select.Value placeholder="— select —" />
                </Select.Trigger>
                <Select.Portal>
                  <Select.Content>
                    <Select.Group>
                      {#each ['PROVISIONAL', 'CONFIRMED', 'DIFFERENTIAL'].map((v) => ({ value: v, label: v })) as opt (opt.value)}
                        <Select.Item value={opt.value} label={opt.label}>{opt.label}</Select.Item>
                      {/each}
                    </Select.Group>
                  </Select.Content>
                </Select.Portal>
              </Select.Root>
            </Field>
          </div>
          <Button variant="secondary" type="submit"><Plus size={14} aria-hidden="true" /> Add diagnosis</Button>
        </form>
        {:else}
          <p class="text-muted-foreground text-sm" role="status">Encounter closed — diagnoses are read-only.</p>
        {/if}
      </Card>
    </Tabs.Content>

    <Tabs.Content value="note">
      <Card class="gap-0 p-4">
        <h4 class="mb-2 font-semibold">SOAP note {editingNoteId ? '(editing)' : ''}</h4>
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
        <form class="space-y-2" onsubmit={(e) => void submitNote(e, (e.submitter as HTMLButtonElement | null)?.value === 'sign')} onkeydown={(e) => { if (e.key === 'Enter' && (e.metaKey || e.ctrlKey)) { e.preventDefault(); void submitNote(null, true); } }}>
          <details class="rounded-lg border border-border px-3 py-2" open>
            <summary class="cursor-pointer text-sm font-semibold">History &amp; examination <span class="text-muted-foreground font-normal">(from triage)</span></summary>
            <div class="mt-2 space-y-2">
          <Field label="Subjective" forId="co-subjective" hint="Tap a chip below, or type .code + space to insert a phrase.">
            <Textarea id="co-subjective" class="min-h-8" rows={2} placeholder="Patient's story — symptoms, duration, what helps or worsens…" bind:value={note.subjective} onkeydown={(e) => onNoteKeydown(e, 'subjective')} />
            <div class="mt-1 flex flex-wrap gap-1">
              {#each SUBJECTIVE_CHIPS as chip (chip)}
                <button type="button" class="rounded-full border border-border min-h-7 px-3 text-xs hover:bg-secondary" onclick={() => appendNote('subjective', chip)}>{chip}</button>
              {/each}
            </div>
          </Field>
          <Field label="Objective" forId="co-objective">
            <Textarea id="co-objective" class="min-h-8" rows={2} placeholder="Examination findings — vitals are pre-filled where recorded…" bind:value={note.objective} onkeydown={(e) => onNoteKeydown(e, 'objective')} />
            <div class="mt-1">
              <button type="button" class="rounded-full border border-border min-h-7 px-3 text-xs hover:bg-secondary disabled:opacity-50" disabled={!latestVitalsText} onclick={() => appendNote('objective', latestVitalsText)}>Insert latest vitals</button>
            </div>
          </Field>
            </div>
          </details>
          <Field label="Assessment" forId="co-assessment">
            <Textarea id="co-assessment" class="min-h-8" rows={2} placeholder="Your impression — most likely diagnoses, differentials…" bind:value={note.assessment} onkeydown={(e) => onNoteKeydown(e, 'assessment')} />
            <Input class="min-h-8 mt-1" placeholder="Search catalogue to insert…" aria-label="Search diagnosis catalogue to insert into assessment" bind:value={assessQuery} oninput={() => searchAssess(assessQuery)} />
            {#if assessQuery.trim().length >= 2 && assessSearch.loading}
              <p class="text-muted-foreground mt-1 text-xs" role="status">Searching catalogue…</p>
            {:else if assessSearch.error}
              <p class="mt-1 flex flex-wrap items-center gap-2 text-xs text-destructive" role="alert">{assessSearch.error} <Button size="sm" variant="ghost" onclick={() => assessSearch.retry()}>Retry</Button></p>
            {/if}
            {#if assessHits.length}
              <div class="mt-1 flex flex-wrap gap-1">
                {#each assessHits.slice(0, 6) as h (h.id)}
                  <button type="button" class="rounded-full border border-border min-h-7 px-3 text-xs hover:bg-secondary" onclick={() => void insertAssessment(h)}>{h.description}{showIcdRefs && h.icd10_code ? ` (${h.icd10_code})` : ''}</button>
                {/each}
              </div>
            {/if}
          </Field>
          <Field label="Plan" forId="co-plan">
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
        {/if}
        {#each (allNotesShown ? detail.notes : detail.notes.slice(-1)) as n (n.id)}
          <div class="mt-3 border-t pt-2 border-border">
            <p class="text-sm">
              <Badge variant={badgeVariant(n.status)}>{n.status}</Badge>
              <span class="text-muted-foreground">{fmtDate(n.created_at)}</span>
            </p>
            {#if n.subjective}<p class="text-sm"><strong>S:</strong> {n.subjective}</p>{/if}
            {#if n.objective}<p class="text-sm"><strong>O:</strong> {n.objective}</p>{/if}
            {#if n.assessment}<p class="text-sm"><strong>A:</strong> {n.assessment}</p>{/if}
            {#if n.plan}<p class="text-sm"><strong>P:</strong> {n.plan}</p>{/if}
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
        <h4 class="mb-2 font-semibold">Prescriptions</h4>
        {#if rxDirty}
          <p class="text-muted-foreground mb-2 text-xs">Draft saved locally{rxSavedAt ? ` · ${rxSavedAt}` : ''} — restored if you leave and return.</p>
        {/if}
        {#if detail.prescriptions.length}
          <ul class="mb-3 space-y-1.5 text-sm">
            {#each detail.prescriptions as p (p.prescription.id)}
              <li>
                <span class="font-mono text-xs text-muted-foreground">{p.prescription.prescription_number}</span> <Badge variant={badgeVariant(p.prescription.status)}>{p.prescription.status}</Badge> <Button class="min-h-8" variant="ghost" onclick={() => void printPrescriptionView(p)}>Print</Button>
                {#each p.items as it (it.id)}<span class="block"><strong>{medName(it.medicine_id)}</strong> {it.dose} · {it.frequency} · qty {it.quantity} <span class="text-muted-foreground">({it.quantity_dispensed} given)</span></span>{/each}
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
                <li class="flex flex-wrap items-center gap-2 {i === editingRxIndex ? 'rounded bg-accent px-1' : ''}">
                  <span class="min-w-0 flex-1">
                    <strong>{line.medicine_name}</strong> {line.dose} · {line.frequency} · {line.duration} · qty {line.quantity}
                    {#if line.instructions}<span class="text-muted-foreground block text-xs">{line.instructions}</span>{/if}
                  </span>
                  {#if i === editingRxIndex}<Badge variant="outline">Editing</Badge>{/if}
                  <Button variant="secondary" class="min-h-8" disabled={editingRxIndex !== null || readOnly} onclick={() => editRxLine(i)}>Edit</Button>
                  <Button variant="secondary" type="button" class="min-h-8 min-w-8 px-2" aria-label={`Remove ${line.medicine_name}`} disabled={editingRxIndex !== null || readOnly} onclick={() => removeRxLine(i)}><X size={16} aria-hidden="true" /></Button>
                </li>
              {/each}
            </ul>
            <Button variant="default" class="mt-2 min-h-8 w-full justify-center" disabled={(savingRx) || (readOnly)} onclick={() => void sendPrescription()} aria-busy={savingRx || undefined}>{#if savingRx}<LoaderCircle class="animate-spin" />{/if}
              <Pill size={14} aria-hidden="true" /> Send to pharmacy ({stagedRxLines.length} medicine{stagedRxLines.length === 1 ? '' : 's'})
            </Button>
          </div>
        {/if}
        {#if editingRxIndex !== null}
          <p class="mb-2 text-sm" role="status">Editing line {editingRxIndex + 1} in the basket above — Save line changes below, or Cancel editing.</p>
        {/if}
        {#if !readOnly && activeSets.some((s) => !dismissedSets.includes(s.id) && s.meds.some((m) => resolveMed(m)))}
          <div class="mb-3 rounded-lg border border-border p-2">
            <p class="mb-1 block text-[11px] font-semibold uppercase tracking-[0.04em] text-muted-foreground">Suggested for your diagnoses — tap a medicine, then Use this below</p>
            {#each activeSets.filter((s) => !dismissedSets.includes(s.id)) as set (set.id)}
              <div class="mt-1.5 flex flex-wrap items-center gap-1.5">
                <span class="text-sm font-medium">{set.label}:</span>
                {#each set.meds as spec (spec.ingredientId)}
                  {@const med = resolveMed(spec)}
                  {#if med}
                    <button
                      type="button"
                      title={spec.note ?? set.source}
                      class="rounded-full border border-border min-h-7 px-3 text-xs hover:bg-secondary {rx.medicine_id === med.id ? 'bg-accent font-semibold' : ''}"
                      aria-label={`Select ${med.name} from ${set.label} order set`}
                      onclick={() => chooseMedWithDefaults({ id: med.id })}
                    >
                      {med.name}{#if !(med.selling_price > 0)} <span class="text-muted-foreground">(no price)</span>{/if}
                    </button>
                  {/if}
                {/each}
                <Button variant="secondary" type="button" class="min-h-8 min-w-8 ml-auto px-2" aria-label={`Hide ${set.label} suggestions`} onclick={() => (dismissedSets = [...dismissedSets, set.id])}>
                  <X size={13} aria-hidden="true" />
                </Button>
              </div>
            {/each}
          </div>
        {/if}
        {#if !readOnly && dismissedSets.filter((id) => activeSets.some((s) => s.id === id)).length}
          <p class="text-muted-foreground mb-2 text-xs">
            Hidden: {#each dismissedSets.filter((id) => activeSets.some((s) => s.id === id)) as id (id)}
              <button type="button" class="mr-2 underline" onclick={() => (dismissedSets = dismissedSets.filter((x) => x !== id))}>Show {activeSets.find((s) => s.id === id)?.label}</button>
            {/each}
          </p>
        {/if}
        {#if !readOnly}
        <form class="space-y-2" onsubmit={submitPrescription}>
          <Field label="Medicine" class="relative">
            {#if rx.medicine_id}
              <div class="input flex items-center gap-2">
                <span class="min-w-0 truncate font-medium">{selectedMed?.name ?? medName(rx.medicine_id)}</span>
                {#if selectedMed}<span class={`shrink-0 text-xs ${selectedMed.quantity_remaining === 0 ? 'font-semibold text-destructive' : 'text-muted-foreground'}`}>stock {selectedMed.quantity_remaining}</span>{/if}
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
          {#if rx.medicine_id && detail && detail.diagnoses.length === 0}
            <p class="flex items-center gap-1 text-sm text-warning" role="status">
              <TriangleAlert size={14} aria-hidden="true" /> No diagnosis captured yet for this visit.
            </p>
          {/if}
          {#if doseSuggestion}
            <div class="rounded-lg border border-primary/30 bg-accent/20 p-2 text-xs" aria-label="Suggested dose">
              <div class="flex flex-wrap items-center gap-2">
                <span class="font-semibold">Suggested for {selectedMed?.name ?? 'this medicine'}</span>
                {#if doseSuggestion.aware_class}<Badge variant="outline">{doseSuggestion.aware_class}</Badge>{/if}
                <Button type="button" size="sm" class="min-h-7 ml-auto" onclick={() => doseSuggestion && applyDoseSuggestion(doseSuggestion)}>
                  {appliedDoseKey === doseKey ? 'Applied ✓ · Use this again' : 'Use this'}
                </Button>
              </div>
              <p class="mt-1 font-medium">{doseSuggestion.dose_text} · {doseSuggestion.frequency} · {doseSuggestion.duration_text}{doseSuggestion.quantity != null ? ` · qty ${doseSuggestion.quantity}` : ''}</p>
              <p class="text-muted-foreground">{doseSuggestion.indication}{doseSuggestion.calculation ? ` · ${doseSuggestion.calculation}` : ''}</p>
              {#if doseSuggestion.warnings.length}
                <p class="mt-1 flex items-center gap-1 font-semibold text-destructive"><TriangleAlert size={13} aria-hidden="true" /> {doseSuggestion.warnings.join(' · ')}</p>
              {/if}
              <details class="mt-1">
                <summary class="text-muted-foreground cursor-pointer">Why this suggestion?</summary>
                <p class="mt-0.5">Source: {doseSuggestion.source || 'Sourced dose rule'}{latestWeightKg != null ? ` · weight ${latestWeightKg} kg` : ''}{patientAgeMonths != null ? ` · age ${patientAgeMonths} mo` : ''}</p>
              </details>
            </div>
          {/if}
          <div class="grid grid-cols-1 @md:grid-cols-3 gap-2">
            <Field label="Dose" forId="co-dose" required>
              <div class="flex items-center gap-1.5">
                <Input id="co-dose" class="min-h-8 min-w-0 flex-1" required inputmode="decimal" bind:value={rx.dose} placeholder="1" />
                <span class="text-muted-foreground shrink-0 text-sm">{pluralUnit(rx.doseUnit)}</span>
              </div>
              {#if doseConversionHint}
                <span class="text-muted-foreground mt-1 block text-xs">{doseConversionHint}</span>
              {:else if selectedMed?.strength}
                <span class="text-muted-foreground mt-1 block text-xs">{selectedMed.strength} each</span>
              {/if}
              {#if selectedMed?.strength_mg && rx.doseUnit !== 'mg' && !/mg$/i.test(rx.dose.trim()) && Number(rx.dose) >= 20}
                <span class="mt-1 block text-xs text-warning">That's {rx.dose} {pluralUnit(rx.doseUnit)} per dose — if you meant mg, set the dose unit to mg under More details.</span>
              {/if}
            </Field>
            <Field label="How often" required>
              <div class="flex flex-wrap gap-1">
                {#each FREQ_CHIPS as f (f.value)}
                  <button type="button" class="rounded-full border border-border min-h-7 px-3 text-xs hover:bg-secondary {rx.frequency === f.value ? 'bg-accent font-semibold' : ''}" onclick={() => (rx.frequency = f.value)}>{f.label}</button>
                {/each}
              </div>
              {#if rx.frequency && !FREQ_CHIPS.some((f) => f.value === rx.frequency)}
                <span class="text-muted-foreground mt-1 block text-xs">Using “{rx.frequency}”</span>
              {/if}
            </Field>
            {#if isPrn}
              <Field label="Max doses per day" forId="co-max-per-day" hint="Sizes the dispense for as-needed medicines.">
                <Input id="co-max-per-day" class="min-h-8" inputmode="numeric" bind:value={rx.maxPerDay} placeholder="4" />
              </Field>
            {/if}
            <Field label="For how long" required>
              <div class="flex flex-wrap gap-1">
                {#each DURATION_CHIPS as d (d)}
                  <button type="button" class="rounded-full border border-border min-h-7 px-3 text-xs hover:bg-secondary {rx.duration === d ? 'bg-accent font-semibold' : ''}" onclick={() => (rx.duration = d)}>{d}</button>
                {/each}
              </div>
              {#if rx.duration && !DURATION_CHIPS.includes(rx.duration)}
                <span class="text-muted-foreground mt-1 block text-xs">Using “{rx.duration}”</span>
              {/if}
            </Field>
            <Field label="Dispense" forId="co-quantity" required hint="Calculated from dose × frequency × duration — edit to override">
              <div class="flex items-center gap-1">
                <Input id="co-quantity" class="min-h-8 font-mono" type="text" inputmode="numeric" required bind:value={rx.quantity} oninput={() => (qtyPinned = true)} />
                <span class="text-muted-foreground shrink-0 text-xs">{pluralUnit(qtyUnit)}</span>
              </div>
              {#if suggestedQty != null}
                <p class="text-muted-foreground mt-1 text-xs">
                  {normalizedDose.amount || 1} × {isPrn ? `max ${rx.maxPerDay || '?'}/day` : `${dosesPerDay(rx.frequency) ?? '?'}/day`} × {durationDays(rx.duration) ?? '?'} days = {suggestedQty}
                </p>
                <button type="button" class="mt-1 rounded-full border border-border min-h-7 px-3 text-xs hover:bg-secondary" onclick={() => { qtyPinned = true; qtyEditable = false; rx.quantity = String(suggestedQty); }}>
                  {Number(rx.quantity) === suggestedQty ? `Applied ✓ · Use ${suggestedQty} again` : `Use ${suggestedQty}`}
                </button>
              {:else if rx.frequency || rx.duration}
                <p class="text-muted-foreground mt-1 text-xs">Can't calculate from “{normalizedDose.amount || 1} · {rx.frequency || '?'} · {rx.duration || '?'}”{isPrn ? ' without a max/day' : ''}.</p>
              {/if}
            </Field>
          </div>
          <details class="mt-1" open={Boolean(editingRxIndex) || rxHasCustomDetails}>
            <summary class="text-muted-foreground cursor-pointer text-xs">More details (custom frequency or duration, dose unit, route, instructions)</summary>
            <div class="mt-2 grid grid-cols-1 @md:grid-cols-3 gap-2">
              <Field label="Frequency (custom)" forId="co-frequency">
                <Input id="co-frequency" class="min-h-8" list="rx-freq-list" bind:value={rx.frequency} placeholder="BD" />
              </Field>
              <Field label="Duration (custom)" forId="co-duration">
                <Input id="co-duration" class="min-h-8" bind:value={rx.duration} placeholder="3 days" />
              </Field>
              <Field label="Dose unit">
                <Select.Root type="single" bind:value={rx.doseUnit}>
                  <Select.Trigger aria-label="Dose unit" class="w-full">
                    <Select.Value placeholder="— select —" />
                  </Select.Trigger>
                  <Select.Portal>
                    <Select.Content>
                      <Select.Group>
                        {#each DOSE_UNITS.map((u) => ({ value: u, label: pluralUnit(u) })) as opt (opt.value)}
                          <Select.Item value={opt.value} label={opt.label}>{opt.label}</Select.Item>
                        {/each}
                      </Select.Group>
                    </Select.Content>
                  </Select.Portal>
                </Select.Root>
              </Field>
              <datalist id="rx-freq-list">
                {#each FREQ_CHIPS as f (f.value)}<option value={f.value}>{f.label}</option>{/each}
              </datalist>
              <Field label="Route" forId="co-route">
                <Input id="co-route" class="min-h-8" list="rx-route-list" bind:value={rx.route} />
                <div class="mt-1 flex flex-wrap gap-1">
                  {#each ROUTE_CHIPS as r (r.value)}
                    <button type="button" class="rounded-full border border-border min-h-7 px-3 text-xs hover:bg-secondary {rx.route === r.value ? 'bg-accent font-semibold' : ''}" onclick={() => (rx.route = r.value)}>{r.label}</button>
                  {/each}
                </div>
              </Field>
              <datalist id="rx-route-list">
                {#each ROUTE_CHIPS as r (r.value)}<option value={r.value}></option>{/each}
              </datalist>
              <Field label="Instructions" forId="co-instructions">
                <Input id="co-instructions" class="min-h-8" bind:value={rx.instructions} />
                <div class="mt-1 flex flex-wrap gap-1">
                  {#each INSTRUCTION_CHIPS as chip (chip)}
                    <button type="button" class="rounded-full border border-border min-h-7 px-3 text-xs hover:bg-secondary" onclick={() => appendInstruction(chip)}>{chip}</button>
                  {/each}
                </div>
              </Field>
            </div>
          </details>
          <div class="flex flex-wrap gap-2">
            <Button type="submit" value="add" variant="default" class="min-h-8"><Pill size={14} aria-hidden="true" /> {editingRxIndex !== null ? 'Save line changes' : 'Add to prescription'}</Button>
            {#if editingRxIndex === null}<Button variant="secondary" type="submit" value="send" class="min-h-8">Add &amp; send</Button>{/if}
            {#if editingRxIndex !== null}<Button variant="secondary" type="button" class="min-h-8" onclick={cancelEditRxLine}>Cancel editing</Button>{/if}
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
            <Button class="min-h-8" variant="ghost" onclick={() => goSection('diagnoses')}>Open</Button>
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
        {#if section === 'note'}{#if signedNote}<strong>Note signed ✓</strong> <span class="text-muted-foreground">· next: diagnoses</span>{:else if unsignedNote}<strong>Note saved — unsigned</strong> <span class="text-muted-foreground">· sign it to continue</span>{:else}<strong>Step 1 of 5 · Note</strong> <span class="text-muted-foreground">· assessment &amp; plan, history from triage</span>{/if}
        {:else if section === 'diagnoses'}<strong>Step 2 of 5 · Diagnoses</strong> <span class="text-muted-foreground">· {detail.diagnoses.length} recorded</span>
        {:else if section === 'lab'}<strong>Step 3 of 5 · Lab orders</strong> <span class="text-muted-foreground">· {detail.lab_orders.length ? `${detail.lab_orders.length} placed` : 'optional, order tests for this visit'}</span>
        {:else if section === 'rx'}<strong>Step 4 of 5 · Prescriptions</strong> <span class="text-muted-foreground">· {detail.prescriptions.length ? `${detail.prescriptions.length} sent` : 'optional, prescribe medicines for this visit'}</span>
        {:else}<strong>Step 5 of 5 · Review &amp; close</strong> <span class="text-muted-foreground">· {signedNote ? 'ready to close when you are' : 'sign a note before closing'}</span>{/if}
      </span>
      {#if section === 'note'}
        {#if unsignedNote && !signedNote}
          <Button variant="default" class="min-h-8 shrink-0" onclick={() => void signUnsignedNote()} disabled={signingNote} aria-busy={signingNote || undefined}>{#if signingNote}<LoaderCircle class="animate-spin" />{/if}Sign note</Button>
        {:else}
          <Button variant="default" class="min-h-8 shrink-0" onclick={() => goSection('diagnoses')}>Next: Diagnoses</Button>
        {/if}
      {:else if section === 'diagnoses'}
        <Button variant="secondary" class="min-h-8 shrink-0" onclick={() => goSection('lab')}>Next: Lab orders</Button>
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
              editingRxIndex = null;
              rx = blankRx();
              qtyPinned = false;
              qtyEditable = false;
              if (store.encounterId) localStorage.removeItem(`rx-lines-draft-${store.encounterId}`);
              clearRxConfirmOpen = false;
            }}>Clear basket</AlertDialog.Action
          >
        </AlertDialog.Footer>
      </AlertDialog.Content>
    </AlertDialog.Portal>
  </AlertDialog.Root>
{/if}
