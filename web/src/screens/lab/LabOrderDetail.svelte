<script lang="ts">
  import { Card } from '../../lib/components/ui/card/index.js';
  import { Table, TableHeader, TableBody, TableRow, TableHead, TableCell } from '../../lib/components/ui/table/index.js';
  import { createMutation, createQuery, useQueryClient } from '@tanstack/svelte-query';
  import {
    amendLabResult,
    cancelLabOrder,
    encounterDetail,
    enterLabResult,
    getBillingMode,
    getEncounterBill,
    getLabTest,
    getPatient,
    recordLabSample,
    ugx,
    uuid,
    verifyLabOrder,
    type FacilityProfile,
    type LabOrderView,
    type LabTest,
  } from '../../lib/api';
  import PrintPreview from '../../lib/components/PrintPreview.svelte';
  import PatientVitalsStrip from '../../lib/components/PatientVitalsStrip.svelte';
  import * as AlertDialog from '../../lib/components/ui/alert-dialog/index.js';
  import { badgeVariant, type BadgeVariant } from '../../lib/statusBadge.js';
import { Badge } from '../../lib/components/ui/badge/index.js';
  import { Button } from '../../lib/components/ui/button/index.js';
  import * as Dialog from '../../lib/components/ui/dialog/index.js';
  import { focusFirstField } from '../../lib/utils.js';
  import Field from '../../lib/components/ui/Field.svelte';
  import * as Select from '../../lib/components/ui/select/index.js';
  import { escapeHtml, letterhead, loadFacility, metaStrip, paperDate } from '../../lib/printReport';
  import { patientAge } from '../../lib/patientAge';
  import { showToast } from '../../lib/store.svelte';
  import { ArrowLeft, Check, FlaskConical, Printer, TestTubeDiagonal, TriangleAlert, LoaderCircle, X } from '@lucide/svelte';
  import { STANDARD_SPECIMENS, TUBE_TYPES, enteredRaw, formatResult, resolveTube, tubeSelection } from './labHelpers';
  import { Input } from '../../lib/components/ui/input/index.js';
  import { Checkbox } from '../../lib/components/ui/checkbox/index.js';

  let {
    view,
    tests,
    onBack,
    onReloadOrders,
  }: {
    view: LabOrderView;
    tests: LabTest[];
    onBack: () => void;
    onReloadOrders: () => Promise<void>;
  } = $props();

  const qc = useQueryClient();
  let detailEl = $state<HTMLElement | null>(null);

  const modeQuery = createQuery(() => ({
    queryKey: ['billing-mode'],
    queryFn: () => getBillingMode(),
    staleTime: 120_000,
  }));
  const billQuery = createQuery(() => ({
    queryKey: ['encounter-bill', view.order.encounter_id ?? ''],
    queryFn: () => getEncounterBill(view.order.encounter_id!),
    enabled: !!view.order.encounter_id,
  }));
  const visitBill = $derived(billQuery.data ?? null);
  // Linked encounter, for the vitals strip and the weight on prints.
  const encounterQuery = createQuery(() => ({
    queryKey: ['encounter-detail', view.order.encounter_id ?? ''],
    queryFn: () => encounterDetail(view.order.encounter_id!),
    enabled: !!view.order.encounter_id,
  }));
  const patientVitals = $derived(encounterQuery.data?.vitals ?? []);

  let sample = $state({ specimen_type: '', tube_type: '', condition: 'ACCEPTABLE' });
  let sampleOtherTube = $state('');
  let sampleFormOpen = $state(false);
  let resultValues = $state<Record<string, string>>({});
  let resultDetails = $state<Record<string, string>>({});
  let verify = $state({ comment: '', critical_notified_to: '' });
  let verifyConfirmOpen = $state(false);
  let cancelOrderOpen = $state(false);
  let cancelReason = $state('');
  let cancellingOrder = $state(false);
  let verifyKey = $state('');
  let amend = $state({ result_id: '', reason: '', value_numeric: '', value_text: '', value_code: '' });
  let amendOpenFor = $state<string | null>(null);

  let printOpen = $state(false);
  let printTitle = $state('');
  let printBody = $state('');
  let printWatermark = $state('');
  let printFacility = $state<FacilityProfile | null>(null);

  const sampleMutation = createMutation(() => ({
    mutationFn: (v: { orderId: string; input: Parameters<typeof recordLabSample>[1] }) => recordLabSample(v.orderId, v.input),
  }));
  const savingSample = $derived(sampleMutation.isPending);

  const resultMutation = createMutation(() => ({
    mutationFn: (v: { orderId: string; input: Parameters<typeof enterLabResult>[1] }) => enterLabResult(v.orderId, v.input),
  }));
  const savingResults = $derived(resultMutation.isPending);

  const verifyMutation = createMutation(() => ({
    mutationFn: (v: { orderId: string; input: Parameters<typeof verifyLabOrder>[1]; key: string }) => verifyLabOrder(v.orderId, v.input, v.key),
  }));
  const savingVerify = $derived(verifyMutation.isPending);

  const specimenOptions = $derived([...new Set([...STANDARD_SPECIMENS, ...tests.map((t) => t.specimen_type).filter(Boolean)])]);

  function latestResult(componentId: string) {
    const rows = view.results.filter((r) => r.component_test_id === componentId);
    return rows.reduce<typeof rows[number] | undefined>(
      (best, r) => (!best || r.created_at > best.created_at ? r : best),
      undefined,
    );
  }

  const enteredCount = $derived(view.tests.filter((t) => latestResult(t.id)).length);
  const activeSample = $derived(
    view.samples.filter((sm) => sm.condition !== 'REJECTED' && sm.status !== 'REJECTED').at(-1) ?? null,
  );
  const orderTotal = $derived(view.items.reduce((s, it) => s + it.price_snapshot, 0));
  const hasCritical = $derived(view.results.some((r) => r.flag === 'HH' || r.flag === 'LL'));
  const isImaging = $derived(view.items.some((i) => i.category_snapshot === 'Imaging'));
  const locked = $derived(view.order.status === 'COMPLETED' || view.order.status === 'CANCELLED');

  function isResultDirty(t: { id: string; value_type: string }) {
    const entered = latestResult(t.id);
    const raw = String(resultValues[t.id] ?? '').trim();
    if (t.value_type === 'CODED') {
      return raw !== (entered?.value_code ?? '') || String(resultDetails[t.id] ?? '').trim() !== (entered?.value_text ?? '').trim();
    }
    return raw !== '' && raw !== enteredRaw(t, entered).trim();
  }
  const typedCount = $derived(view.tests.filter((t) => isResultDirty(t)).length);

  const currentStep = $derived(
    view.order.status === 'COMPLETED' ? 2 : !activeSample ? 0 : enteredCount < view.tests.length ? 1 : 2,
  );
  const stepDefs = $derived([
    { key: 'sample', label: isImaging ? 'Study' : 'Sample', done: !!activeSample },
    { key: 'results', label: isImaging ? 'Report' : 'Results', done: view.tests.length > 0 && enteredCount === view.tests.length },
    { key: 'verify', label: 'Complete', done: view.order.status === 'COMPLETED' },
  ]);

  const resultDraftKey = (orderId: string) => `lab-results-draft-${orderId}`;

  $effect(() => {
    if (!savingResults) {
      const key = resultDraftKey(view.order.id);
      const dirty =
        Object.values(resultValues).some((v) => String(v).trim() !== '') ||
        Object.values(resultDetails).some((v) => String(v).trim() !== '');
      if (dirty) localStorage.setItem(key, JSON.stringify({ v: resultValues, d: resultDetails }));
      else localStorage.removeItem(key);
    }
  });

  let seededFor = '';
  $effect(() => {
    if (seededFor === view.order.id) return;
    seededFor = view.order.id;
    const tubeSel = tubeSelection(view.items[0]?.tube_type_snapshot ?? view.tests[0]?.tube_type);
    sample = { specimen_type: view.tests[0]?.specimen_type ?? 'Blood', tube_type: tubeSel.tube_type, condition: 'ACCEPTABLE' };
    sampleFormOpen = false;
    sampleOtherTube = tubeSel.other;
    verify = { comment: '', critical_notified_to: '' };
    amend = { result_id: '', reason: '', value_numeric: '', value_text: '', value_code: '' };
    amendOpenFor = null;
    let restored: Record<string, string> = {};
    let restoredDetails: Record<string, string> = {};
    try {
      const raw = localStorage.getItem(resultDraftKey(view.order.id));
      if (raw) {
        const parsed = JSON.parse(raw) as Record<string, unknown>;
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
    for (const t of view.tests) {
      restored[t.id] ??= '';
      restoredDetails[t.id] ??= '';
      const entered = latestResult(t.id);
      if (entered && !restored[t.id].trim()) restored[t.id] = enteredRaw(t, entered);
      if (entered && t.value_type === 'CODED' && !restoredDetails[t.id].trim()) restoredDetails[t.id] = entered.value_text ?? '';
    }
    resultValues = restored;
    resultDetails = restoredDetails;
    requestAnimationFrame(() => detailEl?.scrollIntoView({ block: 'start' }));
  });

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
    if (t.value_type !== 'NUMERIC') return { label: 'Entered', variant: 'outline', bar: 'bg-primary' };
    const n = Number(raw);
    if (Number.isNaN(n)) return null;
    if (t.critical_low != null && n < t.critical_low) return { label: 'Critical low', variant: 'destructive', bar: 'bg-danger' };
    if (t.critical_high != null && n > t.critical_high) return { label: 'Critical high', variant: 'destructive', bar: 'bg-danger' };
    if (t.ref_low != null && n < t.ref_low) return { label: 'Low', variant: 'warning', bar: 'bg-warning' };
    if (t.ref_high != null && n > t.ref_high) return { label: 'High', variant: 'warning', bar: 'bg-warning' };
    if (t.ref_low == null && t.ref_high == null) return null;
    return { label: 'Normal', variant: 'success', bar: 'bg-success' };
  }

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
      (el as HTMLElement).focus();
      if (el instanceof HTMLInputElement && el.type === 'text') el.select();
    });
  }

  function focusNextUnentered() {
    const next = view.tests.find((t) => !latestResult(t.id));
    if (next) focusEntry(next);
  }

  function scrollToStep(step: string) {
    requestAnimationFrame(() => document.getElementById(`la-sec-${step}`)?.scrollIntoView({ behavior: 'smooth', block: 'start' }));
  }

  async function reloadView() {
    await qc.invalidateQueries({ queryKey: ['lab-order-detail', view.order.id] });
  }

  async function quickReceiveSample() {
    if (savingSample) return;
    try {
      await sampleMutation.mutateAsync({
        orderId: view.order.id,
        input: {
          specimen_type: sample.specimen_type || null,
          tube_type: resolveTube(sample.tube_type, sampleOtherTube),
          condition: 'ACCEPTABLE',
          collected_at: null,
          received_at: null,
        },
      });
      showToast(isImaging ? 'Study marked performed' : 'Sample received');
      sampleFormOpen = false;
      await reloadView();
      scrollToStep('results');
      focusNextUnentered();
    } catch (e) {
      showToast(e instanceof Error ? e.message : 'Sample failed', 'err');
    }
  }

  async function submitSample(ev: SubmitEvent) {
    ev.preventDefault();
    if (savingSample) return;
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
      await reloadView();
      if (sample.condition !== 'REJECTED') {
        scrollToStep('results');
        focusNextUnentered();
      }
    } catch (e) {
      showToast(e instanceof Error ? e.message : 'Sample failed', 'err');
    }
  }

  async function saveOne(t: { id: string; value_type: string; display_name: string }, advance: 'unentered' | 'none' = 'unentered') {
    if (savingResults) return;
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
      await reloadView();
      showToast(`${t.display_name} saved`);
      if (advance === 'unentered') focusNextUnentered();
    } catch (e) {
      showToast(e instanceof Error ? e.message : 'Result failed', 'err');
    }
  }

  async function commitIfChanged(t: { id: string; value_type: string; display_name: string }) {
    if (savingResults || !isResultDirty(t)) return;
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
      const entered = latestResult(t.id);
      e.preventDefault();
      resultValues[t.id] = enteredRaw(t, entered);
      resultDetails[t.id] = entered?.value_text ?? '';
      return;
    }
    if ((e.key === 'ArrowDown' || e.key === 'ArrowUp')) {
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

  async function saveAllEntered() {
    if (savingResults) return;
    const sampleId = activeSample?.id ?? null;
    const entries = view.tests.filter((t) => isResultDirty(t) && String(resultValues[t.id] ?? '').trim() !== '');
    if (!entries.length) return showToast('Enter at least one result', 'err');
    let ok = 0;
    let failed = 0;
    for (const t of entries) {
      const raw = String(resultValues[t.id] ?? '').trim();
      try {
        await resultMutation.mutateAsync({
          orderId: view.order.id,
          input: {
            component_test_id: t.id,
            sample_id: sampleId,
            value_numeric: t.value_type === 'NUMERIC' ? Number(raw) : null,
            value_text: t.value_type === 'TEXT' ? raw : t.value_type === 'CODED' ? String(resultDetails[t.id] ?? '').trim() || null : null,
            value_code: t.value_type === 'CODED' ? raw : null,
          },
        });
        ok += 1;
      } catch {
        failed += 1;
      }
    }
    showToast(
      failed ? `Saved ${ok}, ${failed} failed — values kept for retry` : `Saved ${ok} result${ok === 1 ? '' : 's'}`,
      failed && !ok ? 'err' : 'ok',
    );
    await reloadView();
  }

  function requestVerify(ev?: SubmitEvent) {
    ev?.preventDefault();
    if (savingVerify) return;
    if (hasCritical && !verify.critical_notified_to.trim()) {
      showToast('Critical result — record who was notified before completing', 'err');
      document.getElementById('la-critical-notified-to-if-hh-ll')?.focus();
      return;
    }
    verifyKey = uuid();
    // Routine complete orders with no critical values complete in one click;
    // partial or critical orders confirm first so nothing is missed.
    if (!hasCritical && enteredCount === view.tests.length && typedCount === 0) {
      void submitVerify();
    } else {
      verifyConfirmOpen = true;
    }
  }

  async function submitVerify() {
    if (savingVerify) return;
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
        showToast(
          chargedAmount > 0
            ? `Results released & visit bill updated (${ugx(chargedAmount)})`
            : 'Results released',
        );
      } else if (verified.order.status === 'COMPLETED') {
        showToast('Results released');
      } else {
        showToast('Entered results verified — enter remaining tests to complete order');
      }
      localStorage.removeItem(resultDraftKey(verified.order.id));
      resultValues = {};
      resultDetails = {};
      await onReloadOrders();
    } catch (e) {
      showToast(e instanceof Error ? e.message : 'Could not complete order', 'err');
    }
  }

  async function submitCancelOrder() {
    if (cancellingOrder || !cancelReason.trim()) return;
    cancellingOrder = true;
    try {
      await cancelLabOrder(view.order.id, cancelReason.trim());
      cancelOrderOpen = false;
      cancelReason = '';
      showToast(`Lab order ${view.order.order_number} cancelled`);
      await Promise.all([
        onReloadOrders(),
        reloadView(),
        qc.invalidateQueries({ queryKey: ['invoices'] }),
        qc.invalidateQueries({ queryKey: ['dashboard'] }),
      ]);
    } catch (e) {
      showToast(e instanceof Error ? e.message : 'Could not cancel this order', 'err');
    } finally {
      cancellingOrder = false;
    }
  }

  async function submitAmend(ev: SubmitEvent) {
    ev.preventDefault();
    try {
      const res = view.results.find((r) => r.id === amend.result_id);
      const test = view.tests.find((t) => t.id === res?.component_test_id);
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
      await reloadView();
    } catch (e) {
      showToast(e instanceof Error ? e.message : 'Amend failed', 'err');
    }
  }

  async function printLabResult() {
    const v = view;
    const [patient, facility, enc] = await Promise.all([
      getPatient(v.order.patient_id).catch(() => null),
      loadFacility(),
      v.order.encounter_id ? encounterDetail(v.order.encounter_id).catch(() => null) : null,
    ]);
    const weightKg = enc?.vitals.at(-1)?.weight ?? null;
    const preliminary = v.order.status !== 'COMPLETED' || v.results.some((r) => r.status !== 'VERIFIED');
    const sortedItems = [...v.items].sort((a, b) => a.sort_order - b.sort_order);
    const panelDetails = new Map<string, LabTest[]>();
    const panelItems = sortedItems.filter((it) => tests.find((t) => t.id === it.test_id)?.is_panel);
    if (panelItems.length) {
      const fetched = await Promise.all(panelItems.map((it) => getLabTest(it.test_id).catch(() => null)));
      panelItems.forEach((it, idx) => {
        if (fetched[idx]) panelDetails.set(it.test_id, fetched[idx]!.components);
      });
    }

    const blocks: string[] = [];
    for (const item of sortedItems) {
      const itemTest = tests.find((t) => t.id === item.test_id);
      const components = itemTest?.is_panel
        ? (panelDetails.get(item.test_id) ?? [])
        : v.tests.filter((x) => x.id === item.test_id);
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
          return `<tr${rowClass}><TableCell><strong>${escapeHtml(t.display_name)}</strong>${t.unit ? ` <span class="text-muted-foreground">(${escapeHtml(t.unit)})</span>` : ''}</TableCell><TableCell class="mono">${escapeHtml(value)}</TableCell>${hasRef ? `<TableCell class="mono">${escapeHtml(refOf(t))}</TableCell>` : ''}${hasFlag ? `<TableCell>${flag}</TableCell>` : ''}</TableRow>`;
        })
        .join('');
      const itemComment = itemTest?.plain_explanation;
      blocks.push(
        `<h3 class="section">${escapeHtml(item.display_name_snapshot)}</h3>` +
        (itemComment ? `<p class="text-muted-foreground" style="margin:0 0 4px;">${escapeHtml(itemComment)}</p>` : '') +
        `<table class="report"><TableHeader><TableRow><TableHead>Test</TableHead><TableHead>Result</TableHead>${hasRef ? '<TableHead>Reference</TableHead>' : ''}${hasFlag ? '<TableHead>Flag</TableHead>' : ''}</TableRow></TableHeader><TableBody>${compRows || `<TableRow><TableCell colspan="${2 + (hasRef ? 1 : 0) + (hasFlag ? 1 : 0)}" class="text-muted-foreground">No components</TableCell></TableRow>`}</TableBody></Table>`,
      );
    }

    const samples = v.samples.length
      ? v.samples.map((s) => `${escapeHtml(s.accession_number)} · ${escapeHtml(s.specimen_type)}${s.tube_type ? ` · ${escapeHtml(s.tube_type)}` : ''} · ${escapeHtml(s.status)}`).join('<br>')
      : '—';
    const verifiedLine = v.order.verified_at
      ? `Verified ${paperDate(v.order.verified_at)}${v.verified_by_name ? ` by ${escapeHtml(v.verified_by_name)}` : ''}${v.order.critical_notified_to ? ` · Critical notified to ${escapeHtml(v.order.critical_notified_to)}` : ''}`
      : 'Not yet verified';
    printTitle = `Lab result ${v.order.order_number}`;
    printBody =
      letterhead(`Order ${v.order.order_number}`, facility) +
      `<div style="display:flex;align-items:center;gap:16px;"><div class="doc-title" style="margin-bottom:2px;">Laboratory &amp; Imaging Result</div><span style="margin-left:auto;">${preliminary ? '' : '<span class="stamp">FINAL</span>'}</span></div>` +
      `<p class="doc-sub">${preliminary ? 'Preliminary — not yet verified' : 'Final verified result'}</p>` +
      metaStrip([
        ['Patient', v.patient_name],
        ['Age / Sex', patient ? [patientAge(patient.date_of_birth, patient.dob_estimated), patient.sex].filter(Boolean).join(' · ') : ''],
        ['Weight', weightKg != null ? `${weightKg} kg` : ''],
        ['Phone', patient?.phone ?? ''],
        ['Address', patient?.address ?? ''],
        ['Blood group', patient?.blood_group ?? '', false, true],
        ['Order', v.order.order_number, true],
        ['Ordered', { html: paperDate(v.order.created_at) }],
        ['Priority', v.order.priority],
        ['Reason', v.order.reason ?? '', false, true],
      ]) +
      `<h3 class="section">Results</h3>${blocks.join('')}` +
      (v.samples.length ? `<h3 class="section">${isImaging ? 'Study' : 'Samples'}</h3><p style="margin:0;">${samples}</p>` : '') +
      `<div class="footer"><span>${escapeHtml(verifiedLine)}</span></div>`;
    printWatermark = preliminary ? 'PRELIMINARY' : '';
    printFacility = facility;
    printOpen = true;
  }
