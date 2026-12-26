<script lang="ts">
  import {
    amendLabResult,
    archiveLabTest,
    cancelLabOrder,
    createLabOrder,
    createLabTest,
    enterLabResult,
    getBillingMode,
    getEncounterBill,
    getLabOrder,
    getLabTest,
    getPatient,
    listLabOrders,
    listLabTests,
    patientLabResults,
    restoreLabTest,
    patientLabTrend,
    recordLabSample,
    setLabTestPrice,
    updateLabTest,
    ugx,
    uuid,
    verifyLabOrder,
    fmtDate,
    type LabOrderSummary,
    type LabOrderView,
    type FacilityProfile,
    type LabTest,
  } from '../lib/api';
  import AlertDialog from '../lib/components/ui/AlertDialog.svelte';
  import Dialog from '../lib/components/ui/Dialog.svelte';
  import PatientPicker from '../lib/components/PatientPicker.svelte';
  import Button from '../lib/components/ui/Button.svelte';
import SearchInput from '../lib/components/ui/SearchInput.svelte';
  import Field from '../lib/components/ui/Field.svelte';
  import EncounterPicker from '../lib/components/EncounterPicker.svelte';
  import CommandPicker, { type CommandOption } from '../lib/components/CommandPicker.svelte';
  import { selectPatient, showToast, store } from '../lib/store.svelte';
  import { ArrowLeft, Check, FlaskConical, Layers, Plus, Printer, TestTubeDiagonal, TriangleAlert, X } from 'lucide-svelte';
  import { escapeHtml, letterhead, loadFacility, metaStrip, paperDate, patientAge } from '../lib/printReport';
  import PrintPreview from '../lib/components/PrintPreview.svelte';
  import Badge, { badgeVariant, type BadgeVariant } from '../lib/components/ui/Badge.svelte';
  import SegmentedControl from '../lib/components/ui/SegmentedControl.svelte';
  import Tabs from '../lib/components/ui/Tabs.svelte';
  import Select from '../lib/components/ui/Select.svelte';
  import { createQuery, createMutation, useQueryClient } from '@tanstack/svelte-query';

  const qc = useQueryClient();
  // Archived tests stay hidden everywhere unless the catalogue's
  // Archived segment explicitly asks for them (to restore).
  let catalogueFilter = $state('active');
  const testsQuery = createQuery(() => ({
    queryKey: ['lab-tests-all', catalogueFilter],
    queryFn: () => listLabTests('', catalogueFilter === 'archived' ? 'false' : ''),
    staleTime: 120_000,
  }));
  const tests = $derived(testsQuery.data ?? []);
  const ordersQuery = createQuery(() => ({
    queryKey: ['lab-orders'],
    queryFn: () => listLabOrders(''),
  }));
  const modeQuery = createQuery(() => ({
    queryKey: ['billing-mode'],
    queryFn: () => getBillingMode(),
    staleTime: 120_000,
  }));
  const orders = $derived(ordersQuery.data ?? []);
  // Order detail is query-owned; entry buffers below are seeded from
  // it once per opened order (effect near openOrder).
  let viewId = $state('');
  // The shell's live lab worklist can open an order directly.
  $effect(() => {
    const id = store.selectedLabOrderId;
    if (id && id !== viewId) viewId = id;
  });
  const viewQuery = createQuery(() => ({
    queryKey: ['lab-order-detail', viewId],
    queryFn: () => getLabOrder(viewId),
    enabled: !!viewId,
  }));
  const view = $derived(viewQuery.data ?? null);
  // Read-only visit-bill pill (cashier collects before sampling in
  // step-by-step mode; this screen never takes money).
  const billQuery = createQuery(() => ({
    queryKey: ['encounter-bill', view?.order.encounter_id ?? ''],
    queryFn: () => getEncounterBill(view!.order.encounter_id!),
    enabled: !!view?.order.encounter_id,
  }));
  const visitBill = $derived(billQuery.data ?? null);
  // Default queue is work-to-do only; Completed/Cancelled stay one tap away.
  let statusFilter = $state('OPEN');
  let orderSearch = $state('');
  let labTab = $state('worklist');
  let printOpen = $state(false);
  let printTitle = $state('');
  let printBody = $state('');
  let printWatermark = $state('');
  let printFacility = $state<FacilityProfile | null>(null);
  const STATUS_FILTERS = [
    { value: 'OPEN', label: 'To do' },
    { value: 'ORDERED', label: 'Ordered' },
    { value: 'IN_PROGRESS', label: 'In progress' },
    { value: 'COMPLETED', label: 'Completed' },
    { value: 'CANCELLED', label: 'Cancelled' },
    { value: '', label: 'All' },
  ];
  const statusCounts = $derived({
    OPEN: orders.filter((o) => o.order.status === 'ORDERED' || o.order.status === 'IN_PROGRESS').length,
    '': orders.length,
    ORDERED: orders.filter((o) => o.order.status === 'ORDERED').length,
    IN_PROGRESS: orders.filter((o) => o.order.status === 'IN_PROGRESS').length,
    COMPLETED: orders.filter((o) => o.order.status === 'COMPLETED').length,
    CANCELLED: orders.filter((o) => o.order.status === 'CANCELLED').length,
  });
  const filteredOrders = $derived.by(() => {
    const q = orderSearch.trim().toLowerCase();
    return orders.filter(
      (o) =>
        (statusFilter === 'OPEN'
          ? o.order.status === 'ORDERED' || o.order.status === 'IN_PROGRESS'
          : !statusFilter || o.order.status === statusFilter) &&
        (!q || `${o.patient_name} ${o.patient_number} ${o.order.order_number}`.toLowerCase().includes(q)),
    );
  });
  let pickedTests = $state<string[]>([]);
  let orderPriority = $state('ROUTINE');
  let orderReason = $state('');
  // Dynamic test-name boxes: each row is a free-text test added by the user.
  // New boxes are appended below the previous one; submitted values create
  // Words tests and are added to the order.
  let newTestRows = $state<string[]>([]);
  let newRowPlaceholder = $state('');
  let newTestCreating = $state<string | null>(null);
  const orderMutation = createMutation(() => ({
    mutationFn: (v: { input: Parameters<typeof createLabOrder>[0]; key: string }) => createLabOrder(v.input, v.key),
  }));
  const savingOrder = $derived(orderMutation.isPending);
  let newOrderOpen = $state(false);
  let detailEl = $state<HTMLElement | null>(null);
  let ordersEl = $state<HTMLElement | null>(null);
  let addTestOpen = $state(false);
  let newTest = $state({ display_name: '', category: '', specimen_type: '', tube_type: '', unit: '', ref_low: '', ref_high: '', price_ugx: '0', value_type: 'NUMERIC' });
  let newTestOtherTube = $state('');
  // Words custom tests are free text at entry (staff type e.g.
  // Positive, mps seen, Done); optional quick phrases are offered
  // as tap-to-insert prompts beside the result box, never as a
  // locked list.
  function parseLineList(text: string): string[] {
    const out: string[] = [];
    for (const part of text.split('\n')) {
      const v = part.trim();
      if (v && !out.some((o) => o.toLowerCase() === v.toLowerCase())) out.push(v);
    }
    return out;
  }
  let newTestQuick = $state('');
  // Panel custom tests bundle existing tests as coupled values
  // (e.g. a 10-parameter urine panel ordered and filled together).
  let newPanelComponents = $state<string[]>([]);
  // Free-form new panel values: one textbox per component test, with
  // an "add new" input at the bottom (no type-ahead search). Created as
  // Words tests at submit and bundled into the panel (existing catalogue
  // names are reused instead of duplicated).
  let newPanelRows = $state<string[]>([]);
  let newPanelRowPlaceholder = $state('');
  // Free-form new panel values, one per line: created as Words
  // tests at submit and bundled into the panel (existing catalogue
  // names are reused instead of duplicated).
  let newPanelValues = $state('');

  // Add-drawer builder: one unified parts list for groups. Existing parts
  // keep their catalogue definition (existingId); typed parts default to
  // Words and can be switched to Number/Pick on their row.
  type BuilderPart = {
    key: string;
    name: string;
    existingId?: string;
    valueType: string;
    unit: string;
    quick: string[];
    refLow: string;
    refHigh: string;
    codedText: string;
  };
  let addParts = $state<BuilderPart[]>([]);
  let partNameInput = $state('');
  let detailsOpen = $state(false);
  let newCodedValues = $state('');
  let newCodedNormal = $state<string[]>([]);
  // Optional comment stored on the test itself (plain_explanation in the API).
  let newTestComment = $state('');
  let editComment = $state('');
  // Edit-drawer group parts: loaded components (removable) + typed new parts.
  let editParts = $state<{ id: string; name: string }[]>([]);
  let editPartNameInput = $state('');
  let editNewParts = $state<BuilderPart[]>([]);

  // Edit catalogue test (Catalogue & prices -> Edit): same fields as
  // create, prefilled from the test detail. Choice (CODED) lists are
  // preserved as-is — this screen does not edit choice lists.
  let editFor = $state<LabTest | null>(null);
  let editOpen = $state(false);
  let editSaving = $state(false);
  let editTest = $state({ display_name: '', category: '', specimen_type: '', tube_type: '', unit: '', ref_low: '', ref_high: '', price_ugx: '0', value_type: 'NUMERIC' });
  let editOtherTube = $state('');
  let editQuick = $state('');
  let editPanelComponents = $state<string[]>([]);
  let editPanelValues = $state('');
  let editCodedAllowed = $state<string[]>([]);
  let editCodedNormal = $state<string[]>([]);
  let editPreserved = $state<{ synonyms: string | null; loinc_code: string | null; ref_text: string | null; critical_low: number | null; critical_high: number | null; plain_explanation: string | null } | null>(null);
  let editComponentNames = $state<string[]>([]);
  let editSnapshot = $state('');
  const editDirty = $derived(
    editOpen &&
      JSON.stringify({ editTest, editOtherTube, editQuick, editPanelValues, editPanelComponents, editParts, editNewParts, editComment }) !==
        editSnapshot,
  );
  let sample = $state({ specimen_type: '', tube_type: '', condition: 'ACCEPTABLE' });
  let sampleOtherTube = $state('');
  let sampleFormOpen = $state(false);
  const sampleMutation = createMutation(() => ({
    mutationFn: (v: { orderId: string; input: Parameters<typeof recordLabSample>[1] }) => recordLabSample(v.orderId, v.input),
  }));
  const savingSample = $derived(sampleMutation.isPending);
  // Batch result entry: one value per component test id, typed by value_type.
  let resultValues = $state<Record<string, string>>({});
  // Optional free-text detail riding alongside a CODED value (e.g.
  // malaria "Positive 2+" + "2-3 mps, Pf trophozoites").
  let resultDetails = $state<Record<string, string>>({});
  const resultMutation = createMutation(() => ({
    mutationFn: (v: { orderId: string; input: Parameters<typeof enterLabResult>[1] }) => enterLabResult(v.orderId, v.input),
  }));
  const savingResults = $derived(resultMutation.isPending);
  let verify = $state({ comment: '', critical_notified_to: '' });
  const verifyMutation = createMutation(() => ({
    mutationFn: (v: { orderId: string; input: Parameters<typeof verifyLabOrder>[1]; key: string }) => verifyLabOrder(v.orderId, v.input, v.key),
  }));
  const savingVerify = $derived(verifyMutation.isPending);
  let verifyConfirmOpen = $state(false);
  let cancelOrderOpen = $state(false);
  let cancelReason = $state('');
  let cancellingOrder = $state(false);
  let verifyKey = $state('');
  let amend = $state({ result_id: '', reason: '', value_numeric: '', value_text: '', value_code: '' });
  let amendOpenFor = $state<string | null>(null);

  // Latest entered result per component (amendments append rows).
  function latestResult(componentId: string) {
    const rows = (view?.results ?? []).filter((r) => r.component_test_id === componentId);
    return rows.reduce<typeof rows[number] | undefined>(
      (best, r) => (!best || r.created_at > best.created_at ? r : best),
      undefined,
    );
  }
  // Display text for a stored result: numeric wins, else coded value
  // with its detail ("Positive 2+ — 2-3 mps, Pf trophozoites").
  function formatResult(r: { value_numeric: number | null; value_text: string | null; value_code: string | null; unit_snapshot?: string | null }) {
    if (r.value_numeric != null) return `${r.value_numeric}${r.unit_snapshot ? ` ${r.unit_snapshot}` : ''}`;
    const parts = [r.value_code, r.value_text].filter(Boolean);
    return parts.length ? parts.join(' — ') : '—';
  }
  // The raw entry-field text corresponding to a saved result, so
  // fields can be prefilled from (and diffed against) entered rows.
  function enteredRaw(t: { value_type: string }, r?: { value_numeric: number | null; value_text: string | null; value_code: string | null }) {
    if (!r) return '';
    return t.value_type === 'NUMERIC' ? String(r.value_numeric ?? '') : t.value_type === 'TEXT' ? (r.value_text ?? '') : (r.value_code ?? '');
  }
  const enteredCount = $derived(view ? view.tests.filter((t) => latestResult(t.id)).length : 0);
  // Results require an acceptable sample first (enforced server-side too).
  const activeSample = $derived(
    view?.samples.filter((sm) => sm.condition !== 'REJECTED' && sm.status !== 'REJECTED').at(-1) ?? null,
  );
  // Typed-but-unsaved = differs from what is already entered (fields
  // are prefilled from saved results, so presence alone means nothing).
  // CODED rows count a detail-only change too.
  function isResultDirty(t: { id: string; value_type: string }) {
    const entered = latestResult(t.id);
    const raw = String(resultValues[t.id] ?? '').trim();
    if (t.value_type === 'CODED') {
      return raw !== (entered?.value_code ?? '') || String(resultDetails[t.id] ?? '').trim() !== (entered?.value_text ?? '').trim();
    }
    return raw !== '' && raw !== enteredRaw(t, entered).trim();
  }
  const typedCount = $derived(view ? view.tests.filter((t) => isResultDirty(t)).length : 0);

  type FlagInfo = { label: string; variant: BadgeVariant; bar: string };
  function liveFlag(t: {
    id: string;
    value_type: string;
    ref_low?: number | null;
    ref_high?: number | null;
    critical_low?: number | null;
    critical_high?: number | null;
  }): FlagInfo | null {
    const raw = String(resultValues[t.id] ?? '').trim();
    if (!raw) return null;
    if (t.value_type !== 'NUMERIC') return { label: 'Entered', variant: 'neutral', bar: 'bg-accent' };
    const n = Number(raw);
    if (Number.isNaN(n)) return null;
    if (t.critical_low != null && n < t.critical_low) return { label: 'Critical low', variant: 'bad', bar: 'bg-danger' };
    if (t.critical_high != null && n > t.critical_high) return { label: 'Critical high', variant: 'bad', bar: 'bg-danger' };
    if (t.ref_low != null && n < t.ref_low) return { label: 'Low', variant: 'warn', bar: 'bg-warning' };
    if (t.ref_high != null && n > t.ref_high) return { label: 'High', variant: 'warn', bar: 'bg-warning' };
    // No reference range given: make no claim (mirrors the server flag).
    if (t.ref_low == null && t.ref_high == null) return null;
    return { label: 'Normal', variant: 'ok', bar: 'bg-success' };
  }

  // First focusable entry control for a test row: the result input, else
  // the CODED detail box, else the CODED select trigger (aria-labelled).
  function entryEl(t: { id: string; display_name: string }) {
    const byId = document.getElementById(`la-result-${t.id}`) ?? document.getElementById(`la-detail-${t.id}`);
    if (byId) return byId;
    const label = `Result for ${t.display_name}`;
    return [...document.querySelectorAll('button, input, select')].find((el) => el.getAttribute('aria-label') === label) ?? null;
  }
  function focusEntry(t: { id: string; display_name: string }) {
    requestAnimationFrame(() => {
      const el = entryEl(t);
      if (!el) return;
      el.scrollIntoView({ block: 'center' });
      ;(el as HTMLElement).focus();
      if (el instanceof HTMLInputElement && el.type === 'text') el.select();
    });
  }
  function focusNextUnentered() {
    const next = view?.tests.find((t) => !latestResult(t.id));
    if (next) focusEntry(next);
  }
  function scrollToStep(step: string) {
    requestAnimationFrame(() => document.getElementById(`la-sec-${step}`)?.scrollIntoView({ behavior: 'smooth', block: 'start' }));
  }

  async function saveOne(t: { id: string; value_type: string; display_name: string }, advance: 'unentered' | 'none' = 'unentered') {
    if (!view || savingResults) return;
    const raw = String(resultValues[t.id] ?? '').trim();
    if (!raw) return;
    try {
      await resultMutation.mutateAsync({
        orderId: view.order.id,
        input: {
          component_test_id: t.id,
          sample_id: activeSample?.id ?? null,
          value_numeric: t.value_type === 'NUMERIC' ? Number(raw) : null,
          value_text: t.value_type === 'TEXT' ? raw : t.value_type === 'CODED' ? String(resultDetails[t.id] ?? '').trim() || null : null,
          value_code: t.value_type === 'CODED' ? raw : null,
        },
      });
      // Keep the saved value + detail in the fields (prefilled):
      // re-saving before verification edits the preliminary row.
      await reloadView(view.order.id);
      showToast(`${t.display_name} result saved`);
      if (advance === 'unentered') focusNextUnentered();
    } catch (e) {
      showToast(e instanceof Error ? e.message : 'Result failed', 'err');
    }
  }

  // Commit-on-move (spreadsheet-lite): Enter/Tab/blur/arrows save the cell
  // first, then movement proceeds. Unchanged or invalid cells are left alone.
  async function commitIfChanged(t: { id: string; value_type: string; display_name: string }) {
    if (!view || savingResults || !isResultDirty(t)) return;
    const raw = String(resultValues[t.id] ?? '').trim();
    if (!raw) return;
    if (t.value_type === 'NUMERIC' && Number.isNaN(Number(raw))) return;
    await saveOne(t, 'none');
  }

  function onResultKeydown(e: KeyboardEvent, t: { id: string; value_type: string; display_name: string }) {
    if (e.key === 'Enter') {
      e.preventDefault();
      void saveOne(t);
      return;
    }
    if (e.key === 'Escape') {
      // Spreadsheet undo-cell: restore exactly what is saved.
      const entered = latestResult(t.id);
      e.preventDefault();
      resultValues[t.id] = enteredRaw(t, entered);
      resultDetails[t.id] = entered?.value_text ?? '';
      return;
    }
    if ((e.key === 'ArrowDown' || e.key === 'ArrowUp') && view) {
      const idx = view.tests.findIndex((x) => x.id === t.id);
      const next = view.tests[idx + (e.key === 'ArrowDown' ? 1 : -1)];
      if (!next) return;
      e.preventDefault();
      void (async () => {
        await commitIfChanged(t);
        focusEntry(next);
      })();
    }
  }

  // One-tap starter groups: fill the builder only (nothing seeded).
  // Number parts carry a preset unit; no reference ranges are imposed.
  const GROUP_TEMPLATES: { name: string; parts: { name: string; type: string; unit?: string; quick?: string[] }[] }[] = [
    {
      name: 'Urinalysis',
      parts: [
        { name: 'Leukocyte esterase', type: 'TEXT', quick: ['Negative', 'Trace', '+', '++', '+++'] },
        { name: 'Nitrite', type: 'TEXT', quick: ['Negative', 'Trace', '+', '++', '+++'] },
        { name: 'Protein', type: 'TEXT', quick: ['Negative', 'Trace', '+', '++', '+++'] },
        { name: 'Glucose', type: 'TEXT', quick: ['Negative', 'Trace', '+', '++', '+++'] },
        { name: 'Ketones', type: 'TEXT', quick: ['Negative', 'Trace', '+', '++', '+++'] },
        { name: 'Bilirubin', type: 'TEXT', quick: ['Negative', 'Trace', '+', '++', '+++'] },
        { name: 'Urobilinogen', type: 'TEXT', quick: ['Negative', 'Normal', '+', '++'] },
        { name: 'Blood', type: 'TEXT', quick: ['Negative', 'Trace', '+', '++', '+++'] },
        { name: 'pH', type: 'NUMERIC' },
        { name: 'Specific gravity', type: 'NUMERIC' },
      ],
    },
    {
      name: 'Full blood count',
      parts: [
        { name: 'Hemoglobin', type: 'NUMERIC', unit: 'g/dL' },
        { name: 'White cell count', type: 'NUMERIC', unit: '×10⁹/L' },
        { name: 'Platelets', type: 'NUMERIC', unit: '×10⁹/L' },
        { name: 'Red cell count', type: 'NUMERIC', unit: '×10⁹/L' },
        { name: 'Packed cell volume', type: 'NUMERIC', unit: '%' },
        { name: 'MCV', type: 'NUMERIC', unit: 'fL' },
        { name: 'MCH', type: 'NUMERIC', unit: 'pg' },
        { name: 'MCHC', type: 'NUMERIC', unit: 'g/dL' },
      ],
    },
    {
      name: 'Kidney tests',
      parts: [
        { name: 'Urea', type: 'NUMERIC', unit: 'mmol/L' },
        { name: 'Creatinine', type: 'NUMERIC', unit: 'µmol/L' },
        { name: 'Sodium', type: 'NUMERIC', unit: 'mmol/L' },
        { name: 'Potassium', type: 'NUMERIC', unit: 'mmol/L' },
        { name: 'Chloride', type: 'NUMERIC', unit: 'mmol/L' },
        { name: 'Bicarbonate', type: 'NUMERIC', unit: 'mmol/L' },
      ],
    },
    {
      name: 'Liver tests',
      parts: [
        { name: 'Total bilirubin', type: 'NUMERIC', unit: 'µmol/L' },
        { name: 'ALT', type: 'NUMERIC', unit: 'IU/L' },
        { name: 'AST', type: 'NUMERIC', unit: 'IU/L' },
        { name: 'ALP', type: 'NUMERIC', unit: 'IU/L' },
        { name: 'Albumin', type: 'NUMERIC', unit: 'g/L' },
        { name: 'Total protein', type: 'NUMERIC', unit: 'g/L' },
      ],
    },
    {
      name: 'Lipid profile',
      parts: [
        { name: 'Total cholesterol', type: 'NUMERIC', unit: 'mmol/L' },
        { name: 'Triglyceride', type: 'NUMERIC', unit: 'mmol/L' },
        { name: 'HDL cholesterol', type: 'NUMERIC', unit: 'mmol/L' },
        { name: 'LDL cholesterol', type: 'NUMERIC', unit: 'mmol/L' },
      ],
    },
  ];
  const UNIT_CHIPS = ['g/dL', 'mg/dL', 'mmol/L', 'µmol/L', 'IU/L', 'mEq/L', 'g/L', '%', '×10⁹/L', 'fL', 'pg'];
  const QUICK_PRESETS = ['Positive', 'Negative', 'Present', 'Absent', 'Done', 'Normal', 'Trace', '+', '++', '+++'];

  function typeLabel(v: string) {
    return v === 'NUMERIC' ? 'Number' : v === 'CODED' ? 'Pick' : 'Words';
  }
  function applyTemplate(tpl: (typeof GROUP_TEMPLATES)[number]) {
    addParts = tpl.parts.map((p) => ({
      key: uuid(),
      name: p.name,
      valueType: p.type,
      unit: p.unit ?? '',
      quick: p.quick ?? [],
      refLow: '',
      refHigh: '',
      codedText: '',
    }));
    newTest.value_type = 'PANEL';
    if (!newTest.display_name.trim()) newTest.display_name = tpl.name;
  }
  const partSuggestions = $derived(
    partNameInput.trim()
      ? tests
          .filter(
            (t) =>
              !t.is_panel &&
              !addParts.some((p) => p.existingId === t.id || p.name.toLowerCase() === t.display_name.toLowerCase()) &&
              t.display_name.toLowerCase().includes(partNameInput.trim().toLowerCase()),
          )
          .slice(0, 6)
      : [],
  );
  const editPartSuggestions = $derived(
    editPartNameInput.trim()
      ? tests
          .filter(
            (t) =>
              !t.is_panel &&
              !editParts.some((p) => p.id === t.id || p.name.toLowerCase() === t.display_name.toLowerCase()) &&
              !editNewParts.some((p) => p.name.toLowerCase() === t.display_name.toLowerCase()) &&
              t.display_name.toLowerCase().includes(editPartNameInput.trim().toLowerCase()),
          )
          .slice(0, 6)
      : [],
  );
  function addPartFromTest(t: LabTest) {
    if (addParts.some((p) => p.existingId === t.id)) return;
    addParts = [
      ...addParts,
      {
        key: uuid(),
        name: t.display_name,
        existingId: t.id,
        valueType: t.value_type,
        unit: t.unit ?? '',
        quick: t.quick_comments ?? [],
        refLow: '',
        refHigh: '',
        codedText: '',
      },
    ];
    partNameInput = '';
  }
  function addTypedPart() {
    const name = partNameInput.trim();
    if (!name) return;
    const ex = tests.find((t) => !t.is_panel && t.display_name.toLowerCase() === name.toLowerCase());
    if (ex) return addPartFromTest(ex);
    if (addParts.some((p) => p.name.toLowerCase() === name.toLowerCase())) {
      partNameInput = '';
      return;
    }
    addParts = [
      ...addParts,
      { key: uuid(), name, valueType: 'TEXT', unit: '', quick: [], refLow: '', refHigh: '', codedText: '' },
    ];
    partNameInput = '';
  }
  function editAddPartFromTest(t: LabTest) {
    if (editParts.some((p) => p.id === t.id)) return;
    editParts = [...editParts, { id: t.id, name: t.display_name }];
    editPartNameInput = '';
  }
  function editAddTypedPart() {
    const name = editPartNameInput.trim();
    if (!name) return;
    const ex = tests.find((t) => !t.is_panel && t.display_name.toLowerCase() === name.toLowerCase());
    if (ex) return editAddPartFromTest(ex);
    if (
      editParts.some((p) => p.name.toLowerCase() === name.toLowerCase()) ||
      editNewParts.some((p) => p.name.toLowerCase() === name.toLowerCase())
    ) {
      editPartNameInput = '';
      return;
    }
    editNewParts = [
      ...editNewParts,
      { key: uuid(), name, valueType: 'TEXT', unit: '', quick: [], refLow: '', refHigh: '', codedText: '' },
    ];
    editPartNameInput = '';
  }
  function toggleQuickIn(text: string, q: string) {
    const cur = parseLineList(text);
    return (cur.includes(q) ? cur.filter((x) => x !== q) : [...cur, q]).join('\n');
  }

  // Mirrors TUBE_TYPES in crates/app-core/src/domain/laboratory.rs.
  const TUBE_TYPES = ['EDTA - Purple Top', 'Plain - Red Top', 'Fluoride - Gray Top', 'Citrate - Blue Top', 'Other'];
  const STANDARD_SPECIMENS = ['Blood', 'Serum', 'Plasma', 'Urine', 'Stool', 'Sputum', 'CSF'];
  // Datalist vocabularies derived from the loaded catalogue, so custom
  // entries stay possible but the common spellings stay consistent.
  const specimenOptions = $derived([...new Set([...STANDARD_SPECIMENS, ...tests.map((t) => t.specimen_type).filter(Boolean)])]);
  const categoryOptions = $derived([...new Set(tests.map((t) => t.category).filter(Boolean))].sort());
  const unitOptions = $derived([...new Set(tests.map((t) => t.unit).filter((u): u is string => Boolean(u)))].sort());

  /** Map a stored tube value onto the select (+ free text for non-standard tubes). */
  function tubeSelection(stored: string | null | undefined) {
    if (!stored) return { tube_type: '', other: '' };
    return TUBE_TYPES.includes(stored) ? { tube_type: stored, other: '' } : { tube_type: 'Other', other: stored };
  }
  function resolveTube(selection: string, other: string): string | null {
    if (!selection) return null;
    return selection === 'Other' ? other.trim() || 'Other' : selection;
  }

  const orderTotal = $derived(view ? view.items.reduce((s, it) => s + it.price_snapshot, 0) : 0);
  // Linear detail flow: the step the bench worker is on right now.
  const currentStep = $derived(
    !view || view.order.status === 'COMPLETED'
      ? 2
      : !activeSample
        ? 0
        : enteredCount < view.tests.length
          ? 1
          : 2,
  );
  const isImaging = $derived(view?.items.some((i) => i.category_snapshot === 'Imaging') ?? false);
  const stepDefs = $derived([
    { key: 'sample', label: isImaging ? 'Study' : 'Sample', done: !!activeSample },
    {
      key: 'results',
      label: isImaging ? 'Report' : 'Results',
      done: !!view && view.tests.length > 0 && enteredCount === view.tests.length,
    },
    { key: 'verify', label: 'Verify', done: view?.order.status === 'COMPLETED' },
  ]);

  // Editable catalogue prices (rail card): drafts keyed by test id,
  // falling back to the catalogue price until edited.
  let priceQuery = $state('');
  let priceDrafts = $state<Record<string, string>>({});
  const testPriceMutation = createMutation(() => ({
    mutationFn: (v: { id: string; price: number }) => setLabTestPrice(v.id, v.price),
  }));
  const savingPriceId = $derived(testPriceMutation.isPending ? (testPriceMutation.variables?.id ?? null) : null);
  const priceMatches = $derived.by(() => {
    const q = priceQuery.trim().toLowerCase();
    return q
      ? tests.filter((t) => [t.display_name, t.local_code, t.category].join(' ').toLowerCase().includes(q))
      : tests;
  });

  const priceChanged = (t: LabTest) => {
    const d = priceDrafts[t.id];
    return d !== undefined && Number(d) !== t.price_ugx;
  };
  const priceInvalid = (t: LabTest) => {
    const d = priceDrafts[t.id];
    if (d === undefined) return false;
    const n = Number(d);
    return !Number.isFinite(n) || n < 0 || !Number.isInteger(n);
  };
  const changedPriceCount = $derived(tests.filter(priceChanged).length);
  const anyPriceInvalid = $derived(tests.some(priceInvalid));

  async function saveTestPrice(t: LabTest): Promise<boolean> {
    const price = Number(priceDrafts[t.id] ?? t.price_ugx);
    if (!Number.isFinite(price) || price < 0) {
      showToast('Price must be 0 or more', 'err');
      return false;
    }
    try {
      await testPriceMutation.mutateAsync({ id: t.id, price });
      const next = { ...priceDrafts };
      delete next[t.id];
      priceDrafts = next;
      showToast(`${t.display_name} price set to ${ugx(price)}`);
      await load();
      return true;
    } catch (e) {
      showToast(e instanceof Error ? e.message : 'Could not save price', 'err');
      return false;
    }
  }

  async function savePriceAndAdvance(t: LabTest) {
    if (!priceChanged(t) || priceInvalid(t)) return;
    const ok = await saveTestPrice(t);
    if (!ok) return;
    const idx = priceMatches.findIndex((x) => x.id === t.id);
    const next = priceMatches[idx + 1];
    if (next) {
      requestAnimationFrame(() => {
        const el = document.getElementById(`la-price-${next.id}`);
        el?.scrollIntoView({ block: 'center' });
        el?.focus();
        (el as HTMLInputElement | null)?.select();
      });
    }
  }

  async function saveAllPrices() {
    const changed = tests.filter((t) => priceChanged(t) && !priceInvalid(t));
    if (!changed.length) return;
    let ok = 0;
    let failed = 0;
    for (const t of changed) {
      if (await saveTestPrice(t)) ok += 1;
      else failed += 1;
    }
    showToast(
      failed ? `Saved ${ok}, ${failed} failed — remaining values kept` : `Saved ${ok} price${ok === 1 ? '' : 's'}`,
      failed && !ok ? 'err' : 'ok',
    );
  }

  // Remove = soft-hide (archive): the test vanishes from ordering
  // and this catalogue, but orders/results already recorded against
  // it stay intact, and it can be restored here if it was a mistake.
  let removeTestFor = $state<LabTest | null>(null);
  let removeTestOpen = $state(false);
  let removingTest = $state(false);
  async function submitRemoveTest() {
    const t = removeTestFor;
    if (!t || removingTest) return;
    removingTest = true;
    try {
      await archiveLabTest(t.id);
      showToast(`${t.display_name} archived`);
      removeTestFor = null;
      await load();
    } catch (e) {
      showToast(e instanceof Error ? e.message : 'Archive failed', 'err');
    } finally {
      removingTest = false;
    }
  }
  async function submitRestoreTest(t: LabTest) {
    try {
      await restoreLabTest(t.id);
      showToast(`${t.display_name} restored to catalogue`);
      await load();
    } catch (e) {
      showToast(e instanceof Error ? e.message : 'Restore failed', 'err');
    }
  }

  function backToOrders() {
    viewId = '';
    store.selectedLabOrderId = '';
    requestAnimationFrame(() => ordersEl?.scrollIntoView({ block: 'start' }));
  }
  const hasCritical = $derived(view?.results.some((r) => r.flag === 'HH' || r.flag === 'LL') ?? false);
  const resultDraftKey = (orderId: string) => `lab-results-draft-${orderId}`;

  $effect(() => {
    // Autosave batch-entered values per order (bench interruptions, screen switches).
    if (view && !savingResults) {
      const key = resultDraftKey(view.order.id);
      const dirty =
        Object.values(resultValues).some((v) => String(v).trim() !== '') ||
        Object.values(resultDetails).some((v) => String(v).trim() !== '');
      if (dirty) localStorage.setItem(key, JSON.stringify({ v: resultValues, d: resultDetails }));
      else localStorage.removeItem(key);
    }
  });
  const patientResultsQuery = createQuery(() => ({
    queryKey: ['patient-lab-results', store.patient?.id ?? ''],
    queryFn: () => patientLabResults(store.patient!.id, false),
    enabled: !!store.patient?.id,
  }));
  const patientResults = $derived(patientResultsQuery.data ?? []);
  let trendTestId = $state('');
  const trendOptions = $derived<CommandOption[]>(
    tests.map((t) => ({ id: t.id, label: t.display_name, detail: `${t.local_code} · ${t.specimen_type}`, keywords: [t.display_name, t.local_code], group: t.is_panel ? 'Panels' : t.category || undefined })),
  );
  const trendQuery = createQuery(() => ({
    queryKey: ['patient-lab-trend', store.patient?.id ?? '', trendTestId],
    queryFn: () => patientLabTrend(store.patient!.id, trendTestId),
    enabled: !!store.patient?.id && !!trendTestId,
  }));
  const trend = $derived(trendQuery.data ?? []);

  // Refresh = invalidate the two queries (SSE also invalidates
  // these keys centrally); kept as `load()` for existing call sites.
  async function load() {
    await Promise.all([
      qc.invalidateQueries({ queryKey: ['lab-tests-all'] }),
      qc.invalidateQueries({ queryKey: ['lab-orders'] }),
    ]);
  }

  function openOrder(id: string) {
    viewId = id;
    store.selectedLabOrderId = id;
  }

  async function reloadView(id: string) {
    await qc.invalidateQueries({ queryKey: ['lab-order-detail', id] });
  }

  // Seed the entry buffers once per opened order (the old openOrder
  // did this right after its fetch; SSE/mutation refetches of the
  // same order must not reset drafts being typed).
  let viewSeededFor = '';
  $effect(() => {
    const v = view;
    if (!v || viewSeededFor === v.order.id) return;
    viewSeededFor = v.order.id;
    const tubeSel = tubeSelection(v.items[0]?.tube_type_snapshot ?? v.tests[0]?.tube_type);
    sample = { specimen_type: v.tests[0]?.specimen_type ?? '', tube_type: tubeSel.tube_type, condition: 'ACCEPTABLE' };
    sampleFormOpen = v.samples.length === 0;
    sampleOtherTube = tubeSel.other;
    verify = { comment: '', critical_notified_to: '' };
    amend = { result_id: '', reason: '', value_numeric: '', value_text: '', value_code: '' };
    amendOpenFor = null;
    let restored: Record<string, string> = {};
    let restoredDetails: Record<string, string> = {};
    try {
      const raw = localStorage.getItem(resultDraftKey(v.order.id));
      if (raw) {
        const parsed = JSON.parse(raw) as Record<string, unknown>;
        // Current shape {v, d}; legacy shape was the values map alone.
        if (parsed && typeof parsed === 'object' && 'v' in parsed) {
          restored = (parsed.v as Record<string, string>) ?? {};
          restoredDetails = (parsed.d as Record<string, string>) ?? {};
        } else {
          restored = parsed as Record<string, string>;
        }
      }
    } catch {
      // ignore corrupt draft
    }
    // Every test needs an entry: binding `resultValues[t.id]` (undefined
    // for untouched tests) into Select's $bindable('') throws
    // props_invalid_value on CODED rows.
    for (const t of v.tests) {
      restored[t.id] ??= '';
      restoredDetails[t.id] ??= '';
      // Prefill from the latest saved result (draft above wins when
      // present): reopening an order shows exactly what was entered,
      // detail included, ready to correct before verification.
      const entered = latestResult(t.id);
      if (entered && !restored[t.id].trim()) restored[t.id] = enteredRaw(t, entered);
      if (entered && t.value_type === 'CODED' && !restoredDetails[t.id].trim()) restoredDetails[t.id] = entered.value_text ?? '';
    }
    resultValues = restored;
    resultDetails = restoredDetails;
    // Detail replaces the list, so bring it to the reader at the top.
    requestAnimationFrame(() => detailEl?.scrollIntoView({ block: 'start' }));
  });

  let viewErrorFor = '';
  $effect(() => {
    if (viewQuery.isError && viewId && viewErrorFor !== viewId) {
      viewErrorFor = viewId;
      showToast(viewQuery.error instanceof Error ? viewQuery.error.message : 'Load failed', 'err');
    }
  });

  // Builder parts -> component ids: existing parts keep their definition;
  // a typed name matching the catalogue reuses that test; anything else is
  // created with the type shown on its row (Words default, switchable),
  // price 0, inheriting the group's category/specimen/tube.
  async function resolveBuilderParts(
    parts: BuilderPart[],
    base: { category: string; specimen_type: string; tube_type: string },
    otherTube: string,
  ): Promise<string[]> {
    const ids: string[] = [];
    for (const part of parts) {
      if (part.existingId) {
        if (!ids.includes(part.existingId)) ids.push(part.existingId);
        continue;
      }
      const existing = tests.find((t) => !t.is_panel && t.display_name.toLowerCase() === part.name.toLowerCase());
      if (existing) {
        if (!ids.includes(existing.id)) ids.push(existing.id);
        continue;
      }
      const isNum = part.valueType === 'NUMERIC';
      const created = await createLabTest({
        display_name: part.name,
        category: base.category || null,
        specimen_type: base.specimen_type || null,
        unit: isNum && part.unit ? part.unit : null,
        ref_low: isNum && part.refLow ? Number(part.refLow) : null,
        ref_high: isNum && part.refHigh ? Number(part.refHigh) : null,
        price_ugx: 0,
        value_type: part.valueType,
        synonyms: null, tube_type: resolveTube(base.tube_type, otherTube), loinc_code: null,
        critical_low: null, critical_high: null, ref_text: null,
        allowed_values: part.valueType === 'CODED' ? parseLineList(part.codedText) : [],
        normal_values: [], plain_explanation: null,
        quick_comments: part.quick, component_ids: [],
      });
      if (!ids.includes(created.id)) ids.push(created.id);
    }
    return ids;
  }

  async function openEditTest(t: LabTest) {
    try {
      const detail = await getLabTest(t.id);
      const tube = tubeSelection(detail.tube_type);
      editTest = {
        display_name: detail.display_name,
        category: detail.category ?? '',
        specimen_type: detail.specimen_type ?? '',
        tube_type: tube.tube_type,
        unit: detail.unit ?? '',
        ref_low: detail.ref_low != null ? String(detail.ref_low) : '',
        ref_high: detail.ref_high != null ? String(detail.ref_high) : '',
        price_ugx: String(detail.price_ugx),
        value_type: detail.value_type,
      };
      editOtherTube = tube.other;
      editQuick = detail.quick_comments.join('\n');
      editPanelComponents = detail.components.map((c) => c.id);
      editPanelValues = '';
      editCodedAllowed = detail.allowed_values;
      editCodedNormal = detail.normal_values;
      editPreserved = {
        synonyms: detail.synonyms,
        loinc_code: detail.loinc_code,
        ref_text: detail.ref_text,
        critical_low: detail.critical_low,
        critical_high: detail.critical_high,
        plain_explanation: detail.plain_explanation,
      };
      editComponentNames = detail.components.map((c) => c.display_name);
      editParts = detail.components.map((c) => ({ id: c.id, name: c.display_name }));
      editNewParts = [];
      editPartNameInput = '';
      editComment = detail.plain_explanation ?? '';
      editFor = t;
      editSnapshot = JSON.stringify({ editTest, editOtherTube, editQuick, editPanelValues, editPanelComponents, editParts, editNewParts, editComment });
      editOpen = true;
    } catch (e) {
      showToast(e instanceof Error ? e.message : 'Could not load test', 'err');
    }
  }

  async function submitEditTest(ev: SubmitEvent) {
    ev.preventDefault();
    const t = editFor;
    if (!t || editSaving) return;
    const isNumeric = editTest.value_type === 'NUMERIC';
    const isPanel = editTest.value_type === 'PANEL';
    const isCoded = editTest.value_type === 'CODED';
    if (isPanel && !editParts.length && !editNewParts.length) return showToast('Add at least one part inside the group', 'err');
    if (isPanel && editParts.some((p) => tests.find((x) => x.id === p.id)?.is_panel)) return showToast('A group cannot contain another group — remove it and include its parts directly', 'err');
    const quick = editTest.value_type === 'TEXT' || isCoded ? parseLineList(editQuick) : [];
    if (quick.length > 12) return showToast('At most 12 quick phrases', 'err');
    editSaving = true;
    try {
      const resolvedPanelIds = isPanel
        ? [...new Set([...editParts.map((p) => p.id), ...(await resolveBuilderParts(editNewParts, editTest, editOtherTube))])]
        : [];
      await updateLabTest(t.id, {
        display_name: editTest.display_name,
        category: editTest.category || null,
        specimen_type: editTest.specimen_type || null,
        unit: isNumeric ? editTest.unit || null : null,
        ref_low: isNumeric && editTest.ref_low ? Number(editTest.ref_low) : null,
        ref_high: isNumeric && editTest.ref_high ? Number(editTest.ref_high) : null,
        price_ugx: Number(editTest.price_ugx),
        value_type: editTest.value_type,
        synonyms: editPreserved?.synonyms ?? null,
        tube_type: resolveTube(editTest.tube_type, editOtherTube),
        loinc_code: editPreserved?.loinc_code ?? null,
        critical_low: editPreserved?.critical_low ?? null,
        critical_high: editPreserved?.critical_high ?? null,
        ref_text: editPreserved?.ref_text ?? null,
        allowed_values: isCoded ? editCodedAllowed : [],
        normal_values: isCoded ? editCodedNormal : [],
        plain_explanation: editComment.trim() || null,
        quick_comments: quick,
        component_ids: isPanel ? [...new Set(resolvedPanelIds)] : [],
      });
      showToast(`${editTest.display_name} updated`);
      editOpen = false;
      editFor = null;
      await load();
    } catch (e) {
      showToast(e instanceof Error ? e.message : 'Update failed', 'err');
    } finally {
      editSaving = false;
    }
  }

  async function submitTest(ev: SubmitEvent) {
    ev.preventDefault();
    const isNumeric = newTest.value_type === 'NUMERIC';
    const isPanel = newTest.value_type === 'PANEL';
    const isCoded = newTest.value_type === 'CODED';
    const quick = newTest.value_type === 'TEXT' ? parseLineList(newTestQuick) : [];
    if (quick.length > 12) return showToast('At most 12 quick phrases', 'err');
    const codedOptions = isCoded ? parseLineList(newCodedValues) : [];
    if (isCoded && !codedOptions.length) return showToast('Add at least one choice for “Pick one”', 'err');
    if (isPanel && !addParts.length) return showToast('Add at least one part inside the group', 'err');
    try {
      const resolvedPanelIds = isPanel ? await resolveBuilderParts(addParts, newTest, newTestOtherTube) : [];
      await createLabTest({
        display_name: newTest.display_name,
        category: newTest.category || null,
        specimen_type: newTest.specimen_type || null,
        unit: isNumeric ? newTest.unit || null : null,
        ref_low: isNumeric && newTest.ref_low ? Number(newTest.ref_low) : null,
        ref_high: isNumeric && newTest.ref_high ? Number(newTest.ref_high) : null,
        price_ugx: Number(newTest.price_ugx),
        value_type: newTest.value_type,
        synonyms: null, tube_type: resolveTube(newTest.tube_type, newTestOtherTube), loinc_code: null,
        critical_low: null, critical_high: null, ref_text: null,
        allowed_values: codedOptions,
        normal_values: newCodedNormal.filter((v) => codedOptions.includes(v)),
        plain_explanation: newTestComment.trim() || null,
        quick_comments: quick, component_ids: isPanel ? [...new Set(resolvedPanelIds)] : [],
      });
      showToast('Test added to catalogue');
      addTestOpen = false;
      newTest = { display_name: '', category: '', specimen_type: '', tube_type: '', unit: '', ref_low: '', ref_high: '', price_ugx: '0', value_type: 'NUMERIC' };
      newTestOtherTube = '';
      newTestQuick = '';
      newPanelComponents = [];
      newPanelRows = [];
      newPanelRowPlaceholder = '';
      newPanelValues = '';
      addParts = [];
      partNameInput = '';
      detailsOpen = false;
      newCodedValues = '';
      newCodedNormal = [];
      newTestComment = '';
      await load();
    } catch (e) {
      showToast(e instanceof Error ? e.message : 'Save failed', 'err');
    }
  }

  async function submitOrder() {
    if (savingOrder) return;
    if (!store.patient) return showToast('Pick a patient first', 'err');
    // Collect row names (including anything still sitting in the
    // placeholder input) and resolve each to a catalogue test id,
    // creating a new Words test where the name is new.
    const rowNames = [...newTestRows];
    if (newRowPlaceholder.trim()) rowNames.push(newRowPlaceholder.trim());
    if (!rowNames.length && !pickedTests.length) return showToast('Add at least one test', 'err');
    newTestCreating = 'order';
    try {
      const ids = [...pickedTests];
      for (const name of rowNames) {
        const trimmed = name.trim();
        if (!trimmed) continue;
        const existing = tests.find((t) => !t.is_panel && t.display_name.toLowerCase() === trimmed.toLowerCase());
        if (existing) {
          if (!ids.includes(existing.id)) ids.push(existing.id);
          continue;
        }
        const created = await createLabTest({
          display_name: trimmed,
          category: '',
          specimen_type: '',
          unit: '',
          ref_low: null, ref_high: null,
          price_ugx: 0,
          value_type: 'TEXT',
          synonyms: null, tube_type: null, loinc_code: null,
          critical_low: null, critical_high: null, ref_text: null,
          allowed_values: [], normal_values: [], plain_explanation: null,
          quick_comments: [], component_ids: [],
        });
        if (!ids.includes(created.id)) ids.push(created.id);
      }
      if (!ids.length) return showToast('Add at least one test', 'err');
      const order = await orderMutation.mutateAsync({
        input: {
          patient_id: store.patient.id,
          encounter_id: store.encounterId || null,
          test_ids: ids,
          priority: orderPriority,
          reason: orderReason.trim() || null,
        },
        key: uuid(),
      });
      showToast('Lab order created');
      pickedTests = [];
      newTestRows = [];
      newRowPlaceholder = '';
      newTestCreating = null;
      orderPriority = 'ROUTINE';
      orderReason = '';
      newOrderOpen = false;
      await load();
      openOrder(order.id);
    } catch (e) {
      showToast(e instanceof Error ? e.message : 'Order failed', 'err');
      newTestCreating = null;
    }
  }

  // -- Dynamic test-name row management ------------------------------------
  function removeTestRow(row: string) {
    newTestRows = newTestRows.filter((r) => r !== row);
  }
  function addTestRow() {
    if (newRowPlaceholder.trim() && !newTestCreating) {
      const newRow = newRowPlaceholder.trim();
      newTestRows = [...newTestRows, newRow];
      newRowPlaceholder = '';
    }
  }
  // --------------------------------------------------------------------------

  async function submitSample(ev: SubmitEvent) {
    ev.preventDefault();
    if (!view || savingSample) return;
    try {
      await sampleMutation.mutateAsync({
        orderId: view.order.id,
        input: {
          specimen_type: sample.specimen_type || null,
          tube_type: resolveTube(sample.tube_type, sampleOtherTube),
          condition: sample.condition || null,
          collected_at: null,
          received_at: null,
        },
      });
      showToast('Sample recorded');
      sampleFormOpen = false;
      await reloadView(view.order.id);
      scrollToStep('results');
      focusNextUnentered();
    } catch (e) {
      showToast(e instanceof Error ? e.message : 'Sample failed', 'err');
    }
  }

  async function saveAllEntered() {
    if (!view || savingResults) return;
    const orderId = view.order.id;
    const sampleId = activeSample?.id ?? null;
    const entries = view.tests.filter((t) => {
      const raw = String(resultValues[t.id] ?? '').trim();
      return raw !== '' && raw !== enteredRaw(t, latestResult(t.id)).trim();
    });
    if (!entries.length) return showToast('Enter at least one result', 'err');
    let ok = 0;
    let failed = 0;
    try {
      for (const t of entries) {
        const raw = String(resultValues[t.id] ?? '').trim();
        try {
          await resultMutation.mutateAsync({
            orderId,
            input: {
              component_test_id: t.id,
              sample_id: sampleId,
              value_numeric: t.value_type === 'NUMERIC' ? Number(raw) : null,
              value_text: t.value_type === 'TEXT' ? raw : t.value_type === 'CODED' ? String(resultDetails[t.id] ?? '').trim() || null : null,
              value_code: t.value_type === 'CODED' ? raw : null,
            },
          });
          ok += 1;
          // Fields stay populated with what was saved (see saveOne).
        } catch {
          failed += 1;
        }
      }
      showToast(
        failed ? `Entered ${ok}, ${failed} failed — values kept for retry` : `Entered ${ok} result${ok === 1 ? '' : 's'}`,
        failed && !ok ? 'err' : 'ok',
      );
      await reloadView(orderId);
    } catch (e) {
      showToast(e instanceof Error ? e.message : 'Result failed', 'err');
    }
  }

  async function submitCancelOrder() {
    if (!view || cancellingOrder || !cancelReason.trim()) return;
    cancellingOrder = true;
    try {
      await cancelLabOrder(view.order.id, cancelReason.trim());
      cancelOrderOpen = false;
      cancelReason = '';
      showToast(`Lab order ${view.order.order_number} cancelled`);
      await Promise.all([
        qc.invalidateQueries({ queryKey: ['lab-orders'] }),
        qc.invalidateQueries({ queryKey: ['lab-order-detail', view.order.id] }),
        qc.invalidateQueries({ queryKey: ['invoices'] }),
        qc.invalidateQueries({ queryKey: ['dashboard'] }),
      ]);
    } catch (e) {
      showToast(e instanceof Error ? e.message : 'Could not cancel this order', 'err');
    } finally {
      cancellingOrder = false;
    }
  }

  function requestVerify(ev?: SubmitEvent) {
    ev?.preventDefault();
    if (!view || savingVerify) return;
    if (hasCritical && !verify.critical_notified_to.trim()) {
      showToast('Critical result — record who was notified before verifying', 'err');
      document.getElementById('la-critical-notified-to-if-hh-ll')?.focus();
      return;
    }
    verifyKey = uuid();
    verifyConfirmOpen = true;
  }

  async function submitVerify() {
    if (!view || savingVerify) return;
    try {
      const verified = await verifyMutation.mutateAsync({
        orderId: view.order.id,
        input: {
          comment: verify.comment || null,
          critical_notified_to: verify.critical_notified_to || null,
        },
        key: verifyKey,
      });
      qc.setQueryData<LabOrderView>(['lab-order-detail', verified.order.id], verified);
      const chargedAmount = verified.items.reduce((s, it) => s + it.price_snapshot, 0);
      if (verified.order.status === 'COMPLETED' && verified.order.charged_at) {
        if (chargedAmount > 0) {
          showToast(`Order verified and charged to the visit bill (${ugx(chargedAmount)}) — collect at cashier`);
        } else {
          showToast('Order verified — charge is UGX 0. Set the test price in Catalogue & prices for future orders', 'err');
        }
      } else if (verified.order.status === 'COMPLETED') {
        showToast(
          verified.order.encounter_id
            ? 'Order verified but not charged yet — open Billing to post it to the visit bill'
            : 'Order verified (no encounter — nothing charged to an invoice)',
          'err',
        );
      } else {
        showToast('Results verified — order still in progress; verify all tests to complete and charge');
      }
      localStorage.removeItem(resultDraftKey(verified.order.id));
      resultValues = {};
      resultDetails = {};
      await load();
    } catch (e) {
      showToast(e instanceof Error ? e.message : 'Verify failed', 'err');
    }
  }

  async function submitAmend(ev: SubmitEvent) {
    ev.preventDefault();
    try {
      const res = view?.results.find((r) => r.id === amend.result_id);
      const test = view?.tests.find((t) => t.id === res?.component_test_id);
      await amendLabResult(amend.result_id, {
        reason: amend.reason,
        sample_id: null,
        value_numeric: test?.value_type === 'NUMERIC' ? Number(amend.value_numeric) : null,
        value_text: test?.value_type === 'TEXT' || test?.value_type === 'CODED' ? amend.value_text.trim() || null : null,
        value_code: test?.value_type === 'CODED' ? amend.value_code || null : null,
      });
      showToast('Amendment saved as a new result row');
      amend = { result_id: '', reason: '', value_numeric: '', value_text: '', value_code: '' };
      amendOpenFor = null;
      if (view) await reloadView(view.order.id);
    } catch (e) {
      showToast(e instanceof Error ? e.message : 'Amend failed', 'err');
    }
  }

  function loadPatientResults() {
    void patientResultsQuery.refetch();
  }
  function loadTrend() {
    void trendQuery.refetch();
  }

  /** Printable A4 result report for the selected order. */
  async function printLabResult() {
    if (!view) return;
    const v = view;
    const patient = await getPatient(v.order.patient_id).catch(() => null);
    const facility = await loadFacility();
    const preliminary =
      v.order.status !== 'COMPLETED' || v.results.some((r) => r.status !== 'VERIFIED');
    // Print each ordered test/panel as its own block: the display
    // name is the heading, then its component values in a table.
    const blocks: string[] = [];
    for (const item of [...v.items].sort((a, b) => a.sort_order - b.sort_order)) {
      const itemTest = tests.find((t) => t.id === item.test_id);
      let components: { id: string; display_name: string; unit: string | null; ref_low: number | null; ref_high: number | null; ref_text: string | null }[] = [];
      if (itemTest?.is_panel) {
        try {
          const detail = await getLabTest(item.test_id);
          components = detail.components.map((c) => ({
            id: c.id,
            display_name: c.display_name,
            unit: c.unit,
            ref_low: c.ref_low,
            ref_high: c.ref_high,
            ref_text: c.ref_text,
          }));
        } catch {
          components = [];
        }
      } else {
        const t = v.tests.find((x) => x.id === item.test_id);
        if (t) components = [{ id: t.id, display_name: t.display_name, unit: t.unit, ref_low: t.ref_low, ref_high: t.ref_high, ref_text: t.ref_text }];
      }
      // Reference column only when a ref was actually given for this block;
      // a row without one prints blank, never a dash placeholder.
      const refOf = (t: (typeof components)[number]) => {
        const entered = v.results.filter((r) => r.component_test_id === t.id).sort((a, b) => b.created_at.localeCompare(a.created_at))[0];
        const refLow = entered?.ref_low_snapshot ?? t.ref_low;
        const refHigh = entered?.ref_high_snapshot ?? t.ref_high;
        if (refLow != null && refHigh != null) return `${refLow}–${refHigh}`;
        if (refLow != null) return `≥ ${refLow}`;
        if (refHigh != null) return `≤ ${refHigh}`;
        return entered?.ref_text_snapshot ?? t.ref_text ?? '';
      };
      const hasRef = components.some((t) => refOf(t) !== '');
      const hasFlag = components.some((t) => {
        const entered = v.results.filter((r) => r.component_test_id === t.id).sort((a, b) => b.created_at.localeCompare(a.created_at))[0];
        return !!entered?.flag_label;
      });
      const compRows = components
        .map((t) => {
          const entered = v.results.filter((r) => r.component_test_id === t.id).sort((a, b) => b.created_at.localeCompare(a.created_at))[0];
          const value = entered ? formatResult(entered) : 'Not entered';
          const flag = entered
            ? `<span class="${entered.flag === 'HH' || entered.flag === 'LL' ? 'flag-critical' : ['H', 'L', 'A'].includes(entered.flag) ? 'flag-abnormal' : ''}">${escapeHtml(entered.flag_label)}</span>`
            : '';
          const rowClass =
            entered && ['HH', 'LL'].includes(entered.flag)
              ? ' class="row-critical"'
              : entered && ['H', 'L', 'A'].includes(entered.flag)
                ? ' class="row-abnormal"'
                : '';
          return `<tr${rowClass}><td><strong>${escapeHtml(t.display_name)}</strong>${t.unit ? ` <span class="muted">(${escapeHtml(t.unit)})</span>` : ''}</td><td class="mono">${escapeHtml(value)}</td>${hasRef ? `<td class="mono">${escapeHtml(refOf(t))}</td>` : ''}${hasFlag ? `<td>${flag}</td>` : ''}</tr>`;
        })
        .join('');
      const itemComment = itemTest?.plain_explanation;
      blocks.push(
        `<h3 class="section">${escapeHtml(item.display_name_snapshot)}</h3>` +
        (itemComment ? `<p class="muted" style="margin:0 0 4px;">${escapeHtml(itemComment)}</p>` : '') +
        `<table class="report"><thead><tr><th>Test</th><th>Result</th>${hasRef ? '<th>Reference</th>' : ''}${hasFlag ? '<th>Flag</th>' : ''}</tr></thead><tbody>${compRows || `<tr><td colspan="${2 + (hasRef ? 1 : 0) + (hasFlag ? 1 : 0)}" class="muted">No components</td></tr>`}</tbody></table>`,
      );
    }
    const rows = blocks.join('');
    const samples = v.samples.length
      ? v.samples.map((s) => `${escapeHtml(s.accession_number)} · ${escapeHtml(s.specimen_type)}${s.tube_type ? ` · ${escapeHtml(s.tube_type)}` : ''} · ${escapeHtml(s.status)}`).join('<br>')
      : '—';
    const verifiedLine = v.order.verified_at
      ? `Verified ${paperDate(v.order.verified_at)}${v.verified_by_name ? ` by ${escapeHtml(v.verified_by_name)}` : ''}${v.order.critical_notified_to ? ` · Critical notified to ${escapeHtml(v.order.critical_notified_to)}` : ''}`
      : 'Not yet verified';
    const body =
      letterhead(`Order ${v.order.order_number}`, facility) +
      `<div style="display:flex;align-items:center;gap:16px;"><div class="doc-title" style="margin-bottom:2px;">Laboratory &amp; Imaging Result</div><span style="margin-left:auto;">${preliminary ? '' : '<span class="stamp">FINAL</span>'}</span></div>` +
      `<p class="doc-sub">${preliminary ? 'Preliminary — not yet verified' : 'Final verified result'}</p>` +
      metaStrip([
        ['Patient', v.patient_name],
        ['Age / Sex', patient ? [patientAge(patient.date_of_birth, patient.dob_estimated), patient.sex].filter(Boolean).join(' · ') : ''],
        ['Phone', patient?.phone ?? ''],
        ['Blood group', patient?.blood_group ?? '', false, true],
        ['Order', v.order.order_number, true],
        ['Ordered', { html: paperDate(v.order.created_at) }],
        ['Priority', v.order.priority],
        ['Reason', v.order.reason ?? '', false, true],
      ]) +
      `<h3 class="section">Results</h3>
       ${rows}
       ${v.samples.length ? `<h3 class="section">${isImaging ? 'Study' : 'Samples'}</h3><p style="margin:0;">${samples}</p>` : ''}
       <div class="footer"><span>${escapeHtml(verifiedLine)}</span></div>`;
    printTitle = `Lab result ${v.order.order_number}`;
    printBody = body;
    printWatermark = preliminary ? 'PRELIMINARY' : '';
    printFacility = facility;
    printOpen = true;
  }
