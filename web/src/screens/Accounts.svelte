<script lang="ts">
  import {
    accountInvoices,
    accountSummary,
    createAccount,
    listAccounts,
    recordAccountPayment,
    ugx,
    uuid,
    type AccountSummary,
    type Invoice,
  } from '../lib/api';
  import { showToast, store } from '../lib/store.svelte';
  import Button from '../lib/components/ui/Button.svelte';
  import Field from '../lib/components/ui/Field.svelte';
  import { Wallet } from 'lucide-svelte';
  import Badge, { badgeVariant } from '../lib/components/ui/Badge.svelte';
  import Select from '../lib/components/ui/Select.svelte';

  let accounts = $state<AccountSummary[]>([]);
  let selected = $state<AccountSummary | null>(null);
  let invoices = $state<Invoice[]>([]);
  let form = $state({ name: '', account_type: 'COMPANY', contact_person: '', phone: '', payment_terms: 'NET', terms_days: '', notes: '' });
  let payment = $state({ amount: '', payment_method: 'BANK', reference_number: '' });

  async function load() {
    try {
      accounts = await listAccounts();
    } catch (e) {
      showToast(e instanceof Error ? e.message : 'Load failed', 'err');
    }
  }
  $effect(() => {
    void store.refreshTick;
    void load();
  });

  async function open(id: string) {
    try {
      selected = await accountSummary(id);
      invoices = await accountInvoices(id);
    } catch (e) {
      showToast(e instanceof Error ? e.message : 'Load failed', 'err');
    }
  }

  async function submit(ev: SubmitEvent) {
    ev.preventDefault();
    try {
      const created = await createAccount({
        name: form.name,
        account_type: form.account_type,
        contact_person: form.contact_person || null,
        phone: form.phone || null,
        payment_terms: form.payment_terms,
        terms_days: form.terms_days ? Number(form.terms_days) : null,
        notes: form.notes || null,
        active: true,
      });
      showToast(`Account ${created.account_number} created`);
      form = { name: '', account_type: 'COMPANY', contact_person: '', phone: '', payment_terms: 'NET', terms_days: '', notes: '' };
      await load();
      await open(created.id);
    } catch (e) {
      showToast(e instanceof Error ? e.message : 'Save failed', 'err');
    }
  }

  async function submitPayment(ev: SubmitEvent) {
    ev.preventDefault();
    if (!selected) return;
    try {
      await recordAccountPayment(selected.account.id, {
        amount: Number(payment.amount),
        payment_method: payment.payment_method,
        reference_number: payment.reference_number || null,
      }, uuid());
      showToast('Account payment recorded');
      payment = { amount: '', payment_method: 'BANK', reference_number: '' };
      await open(selected.account.id);
      await load();
    } catch (e) {
      showToast(e instanceof Error ? e.message : 'Payment failed', 'err');
    }
  }
</script>

<div class="grid gap-4 xl:grid-cols-2">
  <section class="card">
    <h3 class="mb-3 font-semibold">Company accounts</h3>
    <table class="tbl">
      <thead><tr><th>Account</th><th>Billed</th><th>Paid</th><th>Owed</th><th>Overdue</th></tr></thead>
      <tbody>
        {#each accounts as a (a.account.id)}
          <tr class="cursor-pointer" onclick={() => open(a.account.id)}>
            <td><span class="font-semibold">{a.account.account_number}</span><br />{a.account.name}</td>
            <td>{ugx(a.total_billed)}</td><td>{ugx(a.total_paid)}</td>
            <td>{ugx(a.balance_owed)}</td>
            <td>{#if a.overdue_count}<Badge variant="bad">{a.overdue_count}</Badge>{:else}0{/if}</td>
          </tr>
        {/each}
        {#if !accounts.length}<tr><td colspan="5" class="muted">No accounts yet.</td></tr>{/if}
      </tbody>
    </table>

    <form class="mt-4 border-t pt-3 border-border" onsubmit={submit}>
      <p class="label">New account</p>
      <div class="grid grid-cols-2 gap-2">
        <Field label="Name" forId="ac-name" required class="col-span-2"><input id="ac-name" class="input" required bind:value={form.name} /></Field>
        <Field label="Type">
          <Select ariaLabel="Type" bind:value={form.account_type} options={['COMPANY', 'INSURANCE', 'NGO', 'GOVERNMENT'].map((v) => ({ value: v, label: v }))} />
        </Field>
        <Field label="Terms days" forId="ac-terms-days"><input id="ac-terms-days" class="input" type="number" min="0" bind:value={form.terms_days} /></Field>
        <Field label="Contact person" forId="ac-contact-person"><input id="ac-contact-person" class="input" bind:value={form.contact_person} /></Field>
        <Field label="Phone" forId="ac-phone"><input id="ac-phone" class="input" bind:value={form.phone} /></Field>
        <Field label="Notes" forId="ac-notes" class="col-span-2"><input id="ac-notes" class="input" bind:value={form.notes} /></Field>
      </div>
      <Button variant="primary" type="submit" class="mt-2">Create account</Button>
    </form>
  </section>

  <section class="card h-fit">
    {#if selected}
      <h3 class="font-semibold">{selected.account.account_number} — {selected.account.name}</h3>
      <p class="muted text-sm">
        Billed {ugx(selected.total_billed)} · Paid {ugx(selected.total_paid)} ·
        <strong>Owed {ugx(selected.balance_owed)}</strong> · Unallocated credit {ugx(selected.unallocated_credit)} ·
        Open invoices {selected.open_invoice_count} · Overdue {selected.overdue_count}
      </p>
      {#if invoices.length}
        <table class="tbl mt-3">
          <thead><tr><th>Invoice</th><th>Status</th><th>Total</th><th>Due</th></tr></thead>
          <tbody>
            {#each invoices as inv (inv.id)}
              <tr><td>{inv.invoice_number}</td><td><Badge variant={badgeVariant(inv.status)}>{inv.status}</Badge></td><td>{ugx(inv.total)}</td><td>{inv.due_date ?? '—'}</td></tr>
            {/each}
          </tbody>
        </table>
      {/if}
      <form class="mt-4 grid grid-cols-3 gap-2" onsubmit={submitPayment}>
        <Field label="Amount UGX" forId="ac-amount-ugx" required><input id="ac-amount-ugx" class="input" type="number" min="1" required bind:value={payment.amount} /></Field>
        <Field label="Method">
          <Select ariaLabel="Method" bind:value={payment.payment_method} options={['BANK', 'CASH', 'MTN_MOMO', 'AIRTEL_MONEY', 'CHEQUE'].map((v) => ({ value: v, label: v }))} />
        </Field>
        <Field label="Reference" forId="ac-reference"><input id="ac-reference" class="input" bind:value={payment.reference_number} /></Field>
        <div class="col-span-3"><Button variant="primary" type="submit"><Wallet size={14} aria-hidden="true" /> Record account payment</Button></div>
      </form>
    {:else}
      <p class="muted">Select an account to see its statement.</p>
    {/if}
  </section>
</div>
