<script lang="ts">
  import { Card } from '../../lib/components/ui/card/index.js';
  import { Button } from '../../lib/components/ui/button/index.js';
  import { Input } from '../../lib/components/ui/input/index.js';
  import { Label } from '../../lib/components/ui/label/index.js';
  import Field from '../../lib/components/ui/Field.svelte';
  import { Badge } from '../../lib/components/ui/badge/index.js';
  import * as AlertDialog from '../../lib/components/ui/alert-dialog/index.js';
  import CommandPicker, { type CommandOption } from '../../lib/components/CommandPicker.svelte';
  import { History, LoaderCircle, Pencil, Pill, Sparkles, TriangleAlert, X } from '@lucide/svelte';
  import { createQuery, createMutation, useQueryClient } from '@tanstack/svelte-query';
  import {
    createPrescription,
    encounterDetail,
    fmtDate,
    listMedicines,
    patientEncounters,
    suggestDose,
    ugx,
    type EncounterDetail,
    type MedicineStock,
    type PrescriptionView,
    type DoseSuggestion,
  } from '../../lib/api';
  import type { OrderSet } from '../../lib/clinicalOrderSets';
  import { resolveOrderSetMed } from '../../lib/orderSetMatch';
  import { allergyTier, blankStruct, doseCapMessage, dosesPerDay, parseDurationDays, parseLeadingUnits, proposedQuantity, type RxStruct } from '../../lib/rxCalc';
  import { createPickerSearch } from '../../lib/pickerSearch.svelte';
  import { showToast, store } from '../../lib/store.svelte';
  import { badgeVariant } from '../../lib/statusBadge.js';
  import { ageMonthsFromDob, patientAge } from '../../lib/patientAge';

  let {
    detail,
    activeSets = [],
    allMedicines = [],
    medName,
    stagedCount = $bindable(0),
    selectedMedInfo = $bindable(null),
    onPrintPrescription,
  }: {
    detail: EncounterDetail;
    activeSets?: OrderSet[];
    allMedicines?: MedicineStock[];
    medName: (id: string) => string;
    stagedCount?: number;
    selectedMedInfo?: { id: string; name: string } | null;
    onPrintPrescription: (view: PrescriptionView) => void;
  } = $props();

  const qc = useQueryClient();
  let clearRxConfirmOpen = $state(false);
  const latestWeightKg = $derived(detail.vitals.at(-1)?.weight ?? null);
  const selectedPatientAge = $derived(patientAge(store.patient?.date_of_birth, store.patient?.dob_estimated));
  const selectedPatientAgeMonths = $derived(ageMonthsFromDob(store.patient?.date_of_birth));
  async function reloadDetail(id: string) {
    await qc.invalidateQueries({ queryKey: ['encounter-detail', id] });
  }
  const readOnly = $derived(detail.encounter.status !== 'IN_PROGRESS');
  const medicinesQuery = createQuery(() => ({
    queryKey: ['medicines-all'],
    queryFn: () => listMedicines(true, '', 500),
    staleTime: 120_000,
  }));
  const medicines = $derived(medicinesQuery.data ?? []);

  // Prescription line: the doctor's words stay editable text ("500 mg",
  // "BD after food"); chips and the on-demand dose guide only fill them.
  const blankRx = () => ({ medicine_id: '', dose: '', route: 'oral', frequency: '', duration: '', quantity: '1', instructions: '', units: '' });
  let rx = $state(blankRx());
  const rxMutation = createMutation(() => ({
    mutationFn: (input: Parameters<typeof createPrescription>[1]) =>
      createPrescription(store.encounterId, input),
  }));
  const savingRx = $derived(rxMutation.isPending);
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
  const rxDirty = $derived(Boolean(rx.medicine_id || rx.dose || rx.frequency || rx.duration || rx.instructions));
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
    return medicines.find((m) => m.id === id) ?? medResults.find((m) => m.id === id) ?? allMedicines.find((m) => m.id === id);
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
      await reloadDetail(store.encounterId);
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

  // Draft load/autosave for this section (keys unchanged from when
  // these lived in the parent screen).
  let draftsLoadedFor = '';
  $effect(() => {
    const id = detail.encounter.id;
    if (id && draftsLoadedFor !== id) {
      draftsLoadedFor = id;
      dismissedRxSets = [];
      repeatNote = '';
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
  });
  $effect(() => {
    if (draftsLoadedFor && draftsLoadedFor === detail.encounter.id) {
      if (rxDirty) {
        localStorage.setItem(`rx-draft-${detail.encounter.id}`, JSON.stringify(rx));
        rxSavedAt = new Date().toLocaleTimeString();
      } else {
        localStorage.removeItem(`rx-draft-${detail.encounter.id}`);
        rxSavedAt = '';
      }
    }
  });
  $effect(() => {
    if (draftsLoadedFor && draftsLoadedFor === detail.encounter.id) {
      if (stagedRxLines.length) {
        localStorage.setItem(`rx-lines-draft-${detail.encounter.id}`, JSON.stringify(stagedRxLines));
      } else {
        localStorage.removeItem(`rx-lines-draft-${detail.encounter.id}`);
      }
    }
  });
  $effect(() => {
    stagedCount = stagedRxLines.length;
  });
  $effect(() => {
    selectedMedInfo = selectedMed ? { id: selectedMed.id, name: selectedMed.name } : null;
  });
</script>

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
                <span class="font-mono text-xs text-muted-foreground">{p.prescription.prescription_number}</span> <Badge variant={badgeVariant(p.prescription.status)}>{p.prescription.status}</Badge> <Button class="min-h-8" variant="ghost" onclick={() => void onPrintPrescription(p)}>Print</Button>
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
