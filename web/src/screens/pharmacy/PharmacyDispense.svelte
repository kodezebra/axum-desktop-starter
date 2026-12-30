<script lang="ts">
  import { Card } from '../../lib/components/ui/card/index.js';
  import { Table, TableHeader, TableBody, TableRow, TableHead, TableCell } from '../../lib/components/ui/table/index.js';
  import {
    dispensePrescription,
    encounterDetail,
    getPatient,
    ugx,
    uuid,
    type FacilityProfile,
    type MedicineStock,
    type PrescriptionView,
  } from '../../lib/api';
  import { showToast } from '../../lib/store.svelte';
  import { Input } from '../../lib/components/ui/input/index.js';
  let searchRef = $state<HTMLInputElement | null>(null);
  import { Button } from '../../lib/components/ui/button/index.js';
  import { ArrowLeft, TriangleAlert, LoaderCircle, X } from '@lucide/svelte';
  import * as AlertDialog from '../../lib/components/ui/alert-dialog/index.js';
  import PrintPreview from '../../lib/components/PrintPreview.svelte';
  import { loadFacility, prescriptionBody } from '../../lib/printReport';
  import { badgeVariant, type BadgeVariant } from '../../lib/statusBadge.js';
import { Badge } from '../../lib/components/ui/badge/index.js';
  import { createMutation, createQuery } from '@tanstack/svelte-query';
  import PatientVitalsStrip from '../../lib/components/PatientVitalsStrip.svelte';

  let {
    medicines,
    medicinesReady,
    pending,
    pendingLoading,
    selected,
    selectedReady,
    onReload,
    onSelect,
    onBack,
  }: {
    medicines: MedicineStock[];
    medicinesReady: boolean;
    pending: PrescriptionView[];
    pendingLoading: boolean;
    selected: PrescriptionView | null;
    /** Detail query settled — seeding from a cached stale detail would cap against yesterday's remaining quantity. */
    selectedReady: boolean;
    onReload: () => Promise<void>;
    onSelect: (id: string) => void;
    onBack: () => void;
  } = $props();

  const medById = (id: string) => medicines.find((m) => m.id === id);

  // Linked encounter vitals for the header strip (shared cache key).
  const selectedEncounterId = $derived(selected?.prescription.encounter_id ?? '');
  const encounterQuery = createQuery(() => ({
    queryKey: ['encounter-detail', selectedEncounterId],
    queryFn: () => encounterDetail(selectedEncounterId),
    enabled: !!selectedEncounterId,
  }));
  const selectedVitals = $derived(encounterQuery.data?.vitals ?? []);

  // Visit-bill state, mirroring the lab worklist badges.
  function billBadge(v: PrescriptionView): { label: string; variant: BadgeVariant } | null {
    if (v.has_billing_account) return { label: 'Account', variant: 'outline' };
    if ((v.invoice_balance ?? 0) > 0) return { label: `Unpaid · ${ugx(v.invoice_balance!)}`, variant: 'warning' };
    if (v.invoice_status === 'PAID') return { label: 'Paid', variant: 'success' };
    return null;
  }

  let pendingSearch = $state('');
  const filteredPending = $derived.by(() => {
    const q = pendingSearch.trim().toLowerCase();
    return q
      ? pending.filter((v) => `${v.patient_name} ${v.patient_number} ${v.prescription.prescription_number}`.toLowerCase().includes(q))
      : pending;
  });
  const allergyPendingCount = $derived(pending.filter((v) => v.allergies).length);

  let dispenseQty = $state<Record<string, string>>({});
  let dispenseConfirmOpen = $state(false);
  let dispenseKey = $state('');
  let printOpen = $state(false);
  let printTitle = $state('');
  let printBody = $state('');
  let printFacility = $state<FacilityProfile | null>(null);

  const dispenseMutation = createMutation(() => ({
    mutationFn: (v: { id: string; items: { prescription_item_id: string; quantity: number }[]; key: string }) =>
      dispensePrescription(v.id, { items: v.items }, v.key),
  }));
  const dispensing = $derived(dispenseMutation.isPending);

  let detailEl = $state<HTMLElement | null>(null);
  let listEl = $state<HTMLElement | null>(null);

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
      medicineName: (id) => medById(id)?.name ?? 'Unknown medicine',
      diagnoses: enc?.diagnoses.map((d) => d.description) ?? [],
      advice: signed?.plan ?? null,
      facility,
    });
    printTitle = `Prescription ${v.prescription.prescription_number}`;
    printFacility = facility;
    printOpen = true;
  }

  const leftOf = (it: { quantity: number; quantity_dispensed: number }) => it.quantity - it.quantity_dispensed;
  // Pre-fill never promises more than the shelf holds.
  const defaultQty = (it: { id: string; medicine_id: string; quantity: number; quantity_dispensed: number }) => {
    const med = medById(it.medicine_id);
    const left = leftOf(it);
    return Math.max(0, med ? Math.min(left, med.quantity_remaining) : left);
  };

  // Dispense quantities: live validation (dot + blocked confirm).
  const dispenseInvalid = (it: { id: string; medicine_id: string; quantity: number; quantity_dispensed: number }) => {
    const raw = dispenseQty[it.id];
    if (raw === undefined) return false;
    const n = Number(raw);
    const med = medById(it.medicine_id);
    return (
      !Number.isFinite(n) ||
      !Number.isInteger(n) ||
      n < 0 ||
      n > leftOf(it) ||
      (med != null && n > med.quantity_remaining)
    );
  };
  const anyDispenseInvalid = $derived(selected?.items.some(dispenseInvalid) ?? false);
  // Any line dispensing less than the full remainder (partial supply
  // or an out-of-stock line at 0) keeps the confirmation step.
  const anyPartial = $derived(
    selected?.items.some((it) => {
      const n = Number(dispenseQty[it.id] ?? defaultQty(it));
      return Number.isFinite(n) && n < leftOf(it);
    }) ?? false,
  );
  const dispenseTotalQty = $derived(
    selected?.items.reduce((s, it) => {
      const n = Number(dispenseQty[it.id] ?? defaultQty(it));
      return s + (Number.isFinite(n) && n > 0 ? n : 0);
    }, 0) ?? 0,
  );
  function dispenseInvalidMsg(it: { id: string; medicine_id: string; quantity: number; quantity_dispensed: number }) {
    if (!dispenseInvalid(it)) return '';
    const n = Number(dispenseQty[it.id]);
    const left = leftOf(it);
    if (!Number.isFinite(n) || !Number.isInteger(n) || n < 0) return 'Whole number, 0 or more';
    if (n > left) return `Only ${left} left to dispense`;
    const med = medById(it.medicine_id);
    return `Only ${med?.quantity_remaining ?? 0} in stock`;
  }
  const dispenseSummary = $derived(
    selected
      ? selected.items
          .map((it) => ({
            name: medById(it.medicine_id)?.name ?? 'Unknown medicine',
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

  // Seed dispense quantities + idempotency key once per prescription
  // opened (SSE refetches of the same prescription must not reset
  // quantities the pharmacist is typing). Waits for the catalogue so
  // the stock cap is real, then caps each line at what's on the shelf.
  let rxSeededFor = '';
  $effect(() => {
    const rx = selected;
    if (!rx || !medicinesReady || !selectedReady || rxSeededFor === rx.prescription.id) return;
    rxSeededFor = rx.prescription.id;
    dispenseQty = Object.fromEntries(rx.items.map((it) => [it.id, String(defaultQty(it))]));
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
      const remaining = leftOf(it);
      if (!Number.isInteger(qty) || qty < 0 || qty > remaining) {
        return showToast(`Enter a quantity between 0 and ${remaining} for each item`, 'err');
      }
      if (qty > 0) items.push({ prescription_item_id: it.id, quantity: qty });
    }
    if (!items.length) return showToast('Enter a quantity to dispense', 'err');
    try {
      await dispenseMutation.mutateAsync({ id, items, key: dispenseKey });
      showToast('Dispensed — charge added to the visit bill. Send the patient to the cashier to pay before handover.');
      rxSeededFor = '';
      onBack();
      await onReload();
    } catch (e) {
      showToast(e instanceof Error ? e.message : 'Dispense failed', 'err');
    }
  }

  // Routine full dispense with no allergy goes straight through;
  // allergy or any partial/short line keeps the summary confirmation.
  function onDispenseClick() {
    if (!selected) return;
    if (!selected.allergies && !anyPartial && !anyDispenseInvalid) {
      void dispense(selected.prescription.id);
    } else {
      dispenseConfirmOpen = true;
    }
  }
</script>

{#if selected}
  {@const bill = billBadge(selected)}
  <Card class="gap-0 p-4 scroll-mt-2" bind:ref={detailEl}>
    <div class="sticky top-0 z-10 -mx-4 -mt-4 mb-3 flex flex-wrap items-center gap-2 border-b border-border bg-card px-4 pt-4 pb-3">
      <Button variant="secondary" class="min-h-8" onclick={onBack}><ArrowLeft size={14} aria-hidden="true" /> Pending prescriptions</Button>
      <h3 class="font-semibold">
        {selected.patient_name} <span class="text-muted-foreground text-sm font-normal">{selected.prescription.prescription_number} · {selected.patient_number}</span>
      </h3>
      <Button variant="secondary" class="min-h-8" onclick={() => void printPrescriptionFor(selected)}>Print prescription</Button>
      <span class="ml-auto flex items-center gap-2">
        {#if bill}<Badge variant={bill.variant} class="shrink-0">{bill.label}</Badge>{/if}
        <Badge variant={badgeVariant(selected.prescription.status)}>{selected.prescription.status}</Badge>
      </span>
    </div>
    {#if selectedEncounterId}
      <div class="mb-3">
        <PatientVitalsStrip vitals={selectedVitals} loading={encounterQuery.isPending} />
      </div>
    {/if}
    {#if selected.allergies}
      <p class="mb-2 flex items-center gap-1.5 rounded-lg border border-destructive bg-accent px-3 py-2 text-sm font-semibold text-destructive"><TriangleAlert size={16} aria-hidden="true" /> Allergy: {selected.allergies} — check before dispensing</p>
    {/if}
    <p class="text-muted-foreground mb-2 text-sm">Quantities are pre-filled to what is in stock. Lower a quantity for a partial supply — the rest stays pending. Selling prices are snapshotted onto the invoice at dispense time.</p>
    <div class="table-wrap">
      <Table>
        <TableHeader><TableRow><TableHead>Medicine</TableHead><TableHead>Left to dispense</TableHead><TableHead>Dispense now</TableHead></TableRow></TableHeader>
        <TableBody>
          {#each selected.items as it (it.id)}
            {@const med = medById(it.medicine_id)}
            {@const left = leftOf(it)}
            {@const invalidMsg = dispenseInvalidMsg(it)}
            <TableRow>
              <TableCell>
                <span class="font-semibold">{it.medicine_name_snapshot ?? med?.name ?? 'Unknown medicine'}</span>
                {#if med && med.quantity_remaining === 0}
                  <Badge variant="destructive" class="ml-2">Out of stock</Badge>
                {:else if med && med.quantity_remaining < left}
                  <Badge variant="warning" class="ml-2">Partial stock — {med.quantity_remaining} available</Badge>
                {/if}
                <span class="text-muted-foreground block text-sm">{it.dose} {it.route} {it.frequency}</span>
                {#if it.instructions}<span class="block text-sm">{it.instructions}</span>{/if}
                {#if med}
                  <span class="block text-xs {med.quantity_remaining < left ? 'font-semibold text-destructive' : 'muted'}">
                    In stock: {med.quantity_remaining}{med.quantity_remaining < left ? ` — only enough for part of this item` : ''}
                  </span>
                {:else}
                  <span class="text-muted-foreground block text-xs">Stock unknown</span>
                {/if}
              </TableCell>
              <TableCell class="whitespace-nowrap">
                <span class="block font-mono font-semibold">{left}</span>
                <span class="text-muted-foreground block text-xs">of {it.quantity} prescribed{#if it.quantity_dispensed > 0} · {it.quantity_dispensed} already given{/if}</span>
              </TableCell>
              <TableCell class="whitespace-nowrap">
                <Input id={`ph-dispense-${it.id}`} class={`min-h-8 w-28 text-right font-mono ${invalidMsg ? 'ring-2 ring-destructive' : ''}`} type="text" inputmode="numeric" aria-label={`Quantity to dispense for ${med?.name ?? 'medicine'}`} aria-invalid={invalidMsg ? true : undefined} value={dispenseQty[it.id] ?? String(defaultQty(it))} oninput={(e) => (dispenseQty = { ...dispenseQty, [it.id]: (e.currentTarget as HTMLInputElement).value })} onfocus={(e) => e.currentTarget.select()} onkeydown={(e) => onDispenseKeydown(e, it)} />
                {#if invalidMsg}<span class="mt-1 block text-xs font-semibold text-destructive">{invalidMsg}</span>{/if}
              </TableCell>
            </TableRow>
          {/each}
        </TableBody>
      </Table>
    </div>
    <div class="sticky bottom-0 z-10 -mx-4 mt-3 flex flex-wrap items-center gap-2 border-t border-border bg-card px-4 py-3">
      <span class="text-sm">
        <strong>{dispenseTotalQty} to dispense</strong>
        {#if anyDispenseInvalid}<span class="font-semibold text-destructive"> · fix the highlighted quantities first</span>{/if}
      </span>
      <Button variant="default" class="ml-auto min-h-8" disabled={(dispensing) || (anyDispenseInvalid || !dispenseTotalQty)} onclick={onDispenseClick} aria-busy={dispensing || undefined}>{#if dispensing}<LoaderCircle class="animate-spin" />{/if}
        Dispense — oldest expiry first
      </Button>
    </div>
  </Card>
{:else}
  <Card class="gap-0 p-4" bind:ref={listEl}>
    <div class="mb-3 flex flex-wrap items-center gap-2">
      <h3 class="font-semibold">Pending prescriptions</h3>
      <span class="text-muted-foreground text-sm">{filteredPending.length} shown{#if allergyPendingCount} · <span class="font-semibold text-destructive">{allergyPendingCount} allergy flagged</span>{/if}</span>
      <div class="relative ml-auto flex w-full items-center sm:w-64">
        <Input bind:ref={searchRef} bind:value={pendingSearch} class="min-h-8 pr-8" placeholder="Search patient or prescription no…" aria-label="Search pending prescriptions" />
        {#if pendingSearch}
          <button type="button" class="absolute right-1 flex h-7 w-7 items-center justify-center rounded-md text-muted-foreground hover:bg-accent hover:text-foreground" aria-label="Clear prescription search" title="Clear prescription search" onclick={() => { pendingSearch = ''; searchRef?.focus(); }}>
            <X size={14} aria-hidden="true" />
          </button>
        {/if}
      </div>
    </div>
    <div class="flex flex-col gap-2" aria-label="Pending prescriptions">
      {#each filteredPending as v (v.prescription.id)}
        {@const bill = billBadge(v)}
        <Button variant="secondary" type="button" class="min-h-[60px] w-full justify-start gap-3 px-4 py-2 text-left" onclick={() => onSelect(v.prescription.id)}>
          <span class="min-w-0 flex-1 leading-tight">
            <span class="block truncate font-semibold" title={`${v.prescription.prescription_number} · ${v.patient_number}`}>{v.patient_name}</span>
            <span class="block truncate font-mono text-xs opacity-75">{v.prescription.prescription_number} · {v.patient_number}</span>
          </span>
          <span class="text-muted-foreground hidden shrink-0 text-xs md:inline">{v.items.length} item{v.items.length === 1 ? '' : 's'}</span>
          {#if v.allergies}<span class="shrink-0 rounded-full border border-destructive px-2 py-0.5 text-[11px] font-semibold text-destructive">Allergy</span>{/if}
          {#if bill}<Badge variant={bill.variant} class="shrink-0">{bill.label}</Badge>{/if}
          <Badge variant={badgeVariant(v.prescription.status)} class="shrink-0">{v.prescription.status}</Badge>
        </Button>
      {/each}
      {#if pendingLoading}
        <p class="text-muted-foreground py-6 text-center text-sm">Loading pending prescriptions…</p>
      {:else if !filteredPending.length}
        <p class="text-muted-foreground py-6 text-center text-sm">{pending.length ? 'No prescriptions match your search.' : 'Nothing pending — all prescriptions have been dispensed.'}</p>
      {/if}
    </div>
  </Card>
{/if}

<PrintPreview bind:open={printOpen} title={printTitle} bodyHtml={printBody} docKind="invoice" facility={printFacility} />

{#if selected}
  <AlertDialog.Root bind:open={dispenseConfirmOpen}>
    <AlertDialog.Portal>
      <AlertDialog.Overlay class="bg-black/50" />
      <AlertDialog.Content class="w-[min(92vw,440px)] bg-card text-card-foreground p-5 gap-0 data-[size=default]:max-w-[440px] data-[size=default]:sm:max-w-[440px]">
        <AlertDialog.Header class="text-left place-items-start">
          <AlertDialog.Title class="text-lg font-semibold">Dispense this prescription?</AlertDialog.Title>
          <AlertDialog.Description>{selected.patient_number} {selected.patient_name} — {selected.prescription.prescription_number}. Dispense: {dispenseSummary.map((x) => `${x.name} × ${x.qty}`).join(' · ') || '—'}. Oldest expiry first, stock deducted, invoice charged.{selected.allergies ? ` Allergy on record: ${selected.allergies}.` : ''}</AlertDialog.Description>
        </AlertDialog.Header>
        <AlertDialog.Footer class="mx-0 mb-0 mt-5 border-t-0 bg-transparent p-0 rounded-none flex-row justify-end">
          <AlertDialog.Cancel>Cancel</AlertDialog.Cancel>
          <AlertDialog.Action
            onclick={() => {
              dispense(selected!.prescription.id);
              dispenseConfirmOpen = false;
            }}>Dispense — oldest expiry first</AlertDialog.Action
          >
        </AlertDialog.Footer>
      </AlertDialog.Content>
    </AlertDialog.Portal>
  </AlertDialog.Root>
{/if}
