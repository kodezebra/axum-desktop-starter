<script lang="ts">
  import {
    archiveMedicine,
    createMedicine,
    dispensePrescription,
    getPrescription,
    listMedicines,
    listPendingPrescriptions,
    nextBatchNumber,
    receiveStockBulk,
    restoreMedicine,
    searchDrugReference,
    setMedicinePrice,
    ugx,
    uuid,
    type DrugReferenceHit,
    type MedicineStock,
  } from '../lib/api';
  import { showToast } from '../lib/store.svelte';
  import Button from '../lib/components/ui/Button.svelte';
  import Field from '../lib/components/ui/Field.svelte';
  import { ArrowLeft, Plus, TriangleAlert, X } from 'lucide-svelte';
  import AlertDialog from '../lib/components/ui/AlertDialog.svelte';
  import DatePicker from '../lib/components/ui/DatePicker.svelte';
  import Select from '../lib/components/ui/Select.svelte';
  import CommandPicker, { type CommandOption } from '../lib/components/CommandPicker.svelte';
  import { createPickerSearch } from '../lib/pickerSearch.svelte';
  import Badge, { badgeVariant } from '../lib/components/ui/Badge.svelte';
  import Tabs from '../lib/components/ui/Tabs.svelte';
  import { createQuery, createMutation, useQueryClient } from '@tanstack/svelte-query';

  const qc = useQueryClient();
  // The admin catalogue loads every medicine (active + removed);
  // removed ones are hidden from this table and from pickers unless
  // "Show removed" is ticked, so they can be restored if a mistake.
  let showRemovedMedicines = $state(false);
  const medicinesQuery = createQuery(() => ({
    queryKey: ['medicines-admin'],
    queryFn: () => listMedicines(false, '', 500),
    staleTime: 30_000,
  }));
  const medicines = $derived(medicinesQuery.data ?? []);
  const visibleMedicines = $derived(showRemovedMedicines ? medicines : medicines.filter((m) => m.is_active));
  // Receive-stock picker: server-side search (50/page, debounced) — rendering
  // every medicine as a picker item froze typing on large catalogues.
  const receiveSearch = createPickerSearch<MedicineStock>('medicines-search-admin', (q) => listMedicines(true, q, 50));
  const receiveResults = $derived(receiveSearch.results);
  const receiveLoading = $derived(receiveSearch.loading);
  const receiveError = $derived(receiveSearch.error);
  const searchReceiveMedicines = (q: string) => receiveSearch.search(q);
  const medicineOptions = $derived<CommandOption[]>(
    receiveResults.map((m) => ({ id: m.id, label: m.name, detail: m.code, keywords: [m.name, m.code, m.generic_name ?? '', m.strength ?? ''] })),
  );
  // Add-medicine search & fill: one grouped picker over the clinic's
  // own catalogue (duplicate guard) and the seeded drug reference
  // (autofills generic/strength/form for genuinely new medicines).
  const addMedSearch = createPickerSearch<MedicineStock>('medicines-search-add', (q) => listMedicines(false, q, 50));
  const refSearch = createPickerSearch<DrugReferenceHit>('drug-reference-search', (q) => searchDrugReference(q));
  let addPickId = $state('');
  let addRefId = $state<string | null>(null);
  let duplicateMed = $state<MedicineStock | null>(null);
  let justCreated = $state<{ id: string; name: string; selling_price: number } | null>(null);
  const addOptions = $derived<CommandOption[]>([
    ...addMedSearch.results.map((m) => ({
      id: `med:${m.id}`,
      label: m.name,
      detail: `${m.code}${m.strength ? ` · ${m.strength}` : ''} · stock ${m.quantity_remaining}`,
      group: 'In your clinic',
      keywords: [m.name, m.code, m.generic_name ?? '', m.strength ?? ''],
    })),
    ...refSearch.results.map((h) => ({
      id: `ref:${h.id}`,
      label: h.brand,
      detail: `${h.composition_text} · ${h.dosage_form} · reference`,
      group: 'Drug reference — not stocked',
      keywords: [h.brand, h.generic_name, h.dosage_form],
    })),
  ]);
  const searchAdd = (q: string) => {
    addMedSearch.search(q);
    refSearch.search(q);
  };
  const capForm = (f: string) => (f ? f[0].toUpperCase() + f.slice(1) : f);
  const unitForForm = (f: string) =>
    f.includes('tablet') ? 'tablet' : f === 'capsule' ? 'capsule' : f === 'sachet' ? 'sachet' : f === 'inhaler' ? 'inhaler' : f === 'injection' ? 'vial' : f === 'suspension' ? 'bottle' : 'unit';
  function onAddPick(o: CommandOption) {
    if (o.id.startsWith('med:')) {
      const id = o.id.slice(4);
      const m = addMedSearch.results.find((x) => x.id === id) ?? medicines.find((x) => x.id === id);
      if (m) duplicateMed = m;
      return;
    }
    if (o.id.startsWith('ref:')) {
      const h = refSearch.results.find((x) => x.id === o.id.slice(4));
      if (!h) return;
      duplicateMed = null;
      addRefId = h.id;
      med = { ...med, name: h.brand, generic_name: h.generic_name, strength: h.strength, dosage_form: capForm(h.dosage_form), unit: unitForForm(h.dosage_form) };
      showToast(`Filled from drug reference: ${h.brand} — check and edit before adding`);
    }
  }
  const pendingQuery = createQuery(() => ({
    queryKey: ['pending-prescriptions'],
    queryFn: () => listPendingPrescriptions(),
  }));
  const pending = $derived(pendingQuery.data ?? []);
  let selectedId = $state('');
  const selectedQuery = createQuery(() => ({
    queryKey: ['prescription-detail', selectedId],
    queryFn: () => getPrescription(selectedId),
    enabled: !!selectedId,
  }));
  const selected = $derived(selectedQuery.data ?? null);
  let med = $state({ code: '', name: '', generic_name: '', strength: '', dosage_form: '', unit: '', selling_price: '0', track_expiry: true });
  // Live duplicate warning while typing a name that already exists.
  const nameDuplicate = $derived(
    med.name.trim()
      ? ([...addMedSearch.results, ...medicines].find((m) => m.name.trim().toLowerCase() === med.name.trim().toLowerCase()) ?? null)
      : null,
  );
  // Suggested medicine code from name + strength ("Amoxicillin 500mg"
  // → AMOX500): a "use this" chip under the Code field, always editable.
  const codeSuggestion = $derived.by(() => {
    const letters = med.name.trim().split(/\s+/)[0]?.replace(/[^a-zA-Z]/g, '').toUpperCase().slice(0, 4) ?? '';
    if (letters.length < 2) return null;
    const source = med.strength?.trim() ? med.strength : med.name;
    const groups = source.match(/\d+/g) ?? [];
    const digits = !groups.length ? '' : source.toLowerCase().includes('ml') ? groups[0] : groups.join('');
    const code = letters + digits;
    const taken = [...addMedSearch.results, ...medicines].some((m) => m.code.toLowerCase() === code.toLowerCase());
    return { code, taken };
  });
  let priceDrafts = $state<Record<string, string>>({});
  const priceMutation = createMutation(() => ({
    mutationFn: (v: { id: string; price: number }) => setMedicinePrice(v.id, v.price),
  }));
  const savingPriceId = $derived(priceMutation.isPending ? (priceMutation.variables?.id ?? null) : null);
  let stock = $state({ medicine_id: '', batch_number: '', expiry_date: '', purchase_price: '0', selling_price: '0', quantity: '1', auto_batch_number: false, no_expiry_on_pack: false });
  // Staged bulk-receipt lines (one per batch on the delivery note),
  // posted atomically as a single goods-receipt note.
  interface ReceiptLine {
    medicine_id: string;
    medicine_name: string;
    batch_number: string;
    auto_batch_number: boolean;
    expiry_date: string | null;
    no_expiry_on_pack: boolean;
    purchase_price: number;
    selling_price: number;
    quantity: number;
  }
  let receiptLines = $state<ReceiptLine[]>([]);
  let receiptRef = $state('');
  let receiptSupplier = $state('');
  let receiptKey = $state(uuid());
  const receiptTotalQty = $derived(receiptLines.reduce((s, l) => s + l.quantity, 0));
  const receiptTotalCost = $derived(receiptLines.reduce((s, l) => s + l.quantity * l.purchase_price, 0));
  // Generate-button preview: server peek of the next RCV number
  // (not allocated — posting assigns authoritatively), advanced by
  // the auto lines already staged so previews stay sequential.
  let batchSeqBase = $state<number | null>(null);
  const autoStagedCount = $derived(receiptLines.filter((l) => l.auto_batch_number).length);
  const currentBatchPreview = $derived(batchSeqBase != null ? `RCV${String(batchSeqBase + autoStagedCount).padStart(4, '0')}` : '');
  const selectedReceiveMed = $derived(medicines.find((m) => m.id === stock.medicine_id) ?? receiveResults.find((m) => m.id === stock.medicine_id) ?? null);
  const expiryOptional = $derived(selectedReceiveMed?.track_expiry === false || stock.no_expiry_on_pack);
  let showAddMed = $state(false);
  const bulkMutation = createMutation(() => ({
    mutationFn: (v: { input: Parameters<typeof receiveStockBulk>[0]; key: string }) => receiveStockBulk(v.input, v.key),
  }));
  const savingStock = $derived(bulkMutation.isPending);
  const dispenseMutation = createMutation(() => ({
    mutationFn: (v: { id: string; items: { prescription_item_id: string; quantity: number }[]; key: string }) =>
      dispensePrescription(v.id, { items: v.items }, v.key),
  }));
  const dispensing = $derived(dispenseMutation.isPending);
  const medicineMutation = createMutation(() => ({
    mutationFn: (v: Parameters<typeof createMedicine>[0]) => createMedicine(v),
  }));
  let detailEl = $state<HTMLElement | null>(null);
  let listEl = $state<HTMLElement | null>(null);

  function backToList() {
    listEl?.scrollIntoView({ behavior: 'smooth', block: 'start' });
  }
  let rxTab = $state('dispense');
  const allergyPendingCount = $derived(pending.filter((v) => v.allergies).length);
  let dispenseQty = $state<Record<string, string>>({});
  let dispenseConfirmOpen = $state(false);
  let dispenseKey = $state('');

  // Refresh = invalidate the two queries (SSE also invalidates
  // these keys centrally); kept as `load()` for existing call sites.
  async function load() {
    await Promise.all([
      qc.invalidateQueries({ queryKey: ['medicines-admin'] }),
      qc.invalidateQueries({ queryKey: ['pending-prescriptions'] }),
    ]);
  }

  async function submitMedicine(ev: SubmitEvent) {
    ev.preventDefault();
    try {
      const created = await medicineMutation.mutateAsync({
        code: med.code,
        name: med.name,
        generic_name: med.generic_name || null,
        strength: med.strength || null,
        dosage_form: med.dosage_form || null,
        unit: med.unit || null,
        selling_price: Number(med.selling_price),
        drug_product_id: addRefId,
        track_expiry: med.track_expiry,
      });
      showToast('Medicine added');
      justCreated = { id: created.id, name: created.name, selling_price: created.selling_price };
      med = { code: '', name: '', generic_name: '', strength: '', dosage_form: '', unit: '', selling_price: '0', track_expiry: true };
      addRefId = null;
      duplicateMed = null;
      addPickId = '';
      await load();
    } catch (e) {
      showToast(e instanceof Error ? e.message : 'Save failed', 'err');
    }
  }

  // Jump straight from a duplicate warning / new medicine to
  // receiving stock for it, price prefilled.
  function goReceive(medicineId: string, sellingPrice: number) {
    stock = { ...stock, medicine_id: medicineId, selling_price: String(sellingPrice) };
    rxTab = 'receive';
    requestAnimationFrame(() => document.getElementById('ph-batch')?.focus());
  }

  const medPriceChanged = (m: MedicineStock) => {
    const d = priceDrafts[m.id];
    return d !== undefined && Number(d) !== m.selling_price;
  };
  const medPriceInvalid = (m: MedicineStock) => {
    const d = priceDrafts[m.id];
    if (d === undefined) return false;
    const n = Number(d);
    return !Number.isFinite(n) || n < 0 || !Number.isInteger(n);
  };
  const changedMedCount = $derived(visibleMedicines.filter(medPriceChanged).length);
  const anyMedPriceInvalid = $derived(visibleMedicines.some(medPriceInvalid));

  async function saveMedicinePrice(m: MedicineStock): Promise<boolean> {
    const price = Number(priceDrafts[m.id] ?? m.selling_price);
    if (!Number.isFinite(price) || price < 0) {
      showToast('Price must be 0 or more', 'err');
      return false;
    }
    try {
      await priceMutation.mutateAsync({ id: m.id, price });
      const next = { ...priceDrafts };
      delete next[m.id];
      priceDrafts = next;
      showToast(`${m.name} price set to ${ugx(price)}`);
      await load();
      return true;
    } catch (e) {
      showToast(e instanceof Error ? e.message : 'Could not save price', 'err');
      return false;
    }
  }

  async function saveMedPriceAndAdvance(m: MedicineStock) {
    if (!medPriceChanged(m) || medPriceInvalid(m)) return;
    if (!(await saveMedicinePrice(m))) return;
    const idx = visibleMedicines.findIndex((x) => x.id === m.id);
    const next = visibleMedicines[idx + 1];
    if (next) {
      requestAnimationFrame(() => {
        const el = document.getElementById(`ph-price-${next.id}`) as HTMLInputElement | null;
        el?.scrollIntoView({ block: 'center' });
        el?.focus();
        el?.select();
      });
    }
  }

  async function saveAllMedPrices() {
    const changed = visibleMedicines.filter((m) => medPriceChanged(m) && !medPriceInvalid(m));
    if (!changed.length) return;
    let ok = 0;
    let failed = 0;
    for (const m of changed) {
      if (await saveMedicinePrice(m)) ok += 1;
      else failed += 1;
    }
    showToast(
      failed ? `Saved ${ok}, ${failed} failed — remaining values kept` : `Saved ${ok} price${ok === 1 ? '' : 's'}`,
      failed && !ok ? 'err' : 'ok',
    );
  }

  // Remove = soft-hide (archive): the medicine vanishes from the
  // catalogue and prescribing, but batches and prescription history
  // stay intact, and it can be restored here if it was a mistake.
  // The server refuses while stock remains, so units never vanish.
  let removeMedFor = $state<MedicineStock | null>(null);
  let removeMedOpen = $state(false);
  let removingMed = $state(false);
  async function submitRemoveMedicine() {
    const m = removeMedFor;
    if (!m || removingMed) return;
    removingMed = true;
    try {
      await archiveMedicine(m.id);
      showToast(`${m.name} removed from catalogue`);
      removeMedFor = null;
      await load();
    } catch (e) {
      showToast(e instanceof Error ? e.message : 'Remove failed', 'err');
    } finally {
      removingMed = false;
    }
  }
  async function submitRestoreMedicine(m: MedicineStock) {
    try {
      await restoreMedicine(m.id);
      showToast(`${m.name} restored to catalogue`);
      await load();
    } catch (e) {
      showToast(e instanceof Error ? e.message : 'Restore failed', 'err');
    }
  }

  // Dispense quantities: live validation (dot + blocked confirm).
  const dispenseInvalid = (it: { id: string; quantity: number; quantity_dispensed: number }) => {
    const raw = dispenseQty[it.id];
    if (raw === undefined) return false;
    const n = Number(raw);
    const remaining = it.quantity - it.quantity_dispensed;
    return !Number.isFinite(n) || !Number.isInteger(n) || n < 0 || n > remaining;
  };
  const anyDispenseInvalid = $derived(selected?.items.some(dispenseInvalid) ?? false);
  const dispenseTotalQty = $derived(
    selected?.items.reduce((s, it) => {
      const n = Number(dispenseQty[it.id] ?? it.quantity - it.quantity_dispensed);
      return s + (Number.isFinite(n) && n > 0 ? n : 0);
    }, 0) ?? 0,
  );
  function onDispenseKeydown(e: KeyboardEvent, it: { id: string; medicine_id: string }) {
    if (e.key !== 'Enter' || !selected) return;
    e.preventDefault();
    const idx = selected.items.findIndex((x) => x.id === it.id);
    const next = selected.items[idx + 1];
    if (next) {
      requestAnimationFrame(() => {
        const el = document.getElementById(`ph-dispense-${next.id}`) as HTMLInputElement | null;
        el?.scrollIntoView({ block: 'center' });
        el?.focus();
        el?.select();
      });
    }
  }

  async function generateBatch() {
    if (batchSeqBase == null) {
      try {
        const r = await nextBatchNumber();
        batchSeqBase = Number(r.batch_number.replace(/\D/g, '')) || 1;
      } catch (e) {
        return showToast(e instanceof Error ? e.message : 'Could not generate a batch number', 'err');
      }
    }
    const preview = `RCV${String(batchSeqBase + autoStagedCount).padStart(4, '0')}`;
    stock = { ...stock, auto_batch_number: true, batch_number: preview };
  }

  function clearAutoBatch() {
    stock = { ...stock, auto_batch_number: false, batch_number: '' };
    document.getElementById('ph-batch')?.focus();
  }

  // Stage the editor's batch as a receipt line (posting happens
  // once, atomically, via Post receipt below).
  function addLine(ev: SubmitEvent) {
    ev.preventDefault();
    if (!stock.medicine_id) return showToast('Pick a medicine', 'err');
    if (!stock.auto_batch_number && !stock.batch_number.trim()) {
      return showToast('Enter the batch printed on the pack — or generate an internal batch number', 'err');
    }
    if (!expiryOptional && !stock.expiry_date) {
      return showToast('Enter the expiry date printed on the pack — or tick “no expiry date on pack” if it has none', 'err');
    }
    const qty = Number(stock.quantity);
    const purchase = Number(stock.purchase_price);
    const selling = Number(stock.selling_price);
    if (!Number.isInteger(qty) || qty <= 0) return showToast('Quantity must be a whole number above 0', 'err');
    if (!Number.isInteger(purchase) || purchase < 0 || !Number.isInteger(selling) || selling < 0) {
      return showToast('Prices must be 0 or more', 'err');
    }
    if (selling === 0 && purchase > 0) {
      return showToast('Selling price is required for stock bought at a cost — set the medicine price first', 'err');
    }
    const batch = stock.auto_batch_number ? stock.batch_number.trim() || currentBatchPreview : stock.batch_number.trim();
    if (
      batch &&
      receiptLines.some((l) => l.medicine_id === stock.medicine_id && !l.auto_batch_number && l.batch_number === batch)
    ) {
      return showToast('That batch is already staged for this medicine — edit or remove the existing line', 'err');
    }
    receiptLines = [
      ...receiptLines,
      {
        medicine_id: stock.medicine_id,
        medicine_name: selectedReceiveMed?.name ?? 'Medicine',
        batch_number: batch,
        auto_batch_number: stock.auto_batch_number,
        expiry_date: stock.no_expiry_on_pack ? null : stock.expiry_date || null,
        no_expiry_on_pack: stock.no_expiry_on_pack,
        purchase_price: purchase,
        selling_price: selling,
        quantity: qty,
      },
    ];
    // Repeat-entry: keep medicine + prices for the next delivery-note
    // line, clear the per-line fields.
    stock = { ...stock, batch_number: '', expiry_date: '', quantity: '1', auto_batch_number: false, no_expiry_on_pack: false };
    document.getElementById('ph-batch')?.focus();
  }

  function editLine(idx: number) {
    const l = receiptLines[idx];
    if (!l) return;
    receiptLines = receiptLines.filter((_, i) => i !== idx);
    stock = {
      ...stock,
      medicine_id: l.medicine_id,
      batch_number: l.batch_number,
      auto_batch_number: l.auto_batch_number,
      expiry_date: l.expiry_date ?? '',
      no_expiry_on_pack: l.no_expiry_on_pack,
      purchase_price: String(l.purchase_price),
      selling_price: String(l.selling_price),
      quantity: String(l.quantity),
    };
    document.getElementById('ph-medicine')?.focus();
  }

  function removeLine(idx: number) {
    receiptLines = receiptLines.filter((_, i) => i !== idx);
  }

  async function postReceipt() {
    if (savingStock || !receiptLines.length) return;
    try {
      const view = await bulkMutation.mutateAsync({
        input: {
          reference: receiptRef.trim() || null,
          supplier: receiptSupplier.trim() || null,
          lines: receiptLines.map((l) => ({
            medicine_id: l.medicine_id,
            // Auto lines carry only the preview; the server assigns
            // the authoritative RCV number at posting.
            batch_number: l.auto_batch_number ? '' : l.batch_number,
            auto_batch_number: l.auto_batch_number,
            expiry_date: l.expiry_date,
            no_expiry_on_pack: l.no_expiry_on_pack,
            purchase_price: l.purchase_price,
            selling_price: l.selling_price,
            quantity: l.quantity,
          })),
        },
        key: receiptKey,
      });
      showToast(`Receipt ${view.receipt.number} posted — ${view.batches.length} line${view.batches.length === 1 ? '' : 's'}`);
      receiptLines = [];
      receiptRef = '';
      receiptSupplier = '';
      receiptKey = uuid();
      batchSeqBase = null;
      await load();
      document.getElementById('ph-medicine')?.focus();
    } catch (e) {
      showToast(e instanceof Error ? e.message : 'Receive failed — no stock was posted', 'err');
    }
  }

  function openRx(id: string) {
    selectedId = id;
  }

  // Seed dispense quantities + idempotency key once per prescription
  // opened (SSE refetches of the same prescription must not reset
  // quantities the pharmacist is typing).
  let rxSeededFor = '';
  $effect(() => {
    const rx = selected;
    if (!rx || rxSeededFor === rx.prescription.id) return;
    rxSeededFor = rx.prescription.id;
    dispenseQty = Object.fromEntries(
      rx.items.map((it) => [it.id, String(it.quantity - it.quantity_dispensed)]),
    );
    dispenseKey = uuid();
    requestAnimationFrame(() => {
      const stacked = !detailEl || !listEl || detailEl.getBoundingClientRect().top > listEl.getBoundingClientRect().bottom - 8;
      if (stacked) detailEl?.scrollIntoView({ behavior: 'smooth', block: 'start' });
    });
  });

  async function dispense(id: string) {
    if (dispensing || !selected) return;
    const items: { prescription_item_id: string; quantity: number }[] = [];
    for (const it of selected.items) {
      const qty = Number(dispenseQty[it.id] ?? 0);
      const remaining = it.quantity - it.quantity_dispensed;
      if (!Number.isInteger(qty) || qty < 0 || qty > remaining) {
        return showToast(`Enter a quantity between 0 and ${remaining} for each item`, 'err');
      }
      if (qty > 0) items.push({ prescription_item_id: it.id, quantity: qty });
    }
    if (!items.length) return showToast('Enter a quantity to dispense', 'err');
    try {
      await dispenseMutation.mutateAsync({ id, items, key: dispenseKey });
      showToast('Dispensed — charge added to the visit bill. Send the patient to the cashier to pay before handover.');
      selectedId = '';
      rxSeededFor = '';
      await load();
    } catch (e) {
      showToast(e instanceof Error ? e.message : 'Dispense failed', 'err');
    }
  }
