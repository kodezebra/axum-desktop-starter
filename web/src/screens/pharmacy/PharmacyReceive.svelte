<script lang="ts">
  import { Card } from '../../lib/components/ui/card/index.js';
  import { Table, TableHeader, TableBody, TableRow, TableHead, TableCell } from '../../lib/components/ui/table/index.js';
  import {
    listMedicines,
    nextBatchNumber,
    receiveStockBulk,
    ugx,
    uuid,
    type MedicineStock,
  } from '../../lib/api';
  import { showToast } from '../../lib/store.svelte';
  import { Button } from '../../lib/components/ui/button/index.js';
  import Field from '../../lib/components/ui/Field.svelte';
  import { Plus, X, LoaderCircle } from '@lucide/svelte';
  import * as AlertDialog from '../../lib/components/ui/alert-dialog/index.js';
  import DatePicker from '../../lib/components/ui/DatePicker.svelte';
  import * as Select from '../../lib/components/ui/select/index.js';
  import CommandPicker, { type CommandOption } from '../../lib/components/CommandPicker.svelte';
  import { createPickerSearch } from '../../lib/pickerSearch.svelte';
  import { Badge } from '../../lib/components/ui/badge/index.js';
  import { createMutation } from '@tanstack/svelte-query';
  import { EXP_MONTHS, EXP_YEARS, expiryDateFromMonthYear, monthYearFromDate } from './pharmacyHelpers';
  import { Input } from '../../lib/components/ui/input/index.js';
  import { Checkbox } from '../../lib/components/ui/checkbox/index.js';

  let {
    medicines,
    onReload,
  }: {
    medicines: MedicineStock[];
    onReload: () => Promise<void>;
  } = $props();

  // Receive-stock picker: server-side search (50/page, debounced) — rendering
  // every medicine as a picker item froze typing on large catalogues.
  const receiveSearch = createPickerSearch<MedicineStock>('medicines-search-receive', (q) => listMedicines(true, q, 50));
  const receiveResults = $derived(receiveSearch.results);
  const receiveLoading = $derived(receiveSearch.loading);
  const receiveError = $derived(receiveSearch.error);
  const searchReceiveMedicines = (q: string) => receiveSearch.search(q);
  const medicineOptions = $derived<CommandOption[]>(
    receiveResults.map((m) => ({ id: m.id, label: m.name, detail: m.code, keywords: [m.name, m.code, m.generic_name ?? '', m.strength ?? ''] })),
  );

  // Batch numbers are auto-generated (RCV…) unless the receiver opens
  // More details and types the pack batch.
  let stock = $state({ medicine_id: '', batch_number: '', expiry_date: '', purchase_price: '0', selling_price: '0', quantity: '1', auto_batch_number: true, no_expiry_on_pack: false });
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
  // Collapsed optional fields; auto-opens whenever hidden state is in
  // play (editing a line, exact date, no-expiry) so nothing filled is
  // ever invisible at submit time.
  let moreOpen = $state(false);
  function setExpiryMonthYear(m: string, y: string) {
    expMonth = m;
    expYear = y;
    stock = { ...stock, expiry_date: expiryDateFromMonthYear(m, y) };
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
  const sellingNeedsPrice = $derived(!!stock.medicine_id && !(Number(stock.selling_price) > 0));

  $effect(() => {
    if (batchSeqBase != null) return;
    nextBatchNumber()
      .then((r) => {
        batchSeqBase = Number(r.batch_number.replace(/\D/g, '')) || 1;
      })
      .catch(() => {
        batchSeqBase = 1;
      });
  });

  const bulkMutation = createMutation(() => ({
    mutationFn: (v: { input: Parameters<typeof receiveStockBulk>[0]; key: string }) => receiveStockBulk(v.input, v.key),
  }));
  const savingStock = $derived(bulkMutation.isPending);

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

  function resetLineFields() {
    stock = { ...stock, batch_number: '', expiry_date: '', quantity: '1', auto_batch_number: true, no_expiry_on_pack: false };
    expMonth = '';
    expYear = '';
    exactExpiry = false;
    moreOpen = false;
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
    if (!Number.isInteger(purchase) || purchase < 0) return showToast('Purchase price must be 0 or more', 'err');
    if (!Number.isInteger(selling) || selling <= 0) {
      return showToast('Selling price must be above UGX 0 — set the medicine price first', 'err');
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
    // line, clear the per-line fields (batch stays auto-generated).
    resetLineFields();
    document.getElementById('ph-quantity')?.focus();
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
    const { month, year } = monthYearFromDate(l.expiry_date);
    expMonth = month;
    expYear = year;
    exactExpiry = false;
    // Every staged value is visible while editing — nothing hidden.
    moreOpen = true;
    document.getElementById('ph-medicine')?.focus();
  }

  function cancelEditLine() {
    editingIndex = null;
    resetLineFields();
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
      editingIndex = null;
      receiptRef = '';
      receiptSupplier = '';
      receiptKey = uuid();
      batchSeqBase = null;
      await onReload();
      document.getElementById('ph-medicine')?.focus();
    } catch (e) {
      showToast(e instanceof Error ? e.message : 'Receive failed — no stock was posted', 'err');
    }
  }
</script>

<div class="max-w-4xl">
  <Card class="gap-0 p-4">
    <h4 class="mb-2 font-semibold">Receive stock</h4>
    <p class="text-muted-foreground mb-3 text-xs">One receipt per delivery: stage each batch as a line, check them against the delivery note, then post — all lines land in stock together or not at all.</p>
    {#if editingIndex !== null}
      <p class="mb-2 rounded-lg border border-border bg-accent px-3 py-2 text-sm" role="status">Editing line {editingIndex + 1} below — <strong>Save changes</strong> updates it in place, or Cancel to leave it as staged.</p>
    {/if}
    <form class="grid grid-cols-1 @sm:grid-cols-2 gap-2" onsubmit={addLine}>
      <div class="@sm:col-span-2">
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
          <p class="text-muted-foreground mt-1 text-xs">
            Stock {selectedReceiveMed.quantity_remaining}{#if selectedReceiveMed.undated_quantity > 0} ({selectedReceiveMed.undated_quantity} with no expiry date){/if}
            · nearest expiry {selectedReceiveMed.nearest_expiry ?? '—'}
          </p>
        {/if}
      </div>
      <Field label="Quantity" forId="ph-quantity" required><Input id="ph-quantity" class="min-h-11 text-[15px]" type="text" inputmode="numeric" required bind:value={stock.quantity} /></Field>
      <div>
        <Field label="Selling price (UGX)" forId="ph-selling-ugx" hint="Prefilled from the medicine price — this batch's price is what dispensing charges"><Input id="ph-selling-ugx" class="min-h-11 text-[15px]" type="text" inputmode="numeric" bind:value={stock.selling_price} /></Field>
        {#if sellingNeedsPrice}
          <p class="mt-1 text-xs font-semibold text-warning" role="alert">Set a price above UGX 0 before staging this line.</p>
        {/if}
      </div>
      {#if selectedReceiveMed && !selectedReceiveMed.track_expiry}
        <Field label="Expiry" class="@sm:col-span-2"><p class="text-muted-foreground text-sm">Expiry is not tracked for this medicine.</p></Field>
      {:else if stock.no_expiry_on_pack}
        <Field label="Expiry" class="@sm:col-span-2"><p class="text-muted-foreground text-sm">No expiry date will be recorded for this batch.</p></Field>
      {:else if exactExpiry}
        <div class="@sm:col-span-2">
          <Field label="Expiry" required hint="Pick the exact date printed on the pack">
            <DatePicker bind:value={stock.expiry_date} label="Expiry date" />
          </Field>
        </div>
      {:else}
        <div class="@sm:col-span-2">
          <p class="mb-1 block text-[11px] font-semibold uppercase tracking-[0.04em] text-muted-foreground">Expiry (month &amp; year on the pack)</p>
          <div class="grid grid-cols-2 gap-2">
            <Select.Root
              type="single"
              value={expMonth === '' ? '__empty__' : expMonth}
              onValueChange={(v) => {
                const next = v === '__empty__' ? '' : v;
                expMonth = next;
                setExpiryMonthYear(next, expYear);
              }}
            >
              <Select.Trigger aria-label="Expiry month" class="min-h-11 w-full text-[15px]">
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
              value={expYear === '' ? '__empty__' : expYear}
              onValueChange={(v) => {
                const next = v === '__empty__' ? '' : v;
                expYear = next;
                setExpiryMonthYear(expMonth, next);
              }}
            >
              <Select.Trigger aria-label="Expiry year" class="min-h-11 w-full text-[15px]">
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
          {#if stock.expiry_date}<p class="mt-1 text-sm">Records <strong>{stock.expiry_date}</strong> (last day of the month)</p>{/if}
        </div>
      {/if}
      <details
        class="rounded-lg border border-border @sm:col-span-2"
        open={moreOpen}
        ontoggle={(e) => (moreOpen = (e.currentTarget as HTMLDetailsElement).open)}
      >
        <summary class="cursor-pointer px-3 py-2 text-sm font-semibold">More details <span class="text-muted-foreground font-normal">(batch, supplier, buying price)</span></summary>
        {#if moreOpen}
        <div class="grid grid-cols-1 gap-2 border-t border-border p-3 @sm:grid-cols-2">
          <Field label="Delivery note ref (optional)" forId="ph-receipt-ref"><Input id="ph-receipt-ref" placeholder="e.g. DN-1042" bind:value={receiptRef} /></Field>
          <Field label="Supplier (optional)" forId="ph-receipt-supplier"><Input id="ph-receipt-supplier" placeholder="Who delivered it" bind:value={receiptSupplier} /></Field>
          <Field label="Batch" forId="ph-batch" hint={stock.auto_batch_number ? 'Auto-generated — the final RCV number is confirmed when the receipt posts' : 'Type the batch printed on the pack, or leave blank for an internal RCV number'}>
            <div class="flex items-center gap-1.5">
              <Input id="ph-batch" class="min-h-11 text-[15px] flex-1" disabled={stock.auto_batch_number} placeholder={stock.auto_batch_number ? currentBatchPreview : 'Pack batch (optional)'} bind:value={stock.batch_number} />
              {#if stock.auto_batch_number}
                <Button variant="secondary" type="button" class="min-h-10 min-w-10 shrink-0 px-2" aria-label="Clear generated batch number" onclick={clearAutoBatch}><X size={16} aria-hidden="true" /></Button>
              {:else}
                <Button type="button" class="min-h-10" variant="ghost" onclick={generateBatch}>Generate</Button>
              {/if}
            </div>
          </Field>
          <Field label="Purchase UGX" forId="ph-purchase-ugx" hint={selectedReceiveMed?.last_purchase_price != null ? 'Prefilled with the last purchase price — edit if the invoice differs' : undefined}><Input id="ph-purchase-ugx" class="min-h-11 text-[15px]" type="text" inputmode="numeric" bind:value={stock.purchase_price} /></Field>
          <div class="flex flex-wrap items-center gap-2 @sm:col-span-2">
            {#if exactExpiry}
              <Button type="button" variant="ghost" class="min-h-10" onclick={() => { exactExpiry = false; if (stock.expiry_date) { const { month, year } = monthYearFromDate(stock.expiry_date); expMonth = month; expYear = year; } }}>Use month &amp; year instead</Button>
            {:else if !expiryOptional}
              <Button type="button" variant="ghost" class="min-h-10" onclick={() => { exactExpiry = true; moreOpen = true; }}>Use exact day instead</Button>
            {/if}
            <label class="flex min-h-11 items-center gap-2 text-sm">
              <Checkbox
                class="h-5 w-5 shrink-0"
                bind:checked={stock.no_expiry_on_pack}
                onCheckedChange={(v) => { if (v) moreOpen = true; }}
              />
              <span>No expiry date on pack <span class="text-muted-foreground text-xs">(only when the pack truly shows none — never invent a date)</span></span>
            </label>
          </div>
        </div>
        {/if}
      </details>
      <div class="flex flex-wrap items-center gap-2 @sm:col-span-2">
        <Button type="submit" variant="default" class="min-h-11"><Plus size={14} aria-hidden="true" /> {editingIndex !== null ? 'Save changes' : 'Add line'}</Button>
        {#if editingIndex !== null}<Button type="button" variant="ghost" class="min-h-11" onclick={cancelEditLine}>Cancel editing</Button>{/if}
        <span class="text-muted-foreground text-xs">Enter in a field stages the line and moves to the next batch.</span>
      </div>
    </form>
    {#if receiptLines.length}
      <div class="table-wrap mt-4">
        <Table>
          <TableHeader><TableRow><TableHead>Medicine</TableHead><TableHead>Batch</TableHead><TableHead>Expiry</TableHead><TableHead>Qty</TableHead><TableHead>Purchase</TableHead><TableHead>Selling</TableHead><TableHead>Total</TableHead><TableHead><span class="sr-only">Actions</span></TableHead></TableRow></TableHeader>
          <TableBody>
            {#each receiptLines as l, i (i)}
              <TableRow class={i === editingIndex ? 'bg-accent' : ''}>
                <TableCell>{l.medicine_name}{#if i === editingIndex} <Badge variant="outline">Editing</Badge>{/if}</TableCell>
                <TableCell>{l.auto_batch_number ? `${l.batch_number || 'RCV####'} (suggested)` : l.batch_number}</TableCell>
                <TableCell>{l.no_expiry_on_pack || !l.expiry_date ? 'no date' : l.expiry_date}</TableCell>
                <TableCell>{l.quantity}</TableCell>
                <TableCell>{ugx(l.purchase_price)}</TableCell>
                <TableCell>{ugx(l.selling_price)}</TableCell>
                <TableCell>{ugx(l.quantity * l.purchase_price)}</TableCell>
                <TableCell class="whitespace-nowrap">
                  <Button variant="secondary" type="button" class="min-h-10" disabled={editingIndex !== null} onclick={() => editLine(i)}>Edit</Button>
                  <Button variant="secondary" type="button" class="min-h-10 min-w-10 px-2" aria-label={`Remove line ${i + 1}`} disabled={editingIndex !== null} onclick={() => removeLine(i)}><X size={16} aria-hidden="true" /></Button>
                </TableCell>
              </TableRow>
            {/each}
          </TableBody>
        </Table>
      </div>
    {:else}
      <p class="text-muted-foreground mt-4 text-sm">No lines staged yet — add each batch from the delivery note, then post the receipt.</p>
    {/if}
    <div class="sticky bottom-0 mt-3 flex flex-wrap items-center gap-2 border-t border-border bg-card py-2">
      <span class="text-sm">
        <strong>{receiptLines.length} line{receiptLines.length === 1 ? '' : 's'}</strong>
        {#if receiptLines.length} · {receiptTotalQty} units · {ugx(receiptTotalCost)} bought{/if}
      </span>
      <span class="ml-auto flex gap-2">
        {#if receiptLines.length}<Button variant="ghost" class="min-h-11" onclick={() => (clearLinesOpen = true)}>Clear lines</Button>{/if}
        <Button variant="default" class="min-h-11" disabled={(savingStock) || (!receiptLines.length || editingIndex !== null)} onclick={() => (postConfirmOpen = true)} aria-busy={savingStock || undefined}>{#if savingStock}<LoaderCircle class="animate-spin" />{/if}{savingStock ? 'Posting…' : 'Post receipt'}</Button>
      </span>
    </div>
  </Card>
</div>

<AlertDialog.Root bind:open={clearLinesOpen}>
  <AlertDialog.Portal>
    <AlertDialog.Overlay class="bg-black/50" />
    <AlertDialog.Content class="w-[min(92vw,440px)] bg-card text-card-foreground p-5 gap-0 data-[size=default]:max-w-[440px] data-[size=default]:sm:max-w-[440px]">
      <AlertDialog.Header class="text-left place-items-start">
        <AlertDialog.Title class="text-lg font-semibold">Clear staged lines?</AlertDialog.Title>
        <AlertDialog.Description>Remove all {receiptLines.length} staged line{receiptLines.length === 1 ? '' : 's'}? They have not been posted to stock yet, and this cannot be undone.</AlertDialog.Description>
      </AlertDialog.Header>
      <AlertDialog.Footer class="mx-0 mb-0 mt-5 border-t-0 bg-transparent p-0 rounded-none flex-row justify-end">
        <AlertDialog.Cancel>Cancel</AlertDialog.Cancel>
        <AlertDialog.Action
          variant="destructive"
          onclick={() => {
            receiptLines = [];
            editingIndex = null;
            clearLinesOpen = false;
          }}>Clear lines</AlertDialog.Action
        >
      </AlertDialog.Footer>
    </AlertDialog.Content>
  </AlertDialog.Portal>
</AlertDialog.Root>

<AlertDialog.Root bind:open={postConfirmOpen}>
  <AlertDialog.Portal>
    <AlertDialog.Overlay class="bg-black/50" />
    <AlertDialog.Content class="w-[min(92vw,440px)] bg-card text-card-foreground p-5 gap-0 data-[size=default]:max-w-[440px] data-[size=default]:sm:max-w-[440px]">
      <AlertDialog.Header class="text-left place-items-start">
        <AlertDialog.Title class="text-lg font-semibold">Post this receipt?</AlertDialog.Title>
        <AlertDialog.Description>{receiptLines.length} line{receiptLines.length === 1 ? '' : 's'} · {receiptTotalQty} units · {ugx(receiptTotalCost)} bought{receiptRef.trim() ? ` · Delivery note ${receiptRef.trim()}` : ''}{receiptSupplier.trim() ? ` · ${receiptSupplier.trim()}` : ''}. This adds the stock straight away.</AlertDialog.Description>
      </AlertDialog.Header>
      <AlertDialog.Footer class="mx-0 mb-0 mt-5 border-t-0 bg-transparent p-0 rounded-none flex-row justify-end">
        <AlertDialog.Cancel>Cancel</AlertDialog.Cancel>
        <AlertDialog.Action
          onclick={() => {
            void postReceipt();
            postConfirmOpen = false;
          }}>Post receipt</AlertDialog.Action
        >
      </AlertDialog.Footer>
    </AlertDialog.Content>
  </AlertDialog.Portal>
</AlertDialog.Root>
