<script lang="ts">
  import {
    archiveMedicine,
    createMedicine,
    dispensePrescription,
    encounterDetail,
    getPatient,
    getPrescription,
    listMedicines,
    listPendingPrescriptions,
    nextBatchNumber,
    receiveStockBulk,
    restoreMedicine,
    updateMedicine,
    searchDrugReference,
    setMedicinePrice,
    ugx,
    uuid,
    type DrugReferenceHit,
    type MedicineStock,
    type PrescriptionView,
    type FacilityProfile,
  } from '../lib/api';
  import { showToast, store } from '../lib/store.svelte';
import SearchInput from '../lib/components/ui/SearchInput.svelte';
  import Button from '../lib/components/ui/Button.svelte';
  import Field from '../lib/components/ui/Field.svelte';
  import { ArrowLeft, Plus, TriangleAlert, X } from 'lucide-svelte';
  import AlertDialog from '../lib/components/ui/AlertDialog.svelte';
  import Dialog from '../lib/components/ui/Dialog.svelte';
  import PrintPreview from '../lib/components/PrintPreview.svelte';
  import { loadFacility, prescriptionBody } from '../lib/printReport';
  import SegmentedControl from '../lib/components/ui/SegmentedControl.svelte';
  import DatePicker from '../lib/components/ui/DatePicker.svelte';
  import Select from '../lib/components/ui/Select.svelte';
  import CommandPicker, { type CommandOption } from '../lib/components/CommandPicker.svelte';
  import { createPickerSearch } from '../lib/pickerSearch.svelte';
  import Badge, { badgeVariant } from '../lib/components/ui/Badge.svelte';
  import Tabs from '../lib/components/ui/Tabs.svelte';
  import { createQuery, createMutation, useQueryClient } from '@tanstack/svelte-query';

  const qc = useQueryClient();
  // The admin catalogue loads every medicine (active + archived);
  // the Active/Archived segment picks which half the table shows.
  let catalogueFilter = $state('active');
  let catalogueSearch = $state('');
  const medicinesQuery = createQuery(() => ({
    queryKey: ['medicines-admin'],
    queryFn: () => listMedicines(false, '', 500),
    staleTime: 30_000,
  }));
  const medicines = $derived(medicinesQuery.data ?? []);
  const visibleMedicines = $derived.by(() => {
    const q = catalogueSearch.trim().toLowerCase();
    return medicines.filter(
      (m) =>
        (catalogueFilter === 'archived' ? !m.is_active : m.is_active) &&
        (!q || `${m.name} ${m.code} ${m.generic_name ?? ''}`.toLowerCase().includes(q)),
    );
  });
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
  let pendingSearch = $state('');
  const filteredPending = $derived.by(() => {
    const q = pendingSearch.trim().toLowerCase();
    return q
      ? pending.filter((v) => `${v.patient_name} ${v.patient_number} ${v.prescription.prescription_number}`.toLowerCase().includes(q))
      : pending;
  });
  let selectedId = $state('');
  // The shell's live prescriptions pane can open an Rx directly.
  $effect(() => {
    const id = store.selectedPrescriptionId;
    if (id && id !== selectedId) selectedId = id;
  });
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
  // Expiry entry: most packs print month/year only — tap month + year and
  // the last day is recorded; “exact day” reveals the calendar picker.
  let expMonth = $state('');
  let expYear = $state('');
  let exactExpiry = $state(false);
  const EXP_MONTHS = ['01', '02', '03', '04', '05', '06', '07', '08', '09', '10', '11', '12'].map((v, i) => ({
    value: v,
    label: ['Jan', 'Feb', 'Mar', 'Apr', 'May', 'Jun', 'Jul', 'Aug', 'Sep', 'Oct', 'Nov', 'Dec'][i],
  }));
  const EXP_YEARS = Array.from({ length: 11 }, (_, i) => {
    const y = String(new Date().getFullYear() + i);
    return { value: y, label: y };
  });
  function setExpiryMonthYear(m: string, y: string) {
    expMonth = m;
    expYear = y;
    if (m && y) {
      const lastDay = new Date(Number(y), Number(m), 0).getDate();
      stock = { ...stock, expiry_date: `${y}-${m}-${String(lastDay).padStart(2, '0')}` };
    } else {
      stock = { ...stock, expiry_date: '' };
    }
  }
  // Line being edited in place (stays in the staged table while editing).
  let editingIndex = $state<number | null>(null);
  let clearLinesOpen = $state(false);
  let postConfirmOpen = $state(false);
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
  let addMedOpen = $state(false);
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
    selectedId = '';
    store.selectedPrescriptionId = '';
    requestAnimationFrame(() => listEl?.scrollIntoView({ block: 'start' }));
  }
  let rxTab = $state('dispense');
  const allergyPendingCount = $derived(pending.filter((v) => v.allergies).length);
  let dispenseQty = $state<Record<string, string>>({});
  let dispenseConfirmOpen = $state(false);
  let dispenseKey = $state('');
  let printOpen = $state(false);
  let printTitle = $state('');
  let printBody = $state('');
  let printFacility = $state<FacilityProfile | null>(null);
  async function printPrescriptionFor(v: PrescriptionView) {
    const facility = await loadFacility().catch(() => null);
    const enc = await encounterDetail(v.prescription.encounter_id).catch(() => null);
    const patient = await getPatient(v.prescription.patient_id).catch(() => null);
    const signed = enc?.notes.filter((n) => n.status === 'SIGNED').at(-1);
    printBody = prescriptionBody({
      rx: {
        prescription_number: v.prescription.prescription_number,
        created_at: v.prescription.created_at,
        prescribed_by_name: v.prescribed_by_name,
        patient_number: v.patient_number,
        patient_name: v.patient_name,
        patient,
        allergies: v.allergies,
        encounter_number: v.encounter_number,
        items: v.items,
      },
      medicineName: (id) => medicines.find((m) => m.id === id)?.name ?? 'Unknown medicine',
      diagnoses: enc?.diagnoses.map((d) => d.description) ?? [],
      advice: signed?.plan ?? null,
      facility,
    });
    printTitle = `Prescription ${v.prescription.prescription_number}`;
    printFacility = facility;
    printOpen = true;
  }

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
      addMedOpen = false;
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
      showToast(`${m.name} archived`);
      removeMedFor = null;
      await load();
    } catch (e) {
      showToast(e instanceof Error ? e.message : 'Archive failed', 'err');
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

  // Quick import: paste or CSV rows -> preview -> loop-create (the
  // Settings patient-import pattern, with per-row preview instead of a
  // blind confirm). Duplicates are detected against the loaded
  // catalogue by code or name and skipped unless re-ticked after a fix.
  type ImportRow = {
    key: string;
    name: string;
    strength: string;
    dosageForm: string;
    unit: string;
    generic: string;
    code: string;
    price: string;
    include: boolean;
    status: 'new' | 'exists' | 'invalid' | 'done' | 'failed';
    reason: string;
  };
  let importOpen = $state(false);
  let importMode = $state('paste');
  let importText = $state('');
  let importFileText = $state('');
  let importFileName = $state('');
  let importRows = $state<ImportRow[]>([]);
  let importing = $state(false);
  let importDoneCount = $state(0);
  let importTotalCount = $state(0);
  const importIncludedCount = $derived(importRows.filter((r) => r.include && r.status === 'new').length);

  function parseCsvLine(line: string, delim: string): string[] {
    const out: string[] = [];
    let cur = '';
    let quoted = false;
    for (let i = 0; i < line.length; i++) {
      const ch = line[i];
      if (quoted) {
        if (ch === '"') {
          if (line[i + 1] === '"') {
            cur += '"';
            i++;
          } else quoted = false;
        } else cur += ch;
      } else if (ch === '"') {
        quoted = true;
      } else if (ch === delim) {
        out.push(cur.trim());
        cur = '';
      } else cur += ch;
    }
    out.push(cur.trim());
    return out;
  }
  function suggestImportCode(name: string, strength: string) {
    const letters = name.trim().split(/\s+/)[0]?.replace(/[^a-zA-Z]/g, '').toUpperCase().slice(0, 4) ?? '';
    if (letters.length < 2) return '';
    const source = strength.trim() ? strength : name;
    const groups = source.match(/\d+/g) ?? [];
    const digits = !groups.length ? '' : source.toLowerCase().includes('ml') ? groups[0] : groups.join('');
    return letters + digits;
  }
  function cleanImportPrice(raw: string): number | null {
    const cleaned = raw.replace(/ugx/gi, '').replace(/,/g, '').trim();
    if (cleaned === '') return 0;
    const n = Number(cleaned);
    return Number.isFinite(n) && n >= 0 ? n : null;
  }
  function checkImportRows() {
    const text = importMode === 'file' ? importFileText : importText;
    const lines = text.split(/\r?\n/).filter((l) => l.trim() !== '');
    if (!lines.length) return showToast('Paste rows or choose a CSV file first', 'err');
    const delim = lines[0].includes('\t') ? '\t' : ',';
    const parsed = lines.map((l) => parseCsvLine(l, delim));
    const headerKeys: Record<string, keyof ImportRow> = {
      name: 'name', medicine: 'name', drug: 'name', product: 'name',
      code: 'code', sku: 'code',
      generic: 'generic', genericname: 'generic',
      strength: 'strength',
      dosageform: 'dosageForm', form: 'dosageForm', dosage: 'dosageForm',
      unit: 'unit',
      price: 'price', sellingprice: 'price', priceugx: 'price',
    };
    const norm = (v: string) => v.toLowerCase().replace(/[^a-z]/g, '');
    let colMap: Partial<Record<keyof ImportRow, number>> = { name: 0, strength: 1, dosageForm: 2, unit: 3, price: 4, code: 5, generic: 6 };
    let dataLines = parsed;
    const firstTokens = parsed[0].map(norm);
    if (firstTokens.some((t) => t in headerKeys) && firstTokens.some((t) => headerKeys[t] === 'name')) {
      colMap = {};
      parsed[0].forEach((tok, idx) => {
        const key = headerKeys[norm(tok)];
        if (key && colMap[key] === undefined) colMap[key] = idx;
      });
      dataLines = parsed.slice(1);
    }
    const catalogueCodes = new Set(medicines.map((m) => m.code.toLowerCase()));
    const catalogueNames = new Set(medicines.map((m) => m.name.trim().toLowerCase()));
    const usedCodes = new Set<string>();
    importRows = dataLines.map((cells, i) => {
      const get = (k: keyof ImportRow) => (colMap[k] !== undefined ? (cells[colMap[k]!] ?? '') : '');
      const name = get('name').trim();
      const strength = get('strength').trim();
      let code = get('code').trim();
      const providedCode = code !== '';
      if (!code) code = suggestImportCode(name, strength);
      if (code && !providedCode) {
        let candidate = code;
        let suffix = 2;
        while (catalogueCodes.has(candidate.toLowerCase()) || usedCodes.has(candidate.toLowerCase())) {
          candidate = `${code}${suffix++}`;
        }
        code = candidate;
      }
      const priceRaw = get('price');
      const price = cleanImportPrice(priceRaw);
      let status: ImportRow['status'] = 'new';
      let reason = '';
      if (!name) {
        status = 'invalid';
        reason = 'Name is missing';
      } else if (price === null) {
        status = 'invalid';
        reason = 'Price is not a number';
      } else if (code && usedCodes.has(code.toLowerCase())) {
        status = 'invalid';
        reason = 'Same code twice in this list';
      } else if ((code && catalogueCodes.has(code.toLowerCase())) || catalogueNames.has(name.toLowerCase())) {
        status = 'exists';
        reason = 'Already in catalogue';
      }
      if (code) usedCodes.add(code.toLowerCase());
      return {
        key: `${i}-${name}-${code}`,
        name,
        strength,
        dosageForm: get('dosageForm'),
        unit: get('unit'),
        generic: get('generic'),
        code,
        price: price === null ? priceRaw : String(price),
        include: status === 'new',
        status,
        reason,
      };
    });
    if (!importRows.length) showToast('No data rows found in that text', 'err');
  }
  function updateImportPrice(key: string, raw: string) {
    importRows = importRows.map((r) => {
      if (r.key !== key) return r;
      const price = cleanImportPrice(raw);
      if (r.status === 'invalid' && r.name && price !== null && !r.reason.includes('twice')) {
        return { ...r, price: raw, status: 'new' as const, reason: '', include: true };
      }
      return { ...r, price: raw };
    });
  }
  async function onImportFile(ev: Event) {
    const input = ev.target as HTMLInputElement;
    const file = input.files?.[0];
    input.value = '';
    if (!file) return;
    importFileText = await file.text();
    importFileName = file.name;
  }
  async function runImport() {
    const todo = importRows.filter((r) => (r.status === 'new' || r.status === 'failed') && r.include);
    if (!todo.length || importing) return;
    importing = true;
    importTotalCount = todo.length;
    importDoneCount = 0;
    let ok = 0;
    let failed = 0;
    for (const row of todo) {
      try {
        await createMedicine({
          code: row.code || suggestImportCode(row.name, row.strength),
          name: row.name,
          generic_name: row.generic || null,
          strength: row.strength || null,
          dosage_form: row.dosageForm || null,
          unit: row.unit || null,
          selling_price: cleanImportPrice(row.price) ?? 0,
          track_expiry: true,
        });
        ok++;
        importRows = importRows.map((r) => (r.key === row.key ? { ...r, status: 'done' as const, include: false, reason: '' } : r));
      } catch (e) {
        failed++;
        importRows = importRows.map((r) =>
          r.key === row.key ? { ...r, status: 'failed' as const, reason: e instanceof Error ? e.message : 'Failed' } : r,
        );
      }
      importDoneCount++;
    }
    importing = false;
    await load();
    showToast(
      `Import complete: ${ok} created, ${importRows.filter((r) => r.status === 'exists').length} skipped (already exists)${failed ? `, ${failed} failed — see list` : ''}`,
      failed && !ok ? 'err' : 'ok',
    );
  }

  // Edit catalogue medicine (row Edit): same fields as Add, prefilled.
  // The drug-reference link and archive flag are server-preserved.
  let editMedFor = $state<MedicineStock | null>(null);
  let editMedOpen = $state(false);
  let editMedSaving = $state(false);
  let editMed = $state({ code: '', name: '', generic_name: '', strength: '', dosage_form: '', unit: '', selling_price: '0', track_expiry: true });
  let editMedSnapshot = $state('');
  const editMedDirty = $derived(editMedOpen && JSON.stringify(editMed) !== editMedSnapshot);
  function openEditMedicine(m: MedicineStock) {
    editMed = {
      code: m.code,
      name: m.name,
      generic_name: m.generic_name ?? '',
      strength: m.strength ?? '',
      dosage_form: m.dosage_form ?? '',
      unit: m.unit,
      selling_price: String(m.selling_price),
      track_expiry: m.track_expiry,
    };
    editMedFor = m;
    editMedSnapshot = JSON.stringify(editMed);
    editMedOpen = true;
  }
  async function submitEditMedicine(ev: SubmitEvent) {
    ev.preventDefault();
    const m = editMedFor;
    if (!m || editMedSaving) return;
    editMedSaving = true;
    try {
      await updateMedicine(m.id, {
        code: editMed.code,
        name: editMed.name,
        generic_name: editMed.generic_name || null,
        strength: editMed.strength || null,
        dosage_form: editMed.dosage_form || null,
        unit: editMed.unit || null,
        selling_price: Number(editMed.selling_price),
        track_expiry: editMed.track_expiry,
        aliases: m.aliases ?? null,
      });
      showToast(`${editMed.name} updated`);
      editMedOpen = false;
      editMedFor = null;
      await load();
    } catch (e) {
      showToast(e instanceof Error ? e.message : 'Update failed', 'err');
    } finally {
      editMedSaving = false;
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
  function dispenseInvalidMsg(it: { id: string; quantity: number; quantity_dispensed: number }) {
    if (!dispenseInvalid(it)) return '';
    const n = Number(dispenseQty[it.id]);
    const left = it.quantity - it.quantity_dispensed;
    if (!Number.isFinite(n) || !Number.isInteger(n) || n < 0) return 'Whole number, 0 or more';
    return `Only ${left} left to dispense`;
  }
  const dispenseSummary = $derived(
    selected
      ? selected.items
          .map((it) => ({
            name: medicines.find((m) => m.id === it.medicine_id)?.name ?? 'Unknown medicine',
            qty: Number(dispenseQty[it.id] ?? 0),
          }))
          .filter((x) => x.qty > 0)
      : [],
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
    // No pack batch typed? Fall back to an internal RCV lot instead of
    // blocking the line — the server allocates the final number at post.
    const typedBatch = stock.batch_number.trim();
    const autoBatch = stock.auto_batch_number || !typedBatch;
    const batch = autoBatch ? typedBatch || currentBatchPreview : typedBatch;
    if (
      batch &&
      receiptLines.some(
        (l, i) => i !== editingIndex && l.medicine_id === stock.medicine_id && !l.auto_batch_number && l.batch_number === batch,
      )
    ) {
      return showToast('That batch is already staged for this medicine — edit or remove the existing line', 'err');
    }
    const line: ReceiptLine = {
      medicine_id: stock.medicine_id,
      medicine_name: selectedReceiveMed?.name ?? 'Medicine',
      batch_number: batch,
      auto_batch_number: autoBatch,
      expiry_date: stock.no_expiry_on_pack ? null : stock.expiry_date || null,
      no_expiry_on_pack: stock.no_expiry_on_pack,
      purchase_price: purchase,
      selling_price: selling,
      quantity: qty,
    };
    receiptLines =
      editingIndex === null ? [...receiptLines, line] : receiptLines.map((l, i) => (i === editingIndex ? line : l));
    editingIndex = null;
    // Repeat-entry: keep medicine + prices for the next delivery-note
    // line, clear the per-line fields.
    stock = { ...stock, batch_number: '', expiry_date: '', quantity: '1', auto_batch_number: false, no_expiry_on_pack: false };
    expMonth = '';
    expYear = '';
    exactExpiry = false;
    document.getElementById('ph-batch')?.focus();
  }

  // Edit in place: the line stays staged (marked Editing) while its
  // values load into the form; Save changes replaces it, Cancel drops
  // the edits — the staged line is never silently removed.
  function editLine(idx: number) {
    const l = receiptLines[idx];
    if (!l || editingIndex !== null) return;
    editingIndex = idx;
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
    expMonth = l.expiry_date ? l.expiry_date.slice(5, 7) : '';
    expYear = l.expiry_date ? l.expiry_date.slice(0, 4) : '';
    exactExpiry = false;
    document.getElementById('ph-medicine')?.focus();
  }

  function cancelEditLine() {
    editingIndex = null;
    stock = { ...stock, batch_number: '', expiry_date: '', quantity: '1', auto_batch_number: false, no_expiry_on_pack: false };
    expMonth = '';
    expYear = '';
    exactExpiry = false;
    document.getElementById('ph-batch')?.focus();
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
      editingIndex = null;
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
    store.selectedPrescriptionId = id;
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
      store.selectedPrescriptionId = '';
      rxSeededFor = '';
      await load();
    } catch (e) {
      showToast(e instanceof Error ? e.message : 'Dispense failed', 'err');
    }
  }
</script>

{#snippet dispensePanel()}
  {#if selected}
    <section class="card scroll-mt-2" bind:this={detailEl}>
      <div class="sticky top-0 z-10 -mx-4 -mt-4 mb-3 flex flex-wrap items-center gap-2 border-b border-border bg-surface px-4 pt-4 pb-3">
        <Button class="min-h-11" onclick={backToList}><ArrowLeft size={14} aria-hidden="true" /> Pending prescriptions</Button>
        <h3 class="font-semibold">
          {selected.patient_name} <span class="muted text-sm font-normal">{selected.prescription.prescription_number} · {selected.patient_number}</span>
        </h3>
        <Button class="min-h-10" onclick={() => void printPrescriptionFor(selected)}>Print prescription</Button>
        <span class="ml-auto"><Badge variant={badgeVariant(selected.prescription.status)}>{selected.prescription.status}</Badge></span>
      </div>
      {#if selected.allergies}
        <p class="mb-2 flex items-center gap-1.5 rounded-lg border border-danger bg-accent-soft px-3 py-2 text-sm font-semibold text-danger"><TriangleAlert size={16} aria-hidden="true" /> Allergy: {selected.allergies} — check before dispensing</p>
      {/if}
      <p class="muted mb-2 text-sm">Type how many to hand over for each item. Lower a quantity for a partial supply — the rest stays pending. Selling prices are snapshotted onto the invoice at dispense time.</p>
      <div class="table-wrap">
        <table class="tbl tbl-entry">
          <thead><tr><th>Medicine</th><th>Left to dispense</th><th>Dispense now</th></tr></thead>
          <tbody>
            {#each selected.items as it (it.id)}
              {@const med = medicines.find((m) => m.id === it.medicine_id)}
              {@const left = it.quantity - it.quantity_dispensed}
              {@const invalidMsg = dispenseInvalidMsg(it)}
              <tr>
                <td>
                  <span class="font-semibold">{med?.name ?? 'Unknown medicine'}</span>
                  <span class="muted block text-sm">{it.dose} {it.route} {it.frequency}</span>
                  {#if it.instructions}<span class="block text-sm">{it.instructions}</span>{/if}
                  {#if med}
                    <span class="block text-xs {med.quantity_remaining < left ? 'font-semibold text-danger' : 'muted'}">
                      In stock: {med.quantity_remaining}{med.quantity_remaining < left ? ` — only enough for part of this item` : ''}
                    </span>
                  {:else}
                    <span class="muted block text-xs">Stock unknown</span>
                  {/if}
                </td>
                <td class="whitespace-nowrap">
                  <span class="block font-mono font-semibold">{left}</span>
                  <span class="muted block text-xs">of {it.quantity} prescribed{#if it.quantity_dispensed > 0} · {it.quantity_dispensed} already given{/if}</span>
                </td>
                <td class="whitespace-nowrap">
                  <input
                    id={`ph-dispense-${it.id}`}
                    class={`input cell-input w-28 text-right font-mono ${invalidMsg ? 'ring-2 ring-danger' : ''}`}
                    type="text"
                    inputmode="numeric"
                    aria-label={`Quantity to dispense for ${med?.name ?? 'medicine'}`}
                    aria-invalid={invalidMsg ? true : undefined}
                    value={dispenseQty[it.id] ?? String(left)}
                    oninput={(e) => (dispenseQty = { ...dispenseQty, [it.id]: (e.currentTarget as HTMLInputElement).value })}
                    onfocus={(e) => e.currentTarget.select()}
                    onkeydown={(e) => onDispenseKeydown(e, it)}
                  />
                  {#if invalidMsg}<span class="mt-1 block text-xs font-semibold text-danger">{invalidMsg}</span>{/if}
                </td>
              </tr>
            {/each}
          </tbody>
        </table>
      </div>
      <div class="sticky bottom-0 z-10 -mx-4 mt-3 flex flex-wrap items-center gap-2 border-t border-border bg-surface px-4 py-3">
        <span class="text-sm">
          <strong>{dispenseTotalQty} to dispense</strong>
          {#if anyDispenseInvalid}<span class="font-semibold text-danger"> · fix the highlighted quantities first</span>{/if}
        </span>
        <Button variant="primary" class="ml-auto min-h-11" loading={dispensing} disabled={anyDispenseInvalid || !dispenseTotalQty} onclick={() => (dispenseConfirmOpen = true)}>
          Dispense — oldest expiry first
        </Button>
      </div>
    </section>
  {:else}
    <section class="card" bind:this={listEl}>
      <div class="mb-3 flex flex-wrap items-center gap-2">
        <h3 class="font-semibold">Pending prescriptions</h3>
        <span class="muted text-sm">{filteredPending.length} shown{#if allergyPendingCount} · <span class="font-semibold text-danger">{allergyPendingCount} allergy flagged</span>{/if}</span>
        <SearchInput cell class="ml-auto w-full sm:w-64" placeholder="Search patient or prescription no…" aria-label="Search pending prescriptions" clearLabel="Clear prescription search" bind:value={pendingSearch} />
      </div>
      <div class="flex flex-col gap-2" aria-label="Pending prescriptions">
        {#each filteredPending as v (v.prescription.id)}
          <button
            type="button"
            class="btn min-h-[60px] w-full justify-start gap-3 px-4 py-2 text-left"
            onclick={() => openRx(v.prescription.id)}
          >
            <span class="min-w-0 flex-1 leading-tight">
              <span class="block truncate text-[15px] font-semibold" title={`${v.prescription.prescription_number} · ${v.patient_number}`}>{v.patient_name}</span>
              <span class="block truncate font-mono text-xs opacity-75">{v.prescription.prescription_number} · {v.patient_number}</span>
            </span>
            <span class="muted hidden shrink-0 text-xs md:inline">{v.items.length} item{v.items.length === 1 ? '' : 's'}</span>
            {#if v.allergies}<span class="shrink-0 rounded-full border border-danger px-2 py-0.5 text-[11px] font-semibold text-danger">Allergy</span>{/if}
            <Badge variant={badgeVariant(v.prescription.status)} class="shrink-0">{v.prescription.status}</Badge>
          </button>
        {/each}
        {#if pendingQuery.isLoading}
          <p class="muted py-6 text-center text-sm">Loading pending prescriptions…</p>
        {:else if !filteredPending.length}
          <p class="muted py-6 text-center text-sm">{pending.length ? 'No prescriptions match your search.' : 'Nothing pending — all prescriptions have been dispensed.'}</p>
        {/if}
      </div>
    </section>
  {/if}
{/snippet}

{#snippet cataloguePanel()}
  <div class="space-y-4">
    <section class="card">
      <div class="mb-3 flex flex-wrap items-center gap-2">
        <h3 class="font-semibold">Medicines & stock</h3>
        <Button class="ml-auto min-h-11" onclick={() => (importOpen = true)}>Import</Button>
        <Button variant="primary" class="min-h-11" onclick={() => (addMedOpen = true)}><Plus size={14} aria-hidden="true" /> Add medicine</Button>
      </div>
      {#if justCreated}
        <div class="mb-3 flex flex-wrap items-center gap-2 rounded-lg border border-border bg-accent-soft px-3 py-2 text-sm" role="status">
          <span><strong>{justCreated.name}</strong> added.</span>
          <Button class="min-h-10" variant="primary" onclick={() => justCreated && goReceive(justCreated.id, justCreated.selling_price)}>Receive stock now</Button>
          <button type="button" class="btn ml-auto min-h-10 min-w-10 shrink-0 px-2" aria-label="Dismiss" onclick={() => (justCreated = null)}><X size={16} aria-hidden="true" /></button>
        </div>
      {/if}
      <p class="muted mb-2 text-xs">Archive hides a medicine from the catalogue and prescribing — its stock batches and prescription history stay intact, and archived medicines can be restored. A medicine with stock on the shelf cannot be archived until the stock is written off.</p>
      <div class="mb-2 flex flex-wrap items-center gap-2">
        <SearchInput cell class="min-w-52 flex-1" placeholder="Search name, code or generic…" aria-label="Search medicines" clearLabel="Clear medicine search" bind:value={catalogueSearch} />
        <SegmentedControl ariaLabel="Catalogue segment" bind:value={catalogueFilter} options={[{ value: 'active', label: 'Active' }, { value: 'archived', label: 'Archived' }]} />
      </div>
      <div class="table-wrap">
      <table class="tbl tbl-entry">
        <thead><tr><th>Name</th><th>Price (UGX)</th><th>Status</th><th>Stock</th><th>Nearest expiry</th><th><span class="sr-only">Actions</span></th></tr></thead>
        <tbody>
          {#each visibleMedicines as m (m.id)}
            {@const draft = priceDrafts[m.id]}
            {@const changed = medPriceChanged(m)}
            {@const invalid = medPriceInvalid(m)}
            <tr class={changed ? 'bg-accent-soft' : ''}>
              <td>
                <span class="font-semibold">{m.name}</span>{#if !m.is_active}<span class="muted ml-1 text-xs font-semibold">Archived</span>{/if}
                <span class="muted block font-mono text-xs">{m.code}{#if m.generic_name} · {m.generic_name}{/if}{#if m.strength} · {m.strength}{/if}</span>
              </td>
              <td>
                <input
                  id={`ph-price-${m.id}`}
                  class={`input cell-input w-36 text-right font-mono ${invalid ? 'ring-2 ring-danger' : ''}`}
                  type="text"
                  inputmode="numeric"
                  aria-label={`Selling price for ${m.name}`}
                  aria-invalid={invalid || undefined}
                  disabled={!m.is_active}
                  value={draft ?? String(m.selling_price)}
                  oninput={(e) => (priceDrafts = { ...priceDrafts, [m.id]: (e.currentTarget as HTMLInputElement).value })}
                  onfocus={(e) => e.currentTarget.select()}
                  onblur={() => { if (changed && !invalid) void saveMedicinePrice(m); }}
                  onkeydown={(e) => {
                    if (e.key === 'Enter') {
                      e.preventDefault();
                      void saveMedPriceAndAdvance(m);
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
              <td><span class={m.quantity_remaining <= 10 ? 'font-semibold text-danger' : ''}>{m.quantity_remaining}</span> <span class="muted text-xs">{m.unit}</span></td>
              <td>{m.nearest_expiry ?? ''}{#if m.undated_quantity > 0}<span class="ml-1 font-semibold text-danger" title="Batches received with no expiry date">· {m.undated_quantity} no date</span>{/if}</td>
              <td class="whitespace-nowrap">
                {#if m.is_active}
                  <Button class="min-h-10" variant="ghost" onclick={() => openEditMedicine(m)}>Edit</Button>
                  <Button class="min-h-10" variant="ghost" onclick={() => goReceive(m.id, m.selling_price)}>Restock</Button>
                  <Button class="min-h-10" variant="ghost" onclick={() => { removeMedFor = m; removeMedOpen = true; }}>Archive</Button>
                {:else}
                  <Button class="min-h-10" onclick={() => void submitRestoreMedicine(m)}>Restore</Button>
                {/if}
              </td>
            </tr>
          {/each}
          {#if !visibleMedicines.length}<tr><td colspan="6" class="muted">No medicines match.</td></tr>{/if}
        </tbody>
      </table>
      </div>
      <div class="sticky bottom-0 mt-2 flex flex-wrap items-center gap-2 border-t border-border bg-surface py-2">
        <span class="text-sm">
          <strong>{changedMedCount} unsaved change{changedMedCount === 1 ? '' : 's'}</strong>
          {#if anyMedPriceInvalid}<span class="font-semibold text-danger"> · some values invalid</span>{/if}
        </span>
        <span class="muted ml-auto hidden text-xs sm:inline">Enter in a price saves that row and moves to the next medicine.</span>
        {#if changedMedCount}
          <Button variant="ghost" class="min-h-11" onclick={() => (priceDrafts = {})}>Discard changes</Button>
        {/if}
        <Button variant="primary" class="min-h-11" disabled={!changedMedCount || anyMedPriceInvalid} onclick={() => saveAllMedPrices()}>
          Save all prices
        </Button>
      </div>
    </section>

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
      {#if editingIndex !== null}
        <p class="mb-2 rounded-lg border border-border bg-accent-soft px-3 py-2 text-sm" role="status">Editing line {editingIndex + 1} below — <strong>Save changes</strong> updates it in place, or Cancel to leave it as staged.</p>
      {/if}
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
        <Field label="Batch" forId="ph-batch" hint={stock.auto_batch_number ? 'Suggested internal number — the final RCV number is confirmed when the receipt posts' : 'Type the batch printed on the pack, or leave blank for an internal RCV number'}>
          <div class="flex items-center gap-1.5">
            <input id="ph-batch" class="input cell-input flex-1" disabled={stock.auto_batch_number} placeholder={stock.auto_batch_number ? currentBatchPreview : 'Pack batch (optional)'} bind:value={stock.batch_number} />
            {#if stock.auto_batch_number}
              <button type="button" class="btn min-h-10 min-w-10 shrink-0 px-2" aria-label="Clear generated batch number" onclick={clearAutoBatch}><X size={16} aria-hidden="true" /></button>
            {:else}
              <Button type="button" class="min-h-10" variant="ghost" onclick={generateBatch}>Generate</Button>
            {/if}
          </div>
        </Field>
        {#if selectedReceiveMed && !selectedReceiveMed.track_expiry}
          <Field label="Expiry"><p class="muted text-sm">Expiry is not tracked for this medicine.</p></Field>
        {:else if stock.no_expiry_on_pack}
          <Field label="Expiry"><p class="muted text-sm">No expiry date will be recorded for this batch.</p></Field>
        {:else if exactExpiry}
          <Field label="Expiry" required hint="Pick the exact date printed on the pack">
            <DatePicker bind:value={stock.expiry_date} label="Expiry date" />
            <button type="button" class="btn mt-1 min-h-10" onclick={() => { exactExpiry = false; if (stock.expiry_date) { expMonth = stock.expiry_date.slice(5, 7); expYear = stock.expiry_date.slice(0, 4); } }}>Use month &amp; year instead</button>
          </Field>
        {:else}
          <div class="@sm:col-span-2">
            <p class="label">Expiry (month &amp; year on the pack)</p>
            <div class="grid grid-cols-2 gap-2">
              <Select ariaLabel="Expiry month" class="cell-input" allowEmpty bind:value={expMonth} placeholder="Month" options={[{ value: '', label: 'Month' }, ...EXP_MONTHS]} onchange={(v) => setExpiryMonthYear(v, expYear)} />
              <Select ariaLabel="Expiry year" class="cell-input" allowEmpty bind:value={expYear} placeholder="Year" options={[{ value: '', label: 'Year' }, ...EXP_YEARS]} onchange={(v) => setExpiryMonthYear(expMonth, v)} />
            </div>
            <div class="mt-1 flex flex-wrap items-center gap-2">
              {#if stock.expiry_date}<span class="text-sm">Records <strong>{stock.expiry_date}</strong> (last day of the month)</span>{/if}
              <Button variant="ghost" class="min-h-10" onclick={() => (exactExpiry = true)}>Use exact day instead</Button>
            </div>
          </div>
        {/if}
        <label class="flex min-h-11 items-center gap-2 text-sm @sm:col-span-2">
          <input type="checkbox" class="h-5 w-5 shrink-0" bind:checked={stock.no_expiry_on_pack} />
          <span>No expiry date on pack <span class="muted text-xs">(only when the pack truly shows none — never invent a date)</span></span>
        </label>
        <Field label="Quantity" forId="ph-quantity" required><input id="ph-quantity" class="input cell-input" type="text" inputmode="numeric" required bind:value={stock.quantity} /></Field>
        <Field label="Purchase UGX" forId="ph-purchase-ugx" hint={selectedReceiveMed?.last_purchase_price != null ? 'Prefilled with the last purchase price — edit if the invoice differs' : undefined}><input id="ph-purchase-ugx" class="input cell-input" type="text" inputmode="numeric" bind:value={stock.purchase_price} /></Field>
        <Field label="Selling UGX" forId="ph-selling-ugx" hint="Prefilled from the medicine price — this batch's price is what dispensing charges"><input id="ph-selling-ugx" class="input cell-input" type="text" inputmode="numeric" bind:value={stock.selling_price} /></Field>
        <div class="flex flex-wrap items-center gap-2 @sm:col-span-2">
          <Button type="submit" variant="primary" class="min-h-11"><Plus size={14} aria-hidden="true" /> {editingIndex !== null ? 'Save changes' : 'Add line'}</Button>
          {#if editingIndex !== null}<Button type="button" variant="ghost" class="min-h-11" onclick={cancelEditLine}>Cancel editing</Button>{/if}
          <span class="muted text-xs">Enter in a field stages the line and moves to the next batch.</span>
        </div>
      </form>
      {#if receiptLines.length}
        <div class="table-wrap mt-4">
          <table class="tbl tbl-entry">
            <thead><tr><th>Medicine</th><th>Batch</th><th>Expiry</th><th>Qty</th><th>Purchase</th><th>Selling</th><th>Total</th><th><span class="sr-only">Actions</span></th></tr></thead>
            <tbody>
              {#each receiptLines as l, i (i)}
                <tr class={i === editingIndex ? 'bg-accent-soft' : ''}>
                  <td>{l.medicine_name}{#if i === editingIndex} <Badge variant="neutral">Editing</Badge>{/if}</td>
                  <td>{l.auto_batch_number ? `${l.batch_number || 'RCV####'} (suggested)` : l.batch_number}</td>
                  <td>{l.no_expiry_on_pack || !l.expiry_date ? 'no date' : l.expiry_date}</td>
                  <td>{l.quantity}</td>
                  <td>{ugx(l.purchase_price)}</td>
                  <td>{ugx(l.selling_price)}</td>
                  <td>{ugx(l.quantity * l.purchase_price)}</td>
                  <td class="whitespace-nowrap">
                    <Button class="min-h-10" disabled={editingIndex !== null} onclick={() => editLine(i)}>Edit</Button>
                    <button type="button" class="btn min-h-10 min-w-10 px-2" aria-label={`Remove line ${i + 1}`} disabled={editingIndex !== null} onclick={() => removeLine(i)}><X size={16} aria-hidden="true" /></button>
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
          {#if receiptLines.length}<Button variant="ghost" class="min-h-11" onclick={() => (clearLinesOpen = true)}>Clear lines</Button>{/if}
          <Button variant="primary" class="min-h-11" loading={savingStock} disabled={!receiptLines.length || editingIndex !== null} onclick={() => (postConfirmOpen = true)}>{savingStock ? 'Posting…' : 'Post receipt'}</Button>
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

{#snippet addMedFooter(requestClose: () => void)}
  <div class="flex justify-end gap-2">
    <Button type="button" class="min-h-11" onclick={requestClose}>Cancel</Button>
    <Button variant="primary" class="min-h-11" type="submit" form="ph-add-med-form"><Plus size={14} aria-hidden="true" /> Add medicine</Button>
  </div>
{/snippet}

{#snippet editMedFooter(requestClose: () => void)}
  <div class="flex flex-wrap items-center gap-2">
    <Button variant="danger" class="min-h-11" onclick={() => { if (editMedFor) { removeMedFor = editMedFor; editMedOpen = false; removeMedOpen = true; } }}>Archive medicine</Button>
    <span class="ml-auto flex gap-2">
      <Button type="button" class="min-h-11" onclick={requestClose}>Cancel</Button>
      <Button variant="primary" class="min-h-11" type="submit" form="ph-edit-med-form" loading={editMedSaving}>{editMedSaving ? 'Saving…' : 'Save changes'}</Button>
    </span>
  </div>
{/snippet}

<Dialog bind:open={addMedOpen} placement="right" title="Add medicine" footer={addMedFooter} dirty={med.name.trim() !== ''}>
  <form id="ph-add-med-form" class="grid grid-cols-1 gap-2 @sm:grid-cols-2" onsubmit={submitMedicine}>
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
        <Button class="min-h-10" variant="primary" onclick={() => { const m = duplicateMed; addMedOpen = false; if (m) goReceive(m.id, m.selling_price); }}>Receive stock instead</Button>
        <button type="button" class="btn min-h-10 min-w-10 shrink-0 px-2" aria-label="Dismiss duplicate warning" onclick={() => (duplicateMed = null)}><X size={16} aria-hidden="true" /></button>
      </div>
    {:else if nameDuplicate}
      <p class="text-sm font-semibold text-danger @sm:col-span-2" role="alert">A medicine named “{nameDuplicate.name}” ({nameDuplicate.code}) already exists — check before adding a duplicate.</p>
    {/if}
    {#if addRefId}
      <p class="muted text-xs @sm:col-span-2">Filled from the drug reference — check the strength and dosage form, then edit anything before adding.</p>
    {/if}
    <Field label="Name" forId="ph-name" required class="@sm:col-span-2"><input id="ph-name" class="input" required placeholder="e.g. Amoxicillin" value={med.name} oninput={(e) => { med.name = e.currentTarget.value; duplicateMed = null; addRefId = null; }} /></Field>
    <Field label="Strength" forId="ph-strength"><input id="ph-strength" class="input" placeholder="e.g. 500mg" bind:value={med.strength} /></Field>
    <Field label="Generic name (optional)" forId="ph-generic"><input id="ph-generic" class="input" bind:value={med.generic_name} /></Field>
    <Field label="Dosage form" forId="ph-dosage-form">
      <input id="ph-dosage-form" class="input" list="ph-dosage-form-list" bind:value={med.dosage_form} />
      <span class="mt-1 flex flex-wrap gap-1">
        {#each ['Tablet', 'Capsule', 'Syrup', 'Injection', 'Cream', 'Drops'] as f (f)}
          <button type="button" aria-pressed={med.dosage_form === f} class="min-h-9 rounded-full border border-border px-3 text-xs {med.dosage_form === f ? 'border-accent bg-accent text-accent-ink' : ''}" onclick={() => (med.dosage_form = f)}>{f}</button>
        {/each}
      </span>
    </Field>
    <datalist id="ph-dosage-form-list">
      {#each ['Tablet', 'Capsule', 'Syrup', 'Injection', 'Cream', 'Drops'] as f (f)}<option value={f}></option>{/each}
    </datalist>
    <Field label="Unit" forId="ph-unit" hint="What one item is counted in">
      <input id="ph-unit" class="input" list="ph-unit-list" bind:value={med.unit} placeholder="tablet" />
      <span class="mt-1 flex flex-wrap gap-1">
        {#each ['tablet', 'capsule', 'bottle', 'vial', 'tube', 'sachet'] as u (u)}
          <button type="button" aria-pressed={med.unit === u} class="min-h-9 rounded-full border border-border px-3 text-xs {med.unit === u ? 'border-accent bg-accent text-accent-ink' : ''}" onclick={() => (med.unit = u)}>{u}</button>
        {/each}
      </span>
    </Field>
    <datalist id="ph-unit-list">
      {#each ['tablet', 'capsule', 'bottle', 'vial', 'tube', 'sachet'] as u (u)}<option value={u}></option>{/each}
    </datalist>
    <Field label="Selling price (UGX)" forId="ph-med-selling-price" hint="Default selling price — used to prefill Receive stock"><input id="ph-med-selling-price" class="input" type="text" inputmode="numeric" bind:value={med.selling_price} /></Field>
    <div>
      <Field label="Code" forId="ph-code" required><input id="ph-code" class="input font-mono" required bind:value={med.code} /></Field>
      {#if codeSuggestion && codeSuggestion.code !== med.code}
        <p class="mt-1 text-xs">
          <span class="muted">Suggested:</span>
          <button type="button" disabled={codeSuggestion.taken} class="ml-1 inline-flex min-h-9 items-center rounded-full border border-border px-3 font-mono text-xs hover:bg-surface2 disabled:opacity-50" onclick={() => { if (codeSuggestion) med.code = codeSuggestion.code; }}>{codeSuggestion.code} — use this</button>
          {#if codeSuggestion.taken}<span class="muted ml-1">(already used)</span>{/if}
        </p>
      {/if}
    </div>
    <label class="flex min-h-11 items-center gap-2 text-sm @sm:col-span-2">
      <input type="checkbox" class="h-5 w-5 shrink-0" bind:checked={med.track_expiry} />
      <span>Track expiry date <span class="muted text-xs">(on for medicines; turn off only for non-perishable items)</span></span>
    </label>
  </form>
</Dialog>

<Dialog bind:open={editMedOpen} placement="right" title={editMedFor ? `Edit ${editMedFor.name}` : 'Edit medicine'} footer={editMedFooter} dirty={editMedDirty}>
  <form id="ph-edit-med-form" class="grid grid-cols-1 gap-2 @sm:grid-cols-2" onsubmit={submitEditMedicine}>
    <Field label="Name" forId="ph-edit-name" required class="@sm:col-span-2"><input id="ph-edit-name" class="input" required bind:value={editMed.name} /></Field>
    <Field label="Code" forId="ph-edit-code" required hint="Changing the code changes it everywhere it is listed"><input id="ph-edit-code" class="input font-mono" required bind:value={editMed.code} /></Field>
    <Field label="Generic name (optional)" forId="ph-edit-generic"><input id="ph-edit-generic" class="input" bind:value={editMed.generic_name} /></Field>
    <Field label="Strength" forId="ph-edit-strength"><input id="ph-edit-strength" class="input" bind:value={editMed.strength} /></Field>
    <Field label="Dosage form" forId="ph-edit-dosage-form">
      <input id="ph-edit-dosage-form" class="input" list="ph-dosage-form-list" bind:value={editMed.dosage_form} />
      <span class="mt-1 flex flex-wrap gap-1">
        {#each ['Tablet', 'Capsule', 'Syrup', 'Injection', 'Cream', 'Drops'] as f (f)}
          <button type="button" aria-pressed={editMed.dosage_form === f} class="min-h-9 rounded-full border border-border px-3 text-xs {editMed.dosage_form === f ? 'border-accent bg-accent text-accent-ink' : ''}" onclick={() => (editMed.dosage_form = f)}>{f}</button>
        {/each}
      </span>
    </Field>
    <Field label="Unit" forId="ph-edit-unit" hint="What one item is counted in">
      <input id="ph-edit-unit" class="input" list="ph-unit-list" bind:value={editMed.unit} placeholder="tablet" />
      <span class="mt-1 flex flex-wrap gap-1">
        {#each ['tablet', 'capsule', 'bottle', 'vial', 'tube', 'sachet'] as u (u)}
          <button type="button" aria-pressed={editMed.unit === u} class="min-h-9 rounded-full border border-border px-3 text-xs {editMed.unit === u ? 'border-accent bg-accent text-accent-ink' : ''}" onclick={() => (editMed.unit = u)}>{u}</button>
        {/each}
      </span>
    </Field>
    <Field label="Selling price (UGX)" forId="ph-edit-selling-price"><input id="ph-edit-selling-price" class="input" type="text" inputmode="numeric" bind:value={editMed.selling_price} /></Field>
    <label class="flex min-h-11 items-center gap-2 text-sm @sm:col-span-2">
      <input type="checkbox" class="h-5 w-5 shrink-0" bind:checked={editMed.track_expiry} />
      <span>Track expiry date <span class="muted text-xs">(on for medicines; turn off only for non-perishable items)</span></span>
    </label>
  </form>
</Dialog>

{#snippet importFooter(requestClose: () => void)}
  <div class="flex justify-end gap-2">
    <Button type="button" class="min-h-11" onclick={requestClose}>Cancel</Button>
    <Button variant="primary" class="min-h-11" loading={importing} disabled={importIncludedCount === 0} onclick={() => void runImport()}>
      {importing ? `Importing ${importDoneCount}/${importTotalCount}…` : `Import ${importIncludedCount} medicine${importIncludedCount === 1 ? '' : 's'}`}
    </Button>
  </div>
{/snippet}

<Dialog bind:open={importOpen} placement="right" title="Import medicines" footer={importFooter} dirty={importText.trim() !== '' || importFileText !== ''}>
  <div class="space-y-3">
    <SegmentedControl ariaLabel="Import source" bind:value={importMode} options={[{ value: 'paste', label: 'Paste rows' }, { value: 'file', label: 'CSV file' }]} />
    {#if importMode === 'paste'}
      <Field label="Rows" forId="ph-import-text" hint="One medicine per line: Name, Strength, Dosage form, Unit, Selling price — then optional Code, Generic. A header row using those names is recognised too.">
        <textarea id="ph-import-text" class="input" rows="8" bind:value={importText} placeholder={"Amoxicillin\t500mg\tCapsule\tcapsule\t2500\nParacetamol\t500mg\tTablet\ttablet\t300"}></textarea>
      </Field>
    {:else}
      <div>
        <span class="label">CSV file</span>
        <div class="flex flex-wrap items-center gap-2">
          <label class="btn min-h-11">
            Choose CSV file…
            <input type="file" accept=".csv,text/csv" class="hidden" onchange={onImportFile} />
          </label>
          <span class="muted text-sm">{importFileName || 'No file chosen'}</span>
        </div>
        <p class="muted mt-1 text-xs">Save supplier lists as CSV in Excel/Sheets first. Same column order as paste.</p>
      </div>
    {/if}
    <div class="flex flex-wrap items-center gap-2">
      <Button class="min-h-11" onclick={checkImportRows}>Check rows</Button>
      <span class="muted text-sm">Nothing is added until you press Import.</span>
    </div>
    {#if importRows.length}
      <div class="space-y-2">
        <p class="label">Preview — {importRows.filter((r) => r.status === 'new').length} new · {importRows.filter((r) => r.status === 'exists').length} already exists · {importRows.filter((r) => r.status === 'invalid').length} invalid</p>
        {#each importRows as row (row.key)}
          <div class="flex flex-wrap items-center gap-2 rounded-lg border border-border p-2">
            <input
              type="checkbox"
              class="h-5 w-5 shrink-0"
              checked={row.include}
              disabled={row.status === 'exists' || row.status === 'done'}
              aria-label={`Include ${row.name || 'unnamed row'}`}
              onchange={(e) => (importRows = importRows.map((r) => (r.key === row.key ? { ...r, include: e.currentTarget.checked } : r)))}
            />
            <div class="min-w-40 flex-1">
              <span class="block font-semibold">{row.name || '(no name)'}</span>
              <span class="muted block text-xs">{[row.strength, row.dosageForm, row.unit].filter(Boolean).join(' · ')}{#if row.code} · <span class="font-mono">{row.code}</span>{/if}</span>
              {#if row.reason}<span class="block text-xs {row.status === 'failed' || row.status === 'invalid' ? 'font-semibold text-danger' : 'muted'}">{row.reason}</span>{/if}
            </div>
            <Badge variant={row.status === 'new' || row.status === 'done' ? 'ok' : row.status === 'exists' ? 'neutral' : 'bad'}>
              {row.status === 'new' ? 'New' : row.status === 'exists' ? 'Already exists' : row.status === 'invalid' ? 'Invalid' : row.status === 'done' ? 'Imported' : 'Failed'}
            </Badge>
            <input
              class="input cell-input w-32 text-right font-mono"
              type="text"
              inputmode="numeric"
              value={row.price}
              aria-label={`Price for ${row.name || 'unnamed row'}`}
              disabled={row.status === 'done'}
              oninput={(e) => updateImportPrice(row.key, e.currentTarget.value)}
            />
          </div>
        {/each}
      </div>
    {/if}
  </div>
</Dialog>

<PrintPreview bind:open={printOpen} title={printTitle} bodyHtml={printBody} docKind="invoice" facility={printFacility} />

<AlertDialog
  bind:open={removeMedOpen}
  danger
  title="Archive this medicine?"
  description={removeMedFor ? `Archive ${removeMedFor.name} (${removeMedFor.code})? It will no longer be offered for prescribing or restocking. Its batches and prescription history stay intact, and it can be restored from the Archived segment if this was a mistake.` : ''}
  confirmLabel={removingMed ? 'Archiving…' : 'Archive medicine'}
  onConfirm={() => void submitRemoveMedicine()}
/>

{#if selected}
  <AlertDialog
    bind:open={dispenseConfirmOpen}
    title="Dispense this prescription?"
    description={`${selected.patient_number} ${selected.patient_name} — ${selected.prescription.prescription_number}. Dispense: ${dispenseSummary.map((x) => `${x.name} × ${x.qty}`).join(' · ') || '—'}. Oldest expiry first, stock deducted, invoice charged.${selected.allergies ? ` Allergy on record: ${selected.allergies}.` : ''}`}
    confirmLabel="Dispense — oldest expiry first"
    onConfirm={() => dispense(selected!.prescription.id)}
  />
{/if}

<AlertDialog
  bind:open={clearLinesOpen}
  danger
  title="Clear staged lines?"
  description={`Remove all ${receiptLines.length} staged line${receiptLines.length === 1 ? '' : 's'}? They have not been posted to stock yet, and this cannot be undone.`}
  confirmLabel="Clear lines"
  onConfirm={() => { receiptLines = []; editingIndex = null; }}
/>

<AlertDialog
  bind:open={postConfirmOpen}
  title="Post this receipt?"
  description={`${receiptLines.length} line${receiptLines.length === 1 ? '' : 's'} · ${receiptTotalQty} units · ${ugx(receiptTotalCost)} bought${receiptRef.trim() ? ` · Delivery note ${receiptRef.trim()}` : ''}${receiptSupplier.trim() ? ` · ${receiptSupplier.trim()}` : ''}. This adds the stock straight away.`}
  confirmLabel="Post receipt"
  onConfirm={() => void postReceipt()}
/>
