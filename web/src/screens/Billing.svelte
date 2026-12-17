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
  import Button from '../lib/components/ui/Button.svelte';
  import Field from '../lib/components/ui/Field.svelte';
  import EncounterPicker from '../lib/components/EncounterPicker.svelte';
  import { selectPatient, showToast, store } from '../lib/store.svelte';
  import { Wallet } from 'lucide-svelte';
  import DatePicker from '../lib/components/ui/DatePicker.svelte';
  import Badge, { badgeVariant } from '../lib/components/ui/Badge.svelte';
  import Select from '../lib/components/ui/Select.svelte';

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
  <Button variant="primary" onclick={generate}>Generate invoice from encounter</Button>
  <Field label="Filter">
    <Select ariaLabel="Filter" allowEmpty bind:value={statusFilter} options={[{ value: '', label: 'All' }, ...['UNPAID', 'PARTIALLY_PAID', 'PAID'].map((v) => ({ value: v, label: v }))]} />
  </Field>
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
            <td><Badge variant={badgeVariant(inv.status)}>{inv.status}</Badge></td>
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
            <tr><td>{it.description} <Badge>{it.item_type}</Badge></td><td>{it.quantity}</td><td>{ugx(it.unit_price)}</td><td>{ugx(it.total)}</td></tr>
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
          <Field label="Amount UGX" forId="bi-amount-ugx" required><input id="bi-amount-ugx" class="input" type="number" min="1" required bind:value={payment.amount} /></Field>
          <Field label="Method">
            <Select ariaLabel="Method" bind:value={payment.payment_method} options={['CASH', 'MTN_MOMO', 'AIRTEL_MONEY', 'BANK', 'CARD'].map((v) => ({ value: v, label: v }))} />
          </Field>
          <Field label="Reference" forId="bi-reference"><input id="bi-reference" class="input" bind:value={payment.reference_number} /></Field>
          <div class="col-span-3"><Button variant="primary" type="submit"><Wallet size={14} aria-hidden="true" /> Record payment</Button></div>
        </form>

        <form class="mt-3 grid grid-cols-2 gap-2" onsubmit={submitDiscount}>
          <Field label="Discount UGX" forId="bi-discount-ugx" required><input id="bi-discount-ugx" class="input" type="number" min="1" required bind:value={discount.amount} /></Field>
          <Field label="Reason" forId="bi-reason"><input id="bi-reason" class="input" bind:value={discount.reason} /></Field>
          <div><Button type="submit">Apply discount</Button></div>
        </form>

        <div class="mt-3 grid grid-cols-2 gap-2">
          <Field label="Assign to account">
            <Select ariaLabel="Assign to account" allowEmpty bind:value={assignAccountId} options={[{ value: '', label: '— patient pays —' }, ...accounts.map((a) => ({ value: a.account.id, label: a.account.name }))]} />
          </Field>
          <div class="flex items-end"><Button onclick={applyAssign}>Assign</Button></div>
          <Field label="Due date"><DatePicker bind:value={dueDate} label="Due date" /></Field>
          <div class="flex items-end"><Button onclick={applyDueDate}>Set due date</Button></div>
        </div>
      {/if}
    {:else}
      <p class="muted">Select an invoice, or generate one from an encounter above.</p>
    {/if}
  </section>
</div>
