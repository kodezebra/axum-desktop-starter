<script lang="ts">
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
    type UnchargedCharge,
  } from '../lib/api';
  import CommandPicker, { type CommandOption } from '../lib/components/CommandPicker.svelte';
  import Button from '../lib/components/ui/Button.svelte';
  import Field from '../lib/components/ui/Field.svelte';
  import { showToast, store } from '../lib/store.svelte';
  import { Printer, TriangleAlert, Wallet } from 'lucide-svelte';
  import { escapeHtml, letterhead, loadFacility, metaStrip } from '../lib/printReport';
  import PrintPreview from '../lib/components/PrintPreview.svelte';
  import DatePicker from '../lib/components/ui/DatePicker.svelte';
  import Badge, { badgeVariant } from '../lib/components/ui/Badge.svelte';
  import Select from '../lib/components/ui/Select.svelte';
  import AlertDialog from '../lib/components/ui/AlertDialog.svelte';
  import SegmentedControl from '../lib/components/ui/SegmentedControl.svelte';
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
  let statusFilter = $state('');
  let payment = $state({ amount: '', payment_method: 'CASH', reference_number: '' });
  let savingPayment = $state(false);
  let paymentKey = $state(uuid());
  let discount = $state({ amount: '', reason: '' });
  let savingDiscount = $state(false);
  let discountConfirmOpen = $state(false);
  let showDiscount = $state(false);
  let showInvSettings = $state(false);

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

  // Step-by-step view of a bill: lines grouped by source record
  // (consultation / one lab order / one dispensing), in bill order.
  // Payments cover steps oldest-first, so coverage is cumulative.
  interface BillStep { key: string; label: string; total: number; ref: string | null; type: string }
  function billSteps(d: InvoiceDetail): BillStep[] {
    const out: BillStep[] = [];
    for (const it of d.items) {
      const key = it.reference_id ?? it.id;
      const last = out[out.length - 1];
      if (last && last.key === key) {
        last.total += it.total;
      } else {
        const label =
          it.item_type === 'CONSULTATION' ? 'Consultation'
          : it.item_type === 'LABORATORY' ? 'Lab test'
          : it.item_type === 'MEDICINE' ? 'Medicine'
          : it.description;
        out.push({ key, label, total: it.total, ref: it.reference_id, type: it.item_type });
      }
    }
    return out;
  }
  const steps = $derived(detail ? billSteps(detail) : []);
  // Amount still owed on the first not-fully-covered step.
  const nextStepDue = $derived.by(() => {
    if (!detail) return 0;
    let left = detail.paid_total + detail.invoice.discount;
    for (const s of steps) {
      if (left >= s.total) { left -= s.total; continue; }
      return Math.min(s.total - left, detail.balance);
    }
    return detail.balance;
  });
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
      showDiscount = false;
      showInvSettings = false;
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
    const itemRows = detail.items
      .map(
        (it) =>
          `<tr><td><strong>${escapeHtml(it.description)}</strong> <span class="muted">· ${escapeHtml(it.item_type)}</span></td><td class="num">${it.quantity}</td><td class="num">${escapeHtml(ugx(it.unit_price))}</td><td class="num">${escapeHtml(ugx(it.total))}</td></tr>`,
      )
      .join('');
    const paymentRows = detail.payments.filter((p) => !p.voided_at)
      .map(
        (p) =>
          `<tr><td>${escapeHtml(p.receipt_number)}</td><td>${escapeHtml(fmtDate(p.created_at))}</td><td>${escapeHtml(p.payment_method)}${p.reference_number ? ` · ${escapeHtml(p.reference_number)}` : ''}</td><td class="num">${escapeHtml(ugx(p.amount))}</td></tr>`,
      )
      .join('');
    const stamp =
      inv.status === 'PAID' ? `<span class="stamp">PAID</span>` : '';
    const docLabel = inv.status === 'PAID' ? 'Receipt' : 'Invoice';
    const body =
      letterhead(`${docLabel} ${inv.invoice_number}`, facility) +
      `<div style="display:flex;align-items:center;gap:16px;"><div class="doc-title" style="margin-bottom:2px;">${docLabel}</div><span style="margin-left:auto;">${stamp}</span></div>` +
      `<p class="doc-sub">${escapeHtml(inv.invoice_number)} · ${escapeHtml(inv.status.replace('_', ' '))}</p>` +
      metaStrip([
        ['Patient', patient ? `${patient.patient_number} — ${patient.first_name} ${patient.last_name}` : ''],
        ['Sex / DOB', patient ? `${patient.sex} · ${patient.date_of_birth ?? '—'}` : ''],
        ['Blood group', patient?.blood_group ?? ''],
        ['Issued', fmtDate(inv.created_at)],
        ['Due date', inv.due_date ?? ''],
        ['Billed to', account],
        ['Tax ID', facility?.tax_id ?? '', true],
      ]) +
      `<h3 class="section">Charges</h3>
       <table class="report"><thead><tr><th>Item</th><th class="num">Qty</th><th class="num">Unit</th><th class="num">Total</th></tr></thead><tbody>${itemRows}</tbody></table>
       <div class="totals">
         <div class="row"><span>Subtotal</span><span>${escapeHtml(ugx(inv.subtotal))}</span></div>` +
      (inv.discount
        ? `<div class="row"><span>Discount${inv.discount_reason ? ` <span class="muted">(${escapeHtml(inv.discount_reason)})</span>` : ''}</span><span>−${escapeHtml(ugx(inv.discount))}</span></div>`
        : '') +
      `<div class="row grand"><span>Total</span><span>${escapeHtml(ugx(inv.total))}</span></div>
         <div class="row"><span>Paid</span><span>${escapeHtml(ugx(detail.paid_total))}</span></div>
         <div class="row" style="font-weight:800;"><span>Balance due</span><span>${escapeHtml(ugx(detail.balance))}</span></div>
       </div>` +
      (detail.payments.some((p) => !p.voided_at)
        ? `<h3 class="section">Payments</h3>
       <table class="report"><thead><tr><th>Receipt</th><th>Date</th><th>Method</th><th class="num">Amount</th></tr></thead><tbody>${paymentRows}</tbody></table>`
        : '') +
      `<div class="footer"><span>${escapeHtml(facility?.receipt_footer?.trim() ? facility.receipt_footer : 'Thank you.')}</span><span>Printed ${escapeHtml(new Date().toLocaleString())} · ${escapeHtml(inv.invoice_number)}</span></div>`;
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
      if (detail && posted.invoice.id === detail.invoice.id) {
        await qc.invalidateQueries({ queryKey: ['invoice-detail', posted.invoice.id] });
      }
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
      showDiscount = false;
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

