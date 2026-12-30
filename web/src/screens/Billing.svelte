<script lang="ts">
  import { Card } from '../lib/components/ui/card/index.js';
  import { Table, TableHeader, TableBody, TableRow, TableHead, TableCell } from '../lib/components/ui/table/index.js';
  import { Label } from '../lib/components/ui/label/index.js';
  import {
    applyInvoiceDiscount,
    assignInvoiceAccount,
    cancelPendingLabCharge,
    fmtDate,
    getBillingMode,
    getInvoice,
    getPatient,
    listAccounts,
    listInvoices,
    listPayments,
    listUncharged,
    postUncharged,
    voidPayment,
    recordInvoicePayment,
    setInvoiceDueDate,
    ugx,
    uuid,
    type AccountSummary,
    type Invoice,
    type InvoiceDetail,
    type FacilityProfile,
    type InvoiceView,
    type PaymentView,
    type UnchargedCharge,
  } from '../lib/api';
  import CommandPicker, { type CommandOption } from '../lib/components/CommandPicker.svelte';
  import { Button } from '../lib/components/ui/button/index.js';
import { Input } from '../lib/components/ui/input/index.js';
let searchRef = $state<HTMLInputElement | null>(null);
  import Field from '../lib/components/ui/Field.svelte';
  import { showToast, store } from '../lib/store.svelte';
  import { ArrowLeft, Printer, TriangleAlert, Wallet, LoaderCircle, X } from '@lucide/svelte';
  import { escapeHtml, letterhead, loadFacility, metaStrip, paperDate } from '../lib/printReport';
  import { patientAge } from '../lib/patientAge';
  import PrintPreview from '../lib/components/PrintPreview.svelte';
  import DatePicker from '../lib/components/ui/DatePicker.svelte';
  import { badgeVariant } from '../lib/statusBadge.js';
