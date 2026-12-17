<script lang="ts">
  import {
    applyInvoiceDiscount,
    assignInvoiceAccount,
    ensureInvoice,
    getInvoice,
    listAccounts,
    listInvoices,
    recordInvoicePayment,
    setInvoiceDueDate,
    ugx,
    uuid,
    type AccountSummary,
    type Invoice,
    type InvoiceDetail,
  } from '../lib/api';
  import PatientPicker from '../lib/components/PatientPicker.svelte';
  import EncounterPicker from '../lib/components/EncounterPicker.svelte';
  import { selectPatient, showToast, store } from '../lib/store.svelte';

  let invoices = $state<Invoice[]>([]);
  let detail = $state<InvoiceDetail | null>(null);
  let accounts = $state<AccountSummary[]>([]);
  let statusFilter = $state('');
  let payment = $state({ amount: '', payment_method: 'CASH', reference_number: '' });
  let discount = $state({ amount: '', reason: '' });
  let dueDate = $state('');
  let assignAccountId = $state('');

  async function load() {
    try {
      [invoices, accounts] = await Promise.all([listInvoices(statusFilter), listAccounts()]);
    } catch (e) {
      showToast(e instanceof Error ? e.message : 'Load failed', 'err');
    }
  }
  $effect(() => {
    void store.refreshTick;
    void load();
  });
  $effect(() => {
    void statusFilter;
    void load();
  });

  $effect(() => {
    const id = store.billingInvoiceId;
    if (id) void openInvoice(id);
  });

  async function openInvoice(id: string) {
    try {
      detail = await getInvoice(id);
    } catch (e) {
      showToast(e instanceof Error ? e.message : 'Load failed', 'err');
    }
  }

  async function generate() {
    if (!store.encounterId) return showToast('Pick an encounter first', 'err');
    try {
      const d = await ensureInvoice(store.encounterId, uuid());
      detail = d;
      showToast(`Invoice ${d.invoice.invoice_number} ready`);
      await load();
    } catch (e) {
      showToast(e instanceof Error ? e.message : 'Invoice failed', 'err');
    }
  }

  async function submitPayment(ev: SubmitEvent) {
    ev.preventDefault();
    if (!detail) return;
    try {
      await recordInvoicePayment(detail.invoice.id, {
        amount: Number(payment.amount),
        payment_method: payment.payment_method,
        reference_number: payment.reference_number || null,
      }, uuid());
      showToast('Payment recorded');
      payment = { amount: '', payment_method: 'CASH', reference_number: '' };
      detail = await getInvoice(detail.invoice.id);
      await load();
    } catch (e) {
      showToast(e instanceof Error ? e.message : 'Payment failed', 'err');
    }
  }

  async function submitDiscount(ev: SubmitEvent) {
    ev.preventDefault();
    if (!detail) return;
    try {
      detail = await applyInvoiceDiscount(detail.invoice.id, {
        amount: Number(discount.amount),
        reason: discount.reason || null,
      });
      showToast('Discount applied');
      await load();
    } catch (e) {
      showToast(e instanceof Error ? e.message : 'Discount failed', 'err');
    }
  }

  async function applyAssign() {
    if (!detail) return;
    try {
      detail = await assignInvoiceAccount(detail.invoice.id, assignAccountId || null);
      showToast('Invoice assigned to account');
      await load();
    } catch (e) {
      showToast(e instanceof Error ? e.message : 'Assign failed', 'err');
    }
  }

  async function applyDueDate() {
    if (!detail) return;
    try {
      detail = await setInvoiceDueDate(detail.invoice.id, dueDate || null);
      showToast('Due date saved');
      await load();
    } catch (e) {
      showToast(e instanceof Error ? e.message : 'Save failed', 'err');
    }
  }
</script>

<div class="mb-4 flex flex-wrap items-end gap-3">
  <PatientPicker label="Patient (for encounter invoices)" onselect={(p) => selectPatient(p)} />
  <EncounterPicker />
  <button class="btn btn-primary" onclick={generate}>Generate invoice from encounter</button>
  <label class="field">
    <span class="label">Filter</span>
    <select class="input" bind:value={statusFilter}>
      <option value="">All</option><option>UNPAID</option><option>PARTIALLY_PAID</option><option>PAID</option>
    </select>
  </label>
