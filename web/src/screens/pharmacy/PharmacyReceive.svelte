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
  import CommandPicker, { type CommandOption } from '../../lib/components/CommandPicker.svelte';
  import { createPickerSearch } from '../../lib/pickerSearch.svelte';
  import { Badge } from '../../lib/components/ui/badge/index.js';
  import { createMutation } from '@tanstack/svelte-query';
  import { Input } from '../../lib/components/ui/input/index.js';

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

  // Expiry is one optional text field; an internal RCV batch is
  // populated by default unless the receiver switches to a pack batch.
  let stock = $state({ medicine_id: '', batch_number: '', expiry_date: '', purchase_price: '0', selling_price: '0', quantity: '1', auto_batch_number: true });
  // Staged bulk-receipt lines (one per batch on the delivery note),
  // posted atomically as a single goods-receipt note.
  interface ReceiptLine {
    medicine_id: string;
    medicine_name: string;
    batch_number: string;
    auto_batch_number: boolean;
    expiry_date: string | null;
    purchase_price: number;
    selling_price: number;
    quantity: number;
  }
  let receiptLines = $state<ReceiptLine[]>([]);
  let receiptRef = $state('');
  let receiptSupplier = $state('');
  let receiptKey = $state(uuid());
  // Collapsed optional fields; auto-opens while editing a line so
  // nothing filled is ever invisible at submit time.
  let moreOpen = $state(false);
  // Line being edited in place (stays in the staged table while editing).
  let editingIndex = $state<number | null>(null);
  let clearLinesOpen = $state(false);
  let postConfirmOpen = $state(false);
  const receiptTotalQty = $derived(receiptLines.reduce((s, l) => s + l.quantity, 0));
  const receiptTotalCost = $derived(receiptLines.reduce((s, l) => s + l.quantity * l.purchase_price, 0));
  // Preview of the next RCV number (not allocated — posting assigns
  // authoritatively), advanced by auto lines already staged so the
  // populated number stays sequential.
  let batchSeqBase = $state<number | null>(null);
  const autoStagedCount = $derived(receiptLines.filter((l) => l.auto_batch_number).length);
  const currentBatchPreview = $derived(batchSeqBase != null ? `RCV${String(batchSeqBase + autoStagedCount).padStart(4, '0')}` : '');
  const selectedReceiveMed = $derived(medicines.find((m) => m.id === stock.medicine_id) ?? receiveResults.find((m) => m.id === stock.medicine_id) ?? null);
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

  function resetLineFields() {
    stock = { ...stock, batch_number: '', expiry_date: '', quantity: '1', auto_batch_number: true };
    moreOpen = false;
  }

  // Stage the editor's batch as a receipt line (posting happens
  // once, atomically, via Post receipt below).
  function addLine(ev: SubmitEvent) {
    ev.preventDefault();
    if (!stock.medicine_id) return showToast('Pick a medicine', 'err');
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
      expiry_date: stock.expiry_date.trim() || null,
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
      batch_number: l.auto_batch_number ? '' : l.batch_number,
      auto_batch_number: l.auto_batch_number,
      expiry_date: l.expiry_date ?? '',
      purchase_price: String(l.purchase_price),
      selling_price: String(l.selling_price),
      quantity: String(l.quantity),
    };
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

  function clearReceiveMed() {
    stock = { ...stock, medicine_id: '' };
    requestAnimationFrame(() => document.getElementById('ph-medicine')?.focus());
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
          {#if selectedReceiveMed}
            <div class="input flex items-center gap-2">
              <span class="min-w-0 truncate font-medium">{selectedReceiveMed.name}</span>
              <span class="text-muted-foreground hidden shrink-0 font-mono text-xs @sm:inline">{selectedReceiveMed.code}</span>
              <span class="text-muted-foreground ml-auto shrink-0 text-xs">
                stock {selectedReceiveMed.quantity_remaining}{#if selectedReceiveMed.undated_quantity > 0} ({selectedReceiveMed.undated_quantity} no date){/if}{#if selectedReceiveMed.nearest_expiry} · nearest expiry {selectedReceiveMed.nearest_expiry}{/if}
              </span>
              <Button variant="secondary" type="button" class="min-h-8 min-w-8 shrink-0 px-2" aria-label="Clear medicine" onclick={clearReceiveMed}><X size={14} /></Button>
            </div>
          {:else}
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
              onSelectOption={(o) => { const m = receiveResults.find((x) => x.id === o.id) ?? medicines.find((x) => x.id === o.id); if (m) { stock = { ...stock, selling_price: String(m.selling_price), purchase_price: m.last_purchase_price != null ? String(m.last_purchase_price) : stock.purchase_price }; requestAnimationFrame(() => document.getElementById('ph-quantity')?.focus()); } }}
            />
          {/if}
        </Field>
      </div>
      <Field label="Quantity" forId="ph-quantity" required><Input id="ph-quantity" class="min-h-8" type="text" inputmode="numeric" required bind:value={stock.quantity} /></Field>
      <div>
        <Field label="Selling price (UGX)" forId="ph-selling-ugx" hint="Prefilled from the medicine price — this batch's price is what dispensing charges"><Input id="ph-selling-ugx" class="min-h-8" type="text" inputmode="numeric" bind:value={stock.selling_price} /></Field>
        {#if sellingNeedsPrice}
          <p class="mt-1 text-xs font-semibold text-warning" role="alert">Set a price above UGX 0 before staging this line.</p>
        {/if}
      </div>
      <Field label="Expiry (optional)" forId="ph-expiry" class="@sm:col-span-2" hint="As printed on the pack: 12/2027 or 2027-12-31. Leave blank if there is no date.">
        <Input id="ph-expiry" class="min-h-8" type="text" placeholder="e.g. 12/2027" bind:value={stock.expiry_date} />
      </Field>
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
          <Field label="Batch" forId="ph-batch" hint={stock.auto_batch_number ? 'Internal RCV number — assigned when the receipt posts' : 'Type the batch printed on the pack'}>
            <div class="flex items-center gap-1.5">
              <Input
                id="ph-batch"
                class="min-h-8 flex-1"
                disabled={stock.auto_batch_number}
                placeholder={stock.auto_batch_number ? currentBatchPreview : 'Pack batch'}
                value={stock.auto_batch_number ? currentBatchPreview : stock.batch_number}
                oninput={(e) => (stock = { ...stock, batch_number: e.currentTarget.value })}
              />
              <Button
                type="button"
                variant="ghost"
                class="min-h-8"
                onclick={() => {
                  stock = { ...stock, auto_batch_number: !stock.auto_batch_number, batch_number: '' };
                  if (!stock.auto_batch_number) document.getElementById('ph-batch')?.focus();
                }}
              >{stock.auto_batch_number ? 'Use pack batch' : 'Use auto batch'}</Button>
            </div>
          </Field>
          <Field label="Purchase UGX" forId="ph-purchase-ugx" hint={selectedReceiveMed?.last_purchase_price != null ? 'Prefilled with the last purchase price — edit if the invoice differs' : undefined}><Input id="ph-purchase-ugx" class="min-h-8" type="text" inputmode="numeric" bind:value={stock.purchase_price} /></Field>
        </div>
        {/if}
      </details>
      <div class="flex flex-wrap items-center gap-2 @sm:col-span-2">
        <Button type="submit" variant="default" class="min-h-8"><Plus size={14} aria-hidden="true" /> {editingIndex !== null ? 'Save changes' : 'Add line'}</Button>
        {#if editingIndex !== null}<Button type="button" variant="ghost" class="min-h-8" onclick={cancelEditLine}>Cancel editing</Button>{/if}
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
                <TableCell>{l.expiry_date ?? 'no date'}</TableCell>
                <TableCell>{l.quantity}</TableCell>
                <TableCell>{ugx(l.purchase_price)}</TableCell>
                <TableCell>{ugx(l.selling_price)}</TableCell>
                <TableCell>{ugx(l.quantity * l.purchase_price)}</TableCell>
                <TableCell class="whitespace-nowrap">
                  <Button variant="secondary" type="button" class="min-h-8" disabled={editingIndex !== null} onclick={() => editLine(i)}>Edit</Button>
                  <Button variant="secondary" type="button" class="min-h-8 min-w-8 px-2" aria-label={`Remove line ${i + 1}`} disabled={editingIndex !== null} onclick={() => removeLine(i)}><X size={16} aria-hidden="true" /></Button>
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
        {#if receiptLines.length}<Button variant="ghost" class="min-h-8" onclick={() => (clearLinesOpen = true)}>Clear lines</Button>{/if}
        <Button variant="default" class="min-h-8" disabled={(savingStock) || (!receiptLines.length || editingIndex !== null)} onclick={() => (postConfirmOpen = true)} aria-busy={savingStock || undefined}>{#if savingStock}<LoaderCircle class="animate-spin" />{/if}{savingStock ? 'Posting…' : 'Post receipt'}</Button>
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