<div class="mb-4 flex flex-wrap items-end gap-3">
  <Field label="Filter">
    <Select ariaLabel="Filter" allowEmpty bind:value={statusFilter} options={[{ value: '', label: 'All' }, ...['UNPAID', 'PARTIALLY_PAID', 'PAID'].map((v) => ({ value: v, label: v }))]} />
  </Field>
  <p class="muted pb-1 text-sm">
    {billingMode === 'per_service'
      ? 'Bills open automatically at check-in. Collect each step here as the patient moves through departments.'
      : 'Bills open automatically with the visit. Collect the balance here at checkout.'}
  </p>
</div>

<div class="grid gap-4 @4xl:grid-cols-2">
  <section class="card">
    {#if uncharged.length}
      <section class="card mb-4 border-warning">
        <h3 class="mb-1 flex items-center gap-1.5 font-semibold">
          <TriangleAlert size={15} class="text-warning" aria-hidden="true" /> Uncharged items ({uncharged.length})
        </h3>
        <p class="muted mb-2 text-sm">Verified labs / dispensed medicines never reached an invoice (usually because it was already paid). Post each to reopen its balance.</p>
        <ul class="space-y-1.5 text-sm">
          {#each uncharged as u (u.kind + u.ref_id)}
            <li class="flex flex-wrap items-center gap-2">
              <span class="font-medium">{u.kind === 'lab_order' ? 'Lab order' : 'Dispensing'} {u.ref_number}</span>
              <span class="muted">{u.patient_name}</span>
              <span class="font-mono">{ugx(u.amount)}</span>
              <Button size="sm" class="ml-auto" loading={postingRef === `${u.kind}:${u.ref_id}`} disabled={!!postingRef} onclick={() => postUnchargedCharge(u)}>
                Post charge
              </Button>
            </li>
          {/each}
        </ul>
      </section>
    {/if}
    <h3 class="mb-3 font-semibold">Invoices</h3>
    <div class="table-wrap">
    <table class="tbl">
      <thead><tr><th>Patient</th><th>Status</th><th>Total</th><th>Balance</th><th>Due</th></tr></thead>
      <tbody>
        {#each invoices as inv (inv.id)}
          <tr class="cursor-pointer" onclick={() => openInvoice(inv.id)}>
            <td>
              <span class="font-semibold" title={inv.invoice_number}>{inv.patient_name}</span>
              <span class="muted block font-mono text-xs">{inv.invoice_number}</span>
            </td>
            <td><Badge variant={badgeVariant(inv.status)}>{inv.status}</Badge></td>
            <td>{ugx(inv.total)}{#if inv.discount}<br /><span class="muted text-xs">incl. −{ugx(inv.discount)} discount</span>{/if}</td>
            <td>{#if inv.balance > 0}<strong>{ugx(inv.balance)}</strong>{:else}<span class="muted">0</span>{/if}</td>
            <td>{inv.due_date ?? '—'}{#if inv.billing_account_id}<br /><span class="muted text-xs">on account</span>{/if}</td>
          </tr>
        {/each}
        {#if !invoices.length}<tr><td colspan="5" class="muted">No invoices.</td></tr>{/if}
      </tbody>
    </table>
    </div>
  </section>

  <section class="card h-fit">
    {#if detail}
      <div class="flex flex-wrap items-start gap-2">
        <div class="min-w-0 flex-1">
          <h3 class="font-semibold">
            {detailPatient ? `${detailPatient.first_name} ${detailPatient.last_name} ` : ''}
            <span class="muted text-sm font-normal">{detail.invoice.invoice_number}</span>
          </h3>
          <p class="muted text-sm">
            {detail.invoice.status} · Total {ugx(detail.invoice.total)} · Paid {ugx(detail.paid_total)} ·
            <strong>Balance {ugx(detail.balance)}</strong>
          </p>
        </div>
        <Button size="sm" onclick={() => void printInvoice()}><Printer size={13} aria-hidden="true" /> Print</Button>
      </div>

      <div class="table-wrap">
      <table class="tbl mt-3">
        <thead><tr><th>Item</th><th>Qty</th><th>Unit</th><th>Total</th></tr></thead>
        <tbody>
          {#each detail.items as it (it.id)}
            <tr><td>{it.description} <Badge>{it.item_type}</Badge>{#if it.item_type === 'LABORATORY' && it.reference_id && detail.invoice.status !== 'PAID'}<Button size="sm" variant="ghost" onclick={() => { cancelLabRef = cancelLabRef === it.reference_id ? '' : it.reference_id!; }}>Cancel charge</Button>{/if}</td><td>{it.quantity}</td><td>{ugx(it.unit_price)}</td><td>{ugx(it.total)}</td></tr>
          {/each}
        </tbody>
      </table>
      </div>

      {#if cancelLabRef}
        <div class="mt-2 flex flex-wrap items-center gap-2 rounded-lg border border-danger/50 bg-accent-soft p-2 text-sm">
          <span>Cancel this pending lab charge? Only before the sample is received; if already collected, void the payment first.</span>
          <Button size="sm" variant="danger" loading={cancellingLab} onclick={() => void confirmCancelLabCharge()}>Confirm cancel</Button>
          <Button size="sm" variant="ghost" onclick={() => (cancelLabRef = '')}>Keep charge</Button>
        </div>
      {/if}

      {#if steps.length > 1}
        <p class="label mt-3">Visit steps</p>
        <ul class="space-y-1 text-sm">
          {#each steps as step, i (step.key)}
            {@const covered = detail.paid_total + detail.invoice.discount}
            {@const cumBefore = steps.slice(0, i).reduce((sum, x) => sum + x.total, 0)}
            <li class="flex flex-wrap items-center gap-2">
              <span>{covered >= cumBefore + step.total ? '✓' : covered > cumBefore ? '◐' : '•'}</span>
              <span class="font-medium">{step.label}</span>
              <span class="font-mono">{ugx(step.total)}</span>
              <span class="muted">
                {covered >= cumBefore + step.total ? 'Paid' : covered > cumBefore ? `Part paid — due ${ugx(Math.max(0, cumBefore + step.total - covered))}` : 'Due at cashier'}
              </span>
            </li>
          {/each}
        </ul>
      {/if}

      {#if detail.payments.length}
        <p class="label mt-3">Payments</p>
        <ul class="space-y-1 text-sm">
          {#each detail.payments as p (p.id)}
            <li class="flex flex-wrap items-center gap-2">
              <span class={`font-mono text-xs ${p.voided_at ? 'text-danger line-through' : 'muted'}`}>{p.receipt_number}</span>
              <span class={p.voided_at ? 'text-danger' : ''}>{ugx(p.amount)}</span>
              <span class="muted">{p.payment_method}{p.reference_number ? ` · ${p.reference_number}` : ''}</span>
              {#if p.voided_at}
                <span class="text-danger">Voided{p.void_reason ? ` · ${p.void_reason}` : ''}</span>
              {:else}
                <Button size="sm" variant="ghost" class="ml-auto" onclick={() => { voidingId = voidingId === p.id ? '' : p.id; voidReason = ''; }}>Void</Button>
              {/if}
            </li>
            {#if voidingId === p.id}
              <li class="flex flex-wrap items-center gap-2 rounded-lg border border-danger/50 bg-accent-soft p-2">
                <input class="input min-w-48 flex-1" placeholder="Reason for voiding (required)" aria-label="Void reason" bind:value={voidReason} />
                <Button size="sm" variant="danger" disabled={!voidReason.trim()} onclick={() => confirmVoidPayment()}>Confirm void</Button>
                <Button size="sm" variant="ghost" onclick={() => (voidingId = '')}>Cancel</Button>
              </li>
            {/if}
          {/each}
        </ul>
      {/if}

      {#if detail.invoice.status !== 'PAID'}
        <form class="mt-4 grid grid-cols-1 @md:grid-cols-3 gap-2" onsubmit={submitPayment}>
          <Field label="Amount UGX" forId="bi-amount-ugx" required><input id="bi-amount-ugx" class="input" type="text" inputmode="numeric" required bind:value={payment.amount} /></Field>
          <Field label="Reference" forId="bi-reference" hint={REF_HINTS[payment.payment_method]}><input id="bi-reference" class="input" bind:value={payment.reference_number} /></Field>
          <div class="@md:col-span-3">
            <span class="label">Method</span>
            <SegmentedControl ariaLabel="Method" size="sm" bind:value={payment.payment_method} options={[
              { value: 'CASH', label: 'Cash' },
              { value: 'MTN_MOMO', label: 'MTN MoMo' },
              { value: 'AIRTEL_MONEY', label: 'Airtel Money' },
              { value: 'BANK', label: 'Bank' },
              { value: 'CARD', label: 'Card' },
            ]} />
          </div>
          {#if tendered > 0}
            <p class="@md:col-span-3 text-sm" aria-live="polite">
              {#if changeDue > 0 && payment.payment_method === 'CASH'}
                Covers the balance in full — change to return: <strong>{ugx(changeDue)}</strong>
              {:else if overpaidElectronic}
                <span class="text-danger font-semibold">Amount is above the balance of {ugx(balanceDue)}.</span>
                <span class="muted">{payment.payment_method} must match the balance exactly — use Cash if change is needed.</span>
              {:else if balanceAfter > 0}
                <span class="muted">Balance after payment: {ugx(balanceAfter)}</span>
              {:else}
                <span class="muted">Covers the balance in full</span>
              {/if}
            </p>
          {/if}
          {#if billingMode === 'per_service' && balanceDue > 0 && tendered !== balanceDue}
            <div class="@md:col-span-3">
              <Button variant="ghost" size="sm" onclick={() => (payment.amount = String(balanceDue))}>Pay full balance {ugx(balanceDue)} instead</Button>
            </div>
          {/if}
          <div class="@md:col-span-3"><Button variant="primary" type="submit" loading={savingPayment} disabled={overpaidElectronic}><Wallet size={14} aria-hidden="true" /> {savingPayment ? 'Recording…' : billingMode === 'per_service' ? 'Collect payment' : 'Complete checkout'}</Button></div>
        </form>

        <div class="mt-3 flex gap-2">
          <Button variant="ghost" size="sm" onclick={() => (showDiscount = !showDiscount)}>{showDiscount ? 'Hide discount' : 'Apply discount'}</Button>
          <Button variant="ghost" size="sm" onclick={() => (showInvSettings = !showInvSettings)}>{showInvSettings ? 'Hide invoice settings' : 'Invoice settings'}</Button>
        </div>

        {#if showDiscount}
        <form class="mt-3 grid grid-cols-1 @sm:grid-cols-2 gap-2" onsubmit={(e) => { e.preventDefault(); discountConfirmOpen = true; }}>
          <Field label="Discount UGX" forId="bi-discount-ugx" required><input id="bi-discount-ugx" class="input" type="text" inputmode="numeric" required bind:value={discount.amount} /></Field>
          <Field label="Reason" forId="bi-reason" required hint="Required for audit — e.g. staff waiver, billing correction"><input id="bi-reason" class="input" required bind:value={discount.reason} /></Field>
          <div><Button type="submit">Apply discount</Button></div>
        </form>
        {/if}

        {#if showInvSettings}
        <div class="mt-3 grid grid-cols-1 @sm:grid-cols-2 gap-2">
          <Field label="Assign to account" hint="Applies immediately">
            <CommandPicker
              options={accountOptions}
              bind:value={assignAccountId}
              allowEmpty
              inputId="bi-assign-account"
              placeholder="Search account…"
              ariaLabel="Assign to account"
              emptyText="No accounts match your search."
              onSelectOption={() => void applyAssign()}
            />
          </Field>
          <div class="flex items-end"><span class="muted text-xs">Applies on change</span></div>
          <Field label="Due date"><DatePicker bind:value={dueDate} label="Due date" /></Field>
          <div class="flex items-end"><Button onclick={applyDueDate}>Set due date</Button></div>
        </div>
        {/if}
      {/if}
    {:else}
      <p class="muted">Select an invoice, or generate one from an encounter above.</p>
    {/if}
  </section>
</div>

<PrintPreview bind:open={printOpen} title={printTitle} bodyHtml={printBody} watermark={printWatermark} docKind="invoice" facility={printFacility} />

{#if detail}
  <AlertDialog
    bind:open={discountConfirmOpen}
    title="Apply discount?"
    description={`Apply ${ugx(Number(discount.amount) || 0)} discount to ${detail.invoice.invoice_number}? Balance becomes ${ugx(Math.max(0, detail.balance - (Number(discount.amount) || 0)))}. Reason: ${discount.reason}`}
    confirmLabel="Apply discount"
    onConfirm={() => void submitDiscount()}
  />
{/if}
