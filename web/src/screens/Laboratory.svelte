<script lang="ts">
  import {
    amendLabResult,
    createLabOrder,
    createLabTest,
    enterLabResult,
    getLabOrder,
    getPatient,
    listLabOrders,
    listLabTests,
    patientLabResults,
    patientLabTrend,
    recordLabSample,
    setLabTestPrice,
    ugx,
    uuid,
    verifyLabOrder,
    fmtDate,
    type LabOrderView,
    type LabResult,
    type LabTest,
  } from '../lib/api';
  import AlertDialog from '../lib/components/ui/AlertDialog.svelte';
  import Dialog from '../lib/components/ui/Dialog.svelte';
  import PatientPicker from '../lib/components/PatientPicker.svelte';
  import Button from '../lib/components/ui/Button.svelte';
  import Field from '../lib/components/ui/Field.svelte';
  import EncounterPicker from '../lib/components/EncounterPicker.svelte';
  import { selectPatient, showToast, store } from '../lib/store.svelte';
  import { ArrowLeft, Check, FlaskConical, Plus, Printer, TestTubeDiagonal, X } from 'lucide-svelte';
  import { escapeHtml, letterhead, metaStrip, openPrintWindow } from '../lib/printReport';
  import Badge, { badgeVariant } from '../lib/components/ui/Badge.svelte';
  import SegmentedControl from '../lib/components/ui/SegmentedControl.svelte';
  import Select from '../lib/components/ui/Select.svelte';

  let tests = $state<LabTest[]>([]);
  let orders = $state<LabOrderView[]>([]);
  let view = $state<LabOrderView | null>(null);
  let testQuery = $state('');
  let statusFilter = $state('');
  let pickedTests = $state<string[]>([]);
  let orderPriority = $state('ROUTINE');
  let orderReason = $state('');
  let savingOrder = $state(false);
  // Catalogue typeahead: search filters the loaded catalogue
  // client-side; picking a result turns it into a removable chip.
  let labSearchOpen = $state(false);
  let labHighlight = $state(0);
  const labMatches = $derived.by(() => {
    const q = testQuery.trim().toLowerCase();
    const pool = tests.filter((t) => !pickedTests.includes(t.id));
    const hits = q
      ? pool.filter((t) => [t.display_name, t.local_code, t.specimen_type, t.category, t.synonyms ?? ''].join(' ').toLowerCase().includes(q))
      : pool;
    return hits.slice(0, 8);
  });

  function pickLabTest(t: LabTest) {
    pickedTests = [...pickedTests, t.id];
    testQuery = '';
    labHighlight = 0;
    labSearchOpen = false;
    requestAnimationFrame(() => document.getElementById('la-test-search')?.focus());
  }

  function onLabSearchKeydown(e: KeyboardEvent) {
    if (e.key === 'ArrowDown' && labMatches.length) {
      e.preventDefault();
      labHighlight = Math.min(labHighlight + 1, labMatches.length - 1);
    } else if (e.key === 'ArrowUp' && labMatches.length) {
      e.preventDefault();
      labHighlight = Math.max(labHighlight - 1, 0);
    } else if (e.key === 'Enter') {
      const pick = labMatches[labHighlight];
      if (pick) {
        e.preventDefault();
        pickLabTest(pick);
      }
    } else if (e.key === 'Escape') {
      labSearchOpen = false;
    }
  }
  let newOrderOpen = $state(false);
  let detailEl = $state<HTMLElement | null>(null);
  let ordersEl = $state<HTMLElement | null>(null);
  let flashDetail = $state(false);
  let showCustomTest = $state(false);
  let newTest = $state({ display_name: '', category: '', specimen_type: '', tube_type: '', unit: '', ref_low: '', ref_high: '', price_ugx: '0', value_type: 'NUMERIC' });
  let newTestOtherTube = $state('');
  let sample = $state({ specimen_type: '', tube_type: '', condition: 'ACCEPTABLE' });
  let sampleOtherTube = $state('');
  let savingSample = $state(false);
  // Batch result entry: one value per component test id, typed by value_type.
  let resultValues = $state<Record<string, string>>({});
  let savingResults = $state(false);
  let verify = $state({ comment: '', critical_notified_to: '' });
  let savingVerify = $state(false);
  let verifyConfirmOpen = $state(false);
  let verifyKey = $state('');
  let amend = $state({ result_id: '', reason: '', value_numeric: '', value_text: '' });
  let amendOpenFor = $state<string | null>(null);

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
  let savingPriceId = $state<string | null>(null);
  const priceMatches = $derived.by(() => {
    const q = priceQuery.trim().toLowerCase();
    return q
      ? tests.filter((t) => [t.display_name, t.local_code, t.category].join(' ').toLowerCase().includes(q))
      : tests;
  });

  async function saveTestPrice(t: LabTest) {
    const price = Number(priceDrafts[t.id] ?? t.price_ugx);
    if (!Number.isFinite(price) || price < 0) return showToast('Price must be 0 or more', 'err');
    savingPriceId = t.id;
    try {
      await setLabTestPrice(t.id, price);
      const next = { ...priceDrafts };
      delete next[t.id];
      priceDrafts = next;
      showToast(`${t.display_name} price set to ${ugx(price)}`);
      await load();
    } catch (e) {
      showToast(e instanceof Error ? e.message : 'Could not save price', 'err');
    } finally {
      savingPriceId = null;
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
      const dirty = Object.values(resultValues).some((v) => String(v).trim() !== '');
      if (dirty) localStorage.setItem(key, JSON.stringify(resultValues));
      else localStorage.removeItem(key);
    }
  });
  let patientResults = $state<LabResult[]>([]);
  let trendTestId = $state('');
  let trend = $state<LabResult[]>([]);

  async function load() {
    try {
      [tests, orders] = await Promise.all([listLabTests(''), listLabOrders(statusFilter)]);
    } catch (e) {
      showToast(e instanceof Error ? e.message : 'Load failed', 'err');
    }
  }
  $effect(() => {
    void store.refreshTick;
    void load();
  });

  async function openOrder(id: string) {
    try {
      view = await getLabOrder(id);
      const tubeSel = tubeSelection(view.items[0]?.tube_type_snapshot ?? view.tests[0]?.tube_type);
      sample = { specimen_type: view.tests[0]?.specimen_type ?? '', tube_type: tubeSel.tube_type, condition: 'ACCEPTABLE' };
      sampleOtherTube = tubeSel.other;
      verify = { comment: '', critical_notified_to: '' };
      amend = { result_id: '', reason: '', value_numeric: '', value_text: '' };
      amendOpenFor = null;
      let restored: Record<string, string> = {};
      try {
        const raw = localStorage.getItem(resultDraftKey(id));
        if (raw) restored = JSON.parse(raw) as Record<string, string>;
      } catch {
        // ignore corrupt draft
      }
      resultValues = restored;
      // Stacked layout: bring the detail to the reader instead of
      // leaving it far below the worklist. (Side-by-side panes on
      // desktop already show it; no jump needed there.)
      if (window.innerWidth < 1024) {
        requestAnimationFrame(() => {
          detailEl?.scrollIntoView({ behavior: 'smooth', block: 'start' });
          flashDetail = true;
          window.setTimeout(() => (flashDetail = false), 1500);
        });
      }
    } catch (e) {
      showToast(e instanceof Error ? e.message : 'Load failed', 'err');
    }
  }

  async function submitTest(ev: SubmitEvent) {
    ev.preventDefault();
    try {
      await createLabTest({
        display_name: newTest.display_name,
        category: newTest.category || null,
        specimen_type: newTest.specimen_type || null,
        unit: newTest.unit || null,
        ref_low: newTest.ref_low ? Number(newTest.ref_low) : null,
        ref_high: newTest.ref_high ? Number(newTest.ref_high) : null,
        price_ugx: Number(newTest.price_ugx),
        value_type: newTest.value_type,
        synonyms: null, tube_type: resolveTube(newTest.tube_type, newTestOtherTube), loinc_code: null,
        critical_low: null, critical_high: null, ref_text: null,
        allowed_values: [], normal_values: [], plain_explanation: null,
        quick_comments: [], component_ids: [],
      });
      showToast('Test added to catalogue');
      newTest = { display_name: '', category: '', specimen_type: '', tube_type: '', unit: '', ref_low: '', ref_high: '', price_ugx: '0', value_type: 'NUMERIC' };
      newTestOtherTube = '';
      await load();
    } catch (e) {
      showToast(e instanceof Error ? e.message : 'Save failed', 'err');
    }
  }

  async function submitOrder() {
    if (savingOrder) return;
    if (!store.patient) return showToast('Pick a patient first', 'err');
    if (!pickedTests.length) return showToast('Search and add at least one test', 'err');
    savingOrder = true;
    try {
      const order = await createLabOrder({
        patient_id: store.patient.id,
        encounter_id: store.encounterId || null,
        test_ids: pickedTests,
        priority: orderPriority,
        reason: orderReason.trim() || null,
      }, uuid());
      showToast(`Order ${order.order_number} created`);
      pickedTests = [];
      orderPriority = 'ROUTINE';
      orderReason = '';
      newOrderOpen = false;
      await load();
      await openOrder(order.id);
    } catch (e) {
      showToast(e instanceof Error ? e.message : 'Order failed', 'err');
    } finally {
      savingOrder = false;
    }
  }

  async function submitSample(ev: SubmitEvent) {
    ev.preventDefault();
    if (!view || savingSample) return;
    savingSample = true;
    try {
      await recordLabSample(view.order.id, {
        specimen_type: sample.specimen_type || null,
        tube_type: resolveTube(sample.tube_type, sampleOtherTube),
        condition: sample.condition || null,
        collected_at: null,
        received_at: null,
      });
      showToast('Sample recorded');
      view = await getLabOrder(view.order.id);
    } catch (e) {
      showToast(e instanceof Error ? e.message : 'Sample failed', 'err');
    } finally {
      savingSample = false;
    }
  }

  async function submitResults(ev: SubmitEvent) {
    ev.preventDefault();
    if (!view || savingResults) return;
    const orderId = view.order.id;
    const sampleId = view.samples[0]?.id ?? null;
    const entries = view.tests.filter((t) => String(resultValues[t.id] ?? '').trim() !== '');
    if (!entries.length) return showToast('Enter at least one result', 'err');
    savingResults = true;
    let ok = 0;
    let failed = 0;
    try {
      for (const t of entries) {
        const raw = String(resultValues[t.id] ?? '').trim();
        try {
          await enterLabResult(orderId, {
            component_test_id: t.id,
            sample_id: sampleId,
            value_numeric: t.value_type === 'NUMERIC' ? Number(raw) : null,
            value_text: t.value_type === 'TEXT' ? raw : null,
            value_code: t.value_type === 'CODED' ? raw : null,
          });
          ok += 1;
          const next = { ...resultValues };
          delete next[t.id];
          resultValues = next;
        } catch {
          failed += 1;
        }
      }
      showToast(
        failed ? `Entered ${ok}, ${failed} failed — values kept for retry` : `Entered ${ok} result${ok === 1 ? '' : 's'}`,
        failed && !ok ? 'err' : 'ok',
      );
      view = await getLabOrder(orderId);
    } catch (e) {
      showToast(e instanceof Error ? e.message : 'Result failed', 'err');
    } finally {
      savingResults = false;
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
    savingVerify = true;
    try {
      view = await verifyLabOrder(view.order.id, {
        comment: verify.comment || null,
        critical_notified_to: verify.critical_notified_to || null,
      }, verifyKey);
      showToast('Order verified and charged to invoice');
      localStorage.removeItem(resultDraftKey(view.order.id));
      resultValues = {};
      await load();
    } catch (e) {
      showToast(e instanceof Error ? e.message : 'Verify failed', 'err');
    } finally {
      savingVerify = false;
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
        value_text: test?.value_type === 'TEXT' ? amend.value_text || null : null,
        value_code: test?.value_type === 'CODED' ? amend.value_text || null : null,
      });
      showToast('Amendment saved as a new result row');
      amend = { result_id: '', reason: '', value_numeric: '', value_text: '' };
      amendOpenFor = null;
      if (view) view = await getLabOrder(view.order.id);
    } catch (e) {
      showToast(e instanceof Error ? e.message : 'Amend failed', 'err');
    }
  }

  async function loadPatientResults() {
    if (!store.patient) return;
    try {
      patientResults = await patientLabResults(store.patient.id, false);
    } catch (e) {
      showToast(e instanceof Error ? e.message : 'Load failed', 'err');
    }
  }
  async function loadTrend() {
    if (!store.patient || !trendTestId) return;
    try {
      trend = await patientLabTrend(store.patient.id, trendTestId);
    } catch (e) {
      showToast(e instanceof Error ? e.message : 'Load failed', 'err');
    }
  }

  /** Printable A4 result report for the selected order. */
  async function printLabResult() {
    if (!view) return;
    const v = view;
    const patient = await getPatient(v.order.patient_id).catch(() => null);
    const preliminary =
      v.order.status !== 'COMPLETED' || v.results.some((r) => r.status !== 'VERIFIED');
    const rows = v.tests
      .map((t) => {
        const entered = v.results.find((r) => r.component_test_id === t.id);
        const value = entered
          ? `${entered.value_numeric ?? entered.value_text ?? entered.value_code ?? '—'}${entered.unit_snapshot ? ` ${entered.unit_snapshot}` : ''}`
          : 'Not entered';
        const refLow = entered?.ref_low_snapshot ?? t.ref_low;
        const refHigh = entered?.ref_high_snapshot ?? t.ref_high;
        const ref = refLow != null || refHigh != null ? `${refLow ?? '—'}–${refHigh ?? '—'}` : (entered?.ref_text_snapshot ?? t.ref_text ?? '—');
        const flag = entered
          ? `<span class="${entered.flag === 'HH' || entered.flag === 'LL' ? 'flag-critical' : ['H', 'L', 'A'].includes(entered.flag) ? 'flag-abnormal' : ''}">${escapeHtml(entered.flag_label)}</span>`
          : '<span class="muted">—</span>';
        return `<tr><td><strong>${escapeHtml(t.display_name)}</strong></td><td>${escapeHtml(value)}</td><td>${escapeHtml(ref)}</td><td>${flag}</td></tr>`;
      })
      .join('');
    const samples = v.samples.length
      ? v.samples.map((s) => `${escapeHtml(s.accession_number)} · ${escapeHtml(s.specimen_type)}${s.tube_type ? ` · ${escapeHtml(s.tube_type)}` : ''} · ${escapeHtml(s.status)}`).join('<br>')
      : '—';
    const verifiedLine = v.order.verified_at
      ? `Verified ${fmtDate(v.order.verified_at)}${v.order.critical_notified_to ? ` · Critical notified to ${escapeHtml(v.order.critical_notified_to)}` : ''}`
      : 'Not yet verified';
    const body =
      letterhead(`Order ${v.order.order_number}`) +
      `<div class="doc-title">Laboratory &amp; Imaging Result</div>` +
      `<p class="doc-sub">${preliminary ? 'Preliminary — not yet verified' : 'Final verified result'}</p>` +
      metaStrip([
        ['Patient', `${v.patient_number} — ${v.patient_name}`],
        ['Sex / DOB', patient ? `${patient.sex} · ${patient.date_of_birth ?? '—'}` : ''],
        ['Blood group', patient?.blood_group ?? ''],
        ['Order', v.order.order_number],
        ['Ordered', fmtDate(v.order.created_at)],
        ['Priority', v.order.priority],
        ['Reason', v.order.reason ?? ''],
      ]) +
      `<h3 class="section">Results</h3>
       <table class="report"><thead><tr><th>Test</th><th>Result</th><th>Reference</th><th>Flag</th></tr></thead><tbody>${rows}</tbody></table>
       <h3 class="section">${isImaging ? 'Study' : 'Samples'}</h3>
       <p style="margin:0;">${samples}</p>
       <div class="footer"><span>${escapeHtml(verifiedLine)}</span><span>Printed ${escapeHtml(new Date().toLocaleString())} · ${escapeHtml(v.order.order_number)}</span></div>`;
    if (!openPrintWindow(`Lab result ${v.order.order_number}`, body, preliminary ? 'PRELIMINARY' : undefined)) {
      showToast('Popup blocked — allow popups for this site to print', 'err');
    }
  }
