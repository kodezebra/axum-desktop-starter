<script lang="ts">
  import { Card } from '../lib/components/ui/card/index.js';
  import { Table, TableHeader, TableBody, TableRow, TableHead, TableCell } from '../lib/components/ui/table/index.js';
  import { Label } from '../lib/components/ui/label/index.js';
  import {
    accountInvoices,
    accountSummary,
    createAccount,
    listAccounts,
    recordAccountPayment,
    ugx,
    uuid,
    type AccountSummary,
  } from '../lib/api';
  import { showToast } from '../lib/store.svelte';
  import { Button } from '../lib/components/ui/button/index.js';
  import Field from '../lib/components/ui/Field.svelte';
  import { Plus, Wallet, LoaderCircle, X } from '@lucide/svelte';
  import { badgeVariant } from '../lib/statusBadge.js';
import { Badge } from '../lib/components/ui/badge/index.js';
  import * as Select from '../lib/components/ui/select/index.js';
  import * as Dialog from '../lib/components/ui/dialog/index.js';
  import * as AlertDialog from '../lib/components/ui/alert-dialog/index.js';
  import { focusFirstField } from '../lib/utils.js';
  let discardOpen = $state(false);
  import * as ToggleGroup from '../lib/components/ui/toggle-group/index.js';
  import { createQuery, useQueryClient } from '@tanstack/svelte-query';
  import { Input } from '../lib/components/ui/input/index.js';

  const qc = useQueryClient();
  const accountsQuery = createQuery(() => ({
    queryKey: ['accounts'],
    queryFn: () => listAccounts(),
    staleTime: 30_000,
  }));
  const accounts = $derived(accountsQuery.data ?? []);
  let selectedId = $state('');
  const selectedQuery = createQuery(() => ({
    queryKey: ['account-detail', selectedId],
    queryFn: () => accountSummary(selectedId),
    enabled: !!selectedId,
  }));
  const selected = $derived(selectedQuery.data ?? null);
  const invoicesQuery = createQuery(() => ({
    queryKey: ['account-invoices', selectedId],
    queryFn: () => accountInvoices(selectedId),
    enabled: !!selectedId,
  }));
  const invoices = $derived(invoicesQuery.data ?? []);
  const blankForm = () => ({ name: '', account_type: 'COMPANY', contact_person: '', phone: '', payment_terms: 'MONTH_END', terms_days: '', notes: '' });
  let form = $state(blankForm());
  let dialogOpen = $state(false);
  let initialForm = $state(blankForm());
  const isDirty = $derived(JSON.stringify(form) !== JSON.stringify(initialForm));
  let payment = $state({ amount: '', payment_method: 'BANK', reference_number: '' });
  let savingPayment = $state(false);
  let paymentKey = $state(uuid());

  const REF_HINTS: Record<string, string> = {
    BANK: 'Bank reference',
    CHEQUE: 'Cheque number',
    MTN_MOMO: 'MoMo transaction reference',
    AIRTEL_MONEY: 'Airtel Money transaction reference',
  };

  function openCreate() {
    form = blankForm();
    initialForm = blankForm();
    dialogOpen = true;
  }

  async function load() {
    await qc.invalidateQueries({ queryKey: ['accounts'] });
  }

  function open(id: string) {
    selectedId = id;
  }

  // Seed the payment draft when an account opens, and re-seed it
  // when the balance changes (after a payment the old code refetched
  // via open(), resetting the amount + idempotency key). A typed
  // amount is preserved across SSE refetches (dirty-draft rule);
  // the idempotency key still rotates with the balance.
  let paymentSeededFor = '';
  let paymentSeededAmount = '';
  $effect(() => {
    const s = selected;
    if (!s) return;
    const key = `${s.account.id}:${s.balance_owed}`;
    if (paymentSeededFor === key) return;
    paymentSeededFor = key;
    if (payment.amount === paymentSeededAmount) {
      payment = {
        amount: s.balance_owed > 0 ? String(Math.round(s.balance_owed)) : '',
        payment_method: 'BANK',
        reference_number: '',
      };
    }
    paymentSeededAmount = payment.amount;
    paymentKey = uuid();
  });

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
      showToast(`Account created for ${created.name}`);
      form = blankForm();
      initialForm = blankForm();
      dialogOpen = false;
      await load();
      open(created.id);
    } catch (e) {
      showToast(e instanceof Error ? e.message : 'Save failed', 'err');
    }
  }

  async function submitPayment(ev: SubmitEvent) {
    ev.preventDefault();
    if (!selected || savingPayment) return;
    savingPayment = true;
    const accountId = selected.account.id;
    try {
      await recordAccountPayment(accountId, {
        amount: Number(payment.amount),
        payment_method: payment.payment_method,
        reference_number: payment.reference_number || null,
      }, paymentKey);
      showToast('Account payment recorded');
      await Promise.all([
        qc.invalidateQueries({ queryKey: ['account-detail', accountId] }),
        qc.invalidateQueries({ queryKey: ['account-invoices', accountId] }),
      ]);
      await load();
    } catch (e) {
      showToast(e instanceof Error ? e.message : 'Payment failed', 'err');
    } finally {
      savingPayment = false;
    }
  }