</div>

<div class="grid gap-4 xl:grid-cols-2">
  <section class="card">
    <h3 class="mb-3 font-semibold">Invoices</h3>
    <table class="tbl">
      <thead><tr><th>Number</th><th>Status</th><th>Total</th><th>Due</th></tr></thead>
      <tbody>
        {#each invoices as inv (inv.id)}
          <tr class="cursor-pointer" onclick={() => openInvoice(inv.id)}>
            <td class="font-semibold">{inv.invoice_number}</td>
            <td><span class="badge" class:badge-ok={inv.status === 'PAID'}>{inv.status}</span></td>
            <td>{ugx(inv.total)}{#if inv.discount}<br /><span class="muted text-xs">incl. −{ugx(inv.discount)} discount</span>{/if}</td>
            <td>{inv.due_date ?? '—'}{#if inv.billing_account_id}<br /><span class="muted text-xs">on account</span>{/if}</td>
          </tr>
        {/each}
        {#if !invoices.length}<tr><td colspan="4" class="muted">No invoices.</td></tr>{/if}
      </tbody>
    </table>
  </section>

  <section class="card h-fit">
    {#if detail}
      <h3 class="font-semibold">{detail.invoice.invoice_number}</h3>
      <p class="muted text-sm">
        {detail.invoice.status} · Total {ugx(detail.invoice.total)} · Paid {ugx(detail.paid_total)} ·
        <strong>Balance {ugx(detail.balance)}</strong>
      </p>

      <table class="tbl mt-3">
        <thead><tr><th>Item</th><th>Qty</th><th>Unit</th><th>Total</th></tr></thead>
        <tbody>
          {#each detail.items as it (it.id)}
            <tr><td>{it.description} <span class="badge">{it.item_type}</span></td><td>{it.quantity}</td><td>{ugx(it.unit_price)}</td><td>{ugx(it.total)}</td></tr>
          {/each}
        </tbody>
      </table>

      {#if detail.payments.length}
        <p class="label mt-3">Payments</p>
        <ul class="text-sm">
          {#each detail.payments as p (p.id)}
            <li>{p.receipt_number} · {ugx(p.amount)} · {p.payment_method}{p.reference_number ? ` · ${p.reference_number}` : ''}</li>
          {/each}
        </ul>
      {/if}

      {#if detail.invoice.status !== 'PAID'}
        <form class="mt-4 grid grid-cols-3 gap-2" onsubmit={submitPayment}>
          <label class="field"><span class="label">Amount UGX</span><input class="input" type="number" min="1" required bind:value={payment.amount} /></label>
          <label class="field"><span class="label">Method</span>
            <select class="input" bind:value={payment.payment_method}>
              <option>CASH</option><option>MTN_MOMO</option><option>AIRTEL_MONEY</option><option>BANK</option><option>CARD</option>
            </select>
          </label>
          <label class="field"><span class="label">Reference</span><input class="input" bind:value={payment.reference_number} /></label>
          <div class="col-span-3"><button class="btn btn-primary" type="submit">Record payment</button></div>
        </form>

        <form class="mt-3 grid grid-cols-2 gap-2" onsubmit={submitDiscount}>
          <label class="field"><span class="label">Discount UGX</span><input class="input" type="number" min="1" required bind:value={discount.amount} /></label>
          <label class="field"><span class="label">Reason</span><input class="input" bind:value={discount.reason} /></label>
          <div><button class="btn" type="submit">Apply discount</button></div>
        </form>

        <div class="mt-3 grid grid-cols-2 gap-2">
          <label class="field"><span class="label">Assign to account</span>
            <select class="input" bind:value={assignAccountId}>
              <option value="">— patient pays —</option>
              {#each accounts as a (a.account.id)}<option value={a.account.id}>{a.account.name}</option>{/each}
            </select>
          </label>
          <div class="flex items-end"><button class="btn" onclick={applyAssign}>Assign</button></div>
          <label class="field"><span class="label">Due date</span><input class="input" type="date" bind:value={dueDate} /></label>
          <div class="flex items-end"><button class="btn" onclick={applyDueDate}>Set due date</button></div>
        </div>
      {/if}
    {:else}
      <p class="muted">Select an invoice, or generate one from an encounter above.</p>
    {/if}
  </section>
</div>