</script>

<div class="mb-4 flex flex-wrap items-center gap-3">
  <div>
    <h3 class="font-semibold">Orders worklist</h3>
    <p class="muted text-sm">Pick an order to record its sample, enter results and verify.</p>
  </div>
  <Button variant="primary" class="ml-auto" onclick={() => (newOrderOpen = true)}><Plus size={14} aria-hidden="true" /> New order</Button>
</div>

<div class="grid gap-4 lg:grid-cols-[380px_minmax(0,1fr)]">
  <div class="space-y-4" bind:this={ordersEl}>
    <section class="card lg:sticky lg:top-4 lg:z-10">
      <div class="mb-2 flex items-center gap-2">
        <h3 class="font-semibold">Orders</h3>
        <Select class="ml-auto w-40" allowEmpty bind:value={statusFilter} placeholder="All statuses" onchange={load} options={[{ value: '', label: 'All statuses' }, ...['ORDERED', 'IN_PROGRESS', 'COMPLETED', 'CANCELLED'].map((v) => ({ value: v, label: v.replace('_', ' ') }))]} />
      </div>
      <div class="space-y-1.5" aria-label="Lab orders">
        {#each orders as o (o.order.id)}
          {@const selected = view?.order.id === o.order.id}
          <button
            type="button"
            aria-current={selected ? 'true' : undefined}
            class="btn w-full justify-start gap-2 px-3 py-2 text-left {selected ? 'btn-primary' : ''}"
            onclick={() => openOrder(o.order.id)}
          >
            <span class="min-w-0 flex-1 leading-tight">
              <span class="block truncate font-semibold">{o.order.order_number}</span>
              <span class="block truncate text-xs opacity-75">{o.patient_number} · {o.patient_name}</span>
            </span>
            <Badge variant={badgeVariant(o.order.status)}>{o.order.status}</Badge>
          </button>
        {/each}
        {#if !orders.length}<p class="muted text-sm">No orders.</p>{/if}
      </div>
    </section>

    <section class="card">
      <h4 class="mb-1 font-semibold">Lab & imaging prices</h4>
      <p class="muted mb-2 text-xs">Changes apply to future orders. Panels priced UGX 0 charge the sum of their components.</p>
      <input class="input mb-2" type="text" placeholder="Search tests…" aria-label="Search tests to price" bind:value={priceQuery} />
      <div class="max-h-80 space-y-1 overflow-auto pr-1">
        {#each priceMatches as t (t.id)}
          {@const draft = priceDrafts[t.id]}
          <div class="flex items-center gap-2">
            <div class="min-w-0 flex-1 leading-tight">
              <p class="truncate text-sm font-medium">{t.display_name}</p>
              <p class="muted truncate text-xs">{t.local_code} · {t.category}{t.is_panel ? ' · panel' : ''}</p>
            </div>
            <input
              class="input w-24 shrink-0"
              type="number"
              min="0"
              step="1"
              aria-label={`Price for ${t.display_name}`}
              value={draft ?? String(t.price_ugx)}
              oninput={(e) => (priceDrafts = { ...priceDrafts, [t.id]: (e.currentTarget as HTMLInputElement).value })}
            />
            <Button
              size="sm"
              loading={savingPriceId === t.id}
              disabled={draft === undefined || Number(draft) === t.price_ugx}
              onclick={() => saveTestPrice(t)}
            >Save</Button>
          </div>
        {/each}
        {#if !priceMatches.length}<p class="muted text-sm">No tests match.</p>{/if}
      </div>
    </section>

    <section class="card">
      <div class="flex items-center gap-2">
        <h4 class="font-semibold">Custom test</h4>
        <Button variant="ghost" size="sm" class="ml-auto" onclick={() => (showCustomTest = !showCustomTest)}>{showCustomTest ? 'Hide' : 'Show form'}</Button>
      </div>
      {#if showCustomTest}
      <form class="mt-3 grid grid-cols-2 gap-2" onsubmit={submitTest}>
        <Field label="Display name" forId="la-display-name" required class="col-span-2"><input id="la-display-name" class="input" required bind:value={newTest.display_name} /></Field>
        <Field label="Category" forId="la-category"><input id="la-category" class="input" list="la-category-list" bind:value={newTest.category} /></Field>
        <datalist id="la-category-list">{#each categoryOptions as c (c)}<option value={c}></option>{/each}</datalist>
        <Field label="Specimen" forId="la-specimen"><input id="la-specimen" class="input" list="la-custom-specimen-list" bind:value={newTest.specimen_type} placeholder="Serum, Whole blood…" /></Field>
        <datalist id="la-custom-specimen-list">{#each specimenOptions as s (s)}<option value={s}></option>{/each}</datalist>
        <Field label="Unit" forId="la-unit"><input id="la-unit" class="input" list="la-unit-list" bind:value={newTest.unit} /></Field>
        <datalist id="la-unit-list">{#each unitOptions as u (u)}<option value={u}></option>{/each}</datalist>
        <Field label="Tube">
          <Select ariaLabel="Tube type for custom test" allowEmpty bind:value={newTest.tube_type} placeholder="— select —" options={[{ value: '', label: '— select —' }, ...TUBE_TYPES.map((v) => ({ value: v, label: v }))]} />
          {#if newTest.tube_type === 'Other'}
            <input class="input mt-1" aria-label="Other tube type for custom test" bind:value={newTestOtherTube} placeholder="e.g. Heparin - Green Top" />
          {/if}
        </Field>
        <Field label="Price UGX" forId="la-price-ugx"><input id="la-price-ugx" class="input" type="number" min="0" bind:value={newTest.price_ugx} /></Field>
        <Field label="Ref low" forId="la-ref-low"><input id="la-ref-low" class="input" type="number" step="any" bind:value={newTest.ref_low} /></Field>
        <Field label="Ref high" forId="la-ref-high"><input id="la-ref-high" class="input" type="number" step="any" bind:value={newTest.ref_high} /></Field>
        <div><Button type="submit"><Plus size={14} aria-hidden="true" /> Add test</Button></div>
      </form>
      {/if}
    </section>

    <section class="card">
      <h4 class="mb-2 font-semibold">Patient results & trend</h4>
      {#if store.patient}
        <Button onclick={loadPatientResults} class="mb-2">Load results for {store.patient.patient_number}</Button>
        {#if patientResults.length}
          <div class="overflow-x-auto">
          <table class="tbl">
            <thead><tr><th>Test</th><th>Value</th><th>Flag</th><th>Status</th><th>Date</th></tr></thead>
            <tbody>
              {#each patientResults as r (r.id)}
                <tr><td>{r.display_name_snapshot}</td><td>{r.value_numeric ?? r.value_text ?? '—'} {r.unit_snapshot ?? ''}</td>
                <td><Badge variant={badgeVariant(r.flag)}>{r.flag_label}</Badge></td>
                <td>{r.status}</td><td>{fmtDate(r.created_at)}</td></tr>
              {/each}
            </tbody>
          </table>
          </div>
        {/if}
        <div class="mt-3 flex items-end gap-2">
          <Field label="Trend by test" class="flex-1">
            <Select ariaLabel="Trend by test" allowEmpty bind:value={trendTestId} placeholder="— select test —" options={[{ value: '', label: '— select test —' }, ...tests.map((t) => ({ value: t.id, label: t.display_name }))]} />
          </Field>
          <Button onclick={loadTrend}>Show trend</Button>
        </div>
        {#if trend.length}
          <div class="mt-2 overflow-x-auto">
            <table class="tbl">
              <thead><tr><th>Date</th><th>Value</th><th>Flag</th></tr></thead>
              <tbody>{#each trend as r (r.id)}<tr><td>{fmtDate(r.created_at)}</td><td>{r.value_numeric ?? r.value_text ?? '—'}</td><td>{r.flag_label}</td></tr>{/each}</tbody>
            </table>
          </div>
        {/if}
      {:else}
        <p class="muted text-sm">Pick a patient (New order, or the Patients screen) to see results here.</p>
      {/if}
    </section>
  </div>

  <div class="min-w-0">
    {#if view}
      <section class="card scroll-mt-2 transition-shadow {flashDetail ? 'ring-2 ring-accent' : ''}" bind:this={detailEl}>
        <div class="sticky top-0 z-10 -mx-4 -mt-4 mb-3 flex flex-wrap items-center gap-2 border-b border-border bg-surface px-4 pt-4 pb-3">
          <Button size="sm" class="lg:hidden" onclick={backToOrders}><ArrowLeft size={13} aria-hidden="true" /> Orders</Button>
          <h3 class="font-semibold">{view.order.order_number} — {view.patient_name} ({view.patient_number})</h3>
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
        {#if view.order.status === 'COMPLETED' && !view.order.charged_at && view.order.encounter_id}
          <p class="mb-3 rounded-lg border border-warning bg-accent-soft px-3 py-2 text-sm font-semibold text-warning">
            Verified but not charged — the encounter invoice was already paid when this was verified. Arrange the lab charge with Billing.
          </p>
        {/if}
        <p class="label mt-3">Items</p>
        <ul class="text-sm">{#each view.items as it (it.id)}<li>{it.display_name_snapshot} — {ugx(it.price_snapshot)}</li>{/each}</ul>

        <p class="label mt-3">{isImaging ? 'Study' : 'Samples'}</p>
        {#if view.samples.length}
          <ul class="text-sm">{#each view.samples as s (s.id)}<li>{s.accession_number} · {s.specimen_type}{#if s.tube_type} · {s.tube_type}{/if} · {s.status}</li>{/each}</ul>
        {/if}
        <form class="mt-2 grid grid-cols-3 gap-2" onsubmit={submitSample}>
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

        <p class="label mt-4">Results</p>
        {#if view.results.length}
          <table class="tbl">
            <thead><tr><th>Test</th><th>Value</th><th>Flag</th><th>Status</th><th></th></tr></thead>
            <tbody>
              {#each view.results as r (r.id)}
                <tr><td>{r.display_name_snapshot}</td><td>{r.value_numeric ?? r.value_text ?? r.value_code ?? '—'} {r.unit_snapshot ?? ''}</td>
                <td><Badge variant={badgeVariant(r.flag)}>{r.flag_label}</Badge></td><td>{r.status}</td>
                <td class="whitespace-nowrap"><Button size="sm" onclick={() => { amend = { result_id: r.id, reason: '', value_numeric: '', value_text: '' }; amendOpenFor = r.id; }}>Amend</Button></td></tr>
              {/each}
            </tbody>
          </table>
        {/if}

        {#if view.tests.length}
        <form class="mt-3" onsubmit={submitResults}>
          <p class="label">Enter results — one row per component; blank rows are skipped</p>
          {#if isImaging}<p class="muted mb-2 text-xs">Write the imaging report below (findings + conclusion).</p>{/if}
          <div class="space-y-2">
            {#each view.tests as t (t.id)}
              {@const entered = view.results.find((r) => r.component_test_id === t.id)}
              <div class="grid grid-cols-[1fr_180px] items-end gap-2">
                <div>
                  <p class="text-sm font-medium">{t.display_name}{t.unit ? ` (${t.unit})` : ''}</p>
                  <p class="muted text-xs">
                    {#if t.ref_low != null || t.ref_high != null}Ref {t.ref_low ?? '—'}–{t.ref_high ?? '—'} · {/if}
                    {#if entered}Entered: {entered.value_numeric ?? entered.value_text ?? entered.value_code ?? '—'} ({entered.flag_label}){:else}Not entered{/if}
                  </p>
                </div>
                {#if t.value_type === 'NUMERIC'}
                  <input id={`la-result-${t.id}`} class="input" type="number" step="any" aria-label={`Result for ${t.display_name}`} bind:value={resultValues[t.id]} />
                {:else if t.value_type === 'CODED' && t.allowed_values.length}
                  <Select ariaLabel={`Result for ${t.display_name}`} allowEmpty bind:value={resultValues[t.id]} placeholder="— select —" options={[{ value: '', label: '— select —' }, ...t.allowed_values.map((v) => ({ value: v, label: v }))]} />
                {:else}
                  <input id={`la-result-${t.id}`} class="input" aria-label={`Result for ${t.display_name}`} bind:value={resultValues[t.id]} />
                {/if}
              </div>
            {/each}
          </div>
          <Button variant="primary" type="submit" loading={savingResults} class="mt-3"><FlaskConical size={14} aria-hidden="true" /> {savingResults ? 'Entering…' : 'Enter results'}</Button>
        </form>
        {/if}

        <form class="mt-3 grid grid-cols-2 gap-2 border-t pt-3 border-border" onsubmit={requestVerify}>
          <Field label="Verify comment" forId="la-verify-comment"><input id="la-verify-comment" class="input" bind:value={verify.comment} /></Field>
          <Field label="Critical notified to (if HH/LL)" forId="la-critical-notified-to-if-hh-ll" required={hasCritical} hint={hasCritical ? 'Critical value present — who was notified is required' : undefined}><input id="la-critical-notified-to-if-hh-ll" class="input" bind:value={verify.critical_notified_to} /></Field>
          <div><Button variant="primary" type="submit" loading={savingVerify}>Verify order & charge</Button></div>
        </form>

        {#if amendOpenFor}
          {@const current = view.results.find((r) => r.id === amendOpenFor)}
          {@const currentTest = view.tests.find((t) => t.id === current?.component_test_id)}
          <form class="mt-3 border-t pt-3 border-border" onsubmit={submitAmend}>
            <p class="label">Amend result (creates a new row)</p>
            {#if current}
              <p class="muted mb-2 text-sm">Current: <strong>{current.display_name_snapshot}</strong> — {current.value_numeric ?? current.value_text ?? current.value_code ?? '—'} {current.unit_snapshot ?? ''} ({current.flag_label})</p>
            {/if}
            <div class="grid grid-cols-2 gap-2">
              <Field label="Reason" forId="la-reason" required><input id="la-reason" class="input" required bind:value={amend.reason} /></Field>
              {#if currentTest?.value_type === 'NUMERIC'}
                <Field label="New numeric" forId="la-new-numeric" required><input id="la-new-numeric" class="input" type="number" step="any" required bind:value={amend.value_numeric} /></Field>
              {:else}
                <Field label="New text" forId="la-new-text" required><input id="la-new-text" class="input" required bind:value={amend.value_text} /></Field>
              {/if}
            </div>
            <div class="mt-2 flex gap-2">
              <Button type="submit"><Check size={14} aria-hidden="true" /> Save amendment</Button>
              <Button type="button" onclick={() => (amendOpenFor = null)}>Cancel</Button>
            </div>
          </form>
        {/if}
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
    {/if}
  </div>
</div>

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
    <div class="relative">
      <input id="la-test-search" class="input" type="text" placeholder="Search catalogue e.g. haemoglobin, malaria, FBC…" autocomplete="off" aria-label="Search lab tests" bind:value={testQuery}
        oninput={() => { labSearchOpen = true; labHighlight = 0; }} onfocus={() => { labSearchOpen = true; labHighlight = 0; }} onkeydown={onLabSearchKeydown} />
      {#if labSearchOpen && labMatches.length}
        <div class="absolute top-full z-20 mt-1 max-h-56 w-full overflow-auto rounded-lg border border-border bg-surface shadow-lg" role="listbox" aria-label="Lab tests">
          {#each labMatches as t, i (t.id)}
            <button type="button" class="flex w-full items-center gap-2 px-3 py-1.5 text-left text-sm hover:opacity-90 {i === labHighlight ? 'bg-accent-soft' : ''}" onmouseenter={() => (labHighlight = i)} onclick={() => pickLabTest(t)}>
              <span class="min-w-0 truncate">{t.display_name} <span class="muted">· {t.local_code} · {t.specimen_type}{t.is_panel ? ' · panel' : ''}</span></span>
              <span class="muted ml-auto shrink-0 text-xs">{ugx(t.price_ugx)}</span>
            </button>
          {/each}
        </div>
      {:else if labSearchOpen && testQuery.trim()}
        <p class="muted mt-1 text-sm">No tests match “{testQuery.trim()}”.</p>
      {/if}
    </div>
    {#if pickedTests.length}
      <div class="mt-2 flex flex-wrap items-center gap-1">
        <span class="muted text-xs">Selected:</span>
        {#each pickedTests as id (id)}
          {@const t = tests.find((x) => x.id === id)}
          {#if t}
            <button type="button" class="flex items-center gap-1 rounded-full border border-border px-2 py-0.5 text-xs hover:bg-surface2" aria-label={`Remove ${t.display_name} from order`} onclick={() => (pickedTests = pickedTests.filter((x) => x !== id))}>
              {t.display_name} <X size={11} aria-hidden="true" />
            </button>
          {/if}
        {/each}
        <span class="ml-auto text-sm font-semibold">{ugx(pickedTests.reduce((s, id) => s + (tests.find((t) => t.id === id)?.price_ugx ?? 0), 0))}</span>
      </div>
    {/if}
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

{#if view}
  <AlertDialog
    bind:open={verifyConfirmOpen}
    title="Verify order & charge?"
    description={`Verify ${view.order.order_number} for ${view.patient_number} ${view.patient_name} and charge ${ugx(orderTotal)} to the invoice?${hasCritical ? ` Critical value(s) flagged — notified: ${verify.critical_notified_to}.` : ''}`}
    confirmLabel="Verify & charge"
    onConfirm={() => void submitVerify()}
  />
{/if}