import { Badge } from '../lib/components/ui/badge/index.js';
  import * as Tabs from '../lib/components/ui/tabs/index.js';
  import * as ToggleGroup from '../lib/components/ui/toggle-group/index.js';
  import { createQuery, useQueryClient } from '@tanstack/svelte-query';

  const qc = useQueryClient();
  const accountsQuery = createQuery(() => ({
    queryKey: ['accounts'],
    queryFn: () => listAccounts(),
    staleTime: 30_000,
  }));
  const accounts = $derived(accountsQuery.data ?? []);
  // Invoice detail is query-owned; the payment/due-date/account
  // fields below are local drafts seeded from it (effects further
  // down), exactly like the encounter detail in Consultation.
  let detailId = $state('');
  const detailQuery = createQuery(() => ({
    queryKey: ['invoice-detail', detailId],
    queryFn: () => getInvoice(detailId),
    enabled: !!detailId,
  }));
  const detail = $derived(detailQuery.data ?? null);
  const detailPatientQuery = createQuery(() => ({
    queryKey: ['patient-detail', detail?.invoice.patient_id ?? ''],
    queryFn: () => getPatient(detail!.invoice.patient_id),
    enabled: !!detail?.invoice.patient_id,
  }));
  const detailPatient = $derived(detailPatientQuery.data ?? null);
  // Default queue is work-to-collect only; PAID lives in transactions.
  let statusFilter = $state('OPEN');
  let billingTab = $state('collect');
  let invoiceSearch = $state('');
  let listEl = $state<HTMLElement | null>(null);
  let detailEl = $state<HTMLElement | null>(null);
  const todayISO = (() => {
    const d = new Date();
    return `${d.getFullYear()}-${String(d.getMonth() + 1).padStart(2, '0')}-${String(d.getDate()).padStart(2, '0')}`;
  })();
  let payment = $state({ amount: '', payment_method: 'CASH', reference_number: '' });
  let savingPayment = $state(false);
  let paymentKey = $state(uuid());
  let discount = $state({ amount: '', reason: '' });
  let savingDiscount = $state(false);

  const REF_HINTS: Record<string, string> = {
    MTN_MOMO: 'MoMo transaction reference',
    AIRTEL_MONEY: 'Airtel Money transaction reference',
    BANK: 'Bank reference',
    CARD: 'Card transaction reference',
  };
  let dueDate = $state('');
  let printOpen = $state(false);
  let printTitle = $state('');
  let printBody = $state('');
  let printWatermark = $state('');
  let printFacility = $state<FacilityProfile | null>(null);
  const unchargedQuery = createQuery(() => ({
    queryKey: ['uncharged-charges'],
    queryFn: () => listUncharged().catch(() => [] as UnchargedCharge[]),
  }));
  const uncharged = $derived(unchargedQuery.data ?? []);
  const modeQuery = createQuery(() => ({
    queryKey: ['billing-mode'],
    queryFn: () => getBillingMode(),
  }));
  const billingMode = $derived(modeQuery.data?.billing_mode ?? 'per_service');

  // Transactions (day-end history): payments across all invoices.
  let txRange = $state('today');
  let txMethod = $state('');
  let txSearch = $state('');
  function isoLocal(d: Date) {
    return `${d.getFullYear()}-${String(d.getMonth() + 1).padStart(2, '0')}-${String(d.getDate()).padStart(2, '0')}`;
  }
  const txParams = $derived.by(() => {
    const now = new Date();
    const today = isoLocal(now);
    if (txRange === 'yesterday') {
      const y = new Date(now);
      y.setDate(y.getDate() - 1);
      const s = isoLocal(y);
      return { from: s, to: s };
    }
    if (txRange === '7days') {
      const d = new Date(now);
      d.setDate(d.getDate() - 6);
      return { from: isoLocal(d), to: today };
    }
    if (txRange === 'all') return {};
    return { from: today, to: today };
  });
  const txQuery = createQuery(() => ({
    queryKey: ['payments', txRange, txMethod, txSearch],
    queryFn: () =>
      listPayments({ ...txParams, method: txMethod || undefined, q: txSearch.trim() || undefined }),
  }));
  const txPayments = $derived(txQuery.data ?? ([] as PaymentView[]));
  const txTotals = $derived.by(() => {
    const by = new Map<string, { method: string; total: number; count: number }>();
    for (const p of txPayments) {
      if (p.voided_at) continue;
      const cur = by.get(p.payment_method) ?? { method: p.payment_method, total: 0, count: 0 };
      cur.total += p.amount;
      cur.count += 1;
      by.set(p.payment_method, cur);
    }
    return [...by.values()].sort((a, b) => b.total - a.total);
  });
  const txGrand = $derived(txTotals.reduce((s, t) => s + t.total, 0));
  const txCount = $derived(txTotals.reduce((s, t) => s + t.count, 0));
  const txVoidedCount = $derived(txPayments.filter((p) => p.voided_at).length);
  function methodLabel(m: string) {
    return (
      ({ CASH: 'Cash', MTN_MOMO: 'MTN MoMo', AIRTEL_MONEY: 'Airtel Money', BANK: 'Bank', CARD: 'Card', CHEQUE: 'Cheque' } as Record<string, string>)[
        m
      ] ?? m.replaceAll('_', ' ')
    );
  }

  // Step-by-step view of a bill: lines grouped by source record
  // (consultation / one lab order / one dispensing), in bill order.
  // Payments cover steps oldest-first, so coverage is cumulative.
  interface BillStep { key: string; label: string; total: number; ref: string | null; type: string; items: InvoiceDetail['items'] }
  function billSteps(d: InvoiceDetail): BillStep[] {
    const out: BillStep[] = [];
    for (const it of d.items) {
      const key = it.reference_id ?? it.id;
      const last = out[out.length - 1];
      if (last && last.key === key) {
        last.total += it.total;
        last.items.push(it);
      } else {
        const label =
          it.item_type === 'CONSULTATION' ? 'Consultation'
          : it.item_type === 'LABORATORY' ? 'Lab test'
          : it.item_type === 'MEDICINE' ? 'Medicine'
          : it.description;
        out.push({ key, label, total: it.total, ref: it.reference_id, type: it.item_type, items: [it] });
      }
    }
    return out;
  }
  const steps = $derived(detail ? billSteps(detail) : []);
  // First not-fully-covered step (consultation / lab / medicine) and the
  // amount still owed on it, so the payment card can name what is due.
  const nextDueStep = $derived.by((): (BillStep & { due: number }) | null => {
    if (!detail) return null;
    let left = detail.paid_total + detail.invoice.discount;
    for (const s of steps) {
      if (left >= s.total) { left -= s.total; continue; }
      return { ...s, due: Math.min(s.total - left, detail.balance) };
    }
    return detail.balance > 0 ? { key: 'balance', label: 'Balance', total: detail.balance, ref: null, type: '', items: [], due: detail.balance } : null;
  });
  const nextStepDue = $derived(nextDueStep?.due ?? 0);
  let cancelLabRef = $state('');
  let cancellingLab = $state(false);
  let voidingId = $state('');
  let voidReason = $state('');
  let postingRef = $state('');
  let assignAccountId = $state('');
  const accountOptions = $derived<CommandOption[]>(accounts.map((a) => ({ id: a.account.id, label: a.account.name, keywords: [a.account.name] })));

  // Live cashier maths: tendered vs balance. Excess cash is change to
  // hand back (the server records only the balance as paid); excess
  // on electronic methods is blocked before submit.
  const tendered = $derived(Number(payment.amount) || 0);
  const balanceDue = $derived(detail?.balance ?? 0);
  const changeDue = $derived(Math.max(0, tendered - balanceDue));
  const balanceAfter = $derived(Math.max(0, balanceDue - tendered));
  const overpaidElectronic = $derived(changeDue > 0 && payment.payment_method !== 'CASH');

  const invoicesQuery = createQuery(() => ({
    queryKey: ['invoices', statusFilter],
    queryFn: () => listInvoices(statusFilter),
  }));
  const invoices = $derived(invoicesQuery.data ?? []);
  const filteredInvoices = $derived.by(() => {
    const q = invoiceSearch.trim().toLowerCase();
    return q
      ? invoices.filter((inv) => `${inv.patient_name} ${inv.patient_number} ${inv.invoice_number}`.toLowerCase().includes(q))
      : invoices;
  });
  async function load() {
    await Promise.all([
      qc.invalidateQueries({ queryKey: ['invoices'] }),
      qc.invalidateQueries({ queryKey: ['accounts'] }),
      qc.invalidateQueries({ queryKey: ['uncharged-charges'] }),
    ]);
  }

  $effect(() => {
    const id = store.billingInvoiceId;
    if (id && id !== detailId) detailId = id;
  });

  function openInvoice(id: string) {
    detailId = id;
    store.billingInvoiceId = id;
  }

  function backToInvoices() {
    detailId = '';
    store.billingInvoiceId = '';
    requestAnimationFrame(() => listEl?.scrollIntoView({ block: 'start' }));
  }

  // Seed the cashier drafts when an invoice opens, and re-seed the
  // payment when its balance changes (after a payment, discount or
  // void the old code refetched via openInvoice, which reset the
  // amount to the new balance and minted a fresh idempotency key).
  // If the cashier has typed a different amount since seeding, keep
  // it (an SSE refetch must not overwrite a dirty draft) but still
  // mint a fresh idempotency key for the changed balance.
  let paymentSeededFor = '';
  let paymentSeededAmount = '';
  let settingsSeededFor = '';
  $effect(() => {
    const d = detail;
    if (!d) return;
    const payKey = `${d.invoice.id}:${d.balance}`;
    if (paymentSeededFor !== payKey) {
      paymentSeededFor = payKey;
      if (payment.amount === paymentSeededAmount) {
        payment = {
          // Step-by-step mode collects the next step's amount;
          // checkout collects the whole balance.
          amount:
            d.balance > 0
              ? String(billingMode === 'per_service' && nextStepDue > 0 ? nextStepDue : d.balance)
              : '',
          payment_method: 'CASH',
          reference_number: '',
        };
      }
      paymentSeededAmount = payment.amount;
      paymentKey = uuid();
    }
    if (settingsSeededFor !== d.invoice.id) {
      settingsSeededFor = d.invoice.id;
      dueDate = d.invoice.due_date ?? '';
      assignAccountId = d.invoice.billing_account_id ?? '';
    }
  });

  let detailErrorFor = '';
  $effect(() => {
    if (detailQuery.isError && detailId && detailErrorFor !== detailId) {
      detailErrorFor = detailId;
      showToast(detailQuery.error instanceof Error ? detailQuery.error.message : 'Load failed', 'err');
    }
  });

  async function confirmCancelLabCharge() {
    if (!detail || !cancelLabRef || cancellingLab) return;
    cancellingLab = true;
    try {
      await cancelPendingLabCharge(cancelLabRef);
      showToast('Pending lab charge cancelled');
      cancelLabRef = '';
      await qc.invalidateQueries({ queryKey: ['invoice-detail', detail.invoice.id] });
      await load();
    } catch (e) {
      showToast(e instanceof Error ? e.message : 'Could not cancel lab charge', 'err');
    } finally {
      cancellingLab = false;
    }
  }

  async function submitPayment(ev: SubmitEvent) {
    ev.preventDefault();
    if (!detail || savingPayment) return;
    if (overpaidElectronic) {
      return showToast(
        `${payment.payment_method} amount exceeds the balance of ${ugx(balanceDue)} — use CASH if change is needed`,
        'err',
      );
    }
    const change = changeDue;
    savingPayment = true;
    const invoiceId = detail.invoice.id;
    try {
      await recordInvoicePayment(invoiceId, {
        amount: Number(payment.amount),
        payment_method: payment.payment_method,
        reference_number: payment.reference_number || null,
      }, paymentKey);
      showToast(change > 0 ? `Payment recorded — give change ${ugx(change)}` : 'Payment recorded');
      await qc.invalidateQueries({ queryKey: ['invoice-detail', invoiceId] });
      await load();
    } catch (e) {
      showToast(e instanceof Error ? e.message : 'Payment failed', 'err');
    } finally {
      savingPayment = false;
    }
  }

  /** Printable A4 invoice for the open detail. */
  async function printInvoice() {
    if (!detail) return;
    const inv = detail.invoice;
    const patient = await getPatient(inv.patient_id).catch(() => null);
    const facility = await loadFacility();
    const account = accounts.find((a) => a.account.id === inv.billing_account_id)?.account.name ?? '';
    // Grouped by visit step (consultation / each lab order / each
    // dispensing), mirroring the on-screen charges list.
    const groupHtml = billSteps(detail)
      .map((step) => {
        const title = step.type === 'LABORATORY' ? 'Laboratory' : step.type === 'MEDICINE' ? 'Medicines' : step.label;
        const rows = step.items
          .map(
            (it) =>
              `<TableRow><TableCell><strong>${escapeHtml(it.description)}</strong> <span class="text-muted-foreground a4-only">· ${escapeHtml(it.item_type)}</span>${it.quantity > 1 ? `<span class="thermal-only"> × ${it.quantity}</span>` : ''}</TableCell><TableCell class="num col-qty">${it.quantity}</TableCell><TableCell class="num col-unit">${escapeHtml(ugx(it.unit_price))}</TableCell><TableCell class="num">${escapeHtml(ugx(it.total))}</TableCell></TableRow>`,
          )
          .join('');
        return `<div class="bill-group"><div class="bill-group-head"><span class="bill-group-title">${escapeHtml(title)}</span><span class="bill-group-total">${escapeHtml(ugx(step.total))}</span></div><table class="report"><TableBody>${rows}</TableBody></Table></div>`;
      })
      .join('');
    const stamp =
      inv.status === 'PAID' ? `<span class="stamp">PAID</span>` : '';
    const docLabel = inv.status === 'PAID' ? 'Receipt' : 'Invoice';
    const body =
      letterhead(`${docLabel} ${inv.invoice_number}`, facility) +
      `<div style="display:flex;align-items:center;gap:16px;"><div class="doc-title" style="margin-bottom:2px;">${docLabel}</div><span style="margin-left:auto;">${stamp}</span></div>` +
      `<p class="doc-sub a4-only">${escapeHtml(inv.invoice_number)} · ${escapeHtml(inv.status.replace('_', ' '))}</p>` +
      metaStrip([
        ['Patient', patient ? `${patient.first_name} ${patient.last_name}` : ''],
        ['Age / Sex', patient ? [patientAge(patient.date_of_birth, patient.dob_estimated), patient.sex].filter(Boolean).join(' · ') : ''],
        ['Phone', patient?.phone ?? ''],
        ['Address', patient?.address ?? ''],
        ['Blood group', patient?.blood_group ?? '', false, true],
        ['Issued', { html: paperDate(inv.created_at) }],
        ['Due date', { html: paperDate(inv.due_date) }, false, true],
        ['Billed to', account, false, true],
        ['Tax ID', facility?.tax_id ?? '', true, true],
      ]) +
      `<h3 class="section">Charges</h3>${groupHtml}
       <div class="totals">
         <div class="row"><span>Subtotal</span><span>${escapeHtml(ugx(inv.subtotal))}</span></div>` +
      (inv.discount
        ? `<div class="row"><span>Discount${inv.discount_reason ? ` <span class="text-muted-foreground">(${escapeHtml(inv.discount_reason)})</span>` : ''}</span><span>−${escapeHtml(ugx(inv.discount))}</span></div>`
        : '') +
      `<div class="row grand"><span>Total</span><span>${escapeHtml(ugx(inv.total))}</span></div>
         <div class="row"><span>Paid</span><span>${escapeHtml(ugx(detail.paid_total))}</span></div>
         <div class="row" style="font-weight:800;"><span>Balance due</span><span>${escapeHtml(ugx(detail.balance))}</span></div>
       </div>` +
      `<div class="footer"><span>${escapeHtml(facility?.receipt_footer?.trim() ? facility.receipt_footer : 'Thank you.')}</span></div>`;
    printTitle = `${docLabel} ${inv.invoice_number}`;
    printBody = body;
    printWatermark = inv.status === 'PAID' ? '' : inv.status.replace('_', ' ');
    printFacility = facility;
    printOpen = true;
  }

  async function confirmVoidPayment() {
    if (!detail || !voidingId || !voidReason.trim()) return;
    try {
      await voidPayment(detail.invoice.id, voidingId, voidReason.trim());
      showToast('Payment voided — invoice reopened by that amount');
      voidingId = '';
      voidReason = '';
      await qc.invalidateQueries({ queryKey: ['invoice-detail', detail.invoice.id] });
      await load();
    } catch (e) {
      showToast(e instanceof Error ? e.message : 'Could not void payment', 'err');
    }
  }

  async function postUnchargedCharge(item: UnchargedCharge) {
    const key = `${item.kind}:${item.ref_id}`;
    if (postingRef) return;
    postingRef = key;
    try {
      const posted = await postUncharged(item.kind, item.ref_id);
      showToast(`Posted ${item.ref_number} to ${posted.invoice.invoice_number}`);
      await load();
      // Land on the invoice so collecting its new balance is the next step.
      openInvoice(posted.invoice.id);
    } catch (e) {
      showToast(e instanceof Error ? e.message : 'Could not post charge', 'err');
    } finally {
      postingRef = '';
    }
  }

  async function submitDiscount() {
    if (!detail || savingDiscount) return;
    savingDiscount = true;
    try {
      const updated = await applyInvoiceDiscount(detail.invoice.id, {
        amount: Number(discount.amount),
        reason: discount.reason,
      });
      qc.setQueryData<InvoiceDetail>(['invoice-detail', updated.invoice.id], updated);
      showToast('Discount applied');
      discount = { amount: '', reason: '' };
      await load();
    } catch (e) {
      showToast(e instanceof Error ? e.message : 'Discount failed', 'err');
    } finally {
      savingDiscount = false;
    }
  }

  async function applyAssign() {
    if (!detail) return;
    try {
      const updated = await assignInvoiceAccount(detail.invoice.id, assignAccountId || null);
      qc.setQueryData<InvoiceDetail>(['invoice-detail', updated.invoice.id], updated);
      showToast('Invoice assigned to account');
      await load();
    } catch (e) {
      showToast(e instanceof Error ? e.message : 'Assign failed', 'err');
    }
  }

  async function applyDueDate() {
    if (!detail) return;
    try {
      const updated = await setInvoiceDueDate(detail.invoice.id, dueDate || null);
      qc.setQueryData<InvoiceDetail>(['invoice-detail', updated.invoice.id], updated);
      showToast('Due date saved');
      await load();
    } catch (e) {
      showToast(e instanceof Error ? e.message : 'Save failed', 'err');
    }
  }