</script>

{#snippet dispensePanel()}
  <div class="grid items-start gap-4 @4xl:grid-cols-[minmax(280px,340px)_minmax(0,1fr)]">
    <section class="card @4xl:sticky @4xl:top-4" bind:this={listEl}>
      <div class="mb-1 flex flex-wrap items-baseline gap-x-3">
        <h3 class="font-semibold">Pending prescriptions</h3>
        <span class="muted text-xs">{pending.length} pending{#if allergyPendingCount} · <span class="font-semibold text-danger">{allergyPendingCount} allergy flagged</span>{/if}</span>
      </div>
    <div class="flex max-h-52 flex-wrap gap-2 overflow-y-auto @4xl:max-h-[calc(100vh-280px)] @4xl:flex-col @4xl:flex-nowrap">
    {#each pending as v (v.prescription.id)}
      <button class="min-w-0 rounded-lg border px-3 py-2 text-left border-border @4xl:flex @4xl:w-full @4xl:items-center @4xl:gap-2 {selected?.prescription.id === v.prescription.id ? 'bg-accent-soft' : ''}" onclick={() => openRx(v.prescription.id)}>
        <span class="min-w-0 flex-1">
          <span class="font-semibold @4xl:block @4xl:truncate">{v.patient_name}</span>
          <span class="muted @4xl:block @4xl:truncate">· {v.prescription.prescription_number}</span>
        </span>
        {#if v.allergies}<span class="ml-2 shrink-0 rounded-full border border-danger px-1.5 py-0.5 text-[11px] font-semibold text-danger">Allergy</span>{/if}
        <span class="sr-only">Patient {v.patient_number}, encounter {v.encounter_number}</span>
        <Badge variant={badgeVariant(v.prescription.status)} class="shrink-0">{v.prescription.status}</Badge>
      </button>
    {/each}
    {#if !pending.length}<p class="muted">Nothing pending.</p>{/if}
    </div>

    </section>

    <div class="min-w-0">
      {#if selected}
        <section class="card scroll-mt-2" bind:this={detailEl}>
          <div class="sticky top-0 z-10 -mx-4 -mt-4 mb-3 flex flex-wrap items-center gap-2 border-b border-border bg-surface px-4 pt-4 pb-3">
            <Button size="sm" class="@4xl:hidden" onclick={backToList}><ArrowLeft size={13} aria-hidden="true" /> Pending</Button>
            <h3 class="font-semibold">
              {selected.patient_name} <span class="muted text-sm font-normal">{selected.prescription.prescription_number} · {selected.patient_number}</span>
            </h3>
            <span class="ml-auto"><Badge variant={badgeVariant(selected.prescription.status)}>{selected.prescription.status}</Badge></span>
          </div>
        <p class="font-semibold">{selected.patient_name} <span class="muted text-sm font-normal">{selected.prescription.prescription_number} · {selected.patient_number}</span></p>
        {#if selected.allergies}
          <p class="mt-1 flex items-center gap-1 text-sm font-semibold text-danger"><TriangleAlert size={14} aria-hidden="true" /> Allergy: {selected.allergies} — check before dispensing</p>
        {/if}
        <div class="table-wrap">
        <table class="tbl mt-2">
          <thead><tr><th>Medicine</th><th>Dose</th><th>Qty</th><th>Dispensed</th><th>Dispense now</th></tr></thead>
          <tbody>
            {#each selected.items as it (it.id)}
              <tr>
                <td>{medicines.find((m) => m.id === it.medicine_id)?.name ?? 'Unknown medicine'}</td>
                <td>{it.dose} {it.route} {it.frequency}</td>
                <td>{it.quantity}</td><td>{it.quantity_dispensed}</td>
                <td class="whitespace-nowrap">
                  <input
                    id={`ph-dispense-${it.id}`}
                    class={`input font-mono w-20 ${dispenseInvalid(it) ? 'ring-2 ring-danger' : ''}`}
                    type="text"
                    inputmode="numeric"
                    aria-label={`Quantity to dispense for ${medicines.find((m) => m.id === it.medicine_id)?.name ?? 'medicine'}`}
                    value={dispenseQty[it.id] ?? String(it.quantity - it.quantity_dispensed)}
                    oninput={(e) => (dispenseQty = { ...dispenseQty, [it.id]: (e.currentTarget as HTMLInputElement).value })}
                    onkeydown={(e) => onDispenseKeydown(e, it)}
                  />
                  {#if dispenseInvalid(it)}
                    <span class="status-dot status-dot-bad ml-1.5 align-middle" title="Invalid quantity" aria-hidden="true"></span>
                    <span class="sr-only">Invalid quantity</span>
                  {/if}
                </td>
              </tr>
            {/each}
          </tbody>
        </table>
        </div>
        <div class="sticky bottom-0 mt-2 flex flex-wrap items-center gap-2 border-t border-border bg-surface py-2">
          <span class="text-sm">
            <strong>{dispenseTotalQty} item{dispenseTotalQty === 1 ? '' : 's'} to dispense</strong>
            {#if anyDispenseInvalid}<span class="font-semibold text-danger"> · check highlighted quantities</span>{/if}
          </span>
          <span class="ml-auto">
            <Button variant="primary" loading={dispensing} disabled={anyDispenseInvalid || !dispenseTotalQty} onclick={() => (dispenseConfirmOpen = true)}>
              Dispense selected (FEFO)
            </Button>
          </span>
        </div>
        <p class="muted mt-1 text-xs">Adjust quantities for partial dispensing (e.g. stock or affordability shortfalls) — the rest stays pending.</p>
        <p class="muted mt-1 text-xs">Selling prices are snapshotted onto the invoice at dispense time.</p>
        </section>
      {:else}
        <section class="card flex flex-col items-center gap-3 py-10 text-center">
          <p class="font-semibold">No prescription selected</p>
          <p class="muted text-sm">Pick a prescription from the queue to check stock, quantities and allergies — then dispense.</p>
        </section>
      {/if}
    </div>
  </div>
{/snippet}

{#snippet cataloguePanel()}
  <div class="space-y-4">
    <section class="card">
      <div class="mb-3 flex flex-wrap items-center gap-2">
        <h3 class="font-semibold">Medicines & stock</h3>
        <label class="ml-auto flex shrink-0 items-center gap-1.5 text-sm"><input type="checkbox" bind:checked={showRemovedMedicines} /> Show removed</label>
      </div>
      <p class="muted mb-2 text-xs">Remove hides a medicine from the catalogue and prescribing — its stock batches and prescription history stay intact, and removed medicines can be restored. A medicine with stock on the shelf cannot be removed until the stock is written off.</p>
      <div class="table-wrap">
      <table class="tbl">
        <thead><tr><th>Code</th><th>Name</th><th>Price (UGX)</th><th class="w-10"><span class="sr-only">Status</span></th><th>Stock</th><th>Nearest expiry</th><th><span class="sr-only">Actions</span></th></tr></thead>
        <tbody>
          {#each visibleMedicines as m (m.id)}
            {@const draft = priceDrafts[m.id]}
            {@const changed = medPriceChanged(m)}
            {@const invalid = medPriceInvalid(m)}
            <tr class={changed ? 'bg-accent-soft' : ''}>
              <td>{m.code}</td><td>{m.name}{#if !m.is_active}<span class="muted ml-1 text-xs font-semibold">Removed</span>{/if}</td>
              <td>
                <div class="flex items-center gap-1.5">
                  <input
                    id={`ph-price-${m.id}`}
                    class={`input font-mono w-24 ${invalid ? 'ring-2 ring-danger' : ''}`}
                    type="text"
                    inputmode="numeric"
                    aria-label={`Selling price for ${m.name}`}
                    disabled={!m.is_active}
                    value={draft ?? String(m.selling_price)}
                    oninput={(e) => (priceDrafts = { ...priceDrafts, [m.id]: (e.currentTarget as HTMLInputElement).value })}
                    onkeydown={(e) => {
                      if (e.key === 'Enter') {
                        e.preventDefault();
                        void saveMedPriceAndAdvance(m);
                      }
                    }}
                  />
                  <Button
                    size="sm"
                    loading={savingPriceId === m.id}
                    disabled={!m.is_active || !changed || invalid}
                    onclick={() => saveMedicinePrice(m)}
                  >Save</Button>
                </div>
              </td>
              <td class="w-10 text-center">
                {#if invalid}
                  <span class="status-dot status-dot-bad" title="Invalid price" aria-hidden="true"></span><span class="sr-only">Invalid price</span>
                {:else if changed}
                  <span class="status-dot status-dot-warn" title="Unsaved changes" aria-hidden="true"></span><span class="sr-only">Unsaved changes</span>
                {/if}
              </td>
              <td><Badge variant={m.quantity_remaining <= 10 ? 'bad' : 'neutral'}>{m.quantity_remaining}</Badge></td>
              <td>{m.nearest_expiry ?? '—'}{#if m.undated_quantity > 0}<span class="ml-1 font-semibold text-danger" title="Batches received with no expiry date">· {m.undated_quantity} no date</span>{/if}</td>
              <td class="whitespace-nowrap">
                {#if m.is_active}
                  <Button size="sm" variant="ghost" onclick={() => { removeMedFor = m; removeMedOpen = true; }}>Remove</Button>
                {:else}
                  <Button size="sm" onclick={() => void submitRestoreMedicine(m)}>Restore</Button>
                {/if}
              </td>
            </tr>
          {/each}
          {#if !visibleMedicines.length}<tr><td colspan="7" class="muted">No medicines yet.</td></tr>{/if}
        </tbody>
      </table>
      </div>
      <div class="sticky bottom-0 mt-2 flex flex-wrap items-center gap-2 border-t border-border bg-surface py-2">
        <span class="text-sm">
          <strong>{changedMedCount} unsaved change{changedMedCount === 1 ? '' : 's'}</strong>
          {#if anyMedPriceInvalid}<span class="font-semibold text-danger"> · some values invalid</span>{/if}
        </span>
        <span class="muted ml-auto hidden text-xs sm:inline">Enter in a price saves that row and moves to the next medicine.</span>
        <Button variant="primary" disabled={!changedMedCount || anyMedPriceInvalid} onclick={() => saveAllMedPrices()}>
          Save all prices
        </Button>
      </div>
    </section>
    <section class="card">
      <div class="flex items-center gap-2">
        <h4 class="font-semibold">Add medicine</h4>
        <Button variant="ghost" size="sm" class="ml-auto" onclick={() => (showAddMed = !showAddMed)}>{showAddMed ? 'Hide' : 'Show form'}</Button>
      </div>
      {#if showAddMed}
      {#if justCreated}
        <div class="mt-3 flex flex-wrap items-center gap-2 rounded-lg border border-border bg-accent-soft px-3 py-2 text-sm" role="status">
          <span><strong>{justCreated.name}</strong> added.</span>
          <Button size="sm" variant="primary" onclick={() => justCreated && goReceive(justCreated.id, justCreated.selling_price)}>Receive stock now</Button>
          <button type="button" class="btn ml-auto shrink-0 px-1.5" aria-label="Dismiss" onclick={() => (justCreated = null)}><X size={14} /></button>
        </div>
      {/if}
      <form class="mt-3 grid grid-cols-1 @sm:grid-cols-2 gap-2" onsubmit={submitMedicine}>
        <Field label="Search your catalogue or drug reference" hint="Existing medicine: restock it instead of duplicating · Reference drug: fills the form below" class="@sm:col-span-2">
          <CommandPicker
            options={addOptions}
            bind:value={addPickId}
            inputId="ph-add-search"
            placeholder="Search medicine, brand or code…"
            ariaLabel="Search existing medicine or drug reference"
            asyncSearch
            loading={addMedSearch.loading || refSearch.loading}
            error={addMedSearch.error ?? refSearch.error}
            onRetry={() => { addMedSearch.retry(); refSearch.retry(); }}
            emptyText="No matches — type the details below to add it manually."
            onQueryChange={(q) => searchAdd(q)}
            onFocusInput={() => searchAdd('')}
            onSelectOption={onAddPick}
          />
        </Field>
        {#if duplicateMed}
          <div class="flex flex-wrap items-center gap-2 rounded-lg border border-border bg-accent-soft px-3 py-2 text-sm @sm:col-span-2" role="alert">
            <TriangleAlert size={15} aria-hidden="true" />
            <span><strong>{duplicateMed.name}</strong> ({duplicateMed.code}) already exists — stock {duplicateMed.quantity_remaining}. Adding it again would split the stock.</span>
            <Button size="sm" variant="primary" onclick={() => duplicateMed && goReceive(duplicateMed.id, duplicateMed.selling_price)}>Receive stock instead</Button>
            <button type="button" class="btn shrink-0 px-1.5" aria-label="Dismiss duplicate warning" onclick={() => (duplicateMed = null)}><X size={14} /></button>
          </div>
        {:else if nameDuplicate}
          <p class="text-sm font-semibold text-danger @sm:col-span-2" role="alert">A medicine named “{nameDuplicate.name}” ({nameDuplicate.code}) already exists — check before adding a duplicate.</p>
        {/if}
        {#if addRefId}
          <p class="muted text-xs @sm:col-span-2">Filled from the drug reference — check the strength and dosage form, then edit anything before adding.</p>
        {/if}
        <div>
          <Field label="Code" forId="ph-code" required><input id="ph-code" class="input" required bind:value={med.code} /></Field>
          {#if codeSuggestion && codeSuggestion.code !== med.code}
            <p class="mt-1 text-xs">
              <span class="muted">Suggested:</span>
              <button type="button" disabled={codeSuggestion.taken} class="ml-1 rounded-full border border-border px-2 py-0.5 font-mono text-xs hover:bg-surface2 disabled:opacity-50" onclick={() => { if (codeSuggestion) med.code = codeSuggestion.code; }}>{codeSuggestion.code} — use this</button>
              {#if codeSuggestion.taken}<span class="muted ml-1">(already used)</span>{/if}
            </p>
          {/if}
        </div>
        <Field label="Name" forId="ph-name" required><input id="ph-name" class="input" required value={med.name} oninput={(e) => { med.name = e.currentTarget.value; duplicateMed = null; addRefId = null; }} /></Field>
        <Field label="Generic" forId="ph-generic"><input id="ph-generic" class="input" bind:value={med.generic_name} /></Field>
        <Field label="Strength" forId="ph-strength"><input id="ph-strength" class="input" bind:value={med.strength} /></Field>
        <Field label="Dosage form" forId="ph-dosage-form"><input id="ph-dosage-form" class="input" list="ph-dosage-form-list" bind:value={med.dosage_form} /></Field>
        <datalist id="ph-dosage-form-list">
          {#each ['Tablet', 'Capsule', 'Syrup', 'Injection', 'Cream', 'Drops'] as f (f)}<option value={f}></option>{/each}
        </datalist>
        <Field label="Unit" forId="ph-unit"><input id="ph-unit" class="input" list="ph-unit-list" bind:value={med.unit} placeholder="tablet" /></Field>
        <Field label="Selling price (UGX)" forId="ph-med-selling-price" hint="Default selling price — used to prefill Receive stock"><input id="ph-med-selling-price" class="input" type="text" inputmode="numeric" bind:value={med.selling_price} /></Field>
        <datalist id="ph-unit-list">
          {#each ['tablet', 'capsule', 'bottle', 'vial', 'tube', 'sachet'] as u (u)}<option value={u}></option>{/each}
        </datalist>
        <label class="flex items-start gap-2 text-sm @sm:col-span-2">
          <input type="checkbox" class="mt-0.5" bind:checked={med.track_expiry} />
          <span>Track expiry date <span class="muted text-xs">(on for medicines; turn off only for non-perishable items)</span></span>
        </label>
        <div><Button variant="primary" type="submit"><Plus size={14} aria-hidden="true" /> Add medicine</Button></div>
      </form>
      {/if}    </section>
  </div>
{/snippet}

{#snippet receivePanel()}
  <div class="max-w-4xl">
    <section class="card">
      <h4 class="mb-2 font-semibold">Receive stock</h4>
      <p class="muted mb-3 text-xs">One receipt per delivery: stage each batch as a line, check them against the delivery note, then post — all lines land in stock together or not at all.</p>
      <div class="mb-3 grid grid-cols-1 gap-2 @sm:grid-cols-2">
        <Field label="Delivery note ref (optional)" forId="ph-receipt-ref"><input id="ph-receipt-ref" class="input" placeholder="e.g. DN-1042" bind:value={receiptRef} /></Field>
        <Field label="Supplier (optional)" forId="ph-receipt-supplier"><input id="ph-receipt-supplier" class="input" placeholder="Who delivered it" bind:value={receiptSupplier} /></Field>
      </div>
      <form class="grid grid-cols-1 @sm:grid-cols-2 gap-2" onsubmit={addLine}>
        <div>
          <Field label="Medicine" required>
            <CommandPicker
              options={medicineOptions}
              bind:value={stock.medicine_id}
              inputId="ph-medicine"
              placeholder="Search medicine or code…"
              ariaLabel="Medicine"
              asyncSearch
              loading={receiveLoading}
              error={receiveError}
              onRetry={() => receiveSearch.retry()}
              emptyText="No medicines match your search."
              onQueryChange={(q) => searchReceiveMedicines(q)}
              onFocusInput={() => searchReceiveMedicines('')}
              onSelectOption={(o) => { const m = receiveResults.find((x) => x.id === o.id) ?? medicines.find((x) => x.id === o.id); if (m) stock = { ...stock, selling_price: String(m.selling_price), purchase_price: m.last_purchase_price != null ? String(m.last_purchase_price) : stock.purchase_price }; }}
            />
          </Field>
          {#if selectedReceiveMed}
            <p class="muted mt-1 text-xs">
              Stock {selectedReceiveMed.quantity_remaining}{#if selectedReceiveMed.undated_quantity > 0} ({selectedReceiveMed.undated_quantity} with no expiry date){/if}
              · nearest expiry {selectedReceiveMed.nearest_expiry ?? '—'}
              · last bought {selectedReceiveMed.last_purchase_price != null ? ugx(selectedReceiveMed.last_purchase_price) : '—'}
            </p>
          {/if}
        </div>
        <Field label="Batch" forId="ph-batch" required={!stock.auto_batch_number} hint={stock.auto_batch_number ? 'Suggested internal number — the final RCV number is confirmed when the receipt posts' : 'Type the batch printed on the pack, or generate an internal one'}>
          <div class="flex items-center gap-1.5">
            <input id="ph-batch" class="input flex-1" required={!stock.auto_batch_number} disabled={stock.auto_batch_number} placeholder={stock.auto_batch_number ? currentBatchPreview : undefined} bind:value={stock.batch_number} />
            {#if stock.auto_batch_number}
              <button type="button" class="btn shrink-0 px-1.5" aria-label="Clear generated batch number" onclick={clearAutoBatch}><X size={14} /></button>
            {:else}
              <Button type="button" size="sm" variant="ghost" onclick={generateBatch}>Generate</Button>
            {/if}
          </div>
        </Field>
        <Field label="Expiry" required={!expiryOptional} hint={selectedReceiveMed && !selectedReceiveMed.track_expiry ? 'Expiry is not tracked for this medicine' : stock.no_expiry_on_pack ? 'Undated stock: flagged in the catalogue and dispensed after dated stock' : 'Enter the date printed on the pack (month/year packs: pick the last day of that month)'}>
          {#if stock.no_expiry_on_pack}
            <p class="muted text-sm">No expiry date will be recorded for this batch.</p>
          {:else}
            <DatePicker bind:value={stock.expiry_date} label="Expiry date" />
          {/if}
        </Field>
        <label class="flex items-start gap-2 text-sm @sm:col-span-2">
          <input type="checkbox" class="mt-0.5" bind:checked={stock.no_expiry_on_pack} />
          <span>No expiry date on pack <span class="muted text-xs">(only when the pack truly shows none — never invent a date)</span></span>
        </label>
        <Field label="Quantity" forId="ph-quantity" required><input id="ph-quantity" class="input" type="text" inputmode="numeric" required bind:value={stock.quantity} /></Field>
        <Field label="Purchase UGX" forId="ph-purchase-ugx" hint={selectedReceiveMed?.last_purchase_price != null ? 'Prefilled with the last purchase price — edit if the invoice differs' : undefined}><input id="ph-purchase-ugx" class="input" type="text" inputmode="numeric" bind:value={stock.purchase_price} /></Field>
        <Field label="Selling UGX" forId="ph-selling-ugx" hint="Prefilled from the medicine price — this batch's price is what dispensing charges"><input id="ph-selling-ugx" class="input" type="text" inputmode="numeric" bind:value={stock.selling_price} /></Field>
        <div class="flex flex-wrap items-center gap-2 @sm:col-span-2">
          <Button type="submit" variant="primary"><Plus size={14} aria-hidden="true" /> Add line</Button>
          <span class="muted text-xs">Enter in a field stages the line and moves to the next batch.</span>
        </div>
      </form>
      {#if receiptLines.length}
        <div class="table-wrap mt-4">
          <table class="tbl">
            <thead><tr><th>Medicine</th><th>Batch</th><th>Expiry</th><th>Qty</th><th>Purchase</th><th>Selling</th><th>Total</th><th><span class="sr-only">Actions</span></th></tr></thead>
            <tbody>
              {#each receiptLines as l, i (i)}
                <tr>
                  <td>{l.medicine_name}</td>
                  <td>{l.auto_batch_number ? `${l.batch_number || 'RCV####'} (suggested)` : l.batch_number}</td>
                  <td>{l.no_expiry_on_pack || !l.expiry_date ? 'no date' : l.expiry_date}</td>
                  <td>{l.quantity}</td>
                  <td>{ugx(l.purchase_price)}</td>
                  <td>{ugx(l.selling_price)}</td>
                  <td>{ugx(l.quantity * l.purchase_price)}</td>
                  <td class="whitespace-nowrap">
                    <Button size="sm" onclick={() => editLine(i)}>Edit</Button>
                    <button type="button" class="btn px-1.5" aria-label={`Remove line ${i + 1}`} onclick={() => removeLine(i)}><X size={14} /></button>
                  </td>
                </tr>
              {/each}
            </tbody>
          </table>
        </div>
      {:else}
        <p class="muted mt-4 text-sm">No lines staged yet — add each batch from the delivery note, then post the receipt.</p>
      {/if}
      <div class="sticky bottom-0 mt-3 flex flex-wrap items-center gap-2 border-t border-border bg-surface py-2">
        <span class="text-sm">
          <strong>{receiptLines.length} line{receiptLines.length === 1 ? '' : 's'}</strong>
          {#if receiptLines.length} · {receiptTotalQty} units · {ugx(receiptTotalCost)} bought{/if}
        </span>
        <span class="ml-auto flex gap-2">
          {#if receiptLines.length}<Button variant="ghost" onclick={() => (receiptLines = [])}>Clear lines</Button>{/if}
          <Button variant="primary" loading={savingStock} disabled={!receiptLines.length} onclick={postReceipt}>{savingStock ? 'Posting…' : 'Post receipt'}</Button>
        </span>
      </div>
    </section>
  </div>
{/snippet}

<Tabs
  bind:value={rxTab}
  tabs={[
    { value: 'dispense', label: 'Dispense queue' },
    { value: 'catalogue', label: 'Medicines & stock' },
    { value: 'receive', label: 'Receive stock' },
  ]}
  panels={{ dispense: dispensePanel, catalogue: cataloguePanel, receive: receivePanel }}
/>

<AlertDialog
  bind:open={removeMedOpen}
  danger
  title="Remove this medicine?"
  description={removeMedFor ? `Remove ${removeMedFor.name} (${removeMedFor.code}) from the catalogue? It will no longer be offered for prescribing or restocking. Its batches and prescription history stay intact, and it can be restored from here if this was a mistake.` : ''}
  confirmLabel={removingMed ? 'Removing…' : 'Remove medicine'}
  onConfirm={() => void submitRemoveMedicine()}
/>

{#if selected}
  <AlertDialog
    bind:open={dispenseConfirmOpen}
    title="Dispense this prescription?"
    description={`${selected.patient_number} ${selected.patient_name} — ${selected.prescription.prescription_number}. The entered quantities will be dispensed (FEFO), stock deducted, and the invoice charged.${selected.allergies ? ` Allergy on record: ${selected.allergies}.` : ''}`}
    confirmLabel="Dispense (FEFO)"
    onConfirm={() => dispense(selected!.prescription.id)}
  />
{/if}