</script>

<div class="grid gap-4 @4xl:grid-cols-2">
  <Card class="gap-0 p-4">
    <div class="mb-3 flex items-center gap-2">
      <h3 class="font-semibold">Company accounts</h3>
      <Button variant="secondary" class="ml-auto" onclick={openCreate}><Plus size={14} aria-hidden="true" /> New account</Button>
    </div>
    <div class="table-wrap">
    <Table>
      <TableHeader><TableRow><TableHead>Account</TableHead><TableHead>Billed</TableHead><TableHead>Paid</TableHead><TableHead>Owed</TableHead><TableHead>Overdue</TableHead></TableRow></TableHeader>
      <TableBody>
        {#each accounts as a (a.account.id)}
          <TableRow class="cursor-pointer" onclick={() => open(a.account.id)}>
            <TableCell><span class="font-semibold">{a.account.name}</span><br /><span class="text-muted-foreground font-mono text-xs">{a.account.account_number}</span></TableCell>
            <TableCell>{ugx(a.total_billed)}</TableCell><TableCell>{ugx(a.total_paid)}</TableCell>
            <TableCell>{ugx(a.balance_owed)}</TableCell>
            <TableCell>{#if a.overdue_count}<Badge variant="destructive">{a.overdue_count}</Badge>{:else}0{/if}</TableCell>
          </TableRow>
        {/each}
        {#if !accounts.length}<TableRow><TableCell colspan={5} class="text-muted-foreground">No accounts yet.</TableCell></TableRow>{/if}
      </TableBody>
    </Table>
    </div>

  </Card>

  <Card class="gap-0 p-4 h-fit">
    {#if selected}
      <h3 class="font-semibold">{selected.account.name} <span class="text-muted-foreground text-sm font-normal">{selected.account.account_number}</span></h3>
      <p class="text-muted-foreground text-sm">
        Billed {ugx(selected.total_billed)} · Paid {ugx(selected.total_paid)} ·
        <strong>Owed {ugx(selected.balance_owed)}</strong> · Unallocated credit {ugx(selected.unallocated_credit)} ·
        Open invoices {selected.open_invoice_count} · Overdue {selected.overdue_count}
      </p>
      {#if invoices.length}
        <div class="table-wrap">
        <Table class="mt-3">
          <TableHeader><TableRow><TableHead>Invoice</TableHead><TableHead>Status</TableHead><TableHead>Total</TableHead><TableHead>Due</TableHead></TableRow></TableHeader>
          <TableBody>
            {#each invoices as inv (inv.id)}
              <TableRow><TableCell class="font-mono text-xs">{inv.invoice_number}</TableCell><TableCell><Badge variant={badgeVariant(inv.status)}>{inv.status}</Badge></TableCell><TableCell>{ugx(inv.total)}</TableCell><TableCell>{inv.due_date ?? '—'}</TableCell></TableRow>
            {/each}
          </TableBody>
        </Table>
        </div>
      {/if}
      <form class="mt-4 grid grid-cols-1 @md:grid-cols-3 gap-2" onsubmit={submitPayment}>
        <Field label="Amount UGX" forId="ac-amount-ugx" required><Input id="ac-amount-ugx" type="text" inputmode="numeric" required bind:value={payment.amount} /></Field>
        <Field label="Reference" forId="ac-reference" hint={REF_HINTS[payment.payment_method]}><Input id="ac-reference" bind:value={payment.reference_number} /></Field>
        <div class="@md:col-span-3">
          <Label>Method</Label>
          <ToggleGroup.Root
            type="single"
            size="sm"
            value={payment.payment_method}
            onValueChange={(v) => {
              if (v) payment.payment_method = v;
            }}
            aria-label="Method"
            class="flex flex-wrap gap-2"
          >
            {#each [
              { value: 'BANK', label: 'Bank' },
              { value: 'CASH', label: 'Cash' },
              { value: 'MTN_MOMO', label: 'MTN MoMo' },
              { value: 'AIRTEL_MONEY', label: 'Airtel Money' },
              { value: 'CHEQUE', label: 'Cheque' },
            ] as opt (opt.value)}
              <ToggleGroup.Item value={opt.value}>{opt.label}</ToggleGroup.Item>
            {/each}
          </ToggleGroup.Root>
        </div>
        <div class="@md:col-span-3"><Button variant="default" type="submit" disabled={savingPayment} aria-busy={savingPayment || undefined}>{#if savingPayment}<LoaderCircle class="animate-spin" />{/if}<Wallet size={14} aria-hidden="true" /> {savingPayment ? 'Recording…' : 'Record account payment'}</Button></div>
      </form>
    {:else}
      <p class="text-muted-foreground">Select an account to see its statement.</p>
    {/if}
  </Card>
</div>

{#snippet accountFooter(requestClose: () => void)}
  <div class="flex justify-end gap-2">
    <Button variant="secondary" type="button" onclick={() => requestClose()}>Cancel</Button>
    <Button type="submit" form="account-form" variant="default">Create account</Button>
  </div>
{/snippet}

<Dialog.Root bind:open={dialogOpen}>
  <Dialog.Portal>
    <Dialog.Overlay class="bg-black/50" />
    <Dialog.Content
      showCloseButton={false}
      onOpenAutoFocus={focusFirstField}
      onInteractOutside={(e) => {
        if (isDirty) {
          e.preventDefault();
          discardOpen = true;
        }
      }}
      onEscapeKeydown={(e) => {
        if (isDirty) {
          e.preventDefault();
          discardOpen = true;
        }
      }}
      class="bg-card text-card-foreground gap-0 p-0 max-w-none sm:max-w-none top-auto inset-x-0 bottom-0 flex max-h-[88vh] translate-x-0 translate-y-0 flex-col rounded-t-xl border-t border-border shadow-xl sm:top-0 sm:left-auto sm:h-full sm:max-h-none sm:w-[min(92vw,600px)] sm:rounded-none sm:border-t-0 sm:border-l"
    >
      <div class="flex shrink-0 items-start gap-3 px-5 pt-5 pb-4">
        <div class="min-w-0 flex-1">
          <Dialog.Title class="text-lg font-semibold">New account</Dialog.Title>
          <Dialog.Description class="sr-only">New account</Dialog.Description>
        </div>
        <Button
          variant="ghost"
          size="icon-sm"
          class="shrink-0"
          aria-label="Close"
          onclick={() => {
            if (isDirty) discardOpen = true;
            else dialogOpen = false;
          }}><X size={16} /></Button
        >
      </div>
      <div class="min-h-0 flex-1 overflow-y-auto px-5 pb-5 @container">
  <form id="account-form" onsubmit={submit}>
    <div class="grid grid-cols-1 @sm:grid-cols-2 gap-2">
      <Field label="Name" forId="ac-name" required class="@sm:col-span-2"><Input id="ac-name" required bind:value={form.name} /></Field>
      <Field label="Type">
        <Select.Root type="single" bind:value={form.account_type}>
          <Select.Trigger aria-label="Type" class="w-full">
            <Select.Value placeholder="— select —" />
          </Select.Trigger>
          <Select.Portal>
            <Select.Content>
              <Select.Group>
                {#each ['COMPANY', 'INSURANCE', 'NGO', 'GOVERNMENT'].map((v) => ({ value: v, label: v })) as opt (opt.value)}
                  <Select.Item value={opt.value} label={opt.label}>{opt.label}</Select.Item>
                {/each}
              </Select.Group>
            </Select.Content>
          </Select.Portal>
        </Select.Root>
      </Field>
      <Field label="Payment terms">
        <Select.Root type="single" bind:value={form.payment_terms}>
          <Select.Trigger aria-label="Payment terms" class="w-full">
            <Select.Value placeholder="— select —" />
          </Select.Trigger>
          <Select.Portal>
            <Select.Content>
              <Select.Group>
                {#each [
                  { value: 'MONTH_END', label: 'Month end' },
                  { value: 'NET_15', label: 'Net 15 days' },
                  { value: 'NET_30', label: 'Net 30 days' },
                  { value: 'CUSTOM_DAYS', label: 'Custom days' },
                ] as opt (opt.value)}
                  <Select.Item value={opt.value} label={opt.label}>{opt.label}</Select.Item>
                {/each}
              </Select.Group>
            </Select.Content>
          </Select.Portal>
        </Select.Root>
      </Field>
      {#if form.payment_terms === 'CUSTOM_DAYS'}
        <Field label="Terms days" forId="ac-terms-days" required><Input id="ac-terms-days" type="text" inputmode="numeric" required bind:value={form.terms_days} /></Field>
      {/if}
      <Field label="Contact person" forId="ac-contact-person"><Input id="ac-contact-person" bind:value={form.contact_person} /></Field>
      <Field label="Phone" forId="ac-phone"><Input id="ac-phone" bind:value={form.phone} /></Field>
      <Field label="Notes" forId="ac-notes" class="@sm:col-span-2"><Input id="ac-notes" bind:value={form.notes} /></Field>
    </div>
  </form>
      </div>
      <div class="shrink-0 border-t border-border bg-card px-5 py-3">{@render accountFooter(() => { if (isDirty) discardOpen = true; else dialogOpen = false; })}</div>
    </Dialog.Content>
  </Dialog.Portal>
</Dialog.Root>

<AlertDialog.Root bind:open={discardOpen}>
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
            discardOpen = false;
            dialogOpen = false;
          }}>Discard changes</AlertDialog.Action
        >
      </AlertDialog.Footer>
    </AlertDialog.Content>
  </AlertDialog.Portal>
</AlertDialog.Root>
