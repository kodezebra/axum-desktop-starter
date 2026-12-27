<script lang="ts">
  import { Card } from '../../lib/components/ui/card/index.js';
  import { Table, TableHeader, TableBody, TableRow, TableHead, TableCell } from '../../lib/components/ui/table/index.js';
  import { Label } from '../../lib/components/ui/label/index.js';
  import {
    archiveMedicine,
    createMedicine,
    listMedicines,
    receiveStockBulk,
    restoreMedicine,
    searchDrugReference,
    setMedicinePrice,
    ugx,
    updateMedicine,
    uuid,
    type DrugReferenceHit,
    type MedicineStock,
  } from '../../lib/api';
  import { showToast } from '../../lib/store.svelte';
  import { Input } from '../../lib/components/ui/input/index.js';
  let searchRef = $state<HTMLInputElement | null>(null);
  import { Button, buttonVariants } from '../../lib/components/ui/button/index.js';
  import Field from '../../lib/components/ui/Field.svelte';
  import { Plus, TriangleAlert, X, LoaderCircle } from '@lucide/svelte';
  import * as AlertDialog from '../../lib/components/ui/alert-dialog/index.js';
  import * as Dialog from '../../lib/components/ui/dialog/index.js';
  import { cn, focusFirstField } from '../../lib/utils.js';
  let discardAdd = $state(false);
  let discardEdit = $state(false);
  let discardImport = $state(false);
  import * as ToggleGroup from '../../lib/components/ui/toggle-group/index.js';
  import * as Select from '../../lib/components/ui/select/index.js';
  import CommandPicker, { type CommandOption } from '../../lib/components/CommandPicker.svelte';
  import { createPickerSearch } from '../../lib/pickerSearch.svelte';
  import { Badge } from '../../lib/components/ui/badge/index.js';
  import { createMutation } from '@tanstack/svelte-query';
  import { EXP_MONTHS, EXP_YEARS, expiryDateFromMonthYear } from './pharmacyHelpers';
  import { Textarea } from '../../lib/components/ui/textarea/index.js';
  import { Checkbox } from '../../lib/components/ui/checkbox/index.js';

  let {
    medicines,
    onReload,
  }: {
    medicines: MedicineStock[];
    onReload: () => Promise<void>;
  } = $props();

  // The admin catalogue loads every medicine (active + archived);
  // the segment picks which slice the table shows.
  let catalogueFilter = $state('active');
  let catalogueSearch = $state('');
  const visibleMedicines = $derived.by(() => {
    const q = catalogueSearch.trim().toLowerCase();
    return medicines.filter((m) => {
      if (catalogueFilter === 'archived' ? m.is_active : !m.is_active) return false;
      if (catalogueFilter === 'needs-price' && m.selling_price > 0) return false;
      return !q || `${m.name} ${m.code} ${m.generic_name ?? ''}`.toLowerCase().includes(q);
    });
  });
  const needsPriceCount = $derived(medicines.filter((m) => m.is_active && m.selling_price === 0).length);

  let priceDrafts = $state<Record<string, string>>({});
  const priceMutation = createMutation(() => ({
    mutationFn: (v: { id: string; price: number }) => setMedicinePrice(v.id, v.price),
  }));

  const medPriceChanged = (m: MedicineStock) => {
    const d = priceDrafts[m.id];
    return d !== undefined && Number(d) !== m.selling_price;
  };
  const medPriceInvalid = (m: MedicineStock) => {
    const d = priceDrafts[m.id];
    if (d === undefined) return false;
    const n = Number(d);
    return !Number.isFinite(n) || n <= 0 || !Number.isInteger(n);
  };
  const changedMedCount = $derived(visibleMedicines.filter(medPriceChanged).length);
  const anyMedPriceInvalid = $derived(visibleMedicines.some(medPriceInvalid));

  async function saveMedicinePrice(m: MedicineStock): Promise<boolean> {
    const price = Number(priceDrafts[m.id] ?? m.selling_price);
    if (!Number.isFinite(price) || price <= 0) {
      showToast('Price must be above UGX 0', 'err');
      return false;
    }
    try {
      await priceMutation.mutateAsync({ id: m.id, price });
      const next = { ...priceDrafts };
      delete next[m.id];
      priceDrafts = next;
      showToast(`${m.name} price set to ${ugx(price)}`);
      await onReload();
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
      await onReload();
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
      await onReload();
    } catch (e) {
      showToast(e instanceof Error ? e.message : 'Restore failed', 'err');
    }
  }

  // --- Quick Restock: one-step top-up straight from a catalogue row.
  // Selling price is synced to the master medicine first (so a
  // Needs-price medicine becomes prescribable), then one batch is
  // received with an auto RCV number. Purchase price stays tucked
  // away, prefilled from the last buy.
  let restockFor = $state<MedicineStock | null>(null);
  let restockOpen = $state(false);
  let restocking = $state(false);
  let restockQty = $state('1');
  let restockSelling = $state('');
  let restockPurchase = $state('0');
  let restockMonth = $state('');
  let restockYear = $state('');
  let restockMoreOpen = $state(false);
  let restockKey = $state(uuid());

  function openQuickRestock(m: MedicineStock) {
    restockFor = m;
    restockQty = '1';
    restockSelling = String(m.selling_price);
    restockPurchase = m.last_purchase_price != null ? String(m.last_purchase_price) : '0';
    restockMonth = '';
    restockYear = '';
    restockMoreOpen = false;
    restockKey = uuid();
    restockOpen = true;
  }

  async function submitQuickRestock(ev: SubmitEvent) {
    ev.preventDefault();
    const m = restockFor;
    if (!m || restocking) return;
    const qty = Number(restockQty);
    const selling = Number(restockSelling);
    const purchase = Number(restockPurchase || 0);
    if (!Number.isInteger(qty) || qty <= 0) return showToast('Quantity must be a whole number above 0', 'err');
    if (!Number.isInteger(selling) || selling <= 0) return showToast('Selling price must be above UGX 0', 'err');
    if (!Number.isInteger(purchase) || purchase < 0) return showToast('Purchase price must be 0 or more', 'err');
    const expiryDate = m.track_expiry ? expiryDateFromMonthYear(restockMonth, restockYear) : '';
    if (m.track_expiry && !expiryDate) {
      return showToast('Enter the expiry month and year printed on the pack', 'err');
    }
    restocking = true;
    try {
      if (selling !== m.selling_price) {
        await setMedicinePrice(m.id, selling);
      }
      const view = await receiveStockBulk(
        {
          lines: [
            {
              medicine_id: m.id,
              batch_number: '',
              auto_batch_number: true,
              expiry_date: expiryDate || null,
              no_expiry_on_pack: false,
              purchase_price: purchase,
              selling_price: selling,
              quantity: qty,
            },
          ],
        },
        restockKey,
      );
      showToast(`Restocked ${m.name} — batch ${view.batches[0]?.batch_number ?? ''} received`);
      restockOpen = false;
      restockFor = null;
      await onReload();
    } catch (e) {
      showToast(e instanceof Error ? e.message : 'Restock failed — no stock was received', 'err');
    } finally {
      restocking = false;
    }
  }

  // --- Add medicine: search & fill over the clinic catalogue
  // (duplicate guard) and the seeded drug reference (autofills
  // generic/strength/form for genuinely new medicines).
  const addMedSearch = createPickerSearch<MedicineStock>('medicines-search-add', (q) => listMedicines(false, q, 50));
  const refSearch = createPickerSearch<DrugReferenceHit>('drug-reference-search', (q) => searchDrugReference(q));
  let addPickId = $state('');
  let addRefId = $state<string | null>(null);
  let duplicateMed = $state<MedicineStock | null>(null);
  let addMoreOpen = $state(false);
  // Just-created medicine offered straight into Quick Restock.
  let justCreated = $state<MedicineStock | null>(null);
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
      // Reference-filled fields live in More details — open it so the
      // filled values are checked, not hidden.
      addMoreOpen = true;
      showToast(`Filled from drug reference: ${h.brand} — check and edit before adding`);
    }
  }

  let addMedOpen = $state(false);
  let med = $state({ code: '', name: '', generic_name: '', strength: '', dosage_form: '', unit: '', selling_price: '', track_expiry: true });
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

  const medicineMutation = createMutation(() => ({
    mutationFn: (v: Parameters<typeof createMedicine>[0]) => createMedicine(v),
  }));

  async function submitMedicine(ev: SubmitEvent) {
    ev.preventDefault();
    const price = Number(med.selling_price);
    if (!Number.isInteger(price) || price <= 0) {
      return showToast('Enter a selling price above UGX 0', 'err');
    }
    try {
      const created = await medicineMutation.mutateAsync({
        code: med.code,
        name: med.name,
        generic_name: med.generic_name || null,
        strength: med.strength || null,
        dosage_form: med.dosage_form || null,
        unit: med.unit || null,
        selling_price: price,
        drug_product_id: addRefId,
        track_expiry: med.track_expiry,
      });
      showToast('Medicine added');
      addMedOpen = false;
      justCreated = {
        ...created,
        quantity_remaining: 0,
        nearest_expiry: null,
        last_purchase_price: null,
        undated_quantity: 0,
      };
      med = { code: '', name: '', generic_name: '', strength: '', dosage_form: '', unit: '', selling_price: '', track_expiry: true };
      addRefId = null;
      duplicateMed = null;
      addPickId = '';
      addMoreOpen = false;
      await onReload();
    } catch (e) {
      showToast(e instanceof Error ? e.message : 'Save failed', 'err');
    }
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
    const price = Number(editMed.selling_price);
    if (!Number.isInteger(price) || price <= 0) {
      return showToast('Enter a selling price above UGX 0', 'err');
    }
    editMedSaving = true;
    try {
      await updateMedicine(m.id, {
        code: editMed.code,
        name: editMed.name,
        generic_name: editMed.generic_name || null,
        strength: editMed.strength || null,
        dosage_form: editMed.dosage_form || null,
        unit: editMed.unit || null,
        selling_price: price,
        track_expiry: editMed.track_expiry,
        aliases: m.aliases ?? null,
      });
      showToast(`${editMed.name} updated`);
      editMedOpen = false;
      editMedFor = null;
      await onReload();
    } catch (e) {
      showToast(e instanceof Error ? e.message : 'Update failed', 'err');
    } finally {
      editMedSaving = false;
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
    await onReload();
    showToast(
      `Import complete: ${ok} created, ${importRows.filter((r) => r.status === 'exists').length} skipped (already exists)${failed ? `, ${failed} failed — see list` : ''}`,
      failed && !ok ? 'err' : 'ok',
    );
  }
</script>

<div class="space-y-4">
  <Card class="gap-0 p-4">
    <div class="mb-3 flex flex-wrap items-center gap-2">
      <h3 class="font-semibold">Medicines & stock</h3>
      <Button variant="secondary" class="ml-auto min-h-11" onclick={() => (importOpen = true)}>Import</Button>
      <Button variant="default" class="min-h-11" onclick={() => (addMedOpen = true)}><Plus size={14} aria-hidden="true" /> Add medicine</Button>
    </div>
    {#if justCreated}
      <div class="mb-3 flex flex-wrap items-center gap-2 rounded-lg border border-border bg-accent px-3 py-2 text-sm" role="status">
        <span><strong>{justCreated.name}</strong> added.</span>
        <Button class="min-h-10" variant="default" onclick={() => justCreated && openQuickRestock(justCreated)}>Receive stock now</Button>
        <Button variant="secondary" type="button" class="ml-auto min-h-10 min-w-10 shrink-0 px-2" aria-label="Dismiss" onclick={() => (justCreated = null)}><X size={16} aria-hidden="true" /></Button>
      </div>
    {/if}
    <p class="text-muted-foreground mb-2 text-xs">Archive hides a medicine from the catalogue and prescribing — its stock batches and prescription history stay intact, and archived medicines can be restored. A medicine with stock on the shelf cannot be archived until the stock is written off. Medicines priced UGX 0 are hidden from prescribing — find them under “Needs price”.</p>
    <div class="mb-2 flex flex-wrap items-center gap-2">
      <div class="relative flex min-w-52 flex-1 items-center">
        <Input bind:ref={searchRef} bind:value={catalogueSearch} class="min-h-11 pr-8 text-[15px]" placeholder="Search name, code or generic…" aria-label="Search medicines" />
        {#if catalogueSearch}
          <button type="button" class="absolute right-1 flex h-7 w-7 items-center justify-center rounded-md text-muted-foreground hover:bg-accent hover:text-foreground" aria-label="Clear medicine search" title="Clear medicine search" onclick={() => { catalogueSearch = ''; searchRef?.focus(); }}>
            <X size={14} aria-hidden="true" />
          </button>
        {/if}
      </div>
      <ToggleGroup.Root
        type="single"
        value={catalogueFilter}
        onValueChange={(v) => {
          if (v) catalogueFilter = v;
        }}
        aria-label="Catalogue segment"
        class="flex flex-wrap gap-2"
      >
        {#each [
          { value: 'active', label: 'Active' },
          { value: 'needs-price', label: `Needs price${needsPriceCount ? ` (${needsPriceCount})` : ''}` },
          { value: 'archived', label: 'Archived' },
        ] as opt (opt.value)}
          <ToggleGroup.Item value={opt.value}>{opt.label}</ToggleGroup.Item>
        {/each}
      </ToggleGroup.Root>
    </div>
    <div class="table-wrap">
    <Table>
      <TableHeader><TableRow><TableHead>Name</TableHead><TableHead>Price (UGX)</TableHead><TableHead>Status</TableHead><TableHead>Stock</TableHead><TableHead>Nearest expiry</TableHead><TableHead><span class="sr-only">Actions</span></TableHead></TableRow></TableHeader>
      <TableBody>
        {#each visibleMedicines as m (m.id)}
          {@const draft = priceDrafts[m.id]}
          {@const changed = medPriceChanged(m)}
          {@const invalid = medPriceInvalid(m)}
          <TableRow class={changed ? 'bg-accent' : ''}>
            <TableCell>
              <span class="font-semibold">{m.name}</span>{#if !m.is_active}<span class="text-muted-foreground ml-1 text-xs font-semibold">Archived</span>{/if}
              <span class="text-muted-foreground block font-mono text-xs">{m.code}{#if m.generic_name} · {m.generic_name}{/if}{#if m.strength} · {m.strength}{/if}</span>
            </TableCell>
            <TableCell>
              <Input id={`ph-price-${m.id}`} class={`min-h-11 text-[15px] w-36 text-right font-mono ${invalid ? 'ring-2 ring-destructive' : ''}`} type="text" inputmode="numeric" aria-label={`Selling price for ${m.name}`} aria-invalid={invalid || undefined} disabled={!m.is_active} value={draft ?? String(m.selling_price)} oninput={(e) => (priceDrafts = { ...priceDrafts, [m.id]: (e.currentTarget as HTMLInputElement).value })} onfocus={(e) => e.currentTarget.select()} onblur={() => { if (changed && !invalid) void saveMedicinePrice(m); }} onkeydown={(e) => {
                  if (e.key === 'Enter') {
                    e.preventDefault();
                    void saveMedPriceAndAdvance(m);
                  }
                }} />
            </TableCell>
            <TableCell>
              {#if invalid}
                <span class="text-xs font-semibold text-destructive">Invalid</span>
              {:else if changed}
                <span class="text-xs font-semibold text-warning">Unsaved</span>
              {:else if m.selling_price === 0 && m.is_active}
                <span class="text-xs font-semibold text-warning">Hidden (UGX 0)</span>
              {:else}
                <span class="text-muted-foreground">—</span>
              {/if}
            </TableCell>
            <TableCell><span class={m.quantity_remaining <= 10 ? 'font-semibold text-danger' : ''}>{m.quantity_remaining}</span> <span class="text-muted-foreground text-xs">{m.unit}</span></TableCell>
            <TableCell>{m.nearest_expiry ?? ''}{#if m.undated_quantity > 0}<span class="ml-1 font-semibold text-destructive" title="Batches received with no expiry date">· {m.undated_quantity} no date</span>{/if}</TableCell>
            <TableCell class="whitespace-nowrap">
              {#if m.is_active}
                <Button class="min-h-10" variant="ghost" onclick={() => openEditMedicine(m)}>Edit</Button>
                <Button class="min-h-10" variant="ghost" onclick={() => openQuickRestock(m)}>Restock</Button>
                <Button class="min-h-10" variant="ghost" onclick={() => { removeMedFor = m; removeMedOpen = true; }}>Archive</Button>
              {:else}
                <Button variant="secondary" class="min-h-10" onclick={() => void submitRestoreMedicine(m)}>Restore</Button>
              {/if}
            </TableCell>
          </TableRow>
        {/each}
        {#if !visibleMedicines.length}<TableRow><TableCell colspan={6} class="text-muted-foreground">No medicines match.</TableCell></TableRow>{/if}
      </TableBody>
    </Table>
    </div>
    <div class="sticky bottom-0 mt-2 flex flex-wrap items-center gap-2 border-t border-border bg-card py-2">
      <span class="text-sm">
        <strong>{changedMedCount} unsaved change{changedMedCount === 1 ? '' : 's'}</strong>
        {#if anyMedPriceInvalid}<span class="font-semibold text-destructive"> · some values invalid</span>{/if}
      </span>
      <span class="text-muted-foreground ml-auto hidden text-xs sm:inline">Enter in a price saves that row and moves to the next medicine.</span>
      {#if changedMedCount}
        <Button variant="ghost" class="min-h-11" onclick={() => (priceDrafts = {})}>Discard changes</Button>
      {/if}
      <Button variant="default" class="min-h-11" disabled={!changedMedCount || anyMedPriceInvalid} onclick={() => saveAllMedPrices()}>
        Save all prices
      </Button>
    </div>
  </Card>
</div>

{#snippet restockFooter(requestClose: () => void)}
  <div class="flex justify-end gap-2">
    <Button variant="secondary" type="button" class="min-h-11" onclick={requestClose}>Cancel</Button>
    <Button variant="default" class="min-h-11" type="submit" form="ph-quick-restock-form" disabled={restocking} aria-busy={restocking || undefined}>{#if restocking}<LoaderCircle class="animate-spin" />{/if}{restocking ? 'Restocking…' : 'Restock'}</Button>
  </div>
{/snippet}

<Dialog.Root bind:open={restockOpen}>
  <Dialog.Portal>
    <Dialog.Overlay class="bg-black/50" />
    <Dialog.Content
      showCloseButton={false}
      onOpenAutoFocus={focusFirstField}
      class="bg-card text-card-foreground gap-0 p-0 max-w-none sm:max-w-none flex max-h-[88vh] w-[min(92vw,580px)] flex-col overflow-hidden rounded-xl border border-border shadow-xl"
    >
      <div class="flex shrink-0 items-start gap-3 px-5 pt-5 pb-4">
        <div class="min-w-0 flex-1">
          <Dialog.Title class="text-lg font-semibold">{restockFor ? `Restock — ${restockFor.name}` : 'Restock'}</Dialog.Title>
          <Dialog.Description class="sr-only">{restockFor ? `Restock — ${restockFor.name}` : 'Restock'}</Dialog.Description>
        </div>
        <Button variant="ghost" size="icon-sm" class="shrink-0" aria-label="Close" onclick={() => (restockOpen = false)}><X size={16} /></Button>
      </div>
      <div class="min-h-0 flex-1 overflow-y-auto px-5 pb-5 @container">
  {#if restockFor}
    <form id="ph-quick-restock-form" class="grid grid-cols-1 gap-2 @sm:grid-cols-2" onsubmit={submitQuickRestock}>
      <p class="text-muted-foreground text-xs @sm:col-span-2">
        {restockFor.code} · stock {restockFor.quantity_remaining}{#if restockFor.nearest_expiry} · nearest expiry {restockFor.nearest_expiry}{/if}
        · batch number assigned automatically
      </p>
      <Field label="Quantity" forId="qr-quantity" required><Input id="qr-quantity" class="min-h-11 text-[15px]" type="text" inputmode="numeric" required bind:value={restockQty} /></Field>
      <Field label="Selling price (UGX)" forId="qr-selling" required hint="Also updates the medicine's catalogue price"><Input id="qr-selling" class="min-h-11 text-[15px]" type="text" inputmode="numeric" required bind:value={restockSelling} /></Field>
      {#if restockFor.track_expiry}
        <div class="@sm:col-span-2">
          <p class="mb-1 block text-[11px] font-semibold uppercase tracking-[0.04em] text-muted-foreground">Expiry (month &amp; year on the pack)</p>
          <div class="grid grid-cols-2 gap-2">
            <Select.Root
              type="single"
              value={restockMonth === '' ? '__empty__' : restockMonth}
              onValueChange={(v) => {
                restockMonth = v === '__empty__' ? '' : v;
              }}
            >
              <Select.Trigger aria-label="Restock expiry month" class="min-h-11 w-full text-[15px]">
                <Select.Value placeholder="Month" />
              </Select.Trigger>
              <Select.Portal>
                <Select.Content>
                  <Select.Group>
                    {#each [{ value: '', label: 'Month' }, ...EXP_MONTHS] as opt (opt.value)}
                      <Select.Item value={opt.value === '' ? '__empty__' : opt.value} label={opt.label}>{opt.label}</Select.Item>
                    {/each}
                  </Select.Group>
                </Select.Content>
              </Select.Portal>
            </Select.Root>
            <Select.Root
              type="single"
              value={restockYear === '' ? '__empty__' : restockYear}
              onValueChange={(v) => {
                restockYear = v === '__empty__' ? '' : v;
              }}
            >
              <Select.Trigger aria-label="Restock expiry year" class="min-h-11 w-full text-[15px]">
                <Select.Value placeholder="Year" />
              </Select.Trigger>
              <Select.Portal>
                <Select.Content>
                  <Select.Group>
                    {#each [{ value: '', label: 'Year' }, ...EXP_YEARS] as opt (opt.value)}
                      <Select.Item value={opt.value === '' ? '__empty__' : opt.value} label={opt.label}>{opt.label}</Select.Item>
                    {/each}
                  </Select.Group>
                </Select.Content>
              </Select.Portal>
            </Select.Root>
          </div>
          {#if expiryDateFromMonthYear(restockMonth, restockYear)}<p class="mt-1 text-sm">Records <strong>{expiryDateFromMonthYear(restockMonth, restockYear)}</strong> (last day of the month)</p>{/if}
        </div>
      {/if}
      <details
        class="rounded-lg border border-border @sm:col-span-2"
        open={restockMoreOpen}
        ontoggle={(e) => (restockMoreOpen = (e.currentTarget as HTMLDetailsElement).open)}
      >
        <summary class="cursor-pointer px-3 py-2 text-sm font-semibold">More details <span class="text-muted-foreground font-normal">(buying price)</span></summary>
        {#if restockMoreOpen}
          <div class="border-t border-border p-3">
            <Field label="Purchase UGX" forId="qr-purchase" hint={restockFor.last_purchase_price != null ? 'Prefilled with the last purchase price — edit if the invoice differs' : undefined}><Input id="qr-purchase" class="min-h-11 text-[15px]" type="text" inputmode="numeric" bind:value={restockPurchase} /></Field>
          </div>
        {/if}
      </details>
      <p class="text-muted-foreground text-xs @sm:col-span-2">Packs with no expiry date, a printed batch number, or a delivery note: use the <strong>Receive stock</strong> tab instead.</p>
    </form>
  {/if}
      </div>
      <div class="shrink-0 border-t border-border bg-card px-5 py-3">{@render restockFooter(() => (restockOpen = false))}</div>
    </Dialog.Content>
  </Dialog.Portal>
</Dialog.Root>

{#snippet addMedFooter(requestClose: () => void)}
  <div class="flex justify-end gap-2">
    <Button variant="secondary" type="button" class="min-h-11" onclick={requestClose}>Cancel</Button>
    <Button variant="default" class="min-h-11" type="submit" form="ph-add-med-form"><Plus size={14} aria-hidden="true" /> Add medicine</Button>
  </div>
{/snippet}

{#snippet editMedFooter(requestClose: () => void)}
  <div class="flex flex-wrap items-center gap-2">
    <Button variant="destructive" class="min-h-11" onclick={() => { if (editMedFor) { removeMedFor = editMedFor; editMedOpen = false; removeMedOpen = true; } }}>Archive medicine</Button>
    <span class="ml-auto flex gap-2">
      <Button variant="secondary" type="button" class="min-h-11" onclick={requestClose}>Cancel</Button>
      <Button variant="default" class="min-h-11" type="submit" form="ph-edit-med-form" disabled={editMedSaving} aria-busy={editMedSaving || undefined}>{#if editMedSaving}<LoaderCircle class="animate-spin" />{/if}{editMedSaving ? 'Saving…' : 'Save changes'}</Button>
    </span>
  </div>
{/snippet}

<Dialog.Root bind:open={addMedOpen}>
  <Dialog.Portal>
    <Dialog.Overlay class="bg-black/50" />
    <Dialog.Content
      showCloseButton={false}
      onOpenAutoFocus={focusFirstField}
      onInteractOutside={(e) => {
        if (med.name.trim() !== '') {
          e.preventDefault();
          discardAdd = true;
        }
      }}
      onEscapeKeydown={(e) => {
        if (med.name.trim() !== '') {
          e.preventDefault();
          discardAdd = true;
        }
      }}
      class="bg-card text-card-foreground gap-0 p-0 max-w-none sm:max-w-none top-auto inset-x-0 bottom-0 flex max-h-[88vh] translate-x-0 translate-y-0 flex-col rounded-t-xl border-t border-border shadow-xl sm:top-0 sm:left-auto sm:h-full sm:max-h-none sm:w-[min(92vw,600px)] sm:rounded-none sm:border-t-0 sm:border-l"
    >
      <div class="flex shrink-0 items-start gap-3 px-5 pt-5 pb-4">
        <div class="min-w-0 flex-1">
          <Dialog.Title class="text-lg font-semibold">Add medicine</Dialog.Title>
          <Dialog.Description class="sr-only">Add medicine</Dialog.Description>
        </div>
        <Button
          variant="ghost"
          size="icon-sm"
          class="shrink-0"
          aria-label="Close"
          onclick={() => {
            if (med.name.trim() !== '') discardAdd = true;
            else addMedOpen = false;
          }}><X size={16} /></Button
        >
      </div>
      <div class="min-h-0 flex-1 overflow-y-auto px-5 pb-5 @container">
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
      <div class="flex flex-wrap items-center gap-2 rounded-lg border border-border bg-accent px-3 py-2 text-sm @sm:col-span-2" role="alert">
        <TriangleAlert size={15} aria-hidden="true" />
        <span><strong>{duplicateMed.name}</strong> ({duplicateMed.code}) already exists — stock {duplicateMed.quantity_remaining}. Adding it again would split the stock.</span>
        <Button class="min-h-10" variant="default" onclick={() => { const m = duplicateMed; addMedOpen = false; if (m) openQuickRestock(m); }}>Receive stock instead</Button>
        <Button variant="secondary" type="button" class="min-h-10 min-w-10 shrink-0 px-2" aria-label="Dismiss duplicate warning" onclick={() => (duplicateMed = null)}><X size={16} aria-hidden="true" /></Button>
      </div>
    {:else if nameDuplicate}
      <p class="text-sm font-semibold text-destructive @sm:col-span-2" role="alert">A medicine named “{nameDuplicate.name}” ({nameDuplicate.code}) already exists — check before adding a duplicate.</p>
    {/if}
    {#if addRefId}
      <p class="text-muted-foreground text-xs @sm:col-span-2">Filled from the drug reference — check the strength and dosage form, then edit anything before adding.</p>
    {/if}
    <Field label="Name" forId="ph-name" required class="@sm:col-span-2"><Input id="ph-name" required placeholder="e.g. Amoxicillin" value={med.name} oninput={(e) => { med.name = e.currentTarget.value; duplicateMed = null; addRefId = null; }} /></Field>
    <Field label="Strength" forId="ph-strength"><Input id="ph-strength" placeholder="e.g. 500mg" bind:value={med.strength} /></Field>
    <Field label="Selling price (UGX)" forId="ph-med-selling-price" required hint="Must be above UGX 0 to appear in prescribing"><Input id="ph-med-selling-price" type="text" inputmode="numeric" required bind:value={med.selling_price} /></Field>
    <div>
      <Field label="Code" forId="ph-code" required><Input id="ph-code" class="font-mono" required bind:value={med.code} /></Field>
      {#if codeSuggestion && codeSuggestion.code !== med.code}
        <p class="mt-1 text-xs">
          <span class="text-muted-foreground">Suggested:</span>
          <button type="button" disabled={codeSuggestion.taken} class="ml-1 inline-flex min-h-9 items-center rounded-full border border-border px-3 font-mono text-xs hover:bg-secondary disabled:opacity-50" onclick={() => { if (codeSuggestion) med.code = codeSuggestion.code; }}>{codeSuggestion.code} — use this</button>
          {#if codeSuggestion.taken}<span class="text-muted-foreground ml-1">(already used)</span>{/if}
        </p>
      {/if}
    </div>
    <details
      class="rounded-lg border border-border @sm:col-span-2"
      open={addMoreOpen}
      ontoggle={(e) => (addMoreOpen = (e.currentTarget as HTMLDetailsElement).open)}
    >
      <summary class="cursor-pointer px-3 py-2 text-sm font-semibold">More details <span class="text-muted-foreground font-normal">(generic, form, unit)</span></summary>
      {#if addMoreOpen}
      <div class="grid grid-cols-1 gap-2 border-t border-border p-3 @sm:grid-cols-2">
        <Field label="Generic name (optional)" forId="ph-generic"><Input id="ph-generic" bind:value={med.generic_name} /></Field>
        <Field label="Dosage form" forId="ph-dosage-form">
          <Input id="ph-dosage-form" list="ph-dosage-form-list" bind:value={med.dosage_form} />
          <span class="mt-1 flex flex-wrap gap-1">
            {#each ['Tablet', 'Capsule', 'Syrup', 'Injection', 'Cream', 'Drops'] as f (f)}
              <button type="button" aria-pressed={med.dosage_form === f} class="min-h-9 rounded-full border border-border px-3 text-xs {med.dosage_form === f ? 'border-primary bg-primary text-primary-foreground' : ''}" onclick={() => (med.dosage_form = f)}>{f}</button>
            {/each}
          </span>
        </Field>
        <datalist id="ph-dosage-form-list">
          {#each ['Tablet', 'Capsule', 'Syrup', 'Injection', 'Cream', 'Drops'] as f (f)}<option value={f}></option>{/each}
        </datalist>
        <Field label="Unit" forId="ph-unit" hint="What one item is counted in">
          <Input id="ph-unit" list="ph-unit-list" bind:value={med.unit} placeholder="tablet" />
          <span class="mt-1 flex flex-wrap gap-1">
            {#each ['tablet', 'capsule', 'bottle', 'vial', 'tube', 'sachet'] as u (u)}
              <button type="button" aria-pressed={med.unit === u} class="min-h-9 rounded-full border border-border px-3 text-xs {med.unit === u ? 'border-primary bg-primary text-primary-foreground' : ''}" onclick={() => (med.unit = u)}>{u}</button>
            {/each}
          </span>
        </Field>
        <datalist id="ph-unit-list">
          {#each ['tablet', 'capsule', 'bottle', 'vial', 'tube', 'sachet'] as u (u)}<option value={u}></option>{/each}
        </datalist>
        <label class="flex min-h-11 items-center gap-2 text-sm @sm:col-span-2">
          <Checkbox class="h-5 w-5 shrink-0" bind:checked={med.track_expiry} />
          <span>Track expiry date <span class="text-muted-foreground text-xs">(on for medicines; turn off only for non-perishable items)</span></span>
        </label>
      </div>
      {/if}
    </details>
  </form>
      </div>
      <div class="shrink-0 border-t border-border bg-card px-5 py-3">{@render addMedFooter(() => { if (med.name.trim() !== '') discardAdd = true; else addMedOpen = false; })}</div>
    </Dialog.Content>
  </Dialog.Portal>
</Dialog.Root>

<AlertDialog.Root bind:open={discardAdd}>
  <AlertDialog.Portal>
    <AlertDialog.Overlay class="bg-black/50" />
    <AlertDialog.Content class="w-[min(92vw,440px)] bg-card text-card-foreground p-5 gap-0 data-[size=default]:max-w-[440px] data-[size=default]:sm:max-w-[440px]">
      <AlertDialog.Header class="text-left place-items-start">
        <AlertDialog.Title class="text-lg font-semibold">Discard changes?</AlertDialog.Title>
        <AlertDialog.Description>You have unsaved changes. Discard them and close?</AlertDialog.Description>
      </AlertDialog.Header>
      <AlertDialog.Footer class="mx-0 mb-0 mt-5 border-t-0 bg-transparent p-0 rounded-none flex-row justify-end">
        <AlertDialog.Cancel>Keep editing</AlertDialog.Cancel>
        <AlertDialog.Action
          variant="destructive"
          onclick={() => {
            discardAdd = false;
            addMedOpen = false;
          }}>Discard changes</AlertDialog.Action
        >
      </AlertDialog.Footer>
    </AlertDialog.Content>
  </AlertDialog.Portal>
</AlertDialog.Root>

<Dialog.Root bind:open={editMedOpen}>
  <Dialog.Portal>
    <Dialog.Overlay class="bg-black/50" />
    <Dialog.Content
      showCloseButton={false}
      onOpenAutoFocus={focusFirstField}
      onInteractOutside={(e) => {
        if (editMedDirty) {
          e.preventDefault();
          discardEdit = true;
        }
      }}
      onEscapeKeydown={(e) => {
        if (editMedDirty) {
          e.preventDefault();
          discardEdit = true;
        }
      }}
      class="bg-card text-card-foreground gap-0 p-0 max-w-none sm:max-w-none top-auto inset-x-0 bottom-0 flex max-h-[88vh] translate-x-0 translate-y-0 flex-col rounded-t-xl border-t border-border shadow-xl sm:top-0 sm:left-auto sm:h-full sm:max-h-none sm:w-[min(92vw,600px)] sm:rounded-none sm:border-t-0 sm:border-l"
    >
      <div class="flex shrink-0 items-start gap-3 px-5 pt-5 pb-4">
        <div class="min-w-0 flex-1">
          <Dialog.Title class="text-lg font-semibold">{editMedFor ? `Edit ${editMedFor.name}` : 'Edit medicine'}</Dialog.Title>
          <Dialog.Description class="sr-only">{editMedFor ? `Edit ${editMedFor.name}` : 'Edit medicine'}</Dialog.Description>
        </div>
        <Button
          variant="ghost"
          size="icon-sm"
          class="shrink-0"
          aria-label="Close"
          onclick={() => {
            if (editMedDirty) discardEdit = true;
            else editMedOpen = false;
          }}><X size={16} /></Button
        >
      </div>
      <div class="min-h-0 flex-1 overflow-y-auto px-5 pb-5 @container">
  <form id="ph-edit-med-form" class="grid grid-cols-1 gap-2 @sm:grid-cols-2" onsubmit={submitEditMedicine}>
    <Field label="Name" forId="ph-edit-name" required class="@sm:col-span-2"><Input id="ph-edit-name" required bind:value={editMed.name} /></Field>
    <Field label="Code" forId="ph-edit-code" required hint="Changing the code changes it everywhere it is listed"><Input id="ph-edit-code" class="font-mono" required bind:value={editMed.code} /></Field>
    <Field label="Generic name (optional)" forId="ph-edit-generic"><Input id="ph-edit-generic" bind:value={editMed.generic_name} /></Field>
    <Field label="Strength" forId="ph-edit-strength"><Input id="ph-edit-strength" bind:value={editMed.strength} /></Field>
    <Field label="Dosage form" forId="ph-edit-dosage-form">
      <Input id="ph-edit-dosage-form" list="ph-dosage-form-list" bind:value={editMed.dosage_form} />
      <span class="mt-1 flex flex-wrap gap-1">
        {#each ['Tablet', 'Capsule', 'Syrup', 'Injection', 'Cream', 'Drops'] as f (f)}
          <button type="button" aria-pressed={editMed.dosage_form === f} class="min-h-9 rounded-full border border-border px-3 text-xs {editMed.dosage_form === f ? 'border-primary bg-primary text-primary-foreground' : ''}" onclick={() => (editMed.dosage_form = f)}>{f}</button>
        {/each}
      </span>
    </Field>
    <Field label="Unit" forId="ph-edit-unit" hint="What one item is counted in">
      <Input id="ph-edit-unit" list="ph-unit-list" bind:value={editMed.unit} placeholder="tablet" />
      <span class="mt-1 flex flex-wrap gap-1">
        {#each ['tablet', 'capsule', 'bottle', 'vial', 'tube', 'sachet'] as u (u)}
          <button type="button" aria-pressed={editMed.unit === u} class="min-h-9 rounded-full border border-border px-3 text-xs {editMed.unit === u ? 'border-primary bg-primary text-primary-foreground' : ''}" onclick={() => (editMed.unit = u)}>{u}</button>
        {/each}
      </span>
    </Field>
    <Field label="Selling price (UGX)" forId="ph-edit-selling-price" required hint="Must be above UGX 0 to appear in prescribing"><Input id="ph-edit-selling-price" type="text" inputmode="numeric" required bind:value={editMed.selling_price} /></Field>
    <label class="flex min-h-11 items-center gap-2 text-sm @sm:col-span-2">
      <Checkbox class="h-5 w-5 shrink-0" bind:checked={editMed.track_expiry} />
      <span>Track expiry date <span class="text-muted-foreground text-xs">(on for medicines; turn off only for non-perishable items)</span></span>
    </label>
  </form>
      </div>
      <div class="shrink-0 border-t border-border bg-card px-5 py-3">{@render editMedFooter(() => { if (editMedDirty) discardEdit = true; else editMedOpen = false; })}</div>
    </Dialog.Content>
  </Dialog.Portal>
</Dialog.Root>

<AlertDialog.Root bind:open={discardEdit}>
  <AlertDialog.Portal>
    <AlertDialog.Overlay class="bg-black/50" />
    <AlertDialog.Content class="w-[min(92vw,440px)] bg-card text-card-foreground p-5 gap-0 data-[size=default]:max-w-[440px] data-[size=default]:sm:max-w-[440px]">
      <AlertDialog.Header class="text-left place-items-start">
        <AlertDialog.Title class="text-lg font-semibold">Discard changes?</AlertDialog.Title>
        <AlertDialog.Description>You have unsaved changes. Discard them and close?</AlertDialog.Description>
      </AlertDialog.Header>
      <AlertDialog.Footer class="mx-0 mb-0 mt-5 border-t-0 bg-transparent p-0 rounded-none flex-row justify-end">
        <AlertDialog.Cancel>Keep editing</AlertDialog.Cancel>
        <AlertDialog.Action
          variant="destructive"
          onclick={() => {
            discardEdit = false;
            editMedOpen = false;
          }}>Discard changes</AlertDialog.Action
        >
      </AlertDialog.Footer>
    </AlertDialog.Content>
  </AlertDialog.Portal>
</AlertDialog.Root>

{#snippet importFooter(requestClose: () => void)}
  <div class="flex justify-end gap-2">
    <Button variant="secondary" type="button" class="min-h-11" onclick={requestClose}>Cancel</Button>
    <Button variant="default" class="min-h-11" disabled={(importing) || (importIncludedCount === 0)} onclick={() => void runImport()} aria-busy={importing || undefined}>{#if importing}<LoaderCircle class="animate-spin" />{/if}
      {importing ? `Importing ${importDoneCount}/${importTotalCount}…` : `Import ${importIncludedCount} medicine${importIncludedCount === 1 ? '' : 's'}`}
    </Button>
  </div>
{/snippet}

<Dialog.Root bind:open={importOpen}>
  <Dialog.Portal>
    <Dialog.Overlay class="bg-black/50" />
    <Dialog.Content
      showCloseButton={false}
      onOpenAutoFocus={focusFirstField}
      onInteractOutside={(e) => {
        if (importText.trim() !== '' || importFileText !== '') {
          e.preventDefault();
          discardImport = true;
        }
      }}
      onEscapeKeydown={(e) => {
        if (importText.trim() !== '' || importFileText !== '') {
          e.preventDefault();
          discardImport = true;
        }
      }}
      class="bg-card text-card-foreground gap-0 p-0 max-w-none sm:max-w-none top-auto inset-x-0 bottom-0 flex max-h-[88vh] translate-x-0 translate-y-0 flex-col rounded-t-xl border-t border-border shadow-xl sm:top-0 sm:left-auto sm:h-full sm:max-h-none sm:w-[min(92vw,600px)] sm:rounded-none sm:border-t-0 sm:border-l"
    >
      <div class="flex shrink-0 items-start gap-3 px-5 pt-5 pb-4">
        <div class="min-w-0 flex-1">
          <Dialog.Title class="text-lg font-semibold">Import medicines</Dialog.Title>
          <Dialog.Description class="sr-only">Import medicines</Dialog.Description>
        </div>
        <Button
          variant="ghost"
          size="icon-sm"
          class="shrink-0"
          aria-label="Close"
          onclick={() => {
            if (importText.trim() !== '' || importFileText !== '') discardImport = true;
            else importOpen = false;
          }}><X size={16} /></Button
        >
      </div>
      <div class="min-h-0 flex-1 overflow-y-auto px-5 pb-5 @container">
  <div class="space-y-3">
    <ToggleGroup.Root
      type="single"
      value={importMode}
      onValueChange={(v) => {
        if (v) importMode = v;
      }}
      aria-label="Import source"
      class="flex flex-wrap gap-2"
    >
      {#each [
        { value: 'paste', label: 'Paste rows' },
        { value: 'file', label: 'CSV file' },
      ] as opt (opt.value)}
        <ToggleGroup.Item value={opt.value}>{opt.label}</ToggleGroup.Item>
      {/each}
    </ToggleGroup.Root>
    {#if importMode === 'paste'}
      <Field label="Rows" forId="ph-import-text" hint="One medicine per line: Name, Strength, Dosage form, Unit, Selling price — then optional Code, Generic. A header row using those names is recognised too.">
        <Textarea id="ph-import-text" rows={8} bind:value={importText} placeholder={"Amoxicillin\t500mg\tCapsule\tcapsule\t2500\nParacetamol\t500mg\tTablet\ttablet\t300"} />
      </Field>
    {:else}
      <div>
        <Label>CSV file</Label>
        <div class="flex flex-wrap items-center gap-2">
          <label class={cn(buttonVariants({ variant: 'secondary' }), 'min-h-11')}>
            Choose CSV file…
            <input type="file" accept=".csv,text/csv" class="hidden" onchange={onImportFile} />
          </label>
          <span class="text-muted-foreground text-sm">{importFileName || 'No file chosen'}</span>
        </div>
        <p class="text-muted-foreground mt-1 text-xs">Save supplier lists as CSV in Excel/Sheets first. Same column order as paste.</p>
      </div>
    {/if}
    <div class="flex flex-wrap items-center gap-2">
      <Button variant="secondary" class="min-h-11" onclick={checkImportRows}>Check rows</Button>
      <span class="text-muted-foreground text-sm">Nothing is added until you press Import.</span>
    </div>
    {#if importRows.length}
      <div class="space-y-2">
        <p class="mb-1 block text-[11px] font-semibold uppercase tracking-[0.04em] text-muted-foreground">Preview — {importRows.filter((r) => r.status === 'new').length} new · {importRows.filter((r) => r.status === 'exists').length} already exists · {importRows.filter((r) => r.status === 'invalid').length} invalid</p>
        {#each importRows as row (row.key)}
          <div class="flex flex-wrap items-center gap-2 rounded-lg border border-border p-2">
            <Checkbox
              class="h-5 w-5 shrink-0"
              checked={row.include}
              disabled={row.status === 'exists' || row.status === 'done'}
              aria-label={`Include ${row.name || 'unnamed row'}`}
              onCheckedChange={(v) => (importRows = importRows.map((r) => (r.key === row.key ? { ...r, include: v } : r)))}
            />
            <div class="min-w-40 flex-1">
              <span class="block font-semibold">{row.name || '(no name)'}</span>
              <span class="text-muted-foreground block text-xs">{[row.strength, row.dosageForm, row.unit].filter(Boolean).join(' · ')}{#if row.code} · <span class="font-mono">{row.code}</span>{/if}</span>
              {#if row.reason}<span class="block text-xs {row.status === 'failed' || row.status === 'invalid' ? 'font-semibold text-destructive' : 'muted'}">{row.reason}</span>{/if}
            </div>
            <Badge variant={row.status === 'new' || row.status === 'done' ? 'success' : row.status === 'exists' ? 'outline' : 'destructive'}>
              {row.status === 'new' ? 'New' : row.status === 'exists' ? 'Already exists' : row.status === 'invalid' ? 'Invalid' : row.status === 'done' ? 'Imported' : 'Failed'}
            </Badge>
            <Input class="min-h-11 text-[15px] w-32 text-right font-mono" type="text" inputmode="numeric" value={row.price} aria-label={`Price for ${row.name || 'unnamed row'}`} disabled={row.status === 'done'} oninput={(e) => updateImportPrice(row.key, e.currentTarget.value)} />
          </div>
        {/each}
      </div>
    {/if}
  </div>
      </div>
      <div class="shrink-0 border-t border-border bg-card px-5 py-3">{@render importFooter(() => { if (importText.trim() !== '' || importFileText !== '') discardImport = true; else importOpen = false; })}</div>
    </Dialog.Content>
  </Dialog.Portal>
</Dialog.Root>

<AlertDialog.Root bind:open={discardImport}>
  <AlertDialog.Portal>
    <AlertDialog.Overlay class="bg-black/50" />
    <AlertDialog.Content class="w-[min(92vw,440px)] bg-card text-card-foreground p-5 gap-0 data-[size=default]:max-w-[440px] data-[size=default]:sm:max-w-[440px]">
      <AlertDialog.Header class="text-left place-items-start">
        <AlertDialog.Title class="text-lg font-semibold">Discard changes?</AlertDialog.Title>
        <AlertDialog.Description>You have unsaved changes. Discard them and close?</AlertDialog.Description>
      </AlertDialog.Header>
      <AlertDialog.Footer class="mx-0 mb-0 mt-5 border-t-0 bg-transparent p-0 rounded-none flex-row justify-end">
        <AlertDialog.Cancel>Keep editing</AlertDialog.Cancel>
        <AlertDialog.Action
          variant="destructive"
          onclick={() => {
            discardImport = false;
            importOpen = false;
          }}>Discard changes</AlertDialog.Action
        >
      </AlertDialog.Footer>
    </AlertDialog.Content>
  </AlertDialog.Portal>
</AlertDialog.Root>

<AlertDialog.Root bind:open={removeMedOpen}>
  <AlertDialog.Portal>
    <AlertDialog.Overlay class="bg-black/50" />
    <AlertDialog.Content class="w-[min(92vw,440px)] bg-card text-card-foreground p-5 gap-0 data-[size=default]:max-w-[440px] data-[size=default]:sm:max-w-[440px]">
      <AlertDialog.Header class="text-left place-items-start">
        <AlertDialog.Title class="text-lg font-semibold">Archive this medicine?</AlertDialog.Title>
        {#if removeMedFor}<AlertDialog.Description>Archive {removeMedFor.name} ({removeMedFor.code})? It will no longer be offered for prescribing or restocking. Its batches and prescription history stay intact, and it can be restored from the Archived segment if this was a mistake.</AlertDialog.Description>{/if}
      </AlertDialog.Header>
      <AlertDialog.Footer class="mx-0 mb-0 mt-5 border-t-0 bg-transparent p-0 rounded-none flex-row justify-end">
        <AlertDialog.Cancel>Cancel</AlertDialog.Cancel>
        <AlertDialog.Action
          variant="destructive"
          disabled={removingMed}
          onclick={() => {
            void submitRemoveMedicine();
            removeMedOpen = false;
          }}>{removingMed ? 'Archiving…' : 'Archive medicine'}</AlertDialog.Action
        >
      </AlertDialog.Footer>
    </AlertDialog.Content>
  </AlertDialog.Portal>
</AlertDialog.Root>