</script>

<p class="text-muted-foreground mb-4 text-sm">
  {billingMode === 'per_service'
    ? 'Bills open automatically at check-in. Collect each step here as the patient moves through departments.'
    : 'Bills open automatically with the visit. Collect the balance here at checkout.'}
</p>

{#snippet collectPanel()}
  {#if !detail}
  <Card class="gap-0 p-4" bind:ref={listEl}>
    {#if uncharged.length}
      <section class="card mb-4 border-warning">
        <h3 class="mb-1 flex items-center gap-1.5 font-semibold">
          <TriangleAlert size={15} class="text-warning" aria-hidden="true" /> Uncharged items ({uncharged.length})
        </h3>
        <p class="text-muted-foreground mb-2 text-sm">Verified labs / dispensed medicines never reached an invoice (usually because it was already paid). Post each to reopen its balance.</p>
        <ul class="space-y-1.5 text-sm">
          {#each uncharged as u (u.kind + u.ref_id)}
            <li class="flex flex-wrap items-center gap-2">
              <span class="font-medium">{u.kind === 'lab_order' ? 'Lab order' : 'Dispensing'} {u.ref_number}</span>
              <span class="text-muted-foreground">{u.patient_name}</span>
              <span class="font-mono">{ugx(u.amount)}</span>
              <Button variant="secondary" class="ml-auto min-h-8" disabled={(postingRef === `${u.kind}:${u.ref_id}`) || (!!postingRef)} onclick={() => postUnchargedCharge(u)} aria-busy={postingRef === `${u.kind}:${u.ref_id}` || undefined}>{#if postingRef === `${u.kind}:${u.ref_id}`}<LoaderCircle class="animate-spin" />{/if}
                Post charge
              </Button>
            </li>
          {/each}
        </ul>
      </section>
    {/if}
    <div class="mb-3 flex flex-wrap items-center gap-2">
      <h3 class="font-semibold">Invoices</h3>
      <span class="text-muted-foreground text-sm">{filteredInvoices.length} shown</span>
      <div class="relative ml-auto flex w-full items-center sm:w-64">
        <Input bind:ref={searchRef} bind:value={invoiceSearch} class="min-h-8 pr-8" placeholder="Search patient or invoice no…" aria-label="Search invoices" />
        {#if invoiceSearch}
          <button type="button" class="absolute right-1 flex h-7 w-7 items-center justify-center rounded-md text-muted-foreground hover:bg-accent hover:text-foreground" aria-label="Clear invoice search" title="Clear invoice search" onclick={() => { invoiceSearch = ''; searchRef?.focus(); }}>
            <X size={14} aria-hidden="true" />
          </button>
        {/if}
      </div>
    </div>
    <div class="mb-3">
      <ToggleGroup.Root
        type="single"
        value={statusFilter === '' ? '__all__' : statusFilter}
        onValueChange={(v) => {
          statusFilter = v === '__all__' ? '' : v;
        }}
        aria-label="Invoice status filter"
        class="flex flex-wrap gap-2"
      >
        {#each [
          { value: 'OPEN', label: 'To collect' },
          { value: 'PAID', label: 'Paid' },
          { value: '', label: 'All' },
        ] as opt (opt.value)}
          <ToggleGroup.Item value={opt.value === '' ? '__all__' : opt.value}>{opt.label}</ToggleGroup.Item>
        {/each}
      </ToggleGroup.Root>
    </div>
    <div class="table-wrap">
    <Table>
      <TableHeader><TableRow><TableHead>Patient</TableHead><TableHead>Status</TableHead><TableHead>Total</TableHead><TableHead>Balance</TableHead><TableHead>Due</TableHead></TableRow></TableHeader>
      <TableBody>
        {#each filteredInvoices as inv (inv.id)}
          <TableRow class="cursor-pointer" onclick={() => openInvoice(inv.id)}>
            <TableCell>
              <span class="font-semibold" title={inv.invoice_number}>{inv.patient_name}</span>
              <span class="text-muted-foreground block font-mono text-xs">{inv.invoice_number}</span>
            </TableCell>
            <TableCell><Badge variant={badgeVariant(inv.status)}>{inv.status}</Badge></TableCell>
            <TableCell>{ugx(inv.total)}{#if inv.discount}<br /><span class="text-muted-foreground text-xs">incl. −{ugx(inv.discount)} discount</span>{/if}</TableCell>
            <TableCell>{#if inv.balance > 0}<strong>{ugx(inv.balance)}</strong>{#if inv.next_due_label}<br /><span class="text-muted-foreground text-xs">next: {inv.next_due_label}{inv.next_due_amount ? ` · ${ugx(inv.next_due_amount)}` : ''}</span>{/if}{:else}<span class="text-muted-foreground">0</span>{/if}</TableCell>
            <TableCell>{#if inv.due_date}<span class={inv.balance > 0 && inv.due_date < todayISO ? 'font-semibold text-danger' : ''}>{inv.due_date}{#if inv.balance > 0 && inv.due_date < todayISO} · overdue{/if}</span>{/if}{#if inv.billing_account_id}<br /><span class="text-muted-foreground text-xs">on account</span>{/if}</TableCell>
          </TableRow>
        {/each}
        {#if !filteredInvoices.length}<TableRow><TableCell colspan={5} class="text-muted-foreground">{invoices.length ? 'No invoices match your search.' : 'No invoices here.'}</TableCell></TableRow>{/if}
      </TableBody>
    </Table>
    </div>
  </Card>
  {/if}

  {#if detail}
    <Card class="gap-0 p-4 scroll-mt-2" bind:ref={detailEl}>
      <div class="sticky top-0 z-10 -mx-4 -mt-4 mb-3 flex flex-wrap items-center gap-2 border-b border-border bg-card px-4 pt-4 pb-3">
        <Button variant="secondary" class="min-h-8" onclick={backToInvoices}><ArrowLeft size={14} aria-hidden="true" /> To collect</Button>
        <div class="min-w-0 flex-1">
          <h3 class="font-semibold">
            {detailPatient ? `${detailPatient.first_name} ${detailPatient.last_name} ` : ''}
            <span class="text-muted-foreground text-sm font-normal">{detail.invoice.invoice_number}</span>
          </h3>
          <p class="text-muted-foreground text-sm">
            {detail.invoice.status} · Total {ugx(detail.invoice.total)} · Paid {ugx(detail.paid_total)} ·
            <strong>Balance {ugx(detail.balance)}</strong>
          </p>
        </div>
        <Button variant="secondary" class="min-h-8" onclick={() => void printInvoice()}><Printer size={14} aria-hidden="true" /> Print</Button>
      </div>

      {#if detail.invoice.status !== 'PAID'}
        {#if nextDueStep}
          <p class="mt-3 text-sm" role="status">
            Next due: <strong>{nextDueStep.label}</strong> — <strong>{ugx(nextDueStep.due)}</strong> due{#if nextDueStep.due < nextDueStep.total} <span class="text-muted-foreground">(step total {ugx(nextDueStep.total)})</span>{/if}{#if balanceDue > nextDueStep.due}<span class="text-muted-foreground"> · full balance {ugx(balanceDue)}</span>{/if}
          </p>
        {/if}
        <form id="bi-payment-form" class="mt-3 space-y-3" onsubmit={submitPayment}>
          <div>
            <Label>Method</Label>
            <ToggleGroup.Root
              type="single"
              value={payment.payment_method}
              onValueChange={(v) => {
                if (v) payment.payment_method = v;
              }}
              aria-label="Method"
              class="flex flex-wrap gap-2"
            >
              {#each [
                { value: 'CASH', label: 'Cash' },
                { value: 'MTN_MOMO', label: 'MTN MoMo' },
                { value: 'AIRTEL_MONEY', label: 'Airtel Money' },
                { value: 'BANK', label: 'Bank' },
                { value: 'CARD', label: 'Card' },
              ] as opt (opt.value)}
                <ToggleGroup.Item value={opt.value}>{opt.label}</ToggleGroup.Item>
              {/each}
            </ToggleGroup.Root>
          </div>
          <div class="grid grid-cols-1 gap-2 @md:grid-cols-2">
            <Field label="Amount UGX" forId="bi-amount-ugx" required><Input id="bi-amount-ugx" class="min-h-8 text-right font-mono" type="text" inputmode="numeric" required bind:value={payment.amount} onfocus={(e) => e.currentTarget.select()} /></Field>
            {#if payment.payment_method !== 'CASH'}
              <Field label="Reference" forId="bi-reference" required hint={REF_HINTS[payment.payment_method]}><Input id="bi-reference" class="min-h-8" required bind:value={payment.reference_number} /></Field>
            {/if}
          </div>
          {#if billingMode === 'per_service' && balanceDue > 0}
            <div class="flex flex-wrap gap-2">
              <Button variant="secondary" type="button" class="min-h-8" aria-pressed={tendered === nextStepDue} onclick={() => (payment.amount = String(nextStepDue))}>{nextDueStep ? `${nextDueStep.label} due` : 'Step due'} {ugx(nextStepDue)}</Button>
              {#if nextStepDue !== balanceDue}
                <Button variant="secondary" type="button" class="min-h-8" aria-pressed={tendered === balanceDue} onclick={() => (payment.amount = String(balanceDue))}>Full balance {ugx(balanceDue)}</Button>
              {/if}
            </div>
          {/if}
          {#if tendered > 0}
            <p class="text-sm" aria-live="polite">
              {#if changeDue > 0 && payment.payment_method === 'CASH'}
                Covers the balance in full — change to return: <strong>{ugx(changeDue)}</strong>
              {:else if overpaidElectronic}
                <span class="text-destructive font-semibold">Amount is above the balance of {ugx(balanceDue)}.</span>
                <span class="text-muted-foreground">{methodLabel(payment.payment_method)} must match the balance exactly — use Cash if change is needed.</span>
              {:else if balanceAfter > 0}
                <span class="text-muted-foreground">Balance after payment: {ugx(balanceAfter)}</span>
              {:else}
                <span class="text-muted-foreground">Covers the balance in full</span>
              {/if}
            </p>
          {/if}
        </form>
        <div class="sticky bottom-0 z-10 -mx-4 mt-3 flex flex-wrap items-center gap-2 border-t border-border bg-card px-4 py-3">
          <span class="text-sm"><strong>Balance {ugx(balanceDue)}</strong>{#if nextDueStep}<span class="text-muted-foreground"> · next: {nextDueStep.label}</span>{/if}{#if billingMode === 'per_service'}<span class="text-muted-foreground"> · collecting step by step</span>{/if}</span>
          <Button variant="default" class="ml-auto min-h-8" type="submit" form="bi-payment-form" disabled={(savingPayment) || (overpaidElectronic)} aria-busy={savingPayment || undefined}>{#if savingPayment}<LoaderCircle class="animate-spin" />{/if}<Wallet size={14} aria-hidden="true" /> {savingPayment ? 'Recording…' : billingMode === 'per_service' ? 'Collect payment' : 'Complete checkout'}</Button>
        </div>

        <details class="mt-3 rounded-lg border border-border">
          <summary class="cursor-pointer px-3 py-2 text-sm font-semibold">More actions <span class="text-muted-foreground font-normal">(discount, account, due date)</span></summary>
          <div class="space-y-4 border-t border-border p-3">
            <form class="grid grid-cols-1 @sm:grid-cols-2 gap-2" onsubmit={(e) => { e.preventDefault(); void submitDiscount(); }}>
              <Field label="Discount UGX" forId="bi-discount-ugx" required><Input id="bi-discount-ugx" type="text" inputmode="numeric" required bind:value={discount.amount} /></Field>
              <Field label="Reason" forId="bi-reason" required hint="Required for audit — e.g. staff waiver, billing correction"><Input id="bi-reason" required bind:value={discount.reason} /></Field>
              <div class="flex flex-wrap items-center gap-2">
                <Button variant="secondary" type="submit" disabled={savingDiscount} aria-busy={savingDiscount || undefined}>{#if savingDiscount}<LoaderCircle class="animate-spin" />{/if}Apply discount</Button>
                <Button type="button" variant="ghost" disabled={detail.balance <= 0} onclick={() => (discount = { amount: String(detail.invoice.discount + detail.balance), reason: 'Free clinic camp waiver' })}>Waive full bill (Free camp)</Button>
              </div>
            </form>
            <div class="grid grid-cols-1 @sm:grid-cols-2 gap-2 border-t border-border pt-3">
              <Field label="Assign to account" hint="Pick an account, then Save assignment">
                <CommandPicker
                  options={accountOptions}
                  bind:value={assignAccountId}
                  allowEmpty
                  inputId="bi-assign-account"
                  placeholder="Search account…"
                  ariaLabel="Assign to account"
                  emptyText="No accounts match your search."
                />
              </Field>
              <div class="flex items-end"><Button variant="secondary" class="min-h-8" onclick={() => void applyAssign()}>Save assignment</Button></div>
              <Field label="Due date"><DatePicker bind:value={dueDate} label="Due date" /></Field>
              <div class="flex items-end"><Button variant="secondary" class="min-h-8" onclick={() => void applyDueDate()}>Set due date</Button></div>
            </div>
          </div>
        </details>
      {:else}
        <div class="sticky bottom-0 z-10 -mx-4 mt-3 flex flex-wrap items-center gap-2 border-t border-border bg-card px-4 py-3">
          <span class="text-sm"><strong>Paid in full ✓</strong></span>
          <Button variant="default" class="ml-auto min-h-8" onclick={() => void printInvoice()}><Printer size={14} aria-hidden="true" /> Print receipt</Button>
        </div>
      {/if}

      <details class="mt-3 rounded-lg border border-border">
        <summary class="cursor-pointer px-3 py-2 text-sm font-semibold">Charges &amp; payments <span class="text-muted-foreground font-normal">({steps.length} charge step{steps.length === 1 ? '' : 's'})</span></summary>
        <div class="border-t border-border p-3">
          <p class="mb-1 block text-[11px] font-semibold uppercase tracking-[0.04em] text-muted-foreground mt-2">Charges</p>
          <div class="space-y-2">
            {#each steps as step, i (step.key)}
              {@const covered = detail.paid_total + detail.invoice.discount}
              {@const cumBefore = steps.slice(0, i).reduce((sum, x) => sum + x.total, 0)}
              {@const stepDone = covered >= cumBefore + step.total}
              {@const stepPart = !stepDone && covered > cumBefore}
              <div class="rounded-lg border border-border p-2">
                <div class="flex flex-wrap items-center gap-2">
                  <span class="font-semibold">{step.label}</span>
                  <span class="font-mono">{ugx(step.total)}</span>
                  <Badge variant={stepDone ? 'success' : stepPart ? 'warning' : 'outline'}>{stepDone ? 'Paid' : stepPart ? `Part paid — due ${ugx(Math.max(0, cumBefore + step.total - covered))}` : 'Due at cashier'}</Badge>
                </div>
                <ul class="text-muted-foreground mt-1 space-y-0.5 text-sm">
                  {#each step.items as it (it.id)}
                    <li class="flex flex-wrap items-center gap-2">
                      <span class="min-w-0 flex-1">{it.description}{#if it.item_type === 'LABORATORY' && it.reference_id && detail.invoice.status !== 'PAID'} <Button class="min-h-8" variant="ghost" onclick={() => { cancelLabRef = cancelLabRef === it.reference_id ? '' : it.reference_id!; }}>Cancel charge</Button>{/if}</span>
                      <span class="font-mono text-xs">{it.quantity} × {ugx(it.unit_price)}</span>
                      <span class="font-mono">{ugx(it.total)}</span>
                    </li>
                  {/each}
                </ul>
              </div>
            {/each}
          </div>

          {#if cancelLabRef}
            <div class="mt-2 flex flex-wrap items-center gap-2 rounded-lg border border-destructive/50 bg-accent p-2 text-sm">
              <span>Cancel this pending lab charge? Only before the sample is received; if already collected, void the payment first.</span>
              <Button size="sm" variant="destructive" onclick={() => void confirmCancelLabCharge()} disabled={cancellingLab} aria-busy={cancellingLab || undefined}>{#if cancellingLab}<LoaderCircle class="animate-spin" />{/if}Confirm cancel</Button>
              <Button size="sm" variant="ghost" onclick={() => (cancelLabRef = '')}>Keep charge</Button>
            </div>
          {/if}

          {#if detail.payments.length}
            <p class="mb-1 block text-[11px] font-semibold uppercase tracking-[0.04em] text-muted-foreground mt-3">Payments</p>
            <ul class="space-y-1 text-sm">
              {#each detail.payments as p (p.id)}
                <li class="flex flex-wrap items-center gap-2">
                  <span class={`font-mono text-xs ${p.voided_at ? 'text-destructive line-through' : 'text-muted-foreground'}`}>{p.receipt_number}</span>
                  <span class={p.voided_at ? 'text-danger' : ''}>{ugx(p.amount)}</span>
                  <span class="text-muted-foreground">{methodLabel(p.payment_method)}{p.reference_number ? ` · ${p.reference_number}` : ''}</span>
                  {#if p.voided_at}
                    <span class="text-destructive">Voided{p.void_reason ? ` · ${p.void_reason}` : ''}</span>
                  {:else}
                    <Button size="sm" variant="ghost" class="ml-auto" onclick={() => { voidingId = voidingId === p.id ? '' : p.id; voidReason = ''; }}>Void</Button>
                  {/if}
                </li>
                {#if voidingId === p.id}
                  <li class="flex flex-wrap items-center gap-2 rounded-lg border border-destructive/50 bg-accent p-2">
                    <Input class="min-w-48 flex-1" placeholder="Reason for voiding (required)" aria-label="Void reason" bind:value={voidReason} />
                    <Button size="sm" variant="destructive" disabled={!voidReason.trim()} onclick={() => confirmVoidPayment()}>Confirm void</Button>
                    <Button size="sm" variant="ghost" onclick={() => (voidingId = '')}>Cancel</Button>
                  </li>
                {/if}
              {/each}
            </ul>
          {/if}
        </div>
      </details>
    </Card>
  {/if}
{/snippet}

{#snippet transactionsPanel()}
  <Card class="gap-0 p-4">
    <div class="mb-3 flex flex-wrap items-center gap-2">
      <h3 class="font-semibold">Transactions</h3>
      <span class="text-muted-foreground text-sm">{txPayments.length} shown</span>
      <span class="ml-auto">
        <ToggleGroup.Root
          type="single"
          value={txRange}
          onValueChange={(v) => {
            if (v) txRange = v;
          }}
          aria-label="Transaction date range"
          class="flex flex-wrap gap-2"
        >
          {#each [
            { value: 'today', label: 'Today' },
            { value: 'yesterday', label: 'Yesterday' },
            { value: '7days', label: 'Last 7 days' },
            { value: 'all', label: 'All time' },
          ] as opt (opt.value)}
            <ToggleGroup.Item value={opt.value}>{opt.label}</ToggleGroup.Item>
          {/each}
        </ToggleGroup.Root>
      </span>
    </div>
    <div class="mb-3 flex flex-wrap items-center gap-2">
      <Input class="min-h-8 min-w-52 flex-1" type="text" placeholder="Search receipt, patient or invoice no…" aria-label="Search transactions" bind:value={txSearch} />
      <ToggleGroup.Root
        type="single"
        value={txMethod === '' ? '__all__' : txMethod}
        onValueChange={(v) => {
          txMethod = v === '__all__' ? '' : v;
        }}
        aria-label="Payment method filter"
        class="flex flex-wrap gap-2"
      >
        {#each [
          { value: '', label: 'All methods' },
          { value: 'CASH', label: 'Cash' },
          { value: 'MTN_MOMO', label: 'MTN MoMo' },
          { value: 'AIRTEL_MONEY', label: 'Airtel Money' },
          { value: 'BANK', label: 'Bank' },
          { value: 'CARD', label: 'Card' },
        ] as opt (opt.value)}
          <ToggleGroup.Item value={opt.value === '' ? '__all__' : opt.value}>{opt.label}</ToggleGroup.Item>
        {/each}
      </ToggleGroup.Root>
    </div>
    <div class="mb-3 flex flex-wrap items-center gap-2" role="status" aria-label="Totals for this view, voided payments excluded">
      {#each txTotals as t (t.method)}
        <span class="rounded-full border border-border px-3 py-1.5 text-sm"><strong>{methodLabel(t.method)}</strong> {ugx(t.total)} <span class="text-muted-foreground">· {t.count}</span></span>
      {/each}
      <span class="rounded-full border border-border bg-accent px-3 py-1.5 text-sm"><strong>All methods {ugx(txGrand)}</strong> <span class="text-muted-foreground">· {txCount} payment{txCount === 1 ? '' : 's'}</span></span>
      {#if txVoidedCount}<span class="text-sm font-semibold text-destructive">{txVoidedCount} voided excluded</span>{/if}
    </div>
    {#if txQuery.isLoading}
      <p class="text-muted-foreground py-6 text-center text-sm">Loading transactions…</p>
    {:else if !txPayments.length}
      <p class="text-muted-foreground py-6 text-center text-sm">No payments match this view.</p>
    {:else}
      <div class="table-wrap">
        <Table>
          <TableHeader><TableRow><TableHead>Receipt</TableHead><TableHead>Date</TableHead><TableHead>Patient</TableHead><TableHead>Invoice</TableHead><TableHead>Method</TableHead><TableHead class="text-right">Amount</TableHead><TableHead>Received by</TableHead></TableRow></TableHeader>
          <TableBody>
            {#each txPayments as p (p.id)}
              <TableRow class={p.voided_at ? 'text-danger' : ''}>
                <TableCell class="font-mono">{p.receipt_number}</TableCell>
                <TableCell class="whitespace-nowrap">{fmtDate(p.created_at)}</TableCell>
                <TableCell>
                  <span class={p.voided_at ? 'line-through' : 'font-semibold'}>{p.patient_name}</span>
                  <span class="text-muted-foreground block font-mono text-xs">{p.patient_number}</span>
                </TableCell>
                <TableCell><Button variant="secondary" type="button" class="min-h-8 px-2 font-mono text-xs" onclick={() => { billingTab = 'collect'; openInvoice(p.invoice_id); }}>{p.invoice_number}</Button></TableCell>
                <TableCell>
                  {methodLabel(p.payment_method)}{#if p.reference_number}<span class="text-muted-foreground block text-xs">{p.reference_number}</span>{/if}
                  {#if p.voided_at}<span class="block text-xs font-semibold">Voided{#if p.void_reason} · {p.void_reason}{/if}</span>{/if}
                </TableCell>
                <TableCell class="text-right font-mono font-semibold {p.voided_at ? 'line-through' : ''}">{ugx(p.amount)}</TableCell>
                <TableCell>{p.received_by_name ?? '—'}</TableCell>
              </TableRow>
            {/each}
          </TableBody>
        </Table>
      </div>
    {/if}
  </Card>
{/snippet}

<Tabs.Root bind:value={billingTab}>
  <Tabs.List variant="line" class="mb-5">
    <Tabs.Trigger value="collect">To collect</Tabs.Trigger>
    <Tabs.Trigger value="transactions">Transactions</Tabs.Trigger>
  </Tabs.List>
  <Tabs.Content value="collect">{@render collectPanel()}</Tabs.Content>
  <Tabs.Content value="transactions">{@render transactionsPanel()}</Tabs.Content>
</Tabs.Root>

<PrintPreview bind:open={printOpen} title={printTitle} bodyHtml={printBody} watermark={printWatermark} docKind="invoice" facility={printFacility} />