</script>

<Card class="gap-0 p-4 scroll-mt-2" bind:ref={detailEl}>
  <div class="sticky top-0 z-10 -mx-4 -mt-4 mb-3 flex flex-wrap items-center gap-2 border-b border-border bg-card px-4 pt-4 pb-3">
    <Button variant="secondary" class="min-h-8" onclick={onBack}><ArrowLeft size={14} aria-hidden="true" /> Orders</Button>
    <h3 class="font-semibold">
      {view.patient_name} <span class="text-muted-foreground text-sm font-normal">{view.order.order_number} · {view.patient_number}</span>
    </h3>
    <span class="ml-auto flex items-center gap-2">
      {#if view.order.status === 'ORDERED' && !view.samples.length}
        <Button class="min-h-8" variant="destructive" onclick={() => { cancelReason = ''; cancelOrderOpen = true; }}>Cancel order</Button>
      {/if}
      <Button variant="secondary" class="min-h-8" onclick={() => void printLabResult()}><Printer size={14} aria-hidden="true" /> Print</Button>
      <Badge variant={badgeVariant(view.order.status)}>{view.order.status}</Badge>
      <span class="text-muted-foreground hidden text-sm sm:inline">{view.order.priority}</span>
    </span>
  </div>

  <div class="mb-3 flex flex-wrap items-center gap-2">
    {#if encounterQuery.data?.patient}
      {@const p = encounterQuery.data.patient}
      <span class="text-sm text-muted-foreground">{[patientAge(p.date_of_birth, p.dob_estimated), p.sex].filter(Boolean).join(' · ')}</span>
    {/if}
    <PatientVitalsStrip vitals={patientVitals} />
  </div>

  {#if view.order.status === 'CANCELLED'}
    <p class="mb-3 text-sm font-semibold text-destructive">This order was cancelled.</p>
  {:else}
    <ol class="mb-3 flex flex-wrap items-center gap-2" aria-label="Order steps">
      {#each stepDefs as step, i (step.key)}
        <li>
          <button
            type="button"
            aria-current={i === currentStep ? 'step' : undefined}
            class="inline-flex min-h-8 items-center gap-1.5 rounded-full border px-4 text-sm {i === currentStep ? 'border-transparent bg-primary font-semibold text-primary-foreground' : step.done ? 'border-border bg-accent font-semibold text-accent-foreground' : 'border-border text-muted-foreground'}"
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
      <p class="mb-3 flex items-center gap-2 rounded-lg border border-warning bg-accent px-3 py-2 text-sm font-semibold text-warning" role="alert">
        <TriangleAlert size={16} class="shrink-0" aria-hidden="true" />
        Unpaid bill ({ugx(visitBill.balance)}) — patient should pay at Reception first unless urgent.
      </p>
    {/if}
  {/if}

  <section id="la-sec-sample" class="scroll-mt-24 border-t border-border pt-2">
    <h4 class="font-semibold">1 · {isImaging ? 'Study' : 'Sample'}{#if activeSample} ✓{/if}</h4>
    {#if view.samples.length}
      <ul class="mt-1 text-sm">
        {#each view.samples as s (s.id)}
          <li>{s.accession_number} · {s.specimen_type}{#if s.tube_type} · {s.tube_type}{/if} · {s.status}</li>
        {/each}
      </ul>
    {/if}
    {#if view.order.status !== 'COMPLETED' && view.order.status !== 'CANCELLED'}
      <div class="mt-2 flex flex-wrap items-center gap-2">
        {#if !activeSample}
          <Button variant="default" class="min-h-8" onclick={() => void quickReceiveSample()} disabled={savingSample} aria-busy={savingSample || undefined}>{#if savingSample}<LoaderCircle class="animate-spin" />{/if}
            <TestTubeDiagonal size={14} aria-hidden="true" />
            {savingSample ? 'Recording…' : isImaging ? 'Study performed (OK)' : `Sample received (${sample.specimen_type || 'Blood'})`}
          </Button>
        {/if}
        <Button class="min-h-8" variant="ghost" onclick={() => (sampleFormOpen = !sampleFormOpen)}>
          {sampleFormOpen ? 'Hide details' : activeSample ? `Record another ${isImaging ? 'study' : 'sample'}` : 'Edit details / Reject sample'}
        </Button>
      </div>
      {#if sampleFormOpen}
        <form class="mt-2 grid grid-cols-1 @md:grid-cols-3 gap-2" onsubmit={submitSample}>
          <Field label={isImaging ? 'Modality' : 'Specimen'} forId="la-specimen-2">
            <Input id="la-specimen-2" class="min-h-8" list="la-specimen-list" bind:value={sample.specimen_type} />
          </Field>
          <datalist id="la-specimen-list">{#each specimenOptions as s (s)}<option value={s}></option>{/each}</datalist>
          {#if !isImaging}
            <Field label="Tube">
              <Select.Root
                type="single"
                value={sample.tube_type === '' ? '__empty__' : sample.tube_type}
                onValueChange={(v) => {
                  sample.tube_type = v === '__empty__' ? '' : v;
                }}
              >
                <Select.Trigger aria-label="Tube type" class="min-h-8 w-full">
                  <Select.Value placeholder="— select —" />
                </Select.Trigger>
                <Select.Portal>
                  <Select.Content>
                    <Select.Group>
                      {@const selectOptions = [{ value: '', label: '— select —' }, ...TUBE_TYPES.map((v) => ({ value: v, label: v }))]}}
                      {#each selectOptions as opt (opt.value)}
                        <Select.Item value={opt.value === '' ? '__empty__' : opt.value} label={opt.label}>{opt.label}</Select.Item>
                      {/each}
                    </Select.Group>
                  </Select.Content>
                </Select.Portal>
              </Select.Root>
              {#if sample.tube_type === 'Other'}
                <Input class="min-h-8 mt-1" aria-label="Other tube type" bind:value={sampleOtherTube} placeholder="e.g. Heparin - Green Top" />
              {/if}
            </Field>
          {/if}
          <Field label="Condition">
            <Select.Root type="single" bind:value={sample.condition}>
              <Select.Trigger aria-label="Condition" class="min-h-8 w-full">
                <Select.Value placeholder="— select —" />
              </Select.Trigger>
              <Select.Portal>
                <Select.Content>
                  <Select.Group>
                    {#each ['ACCEPTABLE', 'REJECTED'].map((v) => ({ value: v, label: v })) as opt (opt.value)}
                      <Select.Item value={opt.value} label={opt.label}>{opt.label}</Select.Item>
                    {/each}
                  </Select.Group>
                </Select.Content>
              </Select.Portal>
            </Select.Root>
          </Field>
          <div>
            <Button variant="secondary" type="submit" class="min-h-8" disabled={savingSample} aria-busy={savingSample || undefined}>{#if savingSample}<LoaderCircle class="animate-spin" />{/if}
              <TestTubeDiagonal size={14} aria-hidden="true" /> {savingSample ? 'Recording…' : 'Save sample'}
            </Button>
          </div>
        </form>
      {/if}
    {/if}
  </section>

  <section id="la-sec-results" class="scroll-mt-24 mt-3 border-t border-border pt-3">
    <h4 class="font-semibold">2 · {isImaging ? 'Report' : 'Results'} — {enteredCount} of {view.tests.length} entered</h4>
    {#if !activeSample && !locked}
      <p class="mt-1 mb-2 text-sm text-muted-foreground">Tap <strong>{isImaging ? 'Study performed (OK)' : 'Sample received'}</strong> above to unlock result entry.</p>
    {/if}
    {#each view.items as it (it.id)}
      {@const itemComment = tests.find((x) => x.id === it.test_id)?.plain_explanation}
      {#if itemComment}<p class="mb-1 text-sm"><span class="font-semibold">{it.display_name_snapshot}:</span> <span class="text-muted-foreground">{itemComment}</span></p>{/if}
    {/each}

    {#if view.tests.length}
      <Table class="mt-2">
        <TableHeader>
          <TableRow>
            <TableHead scope="col">Test</TableHead>
            <TableHead scope="col">Result</TableHead>
            <TableHead scope="col">Flag / status</TableHead>
            <TableHead scope="col"><span class="sr-only">Actions</span></TableHead>
          </TableRow>
        </TableHeader>
        <TableBody>
          {#each view.tests as t (t.id)}
            {@const entered = latestResult(t.id)}
            {@const rowLocked = locked || entered?.status === 'VERIFIED'}
            {@const flag = liveFlag(t)}
            {@const invalidNum = t.value_type === 'NUMERIC' && String(resultValues[t.id] ?? '').trim() !== '' && Number.isNaN(Number(resultValues[t.id]))}
            <TableRow>
              <TableCell>
                <span class="font-semibold">{t.display_name}</span>
                {#if t.unit}<span class="text-muted-foreground"> ({t.unit})</span>{/if}
                {#if t.ref_low != null || t.ref_high != null || t.ref_text}
                  <span class="text-muted-foreground block font-mono text-xs">Ref {#if t.ref_low != null || t.ref_high != null}{t.ref_low ?? '—'}–{t.ref_high ?? '—'}{:else}{t.ref_text}{/if}</span>
                {/if}
                {#if t.plain_explanation}<span class="text-muted-foreground block text-xs italic">{t.plain_explanation}</span>{/if}
              </TableCell>
              <TableCell>
                {#if t.value_type === 'NUMERIC'}
                  <Input id={`la-result-${t.id}`} class="min-h-8 font-mono w-44 text-right" type="text" inputmode="decimal" placeholder={t.unit ? `e.g. 12.5 ${t.unit}` : 'e.g. 12.5'} aria-label={`Result for ${t.display_name}`} aria-invalid={invalidNum || undefined} disabled={rowLocked || savingResults || !activeSample} bind:value={resultValues[t.id]} onkeydown={(e) => onResultKeydown(e, t)} onfocus={(e) => e.currentTarget.select()} onblur={() => void commitIfChanged(t)} />
                  {#if invalidNum}<p class="mt-1 text-xs font-semibold text-destructive">Numbers only</p>{/if}
                {:else if t.value_type === 'CODED' && t.allowed_values.length === 1}
                  <label class="flex min-h-8 cursor-pointer items-center gap-3 px-1">
                    <Checkbox
                      id={`la-result-${t.id}`}
                      class="h-5 w-5 shrink-0"
                      disabled={rowLocked || savingResults || !activeSample}
                      checked={resultValues[t.id] === t.allowed_values[0]}
                      onCheckedChange={(v) => { resultValues[t.id] = v ? t.allowed_values[0] : ''; if (v) void saveOne(t); }}
                    />
                    {t.allowed_values[0]}
                  </label>
                {:else if t.value_type === 'CODED' && t.allowed_values.length}
                  <div class="space-y-2">
                    <Select.Root
                      type="single"
                      disabled={!activeSample || rowLocked}
                      value={(resultValues[t.id] ?? '') === '' ? '__empty__' : resultValues[t.id]}
                      onValueChange={(v) => {
                        const next = v === '__empty__' ? '' : v;
                        resultValues[t.id] = next;
                        if (next) void saveOne(t, 'none');
                      }}
                    >
                      <Select.Trigger aria-label={`Result for ${t.display_name}`} class="min-h-8 w-52">
                        <Select.Value placeholder="— select —" />
                      </Select.Trigger>
                      <Select.Portal>
                        <Select.Content>
                          <Select.Group>
                            {@const selectOptions = [{ value: '', label: '— select —' }, ...t.allowed_values.map((v) => ({ value: v, label: v }))]}}
                            {#each selectOptions as opt (opt.value)}
                              <Select.Item value={opt.value === '' ? '__empty__' : opt.value} label={opt.label}>{opt.label}</Select.Item>
                            {/each}
                          </Select.Group>
                        </Select.Content>
                      </Select.Portal>
                    </Select.Root>
                    <Input id={`la-detail-${t.id}`} class="min-h-8 w-52 font-mono" type="text" placeholder="Detail e.g. 2-3 mps (optional)" aria-label={`Result detail for ${t.display_name}`} disabled={rowLocked || savingResults || !activeSample} bind:value={resultDetails[t.id]} onkeydown={(e) => onResultKeydown(e, t)} onfocus={(e) => e.currentTarget.select()} onblur={() => void commitIfChanged(t)} />
                    {#if t.quick_comments?.length}
                      <div class="flex max-w-72 flex-wrap gap-2">
                        {#each t.quick_comments as qcItem (qcItem)}
                          <button type="button" class="inline-flex min-h-7 items-center rounded-full border border-border px-3 text-xs hover:bg-secondary" disabled={rowLocked || !activeSample} onclick={() => { const cur = String(resultDetails[t.id] ?? '').trim(); resultDetails[t.id] = cur && !cur.includes(qcItem) ? `${cur} ${qcItem}` : qcItem; void saveOne(t, 'none'); }}>{qcItem}</button>
                        {/each}
                      </div>
                    {/if}
                  </div>
                {:else}
                  <div class="space-y-2">
                    <Input id={`la-result-${t.id}`} class="min-h-8 w-52 font-mono" placeholder="Type result…" aria-label={`Result for ${t.display_name}`} disabled={rowLocked || savingResults || !activeSample} bind:value={resultValues[t.id]} onkeydown={(e) => onResultKeydown(e, t)} onfocus={(e) => e.currentTarget.select()} onblur={() => void commitIfChanged(t)} />
                    {#if t.quick_comments?.length}
                      <div class="flex max-w-72 flex-wrap gap-2">
                        {#each t.quick_comments as qcItem (qcItem)}
                          <button type="button" class="inline-flex min-h-7 items-center rounded-full border border-border px-3 text-xs hover:bg-secondary" disabled={rowLocked || !activeSample} onclick={() => { const cur = String(resultValues[t.id] ?? '').trim(); resultValues[t.id] = cur && !cur.includes(qcItem) ? `${cur} ${qcItem}` : qcItem; void saveOne(t, 'none'); }}>{qcItem}</button>
                        {/each}
                      </div>
                    {/if}
                  </div>
                {/if}
                {#if flag}
                  <span class={`mt-1 block h-1 w-full rounded ${flag.bar}`} aria-hidden="true"></span>
                {/if}
              </TableCell>
              <TableCell>
                <span class="flex flex-col items-start gap-1">
                  {#if flag}
                    <Badge variant={flag.variant}>{flag.label}</Badge>
                  {:else if entered?.flag_label}
                    <Badge variant={badgeVariant(entered.flag)}>{entered.flag_label}</Badge>
                  {:else if !entered}
                    <span class="text-muted-foreground">—</span>
                  {/if}
                  {#if entered}
                    <Badge variant={badgeVariant(entered.status)}>{entered.status}</Badge>
                  {:else}
                    <span class="text-muted-foreground text-xs">Not entered</span>
                  {/if}
                </span>
              </TableCell>
              <TableCell class="whitespace-nowrap">
                {#if entered?.status === 'VERIFIED'}
                  <Button class="min-h-8" variant="ghost" onclick={() => {
                      amend = { result_id: entered.id, reason: '', value_numeric: '', value_text: entered.value_text ?? '', value_code: entered.value_code ?? '' };
                      amendOpenFor = amendOpenFor === entered.id ? null : entered.id;
                    }}>
                    Amend
                  </Button>
                {/if}
              </TableCell>
            </TableRow>
            {#if entered?.status === 'VERIFIED' && amendOpenFor === entered.id}
              <TableRow>
                <TableCell colspan={4} class="bg-accent">
                  <form onsubmit={submitAmend} class="space-y-2">
                    <p class="mb-1 block text-[11px] font-semibold uppercase tracking-[0.04em] text-muted-foreground">Amend {entered.display_name_snapshot} (creates a corrected row)</p>
                    <p class="text-muted-foreground text-sm">Current: <strong>{formatResult(entered)}</strong>{#if entered.flag_label} ({entered.flag_label}){/if}</p>
                    <div class="grid grid-cols-1 @sm:grid-cols-2 gap-2">
                      <Field label="Reason" forId={`la-reason-${entered.id}`} required><Input id={`la-reason-${entered.id}`} required bind:value={amend.reason} /></Field>
                      {#if t.value_type === 'NUMERIC'}
                        <Field label="New numeric" forId={`la-new-numeric-${entered.id}`} required><Input id={`la-new-numeric-${entered.id}`} class="font-mono" type="text" inputmode="decimal" required bind:value={amend.value_numeric} /></Field>
                      {:else if t.value_type === 'CODED' && t.allowed_values.length}
                        <Field label="New result" required>
                          <Select.Root
                            type="single"
                            value={amend.value_code === '' ? '__empty__' : amend.value_code}
                            onValueChange={(v) => {
                              amend.value_code = v === '__empty__' ? '' : v;
                            }}
                          >
                            <Select.Trigger aria-label={`Amended result for ${t.display_name}`} class="w-full">
                              <Select.Value placeholder="— select —" />
                            </Select.Trigger>
                            <Select.Portal>
                              <Select.Content>
                                <Select.Group>
                                  {@const selectOptions = [{ value: '', label: '— select —' }, ...t.allowed_values.map((v) => ({ value: v, label: v }))]}}
                                  {#each selectOptions as opt (opt.value)}
                                    <Select.Item value={opt.value === '' ? '__empty__' : opt.value} label={opt.label}>{opt.label}</Select.Item>
                                  {/each}
                                </Select.Group>
                              </Select.Content>
                            </Select.Portal>
                          </Select.Root>
                        </Field>
                        <Field label="Detail (optional)" forId={`la-new-detail-${entered.id}`}><Input id={`la-new-detail-${entered.id}`} class="font-mono" bind:value={amend.value_text} /></Field>
                      {:else}
                        <Field label="New text" forId={`la-new-text-${entered.id}`} required><Input id={`la-new-text-${entered.id}`} class="font-mono" required bind:value={amend.value_text} /></Field>
                      {/if}
                    </div>
                    <div class="flex gap-2">
                      <Button variant="secondary" type="submit"><Check size={14} aria-hidden="true" /> Save amendment</Button>
                      <Button variant="secondary" type="button" onclick={() => (amendOpenFor = null)}>Cancel</Button>
                    </div>
                  </form>
                </TableCell>
              </TableRow>
            {/if}
          {/each}
        </TableBody>
      </Table>
    {:else}
      <p class="text-muted-foreground text-sm">No components on this order.</p>
    {/if}
  </section>

  <section id="la-sec-verify" class="scroll-mt-24 mt-3 border-t border-border pt-3">
    <h4 class="font-semibold">3 · Complete &amp; release</h4>
    {#if view.order.status !== 'COMPLETED' && view.order.status !== 'CANCELLED'}
      <form class="mt-2 grid grid-cols-1 @sm:grid-cols-2 gap-2" onsubmit={requestVerify}>
        <Field label="Lab comment (optional)" forId="la-verify-comment"><Input id="la-verify-comment" class="min-h-8" bind:value={verify.comment} /></Field>
        {#if hasCritical}
          <Field label="Critical value — who was notified?" forId="la-critical-notified-to-if-hh-ll" required hint="Required for dangerously high/low results">
            <Input id="la-critical-notified-to-if-hh-ll" class="min-h-8" bind:value={verify.critical_notified_to} />
          </Field>
        {/if}
        <div class="@sm:col-span-2">
          <Button variant="default" class="min-h-8" type="submit" disabled={savingVerify} aria-busy={savingVerify || undefined}>{#if savingVerify}<LoaderCircle class="animate-spin" />{/if}Complete &amp; release results</Button>
        </div>
      </form>
    {:else if view.order.status === 'COMPLETED'}
      <p class="mt-1 text-sm text-muted-foreground">
        Completed · {orderTotal > 0 ? `${ugx(orderTotal)} on visit bill` : 'no charge'}{view.verified_by_name ? ` · verified by ${view.verified_by_name}` : ''}
      </p>
    {/if}
  </section>

  <div class="sticky bottom-0 z-10 -mx-4 mt-4 flex flex-wrap items-center gap-2 border-t border-border bg-card px-4 py-3">
    {#if view.order.status === 'COMPLETED'}
      <span class="text-sm"><strong>Results released ✓</strong> <span class="text-muted-foreground">· {orderTotal > 0 ? ugx(orderTotal) : 'UGX 0'}</span></span>
      <Button variant="default" class="ml-auto min-h-8" onclick={() => void printLabResult()}><Printer size={14} aria-hidden="true" /> Print result</Button>
    {:else if view.order.status === 'CANCELLED'}
      <span class="text-sm font-semibold text-destructive">This order was cancelled.</span>
    {:else if !activeSample}
      <span class="text-sm"><strong>Step 1:</strong> <span class="text-muted-foreground">confirm the {isImaging ? 'study' : 'sample'} to unlock results.</span></span>
      <Button variant="default" class="ml-auto min-h-8" onclick={() => void quickReceiveSample()} disabled={savingSample} aria-busy={savingSample || undefined}>{#if savingSample}<LoaderCircle class="animate-spin" />{/if}
        <TestTubeDiagonal size={14} aria-hidden="true" /> {isImaging ? 'Study performed (OK)' : 'Sample received (OK)'}
      </Button>
    {:else if typedCount > 0}
      <span class="text-sm"><strong>{enteredCount} of {view.tests.length} saved</strong> <span class="text-muted-foreground">· {typedCount} unsaved</span></span>
      <Button variant="default" class="ml-auto min-h-8" onclick={() => void saveAllEntered()} disabled={savingResults} aria-busy={savingResults || undefined}>{#if savingResults}<LoaderCircle class="animate-spin" />{/if}
        <FlaskConical size={14} aria-hidden="true" /> Save entered values
      </Button>
    {:else if enteredCount < view.tests.length}
      <span class="text-sm"><strong>{enteredCount} of {view.tests.length} saved</strong> <span class="text-muted-foreground">· Enter/Tab saves and moves on.</span></span>
      <Button variant="default" class="ml-auto min-h-8" onclick={() => { scrollToStep('results'); focusNextUnentered(); }}>
        <FlaskConical size={14} aria-hidden="true" /> Continue entering results
      </Button>
    {:else}
      <span class="text-sm"><strong>All {view.tests.length} results saved ✓</strong> <span class="text-muted-foreground">· ready to release.</span></span>
      <Button variant="default" class="ml-auto min-h-8" onclick={() => requestVerify()} disabled={savingVerify} aria-busy={savingVerify || undefined}>{#if savingVerify}<LoaderCircle class="animate-spin" />{/if}
        Complete &amp; release results
      </Button>
    {/if}
  </div>
</Card>

<PrintPreview bind:open={printOpen} title={printTitle} bodyHtml={printBody} watermark={printWatermark} docKind="lab" facility={printFacility} />

<AlertDialog.Root bind:open={verifyConfirmOpen}>
  <AlertDialog.Portal>
    <AlertDialog.Overlay class="bg-black/50" />
    <AlertDialog.Content class="w-[min(92vw,440px)] bg-card text-card-foreground p-5 gap-0 data-[size=default]:max-w-[440px] data-[size=default]:sm:max-w-[440px]">
      <AlertDialog.Header class="text-left place-items-start">
        <AlertDialog.Title class="text-lg font-semibold">Complete &amp; release results?</AlertDialog.Title>
        <AlertDialog.Description>Release {enteredCount} of {view.tests.length} results for {view.patient_name}?{hasCritical ? ` Critical value(s) flagged — notified: ${verify.critical_notified_to}.` : ' Some tests do not have results yet.'}</AlertDialog.Description>
      </AlertDialog.Header>
      <AlertDialog.Footer class="mx-0 mb-0 mt-5 border-t-0 bg-transparent p-0 rounded-none flex-row justify-end">
        <AlertDialog.Cancel>Cancel</AlertDialog.Cancel>
        <AlertDialog.Action
          onclick={() => {
            void submitVerify();
            verifyConfirmOpen = false;
          }}>Complete &amp; release</AlertDialog.Action
        >
      </AlertDialog.Footer>
    </AlertDialog.Content>
  </AlertDialog.Portal>
</AlertDialog.Root>

{#snippet footer(requestClose: () => void)}
  <div class="flex justify-end gap-2">
    <Button variant="secondary" onclick={requestClose}>Keep order</Button>
    <Button variant="destructive" disabled={(cancellingOrder) || (!cancelReason.trim())} onclick={() => void submitCancelOrder()} aria-busy={cancellingOrder || undefined}>{#if cancellingOrder}<LoaderCircle class="animate-spin" />{/if}Yes, cancel order</Button>
  </div>
{/snippet}

<Dialog.Root bind:open={cancelOrderOpen}>
  <Dialog.Portal>
    <Dialog.Overlay class="bg-black/50" />
    <Dialog.Content
      showCloseButton={false}
      onOpenAutoFocus={focusFirstField}
      class="bg-card text-card-foreground gap-0 p-0 max-w-none sm:max-w-none flex max-h-[88vh] w-[min(92vw,580px)] flex-col overflow-hidden rounded-xl border border-border shadow-xl"
    >
      <div class="flex shrink-0 items-start gap-3 px-5 pt-5 pb-4">
        <div class="min-w-0 flex-1">
          <Dialog.Title class="text-lg font-semibold">Cancel lab order?</Dialog.Title>
          <Dialog.Description class="sr-only">This removes the order from the worklist and drops any unpaid lab charge on the visit bill.</Dialog.Description>
        </div>
        <Button variant="ghost" size="icon-sm" class="shrink-0" aria-label="Close" onclick={() => (cancelOrderOpen = false)}><X size={16} /></Button>
      </div>
      <div class="min-h-0 flex-1 overflow-y-auto px-5 pb-5 @container">
  <Field label="Reason for cancelling" forId="la-cancel-reason" required>
    <Input id="la-cancel-reason" class="min-h-8" required bind:value={cancelReason} placeholder="e.g. ordered for the wrong patient" />
  </Field>
      </div>
      <div class="shrink-0 border-t border-border bg-card px-5 py-3">{@render footer(() => (cancelOrderOpen = false))}</div>
    </Dialog.Content>
  </Dialog.Portal>
</Dialog.Root>
