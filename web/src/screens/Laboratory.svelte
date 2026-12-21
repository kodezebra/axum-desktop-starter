<script lang="ts">
  import {
    amendLabResult,
    archiveLabTest,
    createLabOrder,
    createLabTest,
    enterLabResult,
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
  import Field from '../lib/components/ui/Field.svelte';
  import EncounterPicker from '../lib/components/EncounterPicker.svelte';
  import CommandPicker, { type CommandOption } from '../lib/components/CommandPicker.svelte';
  import { selectPatient, showToast, store } from '../lib/store.svelte';
  import { ArrowLeft, Check, FlaskConical, Plus, Printer, TestTubeDiagonal, X } from 'lucide-svelte';
  import { escapeHtml, letterhead, loadFacility, metaStrip } from '../lib/printReport';
  import PrintPreview from '../lib/components/PrintPreview.svelte';
  import Badge, { badgeVariant, type BadgeVariant } from '../lib/components/ui/Badge.svelte';
  import SegmentedControl from '../lib/components/ui/SegmentedControl.svelte';
  import Tabs from '../lib/components/ui/Tabs.svelte';
  import Select from '../lib/components/ui/Select.svelte';
  import { createQuery, createMutation, useQueryClient } from '@tanstack/svelte-query';

  const qc = useQueryClient();
  // Removed (archived) tests stay hidden everywhere unless the
  // catalogue explicitly asks to show them for restore.
  let showRemovedTests = $state(false);
  const testsQuery = createQuery(() => ({
    queryKey: ['lab-tests-all', showRemovedTests],
    queryFn: () => listLabTests('', showRemovedTests ? 'false' : ''),
    staleTime: 120_000,
  }));
  const tests = $derived(testsQuery.data ?? []);
  const ordersQuery = createQuery(() => ({
    queryKey: ['lab-orders'],
    queryFn: () => listLabOrders(''),
  }));
  const orders = $derived(ordersQuery.data ?? []);
  // Order detail is query-owned; entry buffers below are seeded from
  // it once per opened order (effect near openOrder).
  let viewId = $state('');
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
  let statusFilter = $state('');
  let labTab = $state('worklist');
  let detailTab = $state('samples');
  let printOpen = $state(false);
  let printTitle = $state('');
  let printBody = $state('');
  let printWatermark = $state('');
  let printFacility = $state<FacilityProfile | null>(null);
  const STATUS_FILTERS = [
    { value: '', label: 'All' },
    { value: 'ORDERED', label: 'Ordered' },
    { value: 'IN_PROGRESS', label: 'In progress' },
    { value: 'COMPLETED', label: 'Completed' },
    { value: 'CANCELLED', label: 'Cancelled' },
  ];
  const statusCounts = $derived({
    '': orders.length,
    ORDERED: orders.filter((o) => o.order.status === 'ORDERED').length,
    IN_PROGRESS: orders.filter((o) => o.order.status === 'IN_PROGRESS').length,
    COMPLETED: orders.filter((o) => o.order.status === 'COMPLETED').length,
    CANCELLED: orders.filter((o) => o.order.status === 'CANCELLED').length,
  });
  const filteredOrders = $derived(statusFilter ? orders.filter((o) => o.order.status === statusFilter) : orders);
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
  let flashDetail = $state(false);
  let showCustomTest = $state(false);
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
  let sample = $state({ specimen_type: '', tube_type: '', condition: 'ACCEPTABLE' });
  let sampleOtherTube = $state('');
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
  const typedCount = $derived(
    view
      ? view.tests.filter((t) => {
          const raw = String(resultValues[t.id] ?? '').trim();
          return raw !== '' && raw !== enteredRaw(t, latestResult(t.id)).trim();
        }).length
      : 0,
  );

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
    return { label: 'Normal', variant: 'ok', bar: 'bg-success' };
  }

  function focusNextUnentered() {
    const next = view?.tests.find((t) => !latestResult(t.id));
    if (!next) return;
    requestAnimationFrame(() => {
      const el = document.getElementById(`la-result-${next.id}`);
      el?.scrollIntoView({ block: 'center' });
      el?.focus();
    });
  }

  async function saveOne(t: { id: string; value_type: string; display_name: string }) {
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
      focusNextUnentered();
    } catch (e) {
      showToast(e instanceof Error ? e.message : 'Result failed', 'err');
    }
  }

  function onResultKeydown(e: KeyboardEvent, t: { id: string; value_type: string; display_name: string }) {
    if (e.key === 'Enter') {
      e.preventDefault();
      void saveOne(t);
    }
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
  // Accessioning stepper: Ordered -> In progress (sample taken) -> Completed (verified).
  const STAGES = ['Ordered', 'In progress', 'Completed'];
  const stageIndex = $derived(
    !view ? -1 : view.order.status === 'COMPLETED' ? 2 : view.order.status === 'IN_PROGRESS' ? 1 : 0,
  );
  const isImaging = $derived(view?.items.some((i) => i.category_snapshot === 'Imaging') ?? false);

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
      showToast(`${t.display_name} removed from catalogue`);
      removeTestFor = null;
      await load();
    } catch (e) {
      showToast(e instanceof Error ? e.message : 'Remove failed', 'err');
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
    ordersEl?.scrollIntoView({ behavior: 'smooth', block: 'start' });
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
    detailTab = 'samples';
    const tubeSel = tubeSelection(v.items[0]?.tube_type_snapshot ?? v.tests[0]?.tube_type);
    sample = { specimen_type: v.tests[0]?.specimen_type ?? '', tube_type: tubeSel.tube_type, condition: 'ACCEPTABLE' };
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
    // Stacked layout: bring the detail to the reader instead of
    // leaving it far below the worklist. (Side-by-side panes on
    // desktop already show it; no jump needed there.)
    requestAnimationFrame(() => {
      const stacked = !detailEl || !ordersEl || detailEl.getBoundingClientRect().top > ordersEl.getBoundingClientRect().bottom - 8;
      if (stacked) detailEl?.scrollIntoView({ behavior: 'smooth', block: 'start' });
      flashDetail = true;
      window.setTimeout(() => (flashDetail = false), 1500);
    });
  });

  let viewErrorFor = '';
  $effect(() => {
    if (viewQuery.isError && viewId && viewErrorFor !== viewId) {
      viewErrorFor = viewId;
      showToast(viewQuery.error instanceof Error ? viewQuery.error.message : 'Load failed', 'err');
    }
  });

  // Free-form panel values: create each name as a Words test first
  // (reusing a catalogue test with the same name when one exists),
  // then bundle everything into the panel.
  async function resolvePanelIds(
    newValues: string[],
    picked: string[],
    base: { category: string; specimen_type: string; tube_type: string },
    otherTube: string,
  ): Promise<string[]> {
    const ids = [...picked];
    for (const name of newValues) {
      const existing = tests.find((t) => !t.is_panel && t.display_name.toLowerCase() === name.toLowerCase());
      if (existing) {
        if (!ids.includes(existing.id)) ids.push(existing.id);
        continue;
      }
      const created = await createLabTest({
        display_name: name,
        category: base.category || null,
        specimen_type: base.specimen_type || null,
        unit: null, ref_low: null, ref_high: null,
        price_ugx: 0,
        value_type: 'TEXT',
        synonyms: null, tube_type: resolveTube(base.tube_type, otherTube), loinc_code: null,
        critical_low: null, critical_high: null, ref_text: null,
        allowed_values: [], normal_values: [], plain_explanation: null,
        quick_comments: [], component_ids: [],
      });
      ids.push(created.id);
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
      editFor = t;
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
    const newValues = isPanel ? parseLineList(editPanelValues) : [];
    if (isPanel && !editPanelComponents.length && !newValues.length) return showToast('Pick existing tests or type new values to include in the panel', 'err');
    if (isPanel && editPanelComponents.some((id) => tests.find((x) => x.id === id)?.is_panel)) return showToast('A panel cannot contain another panel — remove it and include its tests directly', 'err');
    const quick = editTest.value_type === 'TEXT' || isCoded ? parseLineList(editQuick) : [];
    if (quick.length > 12) return showToast('At most 12 quick phrases', 'err');
    editSaving = true;
    try {
      const resolvedPanelIds = await resolvePanelIds(newValues, editPanelComponents, editTest, editOtherTube);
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
        plain_explanation: editPreserved?.plain_explanation ?? null,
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
    const quick = newTest.value_type === 'TEXT' ? parseLineList(newTestQuick) : [];
    if (quick.length > 12) return showToast('At most 12 quick phrases', 'err');
    const newValues = isPanel ? [...newPanelRows, ...parseLineList(newPanelValues)] : [];
    if (isPanel && !newPanelComponents.length && !newValues.length) return showToast('Add at least one value to the panel', 'err');
    if (isPanel && newPanelComponents.some((id) => tests.find((t) => t.id === id)?.is_panel)) return showToast('A panel cannot contain another panel — remove it and include its tests directly', 'err');
    try {
      const resolvedPanelIds = await resolvePanelIds(newValues, newPanelComponents, newTest, newTestOtherTube);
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
        allowed_values: [], normal_values: [],
        plain_explanation: null,
        quick_comments: quick, component_ids: isPanel ? [...new Set(resolvedPanelIds)] : [],
      });
      showToast('Test added to catalogue');
      newTest = { display_name: '', category: '', specimen_type: '', tube_type: '', unit: '', ref_low: '', ref_high: '', price_ugx: '0', value_type: 'NUMERIC' };
      newTestOtherTube = '';
      newTestQuick = '';
      newPanelComponents = [];
      newPanelRows = [];
      newPanelRowPlaceholder = '';
      newPanelValues = '';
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
      await reloadView(view.order.id);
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

  function requestVerify(ev: SubmitEvent) {
    ev.preventDefault();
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
      const compRows = components
        .map((t) => {
          const entered = v.results.filter((r) => r.component_test_id === t.id).sort((a, b) => b.created_at.localeCompare(a.created_at))[0];
          const value = entered ? formatResult(entered) : 'Not entered';
          const refLow = entered?.ref_low_snapshot ?? t.ref_low;
          const refHigh = entered?.ref_high_snapshot ?? t.ref_high;
          const ref = refLow != null || refHigh != null ? `${refLow ?? '—'}–${refHigh ?? '—'}` : (entered?.ref_text_snapshot ?? t.ref_text ?? '—');
          const flag = entered
            ? `<span class="${entered.flag === 'HH' || entered.flag === 'LL' ? 'flag-critical' : ['H', 'L', 'A'].includes(entered.flag) ? 'flag-abnormal' : ''}">${escapeHtml(entered.flag_label)}</span>`
            : '<span class="muted">—</span>';
          return `<tr><td><strong>${escapeHtml(t.display_name)}</strong>${t.unit ? ` <span class="muted">(${escapeHtml(t.unit)})</span>` : ''}</td><td class="mono">${escapeHtml(value)}</td><td class="mono">${escapeHtml(ref)}</td><td>${flag}</td></tr>`;
        })
        .join('');
      blocks.push(
        `<h3 class="section">${escapeHtml(item.display_name_snapshot)}</h3>` +
        `<table class="report"><thead><tr><th>Test</th><th>Result</th><th>Reference</th><th>Flag</th></tr></thead><tbody>${compRows || '<tr><td colspan="4" class="muted">No components</td></tr>'}</tbody></table>`,
      );
    }
    const rows = blocks.join('');
    const samples = v.samples.length
      ? v.samples.map((s) => `${escapeHtml(s.accession_number)} · ${escapeHtml(s.specimen_type)}${s.tube_type ? ` · ${escapeHtml(s.tube_type)}` : ''} · ${escapeHtml(s.status)}`).join('<br>')
      : '—';
    const verifiedLine = v.order.verified_at
      ? `Verified ${fmtDate(v.order.verified_at)}${v.order.critical_notified_to ? ` · Critical notified to ${escapeHtml(v.order.critical_notified_to)}` : ''}`
      : 'Not yet verified';
    const body =
      letterhead(`Order ${v.order.order_number}`, facility) +
      `<div class="doc-title">Laboratory &amp; Imaging Result</div>` +
      `<p class="doc-sub">${preliminary ? 'Preliminary — not yet verified' : 'Final verified result'}</p>` +
      metaStrip([
        ['Patient', `${v.patient_number} — ${v.patient_name}`],
        ['Sex / DOB', patient ? `${patient.sex} · ${patient.date_of_birth ?? '—'}` : ''],
        ['Blood group', patient?.blood_group ?? ''],
        ['Order', v.order.order_number, true],
        ['Ordered', fmtDate(v.order.created_at)],
        ['Priority', v.order.priority],
        ['Reason', v.order.reason ?? ''],
      ]) +
      `<h3 class="section">Results</h3>
       ${rows}
       <h3 class="section">${isImaging ? 'Study' : 'Samples'}</h3>
       <p style="margin:0;">${samples}</p>
       <div class="footer"><span>${escapeHtml(verifiedLine)}</span><span>Printed ${escapeHtml(new Date().toLocaleString())} · ${escapeHtml(v.order.order_number)}</span></div>`;
    printTitle = `Lab result ${v.order.order_number}`;
    printBody = body;
    printWatermark = preliminary ? 'PRELIMINARY' : '';
    printFacility = facility;
    printOpen = true;
  }
</script>

<div class="mb-4 flex flex-wrap items-center gap-3">
  <div>
    <h3 class="font-semibold">Orders worklist</h3>
    <p class="muted text-sm">Pick an order to record its sample, enter results and verify.</p>
  </div>
  <Button variant="primary" class="ml-auto" onclick={() => (newOrderOpen = true)}><Plus size={14} aria-hidden="true" /> New order</Button>
</div>


{#snippet labSamplesPanel()}
{#if view}
        <p class="label mt-3">{isImaging ? 'Study' : 'Samples'}</p>
        {#if view.samples.length}
          <ul class="text-sm">{#each view.samples as s (s.id)}<li>{s.accession_number} · {s.specimen_type}{#if s.tube_type} · {s.tube_type}{/if} · {s.status}</li>{/each}</ul>
        {/if}
        <form class="mt-2 grid grid-cols-1 @md:grid-cols-3 gap-2" onsubmit={submitSample}>
          <Field label={isImaging ? 'Modality' : 'Specimen'} forId="la-specimen-2"><input id="la-specimen-2" class="input" list="la-specimen-list" bind:value={sample.specimen_type} /></Field>
          <datalist id="la-specimen-list">{#each specimenOptions as s (s)}<option value={s}></option>{/each}</datalist>
          {#if !isImaging}
            <Field label="Tube">
              <Select ariaLabel="Tube type" allowEmpty bind:value={sample.tube_type} placeholder="— select —" options={[{ value: '', label: '— select —' }, ...TUBE_TYPES.map((v) => ({ value: v, label: v }))]} />
              {#if sample.tube_type === 'Other'}
                <input class="input mt-1" aria-label="Other tube type" bind:value={sampleOtherTube} placeholder="e.g. Heparin - Green Top" />
              {/if}
            </Field>
          {/if}
          <Field label="Condition">
            <Select ariaLabel="Condition" bind:value={sample.condition} options={['ACCEPTABLE', 'REJECTED'].map((v) => ({ value: v, label: v }))} />
          </Field>
          <div><Button type="submit" loading={savingSample}><TestTubeDiagonal size={14} aria-hidden="true" /> {savingSample ? 'Recording…' : isImaging ? 'Mark study performed' : 'Record sample'}</Button></div>
        </form>

{/if}
{/snippet}

{#snippet labResultsPanel()}
{#if view}
        {@const locked = view.order.status === 'COMPLETED' || view.order.status === 'CANCELLED'}
        {@const anyRefs = view.tests.some((t) => t.ref_low != null || t.ref_high != null || t.ref_text)}
        {#if !activeSample && !locked}
          <p class="mb-2 flex flex-wrap items-center gap-2 text-sm">
            <span class="font-semibold text-warning">{isImaging ? 'No study recorded yet.' : 'No acceptable sample recorded yet.'}</span>
            <span class="muted">Record the sample first — results attach to it and entry unlocks.</span>
            <Button size="sm" onclick={() => (detailTab = 'samples')}>{isImaging ? 'Record study' : 'Record sample'}</Button>
          </p>
        {/if}
        {#if isImaging}<p class="muted mb-2 text-xs">Write the imaging report in the Result column (findings + conclusion).</p>{/if}

        {#if view.tests.length}
          <div class="overflow-x-auto">
            <table class="tbl">
              <thead>
                <tr>
                  <th scope="col">Test</th>
                  {#if anyRefs}<th scope="col">Ref range</th>{/if}
                  <th scope="col">Result</th>
                  <th scope="col">Flag</th>
                  <th scope="col" class="w-10"><span class="sr-only">Status</span></th>
                  <th scope="col"><span class="sr-only">Actions</span></th>
                </tr>
              </thead>
              <tbody>
                {#each view.tests as t (t.id)}
                  {@const entered = latestResult(t.id)}
                  {@const flag = liveFlag(t)}
                  {@const typed = String(resultValues[t.id] ?? '').trim() !== ''}
                  <tr>
                    <td>
                      <span class="font-medium">{t.display_name}</span>
                      {#if t.unit}<span class="muted"> ({t.unit})</span>{/if}
                    </td>
                    {#if anyRefs}
                    <td class="font-mono text-xs">
                      {#if t.ref_low != null || t.ref_high != null}{t.ref_low ?? '—'}–{t.ref_high ?? '—'}{:else}{t.ref_text ?? ''}{/if}
                    </td>
                    {/if}
                    <td>
                      {#if t.value_type === 'NUMERIC'}
                        <input
                          id={`la-result-${t.id}`}
                          class="input font-mono w-36"
                          type="text"
                          inputmode="decimal"
                          aria-label={`Result for ${t.display_name}`}
                          disabled={locked || savingResults || !activeSample}
                          bind:value={resultValues[t.id]}
                          onkeydown={(e) => onResultKeydown(e, t)}
                        />
                      {:else if t.value_type === 'CODED' && t.allowed_values.length === 1}
                        <!-- Single-choice tests (e.g. CBC -> Done): one tick enters
                             and saves the only possible result, no dropdown/detail. -->
                        <label class="flex items-center gap-2 text-sm">
                          <input
                            id={`la-result-${t.id}`}
                            type="checkbox"
                            disabled={locked || savingResults || !activeSample}
                            checked={resultValues[t.id] === t.allowed_values[0]}
                            onchange={(e) => { resultValues[t.id] = e.currentTarget.checked ? t.allowed_values[0] : ''; if (e.currentTarget.checked) void saveOne(t); }}
                          />
                          {t.allowed_values[0]}
                        </label>
                      {:else if t.value_type === 'CODED' && t.allowed_values.length}
                        <div class="space-y-1">
                          <Select ariaLabel={`Result for ${t.display_name}`} allowEmpty disabled={!activeSample || locked} bind:value={resultValues[t.id]} placeholder="— select —" options={[{ value: '', label: '— select —' }, ...t.allowed_values.map((v) => ({ value: v, label: v }))]} />
                          <input
                            id={`la-detail-${t.id}`}
                            class="input w-44 font-mono text-xs"
                            type="text"
                            placeholder="Detail e.g. 2-3 mps (optional)"
                            aria-label={`Result detail for ${t.display_name}`}
                            disabled={locked || savingResults || !activeSample}
                            bind:value={resultDetails[t.id]}
                            onkeydown={(e) => onResultKeydown(e, t)}
                          />
                          {#if t.quick_comments?.length}
                            <div class="flex max-w-56 flex-wrap gap-1">
                              {#each t.quick_comments as qc (qc)}
                                <button type="button" class="rounded-full border border-border px-2 py-0.5 text-[11px] hover:bg-surface2" disabled={locked || !activeSample} onclick={() => { const cur = String(resultDetails[t.id] ?? '').trim(); resultDetails[t.id] = cur && !cur.includes(qc) ? `${cur} ${qc}` : qc; }}>{qc}</button>
                              {/each}
                            </div>
                          {/if}
                        </div>
                      {:else}
                        <!-- Free-text tests (all custom Words tests): type
                             anything; quick phrases are optional inserts. -->
                        <div class="space-y-1">
                          <input
                            id={`la-result-${t.id}`}
                            class="input font-mono w-44"
                            aria-label={`Result for ${t.display_name}`}
                            disabled={locked || savingResults || !activeSample}
                            bind:value={resultValues[t.id]}
                            onkeydown={(e) => onResultKeydown(e, t)}
                          />
                          {#if t.quick_comments?.length}
                            <div class="flex max-w-56 flex-wrap gap-1">
                              {#each t.quick_comments as qc (qc)}
                                <button type="button" class="rounded-full border border-border px-2 py-0.5 text-[11px] hover:bg-surface2" disabled={locked || !activeSample} onclick={() => { const cur = String(resultValues[t.id] ?? '').trim(); resultValues[t.id] = cur && !cur.includes(qc) ? `${cur} ${qc}` : qc; }}>{qc}</button>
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
                      {#if flag}
                        <Badge variant={flag.variant}>{flag.label}</Badge>
                      {:else if entered}
                        <Badge variant={badgeVariant(entered.flag)}>{entered.flag_label}</Badge>
                      {:else}
                        <span class="muted">—</span>
                      {/if}
                    </td>
                    <td>
                      {#if entered}
                        <Badge variant={badgeVariant(entered.status)}>{entered.status}</Badge>
                      {:else}
                        <span class="muted">Not entered</span>
                      {/if}
                    </td>
                    <td class="whitespace-nowrap">
                      <Button size="sm" variant="primary" loading={savingResults} disabled={locked || !activeSample || !typed} onclick={() => saveOne(t)}>
                        Save
                      </Button>
                      {#if entered}
                        <Button
                          size="sm"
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
                      <td colspan={anyRefs ? 6 : 5} class="bg-accent-soft">
                        <form onsubmit={submitAmend} class="space-y-2">
                          <p class="label">Amend {entered.display_name_snapshot} (creates a new row)</p>
                          <p class="muted text-sm">
                            Current: <strong>{formatResult(entered)}</strong> ({entered.flag_label})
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

          <div class="sticky bottom-0 mt-2 flex flex-wrap items-center gap-2 border-t border-border bg-surface py-2">
            <span class="text-sm">
              <strong>{enteredCount} of {view.tests.length} entered</strong>
              {#if typedCount}<span class="muted"> · {typedCount} typed, not saved</span>{/if}
            </span>
            <span class="muted ml-auto hidden text-xs sm:inline">Enter in a result saves that row and moves to the next unentered test.</span>
            <Button variant="primary" loading={savingResults} disabled={locked || !activeSample || !typedCount} onclick={() => saveAllEntered()}>
              <FlaskConical size={14} aria-hidden="true" /> Save entered values
            </Button>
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
          <Field label="Verify comment" forId="la-verify-comment"><input id="la-verify-comment" class="input" bind:value={verify.comment} /></Field>
          <Field label="Critical notified to (if HH/LL)" forId="la-critical-notified-to-if-hh-ll" required={hasCritical} hint={hasCritical ? 'Critical value present — who was notified is required' : undefined}><input id="la-critical-notified-to-if-hh-ll" class="input" bind:value={verify.critical_notified_to} /></Field>
          <div><Button variant="primary" type="submit" loading={savingVerify}>Verify order & charge</Button></div>
        </form>

{/if}
{/snippet}

{#snippet worklistPanel()}
  <div class="grid items-start gap-4 @4xl:grid-cols-[minmax(280px,340px)_minmax(0,1fr)]">
      <section class="card @4xl:sticky @4xl:top-4" bind:this={ordersEl}>
        <h3 class="mb-2 font-semibold">Orders</h3>
        <div class="mb-3 flex flex-wrap gap-2" role="group" aria-label="Filter orders by status">
          {#each STATUS_FILTERS as f (f.value)}
            <Button size="sm" variant={statusFilter === f.value ? 'primary' : 'secondary'} pressed={statusFilter === f.value} onclick={() => (statusFilter = f.value)}>
              {f.label} · {statusCounts[f.value as keyof typeof statusCounts]}
            </Button>
          {/each}
        </div>
        <div class="flex max-h-52 flex-wrap gap-2 overflow-y-auto @4xl:max-h-[calc(100vh-280px)] @4xl:flex-col @4xl:flex-nowrap" aria-label="Lab orders">
          {#each filteredOrders as o (o.order.id)}
            {@const selected = view?.order.id === o.order.id}
            <button
              type="button"
              aria-current={selected ? 'true' : undefined}
              class="btn min-w-0 justify-start gap-2 px-3 py-2 text-left @4xl:w-full {selected ? 'btn-primary' : ''}"
              onclick={() => openOrder(o.order.id)}
            >
              <span class="min-w-0 flex-1 leading-tight @4xl:max-w-none">
                <span class="block truncate font-semibold" title={`${o.order.order_number} · ${o.patient_number}`}>{o.patient_name}</span>
                <span class="block truncate font-mono text-xs opacity-75">{o.order.order_number}</span>
              </span>
              <Badge variant={badgeVariant(o.order.status)} class="shrink-0">{o.order.status}</Badge>
            </button>
          {/each}
          {#if !filteredOrders.length}<p class="muted text-sm">No orders.</p>{/if}
        </div>
      </section>

  <div class="min-w-0">
    {#if view}
      <section class="card scroll-mt-2 transition-shadow {flashDetail ? 'ring-2 ring-accent' : ''}" bind:this={detailEl}>
        <div class="sticky top-0 z-10 -mx-4 -mt-4 mb-3 flex flex-wrap items-center gap-2 border-b border-border bg-surface px-4 pt-4 pb-3">
          <Button size="sm" class="@4xl:hidden" onclick={backToOrders}><ArrowLeft size={13} aria-hidden="true" /> Orders</Button>
          <h3 class="font-semibold">
            {view.patient_name} <span class="muted text-sm font-normal">{view.order.order_number} · {view.patient_number}</span>
          </h3>
          <span class="ml-auto flex items-center gap-2">
            <Button size="sm" onclick={() => void printLabResult()}><Printer size={13} aria-hidden="true" /> Print</Button>
            <Badge variant={badgeVariant(view.order.status)}>{view.order.status}</Badge>
            <span class="muted text-sm">Priority {view.order.priority}</span>
          </span>
        </div>
        {#if view.order.status === 'CANCELLED'}
          <p class="mb-3 text-sm font-semibold text-danger">This order was cancelled.</p>
        {:else}
          <ol class="mb-3 flex flex-wrap items-center gap-1 text-xs" aria-label="Order progress">
            {#each STAGES as stage, i (stage)}
              {#if i > 0}<span class="muted" aria-hidden="true">›</span>{/if}
              <li class="rounded-full border px-2 py-0.5 {i < stageIndex ? 'border-transparent bg-accent font-semibold text-accent-ink' : i === stageIndex ? 'border-border bg-accent-soft font-bold text-accent-ink-text' : 'border-border text-muted'}">{stage}</li>
            {/each}
          </ol>
        {/if}
        {#if view.order.encounter_id && visitBill}
          <p class="mb-3 text-sm">
            Visit bill {visitBill.invoice.invoice_number} · Balance <strong>{ugx(visitBill.balance)}</strong>
            {#if visitBill.balance === 0}· Paid ✓{:else}· awaiting cashier collection{/if}
          </p>
        {/if}
        {#if view.order.status === 'COMPLETED' && !view.order.charged_at && view.order.encounter_id}
          <p class="mb-3 rounded-lg border border-warning bg-accent-soft px-3 py-2 text-sm font-semibold text-warning">
            Verified but no charge on the visit bill yet — open Billing to post it, or arrange with the cashier.
          </p>
        {/if}
        <Tabs
          bind:value={detailTab}
          tabs={[
            { value: 'samples', label: isImaging ? 'Study' : 'Sample' },
            { value: 'results', label: isImaging ? 'Report' : 'Results' },
            { value: 'summary', label: 'Summary & verify' },
          ]}
          panels={{ results: labResultsPanel, samples: labSamplesPanel, summary: labSummaryPanel }}
        />

      </section>
    {:else}
      <section class="card flex flex-col items-center gap-3 py-10 text-center">
        <FlaskConical size={32} class="muted" aria-hidden="true" />
        <div>
          <p class="font-semibold">No order selected</p>
          <p class="muted mt-1 text-sm">Pick an order from the worklist to record its sample, enter results and verify — or start a new one.</p>
        </div>
        <Button variant="primary" onclick={() => (newOrderOpen = true)}><Plus size={14} aria-hidden="true" /> New order</Button>
      </section>
    {/if}  </div>
  </div>
{/snippet}

{#snippet patientResultsPanel()}
    <section class="card">
      <h4 class="mb-2 font-semibold">Patient results & trend</h4>
      {#if store.patient}
        <Button onclick={loadPatientResults} class="mb-2">Load results for {store.patient.first_name} {store.patient.last_name}</Button>
        {#if patientResults.length}
          <div class="overflow-x-auto">
          <table class="tbl">
            <thead><tr><th>Test</th><th>Value</th><th>Flag</th><th>Status</th><th>Date</th></tr></thead>
            <tbody>
              {#each patientResults as r (r.id)}
                <tr><td>{r.display_name_snapshot}</td><td class="font-mono">{formatResult(r)}</td>
                <td><Badge variant={badgeVariant(r.flag)}>{r.flag_label}</Badge></td>
                <td>{r.status}</td><td>{fmtDate(r.created_at)}</td></tr>
              {/each}
            </tbody>
          </table>
          </div>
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
          <Button onclick={loadTrend}>Show trend</Button>
        </div>
        {#if trend.length}
          <div class="mt-2 overflow-x-auto">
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
  <div class="grid items-start gap-4 @4xl:grid-cols-2">
    <section class="card">
      <h4 class="mb-1 font-semibold">Lab & imaging prices</h4>
      <p class="muted mb-2 text-xs">Changes apply to future orders. Panels priced UGX 0 charge the sum of their components. Use Edit to fix a test's name, type, ranges or panel values; Remove hides it from ordering — past orders/results stay intact, and removed tests can be restored.</p>
      <div class="mb-2 flex flex-wrap items-center gap-2">
        <input class="input flex-1" type="text" placeholder="Search tests…" aria-label="Search tests to price" bind:value={priceQuery} />
        <label class="flex shrink-0 items-center gap-1.5 text-sm"><input type="checkbox" bind:checked={showRemovedTests} /> Show removed</label>
      </div>
      <div class="table-wrap table-wrap-sticky max-h-96 overflow-auto">
        <table class="tbl">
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
                  <span class="font-medium">{t.display_name}</span>{#if !t.is_active}<span class="muted ml-1 text-xs font-semibold">Removed</span>{/if}<br />
                  <span class="muted text-xs">{t.local_code} · {t.category}{t.is_panel ? ' · panel' : ''}</span>
                </td>
                <td class="font-mono">{ugx(t.price_ugx)}</td>
                <td>
                  <input
                    id={`la-price-${t.id}`}
                    class={`input font-mono w-28 ${invalid ? 'ring-2 ring-danger' : ''}`}
                    type="text"
                    inputmode="numeric"
                    aria-label={`Price for ${t.display_name}`}
                    disabled={!t.is_active}
                    value={draft ?? String(t.price_ugx)}
                    oninput={(e) => (priceDrafts = { ...priceDrafts, [t.id]: (e.currentTarget as HTMLInputElement).value })}
                    onkeydown={(e) => {
                      if (e.key === 'Enter') {
                        e.preventDefault();
                        void savePriceAndAdvance(t);
                      }
                    }}
                  />
                </td>
                <td class="w-10 text-center">
                  {#if invalid}
                    <span class="status-dot status-dot-bad" title="Invalid price" aria-hidden="true"></span>
                    <span class="sr-only">Invalid price</span>
                  {:else if changed}
                    <span class="status-dot status-dot-warn" title="Unsaved changes" aria-hidden="true"></span>
                    <span class="sr-only">Unsaved changes</span>
                  {/if}
                </td>
                <td class="whitespace-nowrap">
                  {#if t.is_active}
                    <Button size="sm" loading={savingPriceId === t.id} disabled={!changed || invalid} onclick={() => saveTestPrice(t)}>
                      Save
                    </Button>
                    <Button size="sm" variant="ghost" onclick={() => void openEditTest(t)}>Edit</Button>
                    <Button size="sm" variant="ghost" onclick={() => { removeTestFor = t; removeTestOpen = true; }}>Remove</Button>
                  {:else}
                    <Button size="sm" onclick={() => void submitRestoreTest(t)}>Restore</Button>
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
        <span class="muted ml-auto hidden text-xs sm:inline">Enter in a price saves that row and moves to the next test.</span>
        <Button variant="primary" disabled={!changedPriceCount || anyPriceInvalid} onclick={() => saveAllPrices()}>
          Save all prices
        </Button>
      </div>    </section>
    <section class="card">
      <div class="flex items-center gap-2">
        <h4 class="font-semibold">Custom test</h4>
        <Button variant="ghost" size="sm" class="ml-auto" onclick={() => (showCustomTest = !showCustomTest)}>{showCustomTest ? 'Hide' : 'Show form'}</Button>
      </div>
      {#if showCustomTest}
      <form class="mt-3 grid grid-cols-1 @sm:grid-cols-2 gap-2" onsubmit={submitTest}>
        <Field label="Display name" forId="la-display-name" required class="@sm:col-span-2"><input id="la-display-name" class="input" required bind:value={newTest.display_name} /></Field>
        <Field label="Result type" class="@sm:col-span-2" hint="Number = measured value (Hb). Words = staff type the result (MRDT: Positive, BS: mps seen, CBC: Done). Panel = bundle existing tests ordered together (e.g. 10 urine values).">
          <SegmentedControl ariaLabel="Result type for custom test" size="sm" bind:value={newTest.value_type} options={[{ value: 'NUMERIC', label: 'Number' }, { value: 'TEXT', label: 'Words' }, { value: 'PANEL', label: 'Panel' }]} />
        </Field>
        <Field label="Category" forId="la-category"><input id="la-category" class="input" list="la-category-list" bind:value={newTest.category} /></Field>
        <datalist id="la-category-list">{#each categoryOptions as c (c)}<option value={c}></option>{/each}</datalist>
        <Field label="Specimen" forId="la-specimen"><input id="la-specimen" class="input" list="la-custom-specimen-list" bind:value={newTest.specimen_type} placeholder="Serum, Whole blood…" /></Field>
        <datalist id="la-custom-specimen-list">{#each specimenOptions as s (s)}<option value={s}></option>{/each}</datalist>
        {#if newTest.value_type === 'NUMERIC'}
          <Field label="Unit" forId="la-unit"><input id="la-unit" class="input" list="la-unit-list" bind:value={newTest.unit} /></Field>
          <datalist id="la-unit-list">{#each unitOptions as u (u)}<option value={u}></option>{/each}</datalist>
        {/if}
        <Field label="Tube">
          <Select ariaLabel="Tube type for custom test" allowEmpty bind:value={newTest.tube_type} placeholder="— select —" options={[{ value: '', label: '— select —' }, ...TUBE_TYPES.map((v) => ({ value: v, label: v }))]} />
          {#if newTest.tube_type === 'Other'}
            <input class="input mt-1" aria-label="Other tube type for custom test" bind:value={newTestOtherTube} placeholder="e.g. Heparin - Green Top" />
          {/if}
        </Field>
        <Field label="Price UGX" forId="la-price-ugx"><input id="la-price-ugx" class="input" type="text" inputmode="numeric" bind:value={newTest.price_ugx} /></Field>
        {#if newTest.value_type === 'NUMERIC'}
          <Field label="Ref low" forId="la-ref-low"><input id="la-ref-low" class="input" type="text" inputmode="decimal" bind:value={newTest.ref_low} /></Field>
          <Field label="Ref high" forId="la-ref-high"><input id="la-ref-high" class="input" type="text" inputmode="decimal" bind:value={newTest.ref_high} /></Field>
        {:else if newTest.value_type === 'PANEL'}
          <Field label="Panel values" required hint="Type each test on its own line (e.g. Leukocyte, Nitrite). Ordered together; result entry shows one free-text row each. Panels cannot contain other panels." class="@sm:col-span-2">
            <div class="space-y-2">
              {#each newPanelRows as row (row)}
                <div class="flex items-center gap-2">
                  <input
                    class="input font-mono flex-1"
                    value={row}
                    oninput={(e) => {
                      const rows = [...newPanelRows];
                      rows[newPanelRows.indexOf(row)] = e.currentTarget.value;
                      newPanelRows = rows;
                    }}
                  />
                  <Button size="sm" variant="ghost" onclick={() => (newPanelRows = newPanelRows.filter((r) => r !== row))} label="Remove this panel value"> <X size={12} aria-hidden="true" /> </Button>
                </div>
              {/each}
              <div class="flex items-center gap-2">
                <input
                  class="input font-mono flex-1"
                  bind:value={newPanelRowPlaceholder}
                  placeholder="Type a test name…"
                  onkeydown={(e) => {
                    if (e.key === 'Enter' && newPanelRowPlaceholder.trim()) {
                      e.preventDefault();
                      const v = newPanelRowPlaceholder.trim();
                      newPanelRows = [...newPanelRows, v];
                      newPanelRowPlaceholder = '';
                    }
                  }}
                />
                <Button variant="ghost" size="sm" disabled={newPanelRowPlaceholder.trim() === ''} onclick={() => { const v = newPanelRowPlaceholder.trim(); if (v) { newPanelRows = [...newPanelRows, v]; newPanelRowPlaceholder = ''; } }}>Add</Button>
              </div>
            </div>
            <textarea id="la-panel-new-values" class="input mt-2" rows="2" aria-label="Or paste multiple panel values, one per line" bind:value={newPanelValues} placeholder={"Or paste multiple, one per line:\nUrine Ketones\nUrine Bilirubin"}></textarea>
          </Field>
        {:else}
          <Field label="Quick phrases (optional)" forId="la-quick-phrases" hint="One phrase per line — shown under the result box as tap-to-insert prompts. Staff can still type anything instead, e.g. Positive, mps seen, Done." class="@sm:col-span-2">
            <textarea id="la-quick-phrases" class="input" rows="2" bind:value={newTestQuick} placeholder={"Positive\nmps seen\nDone"}></textarea>
          </Field>
        {/if}
        <div><Button type="submit"><Plus size={14} aria-hidden="true" /> Add test</Button></div>
      </form>
      {/if}    </section>
  </div>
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
    <Button type="button" onclick={requestClose}>Cancel</Button>
    <Button variant="primary" type="submit" form="lab-order-form" loading={savingOrder}>{savingOrder ? 'Creating…' : 'Create order'}</Button>
  </div>
{/snippet}

<Dialog bind:open={newOrderOpen} placement="right" dirty={pickedTests.length > 0} title="New lab / imaging order" footer={orderFooter}>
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

<PrintPreview bind:open={printOpen} title={printTitle} bodyHtml={printBody} watermark={printWatermark} docKind="lab" facility={printFacility} />

<AlertDialog
  bind:open={removeTestOpen}
  danger
  title="Remove this test?"
  description={removeTestFor ? `Remove ${removeTestFor.display_name} (${removeTestFor.local_code}) from the catalogue? It will no longer be offered for new orders. Orders and results already recorded stay intact, and it can be restored from here if this was a mistake.` : ''}
  confirmLabel={removingTest ? 'Removing…' : 'Remove test'}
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
{/if}