</script>

{#if !(labTab === 'worklist' && view)}
  <div class="mb-4 flex flex-wrap items-center gap-3">
    <div>
      <h3 class="font-semibold">Orders worklist</h3>
      <p class="muted text-sm">Pick an order to record its sample, enter results and verify.</p>
    </div>
    <Button variant="primary" class="ml-auto min-h-11" onclick={() => (newOrderOpen = true)}><Plus size={14} aria-hidden="true" /> New order</Button>
  </div>
{/if}


{#snippet labSamplesPanel()}
{#if view}
        <p class="label mt-3">{isImaging ? 'Study' : 'Samples'}</p>
        {#if view.samples.length}
          <ul class="text-sm">{#each view.samples as s (s.id)}<li>{s.accession_number} · {s.specimen_type}{#if s.tube_type} · {s.tube_type}{/if} · {s.status}</li>{/each}</ul>
        {/if}
        {#if view.samples.length && !sampleFormOpen}
          <Button class="mt-2 min-h-10" onclick={() => (sampleFormOpen = true)}>Record another {isImaging ? 'study' : 'sample'}</Button>
        {:else}
        <form class="mt-2 grid grid-cols-1 @md:grid-cols-3 gap-2" onsubmit={submitSample}>
          <Field label={isImaging ? 'Modality' : 'Specimen'} forId="la-specimen-2"><input id="la-specimen-2" class="input cell-input" list="la-specimen-list" bind:value={sample.specimen_type} /></Field>
          <datalist id="la-specimen-list">{#each specimenOptions as s (s)}<option value={s}></option>{/each}</datalist>
          {#if !isImaging}
            <Field label="Tube">
              <Select ariaLabel="Tube type" allowEmpty class="cell-input" bind:value={sample.tube_type} placeholder="— select —" options={[{ value: '', label: '— select —' }, ...TUBE_TYPES.map((v) => ({ value: v, label: v }))]} />
              {#if sample.tube_type === 'Other'}
                <input class="input cell-input mt-1" aria-label="Other tube type" bind:value={sampleOtherTube} placeholder="e.g. Heparin - Green Top" />
              {/if}
            </Field>
          {/if}
          <Field label="Condition">
            <Select ariaLabel="Condition" class="cell-input" bind:value={sample.condition} options={['ACCEPTABLE', 'REJECTED'].map((v) => ({ value: v, label: v }))} />
          </Field>
          <div><Button type="submit" class="min-h-11" loading={savingSample}><TestTubeDiagonal size={14} aria-hidden="true" /> {savingSample ? 'Recording…' : isImaging ? 'Mark study performed' : 'Record sample'}</Button></div>
        </form>
        {/if}

{/if}
{/snippet}

{#snippet labResultsPanel()}
{#if view}
        {@const locked = view.order.status === 'COMPLETED' || view.order.status === 'CANCELLED'}
        {#if !activeSample && !locked}
          <p class="mb-2 flex flex-wrap items-center gap-2 text-sm">
            <span class="font-semibold text-warning">{isImaging ? 'No study recorded yet.' : 'No acceptable sample recorded yet.'}</span>
            <span class="muted">Record the sample first — results attach to it and entry unlocks.</span>
            <Button class="min-h-10" onclick={() => scrollToStep('sample')}>{isImaging ? 'Record study' : 'Record sample'}</Button>
          </p>
        {/if}
        {#if isImaging}<p class="muted mb-2 text-xs">Write the imaging report in the Result column (findings + conclusion).</p>{/if}
        {#each view.items as it (it.id)}
          {@const itemComment = tests.find((x) => x.id === it.test_id)?.plain_explanation}
          {#if itemComment}<p class="mb-1 text-sm"><span class="font-semibold">{it.display_name_snapshot}:</span> <span class="muted">{itemComment}</span></p>{/if}
        {/each}

        {#if view.tests.length}
          <div>
            <table class="tbl tbl-entry">
              <thead>
                <tr>
                  <th scope="col">Test</th>
                  <th scope="col">Result</th>
                  <th scope="col">Flag / status</th>
                  <th scope="col"><span class="sr-only">Actions</span></th>
                </tr>
              </thead>
              <tbody>
                {#each view.tests as t (t.id)}
                  {@const entered = latestResult(t.id)}
                  {@const flag = liveFlag(t)}
                  {@const invalidNum = t.value_type === 'NUMERIC' && String(resultValues[t.id] ?? '').trim() !== '' && Number.isNaN(Number(resultValues[t.id]))}
                  <tr>
                    <td>
                      <span class="font-semibold">{t.display_name}</span>
                      {#if t.unit}<span class="muted"> ({t.unit})</span>{/if}
                      {#if t.ref_low != null || t.ref_high != null || t.ref_text}
                        <span class="muted block font-mono text-xs">Ref {#if t.ref_low != null || t.ref_high != null}{t.ref_low ?? '—'}–{t.ref_high ?? '—'}{:else}{t.ref_text}{/if}</span>
                      {/if}
                      {#if t.plain_explanation}<span class="muted block text-xs italic">{t.plain_explanation}</span>{/if}
                    </td>
                    <td>
                      {#if t.value_type === 'NUMERIC'}
                        <input
                          id={`la-result-${t.id}`}
                          class="input cell-input font-mono w-44 text-right"
                          type="text"
                          inputmode="decimal"
                          placeholder={t.unit ? `e.g. 12.5 ${t.unit}` : 'e.g. 12.5'}
                          aria-label={`Result for ${t.display_name}`}
                          aria-invalid={invalidNum || undefined}
                          disabled={locked || savingResults || !activeSample}
                          bind:value={resultValues[t.id]}
                          onkeydown={(e) => onResultKeydown(e, t)}
                          onfocus={(e) => e.currentTarget.select()}
                          onblur={() => void commitIfChanged(t)}
                        />
                        {#if invalidNum}<p class="mt-1 text-xs font-semibold text-danger">Numbers only</p>{/if}
                      {:else if t.value_type === 'CODED' && t.allowed_values.length === 1}
                        <!-- Single-choice tests (e.g. CBC -> Done): one tick enters
                             and saves the only possible result, no dropdown/detail. -->
                        <label class="flex min-h-11 cursor-pointer items-center gap-3 px-1 text-[15px]">
                          <input
                            id={`la-result-${t.id}`}
                            class="h-5 w-5 shrink-0"
                            type="checkbox"
                            disabled={locked || savingResults || !activeSample}
                            checked={resultValues[t.id] === t.allowed_values[0]}
                            onchange={(e) => { resultValues[t.id] = e.currentTarget.checked ? t.allowed_values[0] : ''; if (e.currentTarget.checked) void saveOne(t); }}
                          />
                          {t.allowed_values[0]}
                        </label>
                      {:else if t.value_type === 'CODED' && t.allowed_values.length}
                        <div class="space-y-2">
                          <Select ariaLabel={`Result for ${t.display_name}`} allowEmpty class="cell-input w-52" disabled={!activeSample || locked} bind:value={resultValues[t.id]} placeholder="— select —" options={[{ value: '', label: '— select —' }, ...t.allowed_values.map((v) => ({ value: v, label: v }))]} />
                          <input
                            id={`la-detail-${t.id}`}
                            class="input cell-input w-52 font-mono"
                            type="text"
                            placeholder="Detail e.g. 2-3 mps (optional)"
                            aria-label={`Result detail for ${t.display_name}`}
                            disabled={locked || savingResults || !activeSample}
                            bind:value={resultDetails[t.id]}
                            onkeydown={(e) => onResultKeydown(e, t)}
                            onfocus={(e) => e.currentTarget.select()}
                            onblur={() => void commitIfChanged(t)}
                          />
                          {#if t.quick_comments?.length}
                            <div class="flex max-w-72 flex-wrap gap-2">
                              {#each t.quick_comments as qc (qc)}
                                <button type="button" class="inline-flex min-h-9 items-center rounded-full border border-border px-3 text-xs hover:bg-surface2" disabled={locked || !activeSample} onclick={() => { const cur = String(resultDetails[t.id] ?? '').trim(); resultDetails[t.id] = cur && !cur.includes(qc) ? `${cur} ${qc}` : qc; }}>{qc}</button>
                              {/each}
                            </div>
                          {/if}
                        </div>
                      {:else}
                        <!-- Free-text tests (all custom Words tests): type
                             anything; quick phrases are optional inserts. -->
                        <div class="space-y-2">
                          <input
                            id={`la-result-${t.id}`}
                            class="input cell-input w-52 font-mono"
                            placeholder="Type result…"
                            aria-label={`Result for ${t.display_name}`}
                            disabled={locked || savingResults || !activeSample}
                            bind:value={resultValues[t.id]}
                            onkeydown={(e) => onResultKeydown(e, t)}
                            onfocus={(e) => e.currentTarget.select()}
                            onblur={() => void commitIfChanged(t)}
                          />
                          {#if t.quick_comments?.length}
                            <div class="flex max-w-72 flex-wrap gap-2">
                              {#each t.quick_comments as qc (qc)}
                                <button type="button" class="inline-flex min-h-9 items-center rounded-full border border-border px-3 text-xs hover:bg-surface2" disabled={locked || !activeSample} onclick={() => { const cur = String(resultValues[t.id] ?? '').trim(); resultValues[t.id] = cur && !cur.includes(qc) ? `${cur} ${qc}` : qc; }}>{qc}</button>
                              {/each}
                            </div>
                          {/if}
                        </div>
                      {/if}
                      {#if flag}
                        <span class={`mt-1 block h-1 w-full rounded ${flag.bar}`} aria-hidden="true"></span>
                      {/if}
                    </td>
                    <td>
                      <span class="flex flex-col items-start gap-1">
                        {#if flag}
                          <Badge variant={flag.variant}>{flag.label}</Badge>
                        {:else if entered?.flag_label}
                          <Badge variant={badgeVariant(entered.flag)}>{entered.flag_label}</Badge>
                        {:else if !entered}
                          <span class="muted">—</span>
                        {/if}
                        {#if entered}
                          <Badge variant={badgeVariant(entered.status)}>{entered.status}</Badge>
                        {:else}
                          <span class="muted text-xs">Not entered</span>
                        {/if}
                      </span>
                    </td>
                    <td class="whitespace-nowrap">
                      {#if entered}
                        <Button
                          class="min-h-10"
                          variant="ghost"
                          onclick={() => {
                            amend = { result_id: entered.id, reason: '', value_numeric: '', value_text: entered.value_text ?? '', value_code: entered.value_code ?? '' };
                            amendOpenFor = amendOpenFor === entered.id ? null : entered.id;
                          }}
                        >
                          Amend
                        </Button>
                      {/if}
                    </td>
                  </tr>
                  {#if entered && amendOpenFor === entered.id}
                    <tr>
                      <td colspan={4} class="bg-accent-soft">
                        <form onsubmit={submitAmend} class="space-y-2">
                          <p class="label">Amend {entered.display_name_snapshot} (creates a new row)</p>
                          <p class="muted text-sm">
                            Current: <strong>{formatResult(entered)}</strong>{#if entered.flag_label} ({entered.flag_label}){/if}
                          </p>
                          <div class="grid grid-cols-1 @sm:grid-cols-2 gap-2">
                            <Field label="Reason" forId={`la-reason-${entered.id}`} required><input id={`la-reason-${entered.id}`} class="input" required bind:value={amend.reason} /></Field>
                            {#if t.value_type === 'NUMERIC'}
                              <Field label="New numeric" forId={`la-new-numeric-${entered.id}`} required><input id={`la-new-numeric-${entered.id}`} class="input font-mono" type="text" inputmode="decimal" required bind:value={amend.value_numeric} /></Field>
                            {:else if t.value_type === 'CODED' && t.allowed_values.length}
                              <Field label="New result" required>
                                <Select ariaLabel={`Amended result for ${t.display_name}`} allowEmpty bind:value={amend.value_code} placeholder="— select —" options={[{ value: '', label: '— select —' }, ...t.allowed_values.map((v) => ({ value: v, label: v }))]} />
                              </Field>
                              <Field label="Detail (optional)" forId={`la-new-detail-${entered.id}`} hint="e.g. 2-3 mps, Pf trophozoites"><input id={`la-new-detail-${entered.id}`} class="input font-mono" bind:value={amend.value_text} /></Field>
                            {:else}
                              <Field label="New text" forId={`la-new-text-${entered.id}`} required><input id={`la-new-text-${entered.id}`} class="input font-mono" required bind:value={amend.value_text} /></Field>
                            {/if}
                          </div>
                          <div class="flex gap-2">
                            <Button type="submit"><Check size={14} aria-hidden="true" /> Save amendment</Button>
                            <Button type="button" onclick={() => (amendOpenFor = null)}>Cancel</Button>
                          </div>
                        </form>
                      </td>
                    </tr>
                  {/if}
                {/each}
              </tbody>
            </table>
          </div>

        {:else}
          <p class="muted text-sm">No components on this order.</p>
        {/if}
{/if}
{/snippet}

{#snippet labSummaryPanel()}
{#if view}
        <p class="label mt-3">Items</p>
        <ul class="text-sm">{#each view.items as it (it.id)}<li>{it.display_name_snapshot} — {ugx(it.price_snapshot)}</li>{/each}</ul>
        {#if orderTotal === 0}<p class="mt-1 text-sm font-semibold text-warning">Total UGX 0 — no prices set for these tests, so nothing will be charged. Set prices in Catalogue &amp; prices.</p>{/if}

        <form class="mt-3 grid grid-cols-1 @sm:grid-cols-2 gap-2 border-t pt-3 border-border" onsubmit={requestVerify}>
          <Field label="Verify comment" forId="la-verify-comment"><input id="la-verify-comment" class="input cell-input" bind:value={verify.comment} /></Field>
          <Field label="Critical notified to (if HH/LL)" forId="la-critical-notified-to-if-hh-ll" required={hasCritical} hint={hasCritical ? 'Critical value present — who was notified is required' : undefined}><input id="la-critical-notified-to-if-hh-ll" class="input cell-input" bind:value={verify.critical_notified_to} /></Field>
          <div><Button variant="primary" class="min-h-11" type="submit" loading={savingVerify}>Verify order & charge</Button></div>
        </form>

{/if}
{/snippet}

{#snippet worklistPanel()}
  {#if view}
    <section class="card scroll-mt-2" bind:this={detailEl}>
      <div class="sticky top-0 z-10 -mx-4 -mt-4 mb-3 flex flex-wrap items-center gap-2 border-b border-border bg-surface px-4 pt-4 pb-3">
        <Button class="min-h-11" onclick={backToOrders}><ArrowLeft size={14} aria-hidden="true" /> Orders</Button>
        <h3 class="font-semibold">
          {view.patient_name} <span class="muted text-sm font-normal">{view.order.order_number} · {view.patient_number}</span>
        </h3>
        <span class="ml-auto flex items-center gap-2">
          {#if view.order.status === 'ORDERED' && !view.samples.length}
            <Button class="min-h-10" variant="danger" onclick={() => { cancelReason = ''; cancelOrderOpen = true; }}>Cancel order</Button>
          {/if}
          <Button class="min-h-10" onclick={() => void printLabResult()}><Printer size={14} aria-hidden="true" /> Print</Button>
          <Badge variant={badgeVariant(view.order.status)}>{view.order.status}</Badge>
          <span class="muted hidden text-sm sm:inline">Priority {view.order.priority}</span>
        </span>
      </div>
      {#if view.order.status === 'CANCELLED'}
        <p class="mb-3 text-sm font-semibold text-danger">This order was cancelled.</p>
      {:else}
        <ol class="mb-3 flex flex-wrap items-center gap-2" aria-label="Order steps">
          {#each stepDefs as step, i (step.key)}
            <li>
              <button
                type="button"
                aria-current={i === currentStep ? 'step' : undefined}
                class="inline-flex min-h-11 items-center gap-1.5 rounded-full border px-4 text-sm {i === currentStep
                  ? 'border-transparent bg-accent font-semibold text-accent-ink'
                  : step.done
                    ? 'border-border bg-accent-soft font-semibold text-accent-ink-text'
                    : 'border-border text-muted'}"
                onclick={() => scrollToStep(step.key)}
              >
                {step.done ? '✓ ' : ''}{i + 1}. {step.label}{#if step.key === 'results'} ({enteredCount}/{view.tests.length}){/if}
              </button>
            </li>
          {/each}
        </ol>
      {/if}
      {#if view.order.encounter_id && visitBill}
        <p class="mb-3 text-sm">
          Visit bill {visitBill.invoice.invoice_number} · Balance <strong>{ugx(visitBill.balance)}</strong>
          {#if visitBill.balance === 0}· Paid ✓{:else if visitBill.invoice.billing_account_id}· Account{:else}· awaiting cashier collection{/if}
        </p>
        {#if visitBill.balance > 0 && !visitBill.invoice.billing_account_id && modeQuery.data?.billing_mode !== 'checkout' && view.order.status === 'ORDERED' && !activeSample}
          <p class="mb-3 flex items-center gap-2 rounded-lg border border-warning bg-accent-soft px-3 py-2 text-sm font-semibold text-warning" role="alert">
            <TriangleAlert size={16} class="shrink-0" aria-hidden="true" />
            Awaiting cashier payment ({ugx(visitBill.balance)}) before sample collection — confirm with Reception/Billing unless urgent.
          </p>
        {/if}
      {/if}
      {#if view.order.status === 'COMPLETED' && !view.order.charged_at && view.order.encounter_id}
        <p class="mb-3 rounded-lg border border-warning bg-accent-soft px-3 py-2 text-sm font-semibold text-warning">
          Verified but no charge on the visit bill yet — open Billing to post it, or arrange with the cashier.
        </p>
      {/if}
      <section id="la-sec-sample" class="scroll-mt-24 border-t border-border pt-1">
        <h4 class="font-semibold">1 · {isImaging ? 'Study' : 'Sample'}{#if activeSample} ✓{/if}</h4>
        {@render labSamplesPanel()}
      </section>
      <section id="la-sec-results" class="scroll-mt-24 border-t border-border pt-3">
        <h4 class="font-semibold">2 · {isImaging ? 'Report' : 'Results'} — {enteredCount} of {view.tests.length} entered</h4>
        {@render labResultsPanel()}
      </section>
      <section id="la-sec-verify" class="scroll-mt-24 border-t border-border pt-3">
        <h4 class="font-semibold">3 · Verify</h4>
        {@render labSummaryPanel()}
      </section>
      <div class="sticky bottom-0 z-10 -mx-4 mt-4 flex flex-wrap items-center gap-2 border-t border-border bg-surface px-4 py-3">
        {#if view.order.status === 'COMPLETED'}
          <span class="text-sm"><strong>Verified ✓</strong> <span class="muted">· {orderTotal > 0 ? `charged ${ugx(orderTotal)} to the visit bill` : 'nothing charged (UGX 0)'}</span></span>
          <Button variant="primary" class="ml-auto min-h-11" onclick={() => void printLabResult()}><Printer size={14} aria-hidden="true" /> Print result</Button>
        {:else if view.order.status === 'CANCELLED'}
          <span class="text-sm font-semibold text-danger">This order was cancelled.</span>
        {:else if !activeSample}
          <span class="text-sm"><strong>Step 1:</strong> <span class="muted">record the {isImaging ? 'study' : 'sample'} to unlock result entry.</span></span>
          <Button variant="primary" class="ml-auto min-h-11" onclick={() => { scrollToStep('sample'); requestAnimationFrame(() => document.getElementById('la-specimen-2')?.focus()); }}>
            <TestTubeDiagonal size={14} aria-hidden="true" /> {isImaging ? 'Record study' : 'Record sample'}
          </Button>
        {:else if typedCount > 0}
          <span class="text-sm"><strong>{enteredCount} of {view.tests.length} entered</strong> <span class="muted">· {typedCount} typed, not saved</span></span>
          <Button variant="primary" class="ml-auto min-h-11" loading={savingResults} onclick={() => void saveAllEntered()}>
            <FlaskConical size={14} aria-hidden="true" /> Save entered values
          </Button>
        {:else if enteredCount < view.tests.length}
          <span class="text-sm"><strong>{enteredCount} of {view.tests.length} entered</strong> <span class="muted">· Enter/Tab in a field saves it and moves on.</span></span>
          <Button variant="primary" class="ml-auto min-h-11" onclick={() => { scrollToStep('results'); focusNextUnentered(); }}>
            <FlaskConical size={14} aria-hidden="true" /> Continue entering results
          </Button>
        {:else}
          <span class="text-sm"><strong>All {view.tests.length} results in ✓</strong> <span class="muted">· next: verify &amp; charge.</span></span>
          <Button variant="primary" class="ml-auto min-h-11" loading={savingVerify} onclick={() => requestVerify()}>
            Verify order &amp; charge
          </Button>
        {/if}
      </div>
    </section>
  {:else}
    <section class="card" bind:this={ordersEl}>
      <div class="mb-3 flex flex-wrap items-center gap-2">
        <h3 class="font-semibold">Orders</h3>
        <span class="muted text-sm">{filteredOrders.length} shown</span>
        <SearchInput cell class="ml-auto w-full sm:w-64" placeholder="Search patient or order no…" aria-label="Search orders" clearLabel="Clear order search" bind:value={orderSearch} />
      </div>
      <div class="mb-3 flex flex-wrap gap-2" role="group" aria-label="Filter orders by status">
        {#each STATUS_FILTERS as f (f.value)}
          <Button class="min-h-11" variant={statusFilter === f.value ? 'primary' : 'secondary'} pressed={statusFilter === f.value} onclick={() => (statusFilter = f.value)}>
            {f.label} · {statusCounts[f.value as keyof typeof statusCounts]}
          </Button>
        {/each}
      </div>
      <div class="flex flex-col gap-2" aria-label="Lab orders">
        {#each filteredOrders as o (o.order.id)}
          <button
            type="button"
            class="btn min-h-[60px] w-full justify-start gap-3 px-4 py-2 text-left"
            onclick={() => openOrder(o.order.id)}
          >
            <span class="min-w-0 flex-1 leading-tight">
              <span class="block truncate text-[15px] font-semibold" title={`${o.order.order_number} · ${o.patient_number}`}>{o.patient_name}</span>
              <span class="block truncate font-mono text-xs opacity-75">{o.order.order_number} · {o.patient_number}</span>
            </span>
            <span class="muted hidden shrink-0 text-xs md:inline">{o.result_count}/{o.item_count} results · Priority {o.order.priority}</span>
            {#if o.has_billing_account}
              <Badge variant="neutral" class="shrink-0">Account</Badge>
            {:else if (o.invoice_balance ?? 0) > 0}
              <Badge variant="warning" class="shrink-0">Unpaid · {ugx(o.invoice_balance!)}</Badge>
            {:else if o.invoice_status === 'PAID'}
              <Badge variant="success" class="shrink-0">Paid</Badge>
            {/if}
            <Badge variant={badgeVariant(o.order.status)} class="shrink-0">{o.order.status}</Badge>
          </button>
        {/each}
        {#if ordersQuery.isLoading}
          <p class="muted py-6 text-center text-sm">Loading orders…</p>
        {:else if !filteredOrders.length}
          <div class="flex flex-col items-center gap-3 py-10 text-center">
            <FlaskConical size={28} class="muted" aria-hidden="true" />
            <p class="muted text-sm">No orders match.</p>
            {#if !orders.length}<Button variant="primary" class="min-h-11" onclick={() => (newOrderOpen = true)}><Plus size={14} aria-hidden="true" /> New order</Button>{/if}
          </div>
        {/if}
      </div>
    </section>
  {/if}
{/snippet}

{#snippet patientResultsPanel()}
    <section class="card">
      <h4 class="mb-2 font-semibold">Patient results & trend</h4>
      {#if store.patient}
        {#if patientResultsQuery.isLoading}
          <p class="muted mb-2 text-sm">Loading results for {store.patient.first_name} {store.patient.last_name}…</p>
        {:else if patientResults.length}
          <div class="table-wrap">
          <table class="tbl">
            <thead><tr><th>Test</th><th>Value</th><th>Flag / status</th><th>Date</th></tr></thead>
            <tbody>
              {#each patientResults as r (r.id)}
                <tr><td>{r.display_name_snapshot}</td><td class="font-mono">{formatResult(r)}</td>
                <td><Badge variant={badgeVariant(r.flag)}>{r.flag_label}</Badge> <span class="muted text-xs">{r.status}</span></td>
                <td>{fmtDate(r.created_at)}</td></tr>
              {/each}
            </tbody>
          </table>
          </div>
        {:else}
          <p class="muted mb-2 text-sm">No lab results yet for {store.patient.first_name} {store.patient.last_name}.</p>
        {/if}
        <div class="mt-3 flex items-end gap-2">
          <Field label="Trend by test" class="flex-1">
            <CommandPicker
              options={trendOptions}
              bind:value={trendTestId}
              allowEmpty
              inputId="la-trend-test"
              placeholder="Search test…"
              ariaLabel="Trend by test"
              emptyText="No tests match your search."
            />
          </Field>
        </div>
        {#if trendQuery.isLoading && trendTestId}
          <p class="muted mt-2 text-sm">Loading trend…</p>
        {:else if trend.length}
          <div class="table-wrap mt-2">
            <table class="tbl">
              <thead><tr><th>Date</th><th>Value</th><th>Flag</th></tr></thead>
              <tbody>{#each trend as r (r.id)}<tr><td>{fmtDate(r.created_at)}</td><td>{formatResult(r)}</td><td>{r.flag_label}</td></tr>{/each}</tbody>
            </table>
          </div>
        {/if}
      {:else}
        <PatientPicker onselect={(pt) => { selectPatient(pt); void loadPatientResults(); }} onclear={() => selectPatient(null)} />
      {/if}    </section>
{/snippet}

{#snippet cataloguePanel()}
    <section class="card">
      <div class="flex flex-wrap items-start gap-2">
        <div class="min-w-0 flex-1">
          <h4 class="mb-1 font-semibold">Lab & imaging prices</h4>
          <p class="muted mb-2 text-xs">Changes apply to future orders. Panels priced UGX 0 charge the sum of their components. Use Edit to fix a test's name, type, ranges or panel values; Archive hides it from ordering — past orders/results stay intact, and archived tests can be restored.</p>
        </div>
        <Button variant="primary" class="min-h-11" onclick={() => (addTestOpen = true)}><Plus size={14} aria-hidden="true" /> Add test</Button>
      </div>
      <div class="mb-2 flex flex-wrap items-center gap-2">
        <input class="input cell-input min-w-52 flex-1" type="text" placeholder="Search tests…" aria-label="Search tests to price" bind:value={priceQuery} />
        <SegmentedControl ariaLabel="Catalogue segment" bind:value={catalogueFilter} options={[{ value: 'active', label: 'Active' }, { value: 'archived', label: 'Archived' }]} />
      </div>
      <div class="table-wrap">
        <table class="tbl tbl-entry">
          <thead>
            <tr>
              <th scope="col">Test</th>
              <th scope="col">Current</th>
              <th scope="col">New price (UGX)</th>
              <th scope="col">Status</th>
              <th scope="col"><span class="sr-only">Actions</span></th>
            </tr>
          </thead>
          <tbody>
            {#each priceMatches as t (t.id)}
              {@const draft = priceDrafts[t.id]}
              {@const changed = priceChanged(t)}
              {@const invalid = priceInvalid(t)}
              <tr class={changed ? 'bg-accent-soft' : ''}>
                <td>
                  <span class="font-semibold">{t.display_name}</span>{#if !t.is_active}<span class="muted ml-1 text-xs font-semibold">Archived</span>{/if}<br />
                  <span class="muted text-xs">{t.local_code} · {t.category}{t.is_panel ? ' · panel' : ''}</span>
                </td>
                <td class="font-mono">{ugx(t.price_ugx)}</td>
                <td>
                  <input
                    id={`la-price-${t.id}`}
                    class={`input cell-input w-36 text-right font-mono ${invalid ? 'ring-2 ring-danger' : ''}`}
                    type="text"
                    inputmode="numeric"
                    aria-label={`Price for ${t.display_name}`}
                    aria-invalid={invalid || undefined}
                    disabled={!t.is_active}
                    value={draft ?? String(t.price_ugx)}
                    oninput={(e) => (priceDrafts = { ...priceDrafts, [t.id]: (e.currentTarget as HTMLInputElement).value })}
                    onfocus={(e) => e.currentTarget.select()}
                    onblur={() => { if (changed && !invalid) void saveTestPrice(t); }}
                    onkeydown={(e) => {
                      if (e.key === 'Enter') {
                        e.preventDefault();
                        void savePriceAndAdvance(t);
                      }
                    }}
                  />
                </td>
                <td>
                  {#if invalid}
                    <span class="text-xs font-semibold text-danger">Invalid</span>
                  {:else if changed}
                    <span class="text-xs font-semibold text-warning">Unsaved</span>
                  {:else}
                    <span class="muted">—</span>
                  {/if}
                </td>
                <td class="whitespace-nowrap">
                  {#if t.is_active}
                    <Button class="min-h-10" variant="ghost" onclick={() => void openEditTest(t)}>Edit</Button>
                    <Button class="min-h-10" variant="ghost" onclick={() => { removeTestFor = t; removeTestOpen = true; }}>Archive</Button>
                  {:else}
                    <Button class="min-h-10" onclick={() => void submitRestoreTest(t)}>Restore</Button>
                  {/if}
                </td>
              </tr>
            {/each}
            {#if !priceMatches.length}<tr><td colspan="5" class="muted">No tests match.</td></tr>{/if}
          </tbody>
        </table>
      </div>
      <div class="sticky bottom-0 mt-2 flex flex-wrap items-center gap-2 border-t border-border bg-surface py-2">
        <span class="text-sm">
          <strong>{changedPriceCount} unsaved change{changedPriceCount === 1 ? '' : 's'}</strong>
          {#if anyPriceInvalid}<span class="font-semibold text-danger"> · some values invalid</span>{/if}
        </span>
        <span class="muted ml-auto hidden text-xs sm:inline">Enter in a price saves it and moves to the next test.</span>
        <Button variant="primary" class="min-h-11" disabled={!changedPriceCount || anyPriceInvalid} onclick={() => saveAllPrices()}>
          Save all prices
        </Button>
      </div>
    </section>
{/snippet}

<Tabs
  bind:value={labTab}
  tabs={[
    { value: 'worklist', label: 'Worklist' },
    { value: 'results', label: 'Patient results' },
    { value: 'catalogue', label: 'Catalogue & prices' },
  ]}
  panels={{ worklist: worklistPanel, results: patientResultsPanel, catalogue: cataloguePanel }}
/>

{#snippet orderFooter(requestClose: () => void)}
  <div class="flex justify-end gap-2">
    <Button type="button" class="min-h-11" onclick={requestClose}>Cancel</Button>
    <Button variant="primary" class="min-h-11" type="submit" form="lab-order-form" loading={savingOrder}>{savingOrder ? 'Creating…' : 'Create order'}</Button>
  </div>
{/snippet}

{#snippet addTestFooter(requestClose: () => void)}
  <div class="flex justify-end gap-2">
    <Button type="button" class="min-h-11" onclick={requestClose}>Cancel</Button>
    <Button variant="primary" class="min-h-11" type="submit" form="lab-add-test-form"><Plus size={14} aria-hidden="true" /> Add test</Button>
  </div>
{/snippet}

{#snippet editTestFooter(requestClose: () => void)}
  <div class="flex flex-wrap items-center gap-2">
    <Button variant="danger" class="min-h-11" onclick={() => { if (editFor) { removeTestFor = editFor; editOpen = false; removeTestOpen = true; } }}>Archive test</Button>
    <span class="ml-auto flex gap-2">
      <Button type="button" class="min-h-11" onclick={requestClose}>Cancel</Button>
      <Button variant="primary" class="min-h-11" type="submit" form="lab-edit-test-form" loading={editSaving}>{editSaving ? 'Saving…' : 'Save changes'}</Button>
    </span>
  </div>
{/snippet}

<Dialog bind:open={newOrderOpen} placement="right" dirty={pickedTests.length > 0 || newTestRows.length > 0 || newRowPlaceholder.trim() !== ''} title="New lab / imaging order" footer={orderFooter}>
  <form id="lab-order-form" onsubmit={(e) => { e.preventDefault(); void submitOrder(); }}>
    <PatientPicker onselect={(p) => { selectPatient(p); void loadPatientResults(); }} onclear={() => selectPatient(null)} />
    <div class="mt-2"><EncounterPicker /></div>
  <p class="label mt-3">Tests (search to add)</p>
  <!-- Dynamic test-name rows: each row is a free-text test added by the user. -->
  <div class="space-y-2">
    {#each newTestRows as row (row)}
      <div class="flex items-center gap-2">
        <input
          class="input font-mono flex-1"
          value={row}
          oninput={(e) => {
            const rows = [...newTestRows];
            rows[newTestRows.indexOf(row)] = e.currentTarget.value;
            newTestRows = rows;
          }}
        />
        <Button
          size="sm"
          variant="ghost"
          onclick={() => removeTestRow(row)}
          label="Remove this test name"
        >
          <X size={12} aria-hidden="true" />
        </Button>
      </div>
    {/each}
    <div class="flex items-center gap-2">
      <input
        class="input font-mono flex-1"
        bind:value={newRowPlaceholder}
        placeholder="Type a test name…"
        onkeydown={(e) => {
          if (e.key === 'Enter' && newRowPlaceholder.trim()) {
            e.preventDefault();
            addTestRow();
          }
        }}
      />
      <Button
        variant="ghost"
        size="sm"
        disabled={newRowPlaceholder.trim() === '' || !!newTestCreating}
        onclick={() => addTestRow()}
      >
        Add
      </Button>
    </div>
  </div>
  <div class="mt-3">
    <span class="label">Priority</span>
    <SegmentedControl ariaLabel="Lab priority" size="sm" bind:value={orderPriority} options={[
      { value: 'ROUTINE', label: 'Routine' },
      { value: 'STAT', label: 'Stat' },
      { value: 'URGENT', label: 'Urgent' },
    ]} />
    </div>
    <div class="mt-2">
      <Field label="Reason (optional)" forId="la-order-reason"><input id="la-order-reason" class="input" bind:value={orderReason} placeholder="e.g. fever workup" /></Field>
    </div>
  </form>
</Dialog>

<Dialog bind:open={addTestOpen} placement="right" title="Add test" footer={addTestFooter} dirty={newTest.display_name.trim() !== '' || addParts.length > 0 || partNameInput.trim() !== '' || newCodedValues.trim() !== ''}>
  <form id="lab-add-test-form" class="grid grid-cols-1 gap-2 @sm:grid-cols-2" onsubmit={submitTest}>
    <Field label="Name" forId="la-display-name" required class="@sm:col-span-2"><input id="la-display-name" class="input" required placeholder="e.g. Urinalysis, Hemoglobin, Malaria slide" bind:value={newTest.display_name} /></Field>
    <Field label="Price UGX" forId="la-price-ugx"><input id="la-price-ugx" class="input" type="text" inputmode="numeric" bind:value={newTest.price_ugx} /></Field>
    <Field label="Comment (optional)" forId="la-test-comment" hint="Shown under the test name when lab enters results." class="@sm:col-span-2"><input id="la-test-comment" class="input" placeholder="e.g. Analyse within 2 hours, keep refrigerated" bind:value={newTestComment} /></Field>
    <div class="@sm:col-span-2">
      <p class="label">Is this…</p>
      <div class="grid grid-cols-2 gap-2" role="group" aria-label="Single test or group">
        <button
          type="button"
          aria-pressed={newTest.value_type !== 'PANEL'}
          class="min-h-[64px] rounded-lg border p-3 text-left {newTest.value_type !== 'PANEL' ? 'border-accent bg-accent-soft' : 'border-border'}"
          onclick={() => { if (newTest.value_type === 'PANEL') newTest.value_type = 'NUMERIC'; }}
        >
          <span class="flex items-center gap-2 font-semibold"><FlaskConical size={16} aria-hidden="true" /> One result</span>
          <span class="muted mt-1 block text-xs">Lab types ONE answer (Hb, Malaria slide)</span>
        </button>
        <button
          type="button"
          aria-pressed={newTest.value_type === 'PANEL'}
          class="min-h-[64px] rounded-lg border p-3 text-left {newTest.value_type === 'PANEL' ? 'border-accent bg-accent-soft' : 'border-border'}"
          onclick={() => (newTest.value_type = 'PANEL')}
        >
          <span class="flex items-center gap-2 font-semibold"><Layers size={16} aria-hidden="true" /> Group of results</span>
          <span class="muted mt-1 block text-xs">Many answers, one price (Urinalysis)</span>
        </button>
      </div>
    </div>

    {#if newTest.value_type === 'PANEL'}
      <div class="@sm:col-span-2">
        <p class="label">Start fast (optional)</p>
        <div class="flex flex-wrap gap-2">
          {#each GROUP_TEMPLATES as tpl (tpl.name)}
            <Button class="min-h-11" onclick={() => applyTemplate(tpl)}>{tpl.name}</Button>
          {/each}
        </div>
      </div>
      <div class="@sm:col-span-2">
        <p class="label">What's inside?</p>
        {#if !addParts.length}<p class="muted mb-2 text-sm">No parts yet — tap a template above or add below.</p>{/if}
        <div class="mb-2 space-y-2">
          {#each addParts as part (part.key)}
            <div class="space-y-2 rounded-lg border border-border p-2">
              <div class="flex items-center gap-2">
                <span class="min-w-0 flex-1 font-semibold">{part.name}</span>
                {#if part.existingId}
                  <Badge variant="neutral">{typeLabel(part.valueType)}</Badge>
                {:else}
                  <span class="flex shrink-0 gap-1" role="group" aria-label={`Result type for ${part.name}`}>
                    <button type="button" aria-pressed={part.valueType === 'NUMERIC'} class="min-h-10 min-w-10 rounded border px-2 font-mono text-sm {part.valueType === 'NUMERIC' ? 'border-accent bg-accent text-accent-ink' : 'border-border'}" onclick={() => (addParts = addParts.map((p) => (p.key === part.key ? { ...p, valueType: 'NUMERIC' } : p)))}>123</button>
                    <button type="button" aria-pressed={part.valueType === 'TEXT'} class="min-h-10 min-w-10 rounded border px-2 text-sm {part.valueType === 'TEXT' ? 'border-accent bg-accent text-accent-ink' : 'border-border'}" onclick={() => (addParts = addParts.map((p) => (p.key === part.key ? { ...p, valueType: 'TEXT' } : p)))}>Abc</button>
                    <button type="button" aria-pressed={part.valueType === 'CODED'} class="min-h-10 min-w-12 rounded border px-2 text-sm {part.valueType === 'CODED' ? 'border-accent bg-accent text-accent-ink' : 'border-border'}" onclick={() => (addParts = addParts.map((p) => (p.key === part.key ? { ...p, valueType: 'CODED' } : p)))}>Pick</button>
                  </span>
                {/if}
                <Button variant="ghost" class="min-h-10 shrink-0" label={`Remove ${part.name}`} onclick={() => (addParts = addParts.filter((p) => p.key !== part.key))}><X size={16} aria-hidden="true" /></Button>
              </div>
              {#if !part.existingId && part.valueType === 'NUMERIC'}
                <div class="flex flex-wrap items-center gap-1">
                  {#each UNIT_CHIPS as u (u)}
                    <button type="button" aria-pressed={part.unit === u} class="min-h-9 rounded-full border border-border px-3 text-xs {part.unit === u ? 'border-accent bg-accent text-accent-ink' : ''}" onclick={() => (addParts = addParts.map((p) => (p.key === part.key ? { ...p, unit: u } : p)))}>{u}</button>
                  {/each}
                  <input class="input w-24" value={part.unit} aria-label={`Unit for ${part.name}`} placeholder="Unit" oninput={(e) => (addParts = addParts.map((p) => (p.key === part.key ? { ...p, unit: e.currentTarget.value } : p)))} />
                </div>
                <div class="flex gap-2">
                  <input class="input flex-1 font-mono" type="text" inputmode="decimal" value={part.refLow} aria-label={`Normal from for ${part.name}`} placeholder="Normal from (optional)" oninput={(e) => (addParts = addParts.map((p) => (p.key === part.key ? { ...p, refLow: e.currentTarget.value } : p)))} />
                  <input class="input flex-1 font-mono" type="text" inputmode="decimal" value={part.refHigh} aria-label={`Normal to for ${part.name}`} placeholder="to (optional)" oninput={(e) => (addParts = addParts.map((p) => (p.key === part.key ? { ...p, refHigh: e.currentTarget.value } : p)))} />
                </div>
              {:else if !part.existingId && part.valueType === 'TEXT'}
                <div class="flex flex-wrap gap-1">
                  {#each QUICK_PRESETS as q (q)}
                    <button type="button" aria-pressed={part.quick.includes(q)} class="min-h-9 rounded-full border border-border px-3 text-xs {part.quick.includes(q) ? 'border-accent bg-accent text-accent-ink' : ''}" onclick={() => (addParts = addParts.map((p) => (p.key === part.key ? { ...p, quick: p.quick.includes(q) ? p.quick.filter((x) => x !== q) : [...p.quick, q] } : p)))}>{q}</button>
                  {/each}
                </div>
              {:else if !part.existingId && part.valueType === 'CODED'}
                <textarea class="input" rows="2" value={part.codedText} aria-label={`Choices for ${part.name}`} placeholder={"Choices, one per line\nPositive\nNegative"} oninput={(e) => (addParts = addParts.map((p) => (p.key === part.key ? { ...p, codedText: e.currentTarget.value } : p)))}></textarea>
              {/if}
            </div>
          {/each}
        </div>
        {#if partSuggestions.length}
          <div class="mb-2 flex flex-wrap gap-2">
            {#each partSuggestions as t (t.id)}
              <Button class="min-h-10" onclick={() => addPartFromTest(t)}>{t.display_name} · {typeLabel(t.value_type)}</Button>
            {/each}
          </div>
        {/if}
        <div class="flex gap-2">
          <input
            class="input min-w-0 flex-1"
            bind:value={partNameInput}
            aria-label="Search existing tests or type a new part"
            placeholder="Search existing or type a new part…"
            onkeydown={(e) => { if (e.key === 'Enter') { e.preventDefault(); addTypedPart(); } }}
          />
          <Button class="min-h-11 shrink-0" disabled={partNameInput.trim() === ''} onclick={addTypedPart}>Add part</Button>
        </div>
      </div>
      <div class="@sm:col-span-2">
        <p class="label">Preview — how lab will enter it</p>
        <div class="space-y-1 rounded-lg border border-border bg-surface2 p-3">
          <p class="text-sm font-semibold">{newTest.display_name.trim() || 'Group'} · {ugx(Number(newTest.price_ugx) || 0)} <span class="muted font-normal">(charged once)</span></p>
          {#each addParts as part (part.key)}
            <div class="flex items-center gap-2 text-sm">
              <span class="min-w-0 flex-1 truncate">{part.name}</span>
              {#if part.valueType === 'NUMERIC'}
                <span class="inline-block min-w-28 rounded border border-border bg-surface px-2 py-1 text-right font-mono text-xs">12.5{part.unit ? ` ${part.unit}` : ''}</span>
              {:else if part.valueType === 'CODED'}
                <span class="inline-block min-w-28 rounded border border-border bg-surface px-2 py-1 text-xs">{parseLineList(part.codedText)[0] ?? 'Pick…'}</span>
              {:else}
                <span class="inline-block min-w-28 rounded border border-border bg-surface px-2 py-1 text-xs">Type…</span>
              {/if}
            </div>
          {/each}
          {#if !addParts.length}<p class="muted text-xs">No parts yet.</p>{/if}
        </div>
      </div>
    {:else}
      <div class="@sm:col-span-2">
        <p class="label">How will lab type the answer?</p>
        <div class="grid grid-cols-3 gap-2" role="group" aria-label="Result type">
          <button type="button" aria-pressed={newTest.value_type === 'NUMERIC'} class="min-h-[76px] rounded-lg border p-3 text-center {newTest.value_type === 'NUMERIC' ? 'border-accent bg-accent-soft' : 'border-border'}" onclick={() => (newTest.value_type = 'NUMERIC')}>
            <span class="inline-block rounded border border-border-strong bg-surface2 px-2 py-1 font-mono text-sm">13.5</span>
            <span class="mt-1 block font-semibold">A number</span>
          </button>
          <button type="button" aria-pressed={newTest.value_type === 'TEXT'} class="min-h-[76px] rounded-lg border p-3 text-center {newTest.value_type === 'TEXT' ? 'border-accent bg-accent-soft' : 'border-border'}" onclick={() => (newTest.value_type = 'TEXT')}>
            <span class="inline-block rounded border border-border-strong bg-surface2 px-2 py-1 text-sm">Positive</span>
            <span class="mt-1 block font-semibold">Words</span>
          </button>
          <button type="button" aria-pressed={newTest.value_type === 'CODED'} class="min-h-[76px] rounded-lg border p-3 text-center {newTest.value_type === 'CODED' ? 'border-accent bg-accent-soft' : 'border-border'}" onclick={() => (newTest.value_type = 'CODED')}>
            <span class="inline-block rounded border border-border-strong bg-surface2 px-2 py-1 text-sm">Positive ▾</span>
            <span class="mt-1 block font-semibold">Pick one</span>
          </button>
        </div>
      </div>
      {#if newTest.value_type === 'NUMERIC'}
        <div class="@sm:col-span-2">
          <p class="label">Unit</p>
          <div class="flex flex-wrap gap-1">
            {#each UNIT_CHIPS as u (u)}
              <button type="button" aria-pressed={newTest.unit === u} class="min-h-9 rounded-full border border-border px-3 text-xs {newTest.unit === u ? 'border-accent bg-accent text-accent-ink' : ''}" onclick={() => (newTest.unit = u)}>{u}</button>
            {/each}
            <button type="button" aria-pressed={newTest.unit === ''} class="min-h-9 rounded-full border border-border px-3 text-xs {newTest.unit === '' ? 'border-accent bg-accent text-accent-ink' : ''}" onclick={() => (newTest.unit = '')}>none</button>
          </div>
        </div>
        <Field label="Unit (or type your own)" forId="la-unit" class="@sm:col-span-2"><input id="la-unit" class="input" list="la-unit-list" bind:value={newTest.unit} /></Field>
        <datalist id="la-unit-list">{#each unitOptions as u (u)}<option value={u}></option>{/each}</datalist>
        <Field label="Normal from (optional)" forId="la-ref-low"><input id="la-ref-low" class="input font-mono" type="text" inputmode="decimal" placeholder="Leave blank if unsure" bind:value={newTest.ref_low} /></Field>
        <Field label="Normal to (optional)" forId="la-ref-high"><input id="la-ref-high" class="input font-mono" type="text" inputmode="decimal" placeholder="Leave blank if unsure" bind:value={newTest.ref_high} /></Field>
      {:else if newTest.value_type === 'TEXT'}
        <div class="@sm:col-span-2">
          <p class="label">Quick words lab can tap (optional)</p>
          <div class="flex flex-wrap gap-1">
            {#each QUICK_PRESETS as q (q)}
              <button type="button" aria-pressed={parseLineList(newTestQuick).includes(q)} class="min-h-9 rounded-full border border-border px-3 text-xs {parseLineList(newTestQuick).includes(q) ? 'border-accent bg-accent text-accent-ink' : ''}" onclick={() => (newTestQuick = toggleQuickIn(newTestQuick, q))}>{q}</button>
            {/each}
          </div>
        </div>
        <Field label="Or type your own, one per line" forId="la-quick-phrases" class="@sm:col-span-2">
          <textarea id="la-quick-phrases" class="input" rows="2" bind:value={newTestQuick} placeholder={"Positive\nmps seen\nDone"}></textarea>
        </Field>
      {:else}
        <div class="@sm:col-span-2">
          <p class="label">Choices lab can pick</p>
          <div class="mb-2 flex flex-wrap gap-2">
            <Button class="min-h-10" onclick={() => (newCodedValues = [...new Set([...parseLineList(newCodedValues), 'Positive', 'Negative'])].join('\n'))}>Positive / Negative</Button>
            <Button class="min-h-10" onclick={() => (newCodedValues = [...new Set([...parseLineList(newCodedValues), 'Present', 'Absent'])].join('\n'))}>Present / Absent</Button>
            <Button class="min-h-10" onclick={() => (newCodedValues = [...new Set([...parseLineList(newCodedValues), 'Reactive', 'Non-reactive'])].join('\n'))}>Reactive / Non-reactive</Button>
          </div>
          <textarea id="la-coded-values" class="input" rows="3" aria-label="Choices, one per line" bind:value={newCodedValues} placeholder={"One choice per line\nPositive\nNegative"}></textarea>
          {#if parseLineList(newCodedValues).length}
            <p class="label mt-2">Normal answers (optional — tap)</p>
            <div class="flex flex-wrap gap-1">
              {#each parseLineList(newCodedValues) as opt (opt)}
                <button type="button" aria-pressed={newCodedNormal.includes(opt)} class="min-h-9 rounded-full border border-border px-3 text-xs {newCodedNormal.includes(opt) ? 'border-accent bg-accent text-accent-ink' : ''}" onclick={() => (newCodedNormal = newCodedNormal.includes(opt) ? newCodedNormal.filter((x) => x !== opt) : [...newCodedNormal, opt])}>{opt}</button>
              {/each}
            </div>
          {/if}
        </div>
      {/if}
      <div class="@sm:col-span-2">
        <p class="label">Preview — how lab will enter it</p>
        <div class="flex items-center gap-2 rounded-lg border border-border bg-surface2 p-3 text-sm">
          <span class="min-w-0 flex-1 truncate font-semibold">{newTest.display_name.trim() || 'New test'}</span>
          {#if newTest.value_type === 'NUMERIC'}
            <span class="inline-block min-w-28 rounded border border-border bg-surface px-2 py-1 text-right font-mono text-xs">12.5{newTest.unit ? ` ${newTest.unit}` : ''}</span>
          {:else if newTest.value_type === 'CODED'}
            <span class="inline-block min-w-28 rounded border border-border bg-surface px-2 py-1 text-xs">{parseLineList(newCodedValues)[0] ?? 'Pick…'}</span>
          {:else}
            <span class="inline-block min-w-28 rounded border border-border bg-surface px-2 py-1 text-xs">Type…</span>
          {/if}
          <span class="muted text-xs">{ugx(Number(newTest.price_ugx) || 0)}</span>
        </div>
      </div>
    {/if}

    <div class="@sm:col-span-2">
      <button type="button" class="min-h-11 text-sm font-semibold text-accent-ink-text" aria-expanded={detailsOpen} onclick={() => (detailsOpen = !detailsOpen)}>
        {detailsOpen ? 'Hide details' : 'More details'} (optional): specimen &amp; tube
      </button>
      <datalist id="la-category-list">{#each categoryOptions as c (c)}<option value={c}></option>{/each}</datalist>
      <datalist id="la-custom-specimen-list">{#each specimenOptions as s (s)}<option value={s}></option>{/each}</datalist>
      {#if detailsOpen}
        <div class="mt-2 grid grid-cols-1 gap-2 @sm:grid-cols-2">
          <Field label="Category" forId="la-category"><input id="la-category" class="input" list="la-category-list" bind:value={newTest.category} /></Field>
          <Field label="Specimen" forId="la-specimen"><input id="la-specimen" class="input" list="la-custom-specimen-list" bind:value={newTest.specimen_type} placeholder="Serum, Whole blood…" /></Field>
          <Field label="Tube" class="@sm:col-span-2">
            <Select ariaLabel="Tube type for new test" allowEmpty bind:value={newTest.tube_type} placeholder="— select —" options={[{ value: '', label: '— select —' }, ...TUBE_TYPES.map((v) => ({ value: v, label: v }))]} />
            {#if newTest.tube_type === 'Other'}
              <input class="input mt-1" aria-label="Other tube type for new test" bind:value={newTestOtherTube} placeholder="e.g. Heparin - Green Top" />
            {/if}
          </Field>
        </div>
      {/if}
    </div>
  </form>
</Dialog>

<Dialog bind:open={editOpen} placement="right" title={editFor ? `Edit ${editFor.display_name}` : 'Edit test'} footer={editTestFooter} dirty={editDirty}>
  <form id="lab-edit-test-form" class="grid grid-cols-1 gap-2 @sm:grid-cols-2" onsubmit={submitEditTest}>
    <Field label="Display name" forId="la-edit-display-name" required class="@sm:col-span-2"><input id="la-edit-display-name" class="input" required bind:value={editTest.display_name} /></Field>
    <Field label="Result type" class="@sm:col-span-2" hint="Number = measured value (Hb). Words = staff type the result. Choice = pick from the saved list. Panel = bundle tests ordered together.">
      <SegmentedControl ariaLabel="Result type for edited test" bind:value={editTest.value_type} options={[{ value: 'NUMERIC', label: 'Number' }, { value: 'TEXT', label: 'Words' }, { value: 'CODED', label: 'Choice' }, { value: 'PANEL', label: 'Panel' }]} />
    </Field>
    <Field label="Category" forId="la-edit-category"><input id="la-edit-category" class="input" list="la-category-list" bind:value={editTest.category} /></Field>
    <Field label="Specimen" forId="la-edit-specimen"><input id="la-edit-specimen" class="input" list="la-custom-specimen-list" bind:value={editTest.specimen_type} placeholder="Serum, Whole blood…" /></Field>
    {#if editTest.value_type === 'NUMERIC'}
      <Field label="Unit" forId="la-edit-unit"><input id="la-edit-unit" class="input" list="la-unit-list" bind:value={editTest.unit} /></Field>
    {/if}
    <Field label="Tube">
      <Select ariaLabel="Tube type for edited test" allowEmpty bind:value={editTest.tube_type} placeholder="— select —" options={[{ value: '', label: '— select —' }, ...TUBE_TYPES.map((v) => ({ value: v, label: v }))]} />
      {#if editTest.tube_type === 'Other'}
        <input class="input mt-1" aria-label="Other tube type for edited test" bind:value={editOtherTube} placeholder="e.g. Heparin - Green Top" />
      {/if}
    </Field>
    <Field label="Price UGX" forId="la-edit-price-ugx"><input id="la-edit-price-ugx" class="input" type="text" inputmode="numeric" bind:value={editTest.price_ugx} /></Field>
    <Field label="Comment (optional)" forId="la-edit-comment" hint="Shown under the test name when lab enters results." class="@sm:col-span-2"><input id="la-edit-comment" class="input" placeholder="e.g. Analyse within 2 hours, keep refrigerated" bind:value={editComment} /></Field>
    {#if editTest.value_type === 'NUMERIC'}
      <Field label="Ref low" forId="la-edit-ref-low"><input id="la-edit-ref-low" class="input" type="text" inputmode="decimal" bind:value={editTest.ref_low} /></Field>
      <Field label="Ref high" forId="la-edit-ref-high"><input id="la-edit-ref-high" class="input" type="text" inputmode="decimal" bind:value={editTest.ref_high} /></Field>
    {:else if editTest.value_type === 'PANEL'}
      <div class="@sm:col-span-2">
        <p class="label">What's inside?</p>
        {#if !editParts.length && !editNewParts.length}<p class="muted mb-2 text-sm">No parts yet — add below.</p>{/if}
        <div class="mb-2 space-y-2">
          {#each editParts as part (part.id)}
            <div class="flex min-h-11 items-center gap-2 rounded-lg border border-border px-2">
              <span class="min-w-0 flex-1 font-semibold">{part.name}</span>
              <Button variant="ghost" class="min-h-10 shrink-0" label={`Remove ${part.name}`} onclick={() => (editParts = editParts.filter((p) => p.id !== part.id))}><X size={16} aria-hidden="true" /></Button>
            </div>
          {/each}
          {#each editNewParts as part (part.key)}
            <div class="space-y-2 rounded-lg border border-border p-2">
              <div class="flex items-center gap-2">
                <span class="min-w-0 flex-1 font-semibold">{part.name}</span>
                <span class="flex shrink-0 gap-1" role="group" aria-label={`Result type for ${part.name}`}>
                  <button type="button" aria-pressed={part.valueType === 'NUMERIC'} class="min-h-10 min-w-10 rounded border px-2 font-mono text-sm {part.valueType === 'NUMERIC' ? 'border-accent bg-accent text-accent-ink' : 'border-border'}" onclick={() => (editNewParts = editNewParts.map((p) => (p.key === part.key ? { ...p, valueType: 'NUMERIC' } : p)))}>123</button>
                  <button type="button" aria-pressed={part.valueType === 'TEXT'} class="min-h-10 min-w-10 rounded border px-2 text-sm {part.valueType === 'TEXT' ? 'border-accent bg-accent text-accent-ink' : 'border-border'}" onclick={() => (editNewParts = editNewParts.map((p) => (p.key === part.key ? { ...p, valueType: 'TEXT' } : p)))}>Abc</button>
                  <button type="button" aria-pressed={part.valueType === 'CODED'} class="min-h-10 min-w-12 rounded border px-2 text-sm {part.valueType === 'CODED' ? 'border-accent bg-accent text-accent-ink' : 'border-border'}" onclick={() => (editNewParts = editNewParts.map((p) => (p.key === part.key ? { ...p, valueType: 'CODED' } : p)))}>Pick</button>
                </span>
                <Button variant="ghost" class="min-h-10 shrink-0" label={`Remove ${part.name}`} onclick={() => (editNewParts = editNewParts.filter((p) => p.key !== part.key))}><X size={16} aria-hidden="true" /></Button>
              </div>
              {#if part.valueType === 'NUMERIC'}
                <div class="flex flex-wrap items-center gap-1">
                  {#each UNIT_CHIPS as u (u)}
                    <button type="button" aria-pressed={part.unit === u} class="min-h-9 rounded-full border border-border px-3 text-xs {part.unit === u ? 'border-accent bg-accent text-accent-ink' : ''}" onclick={() => (editNewParts = editNewParts.map((p) => (p.key === part.key ? { ...p, unit: u } : p)))}>{u}</button>
                  {/each}
                  <input class="input w-24" value={part.unit} aria-label={`Unit for ${part.name}`} placeholder="Unit" oninput={(e) => (editNewParts = editNewParts.map((p) => (p.key === part.key ? { ...p, unit: e.currentTarget.value } : p)))} />
                </div>
                <div class="flex gap-2">
                  <input class="input flex-1 font-mono" type="text" inputmode="decimal" value={part.refLow} aria-label={`Normal from for ${part.name}`} placeholder="Normal from (optional)" oninput={(e) => (editNewParts = editNewParts.map((p) => (p.key === part.key ? { ...p, refLow: e.currentTarget.value } : p)))} />
                  <input class="input flex-1 font-mono" type="text" inputmode="decimal" value={part.refHigh} aria-label={`Normal to for ${part.name}`} placeholder="to (optional)" oninput={(e) => (editNewParts = editNewParts.map((p) => (p.key === part.key ? { ...p, refHigh: e.currentTarget.value } : p)))} />
                </div>
              {:else if part.valueType === 'CODED'}
                <textarea class="input" rows="2" value={part.codedText} aria-label={`Choices for ${part.name}`} placeholder={"Choices, one per line\nPositive\nNegative"} oninput={(e) => (editNewParts = editNewParts.map((p) => (p.key === part.key ? { ...p, codedText: e.currentTarget.value } : p)))}></textarea>
              {/if}
            </div>
          {/each}
        </div>
        {#if editPartSuggestions.length}
          <div class="mb-2 flex flex-wrap gap-2">
            {#each editPartSuggestions as t (t.id)}
              <Button class="min-h-10" onclick={() => editAddPartFromTest(t)}>{t.display_name} · {typeLabel(t.value_type)}</Button>
            {/each}
          </div>
        {/if}
        <div class="flex gap-2">
          <input
            class="input min-w-0 flex-1"
            bind:value={editPartNameInput}
            aria-label="Search existing tests or type a new part"
            placeholder="Search existing or type a new part…"
            onkeydown={(e) => { if (e.key === 'Enter') { e.preventDefault(); editAddTypedPart(); } }}
          />
          <Button class="min-h-11 shrink-0" disabled={editPartNameInput.trim() === ''} onclick={editAddTypedPart}>Add part</Button>
        </div>
      </div>
    {:else if editTest.value_type === 'CODED'}
      <Field label="Saved choices" hint="This form does not change the choice list." class="@sm:col-span-2">
        <p class="text-sm">{editCodedAllowed.length ? editCodedAllowed.join(' · ') : '—'}</p>
      </Field>
      <Field label="Quick phrases for detail (optional)" forId="la-edit-quick" hint="One phrase per line — tap-to-insert prompts under the result box." class="@sm:col-span-2">
        <textarea id="la-edit-quick" class="input" rows="2" bind:value={editQuick} placeholder={"2-3 mps\nPf trophozoites"}></textarea>
      </Field>
    {:else}
      <Field label="Quick phrases (optional)" forId="la-edit-quick" hint="One phrase per line — shown under the result box as tap-to-insert prompts. Staff can still type anything instead." class="@sm:col-span-2">
        <textarea id="la-edit-quick" class="input" rows="2" bind:value={editQuick} placeholder={"Positive\nmps seen\nDone"}></textarea>
      </Field>
    {/if}
  </form>
</Dialog>

<PrintPreview bind:open={printOpen} title={printTitle} bodyHtml={printBody} watermark={printWatermark} docKind="lab" facility={printFacility} />

<AlertDialog
  bind:open={removeTestOpen}
  danger
  title="Archive this test?"
  description={removeTestFor ? `Archive ${removeTestFor.display_name} (${removeTestFor.local_code})? It will no longer be offered for new orders. Orders and results already recorded stay intact, and it can be restored from the Archived segment if this was a mistake.` : ''}
  confirmLabel={removingTest ? 'Archiving…' : 'Archive test'}
  onConfirm={() => void submitRemoveTest()}
/>

{#if view}
  <AlertDialog
    bind:open={verifyConfirmOpen}
    title="Verify order & charge?"
    description={`Verify ${view.order.order_number} for ${view.patient_number} ${view.patient_name} and charge ${ugx(orderTotal)} to the invoice?${orderTotal === 0 ? ' No prices are set for these tests, so the charge will be UGX 0.' : ''}${hasCritical ? ` Critical value(s) flagged — notified: ${verify.critical_notified_to}.` : ''}`}
    confirmLabel="Verify & charge"
    onConfirm={() => void submitVerify()}
  />
  <Dialog
    bind:open={cancelOrderOpen}
    title="Cancel lab order?"
    description="This removes the order from the worklist and drops any unpaid lab charge on the visit bill. Recorded samples or results prevent cancellation."
  >
    {#snippet footer(requestClose)}
      <div class="flex justify-end gap-2">
        <Button onclick={requestClose}>Keep order</Button>
        <Button variant="danger" disabled={!cancelReason.trim()} loading={cancellingOrder} onclick={() => void submitCancelOrder()}>Yes, cancel order</Button>
      </div>
    {/snippet}
    <Field label="Reason for cancelling" forId="la-cancel-reason" required>
      <input id="la-cancel-reason" class="input cell-input" required bind:value={cancelReason} placeholder="e.g. ordered for the wrong patient" />
    </Field>
  </Dialog>
{/if}
