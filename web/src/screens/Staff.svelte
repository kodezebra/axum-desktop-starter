<script lang="ts">
  import { Card } from '../lib/components/ui/card/index.js';
  import { Table, TableHeader, TableBody, TableRow, TableHead, TableCell } from '../lib/components/ui/table/index.js';
  import {
    createStaff,
    listStaff,
    updateStaff,
    ugx,
    type StaffMember,
  } from '../lib/api';
  import { showToast } from '../lib/store.svelte';
  import { Plus, Settings as SettingsIcon, LoaderCircle, X } from '@lucide/svelte';
  import DatePicker from '../lib/components/ui/DatePicker.svelte';
  import * as Select from '../lib/components/ui/select/index.js';
  import { Button } from '../lib/components/ui/button/index.js';
  import Field from '../lib/components/ui/Field.svelte';
  import { badgeVariant } from '../lib/statusBadge.js';
import { Badge } from '../lib/components/ui/badge/index.js';
  import * as Dialog from '../lib/components/ui/dialog/index.js';
  import * as AlertDialog from '../lib/components/ui/alert-dialog/index.js';
  import { focusFirstField } from '../lib/utils.js';
  let discardOpen = $state(false);
  import { createQuery, keepPreviousData, useQueryClient } from '@tanstack/svelte-query';
  import { Input } from '../lib/components/ui/input/index.js';

  const qc = useQueryClient();
  let query = $state('');
  let editing = $state<StaffMember | null>(null);
  let saving = $state(false);
  const blankForm = () => ({ full_name: '', phone: '', job_title: '', status: 'ACTIVE', start_date: '', monthly_gross_ugx: '0' });
  let form = $state(blankForm());
  let dialogOpen = $state(false);
  let initialForm = $state(blankForm());
  const isDirty = $derived(JSON.stringify(form) !== JSON.stringify(initialForm));

  const staffQuery = createQuery(() => ({
    queryKey: ['staff', query],
    queryFn: () => listStaff(query),
    staleTime: 10_000,
    placeholderData: keepPreviousData,
  }));
  const staff = $derived(staffQuery.data ?? []);
  async function load() {
    await qc.invalidateQueries({ queryKey: ['staff'] });
  }

  function startNew() {
    editing = null;
    form = blankForm();
    initialForm = blankForm();
    dialogOpen = true;
  }
  function startEdit(s: StaffMember) {
    editing = s;
    form = {
      full_name: s.full_name,
      phone: s.phone ?? '',
      job_title: s.job_title,
      status: s.status,
      start_date: s.start_date ?? '',
      monthly_gross_ugx: String(s.monthly_gross_ugx),
    };
    initialForm = { ...form };
    dialogOpen = true;
  }

  async function submit(ev: SubmitEvent) {
    ev.preventDefault();
    const input = {
      full_name: form.full_name,
      phone: form.phone || null,
      job_title: form.job_title,
      status: form.status,
      start_date: form.start_date || null,
      monthly_gross_ugx: Number(form.monthly_gross_ugx),
    };
    saving = true;
    try {
      if (editing) {
        await updateStaff(editing.id, input);
        showToast('Staff member updated');
      } else {
        await createStaff(input);
        showToast('Staff member added');
      }
      editing = null;
      dialogOpen = false;
      await load();
    } catch (e) {
      showToast(e instanceof Error ? e.message : 'Save failed', 'err');
    } finally {
      saving = false;
    }
  }
</script>

<div>
  <Card class="gap-0 p-4">
    <div class="mb-3 flex gap-2">
      <Input placeholder="Search staff…" bind:value={query} />
      <Button variant="secondary" onclick={startNew}><Plus size={14} aria-hidden="true" /> New</Button>
    </div>
    <div class="table-wrap">
    <Table>
      <TableHeader><TableRow><TableHead>Name</TableHead><TableHead>Job title</TableHead><TableHead>Status</TableHead><TableHead>Monthly gross</TableHead><TableHead></TableHead></TableRow></TableHeader>
      <TableBody>
        {#each staff as s (s.id)}
          <TableRow>
            <TableCell>{s.full_name}{#if s.phone}<br /><span class="text-muted-foreground">{s.phone}</span>{/if}</TableCell>
            <TableCell>{s.job_title}</TableCell>
            <TableCell><Badge variant={badgeVariant(s.status)}>{s.status}</Badge></TableCell>
            <TableCell>{ugx(s.monthly_gross_ugx)}</TableCell>
            <TableCell><Button variant="secondary" size="sm" onclick={() => startEdit(s)}><SettingsIcon size={13} aria-hidden="true" /> Edit</Button></TableCell>
          </TableRow>
        {/each}
        {#if !staff.length}<TableRow><TableCell colspan={5} class="text-muted-foreground">No staff found.</TableCell></TableRow>{/if}
      </TableBody>
    </Table>
    </div>
  </Card>

  {#snippet staffFooter(requestClose: () => void)}
    <div class="flex justify-end gap-2">
      <Button variant="secondary" type="button" onclick={() => requestClose()}>Cancel</Button>
      <Button type="submit" form="staff-form" variant="default" disabled={saving} aria-busy={saving || undefined}>{#if saving}<LoaderCircle class="animate-spin" />{/if}{saving ? 'Saving…' : editing ? 'Save changes' : 'Add staff'}</Button>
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
            <Dialog.Title class="text-lg font-semibold">{editing ? 'Edit staff member' : 'Add staff member'}</Dialog.Title>
            <Dialog.Description class="sr-only">{editing ? 'Edit staff member' : 'Add staff member'}</Dialog.Description>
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
    <form id="staff-form" onsubmit={submit}>
      <div class="space-y-2">
        <Field label="Full name" forId="sf-full-name" required><Input id="sf-full-name" required bind:value={form.full_name} /></Field>
        <Field label="Job title" forId="sf-job-title" required><Input id="sf-job-title" list="sf-job-title-list" required bind:value={form.job_title} placeholder="Nurse, Cook, Driver…" /></Field>
        <datalist id="sf-job-title-list">
          {#each ['Doctor', 'Clinical Officer', 'Nurse', 'Midwife', 'Pharmacist', 'Lab Technologist', 'Receptionist', 'Accounts', 'Cleaner', 'Cook', 'Driver'] as t (t)}<option value={t}></option>{/each}
        </datalist>
        <Field label="Phone" forId="sf-phone"><Input id="sf-phone" bind:value={form.phone} /></Field>
        <div class="grid grid-cols-1 @sm:grid-cols-2 gap-2">
          <Field label="Status">
            <Select.Root type="single" bind:value={form.status}>
              <Select.Trigger aria-label="Status" class="w-full">
                <Select.Value placeholder="— select —" />
              </Select.Trigger>
              <Select.Portal>
                <Select.Content>
                  <Select.Group>
                    {#each ['ACTIVE', 'ON_LEAVE', 'INACTIVE'].map((v) => ({ value: v, label: v })) as opt (opt.value)}
                      <Select.Item value={opt.value} label={opt.label}>{opt.label}</Select.Item>
                    {/each}
                  </Select.Group>
                </Select.Content>
              </Select.Portal>
            </Select.Root>
          </Field>
          <Field label="Start date"><DatePicker bind:value={form.start_date} label="Start date" /></Field>
        </div>
        <Field label="Monthly gross UGX" forId="sf-monthly-gross"><Input id="sf-monthly-gross" type="text" inputmode="numeric" bind:value={form.monthly_gross_ugx} /></Field>
      </div>
    </form>
        </div>
        <div class="shrink-0 border-t border-border bg-card px-5 py-3">{@render staffFooter(() => { if (isDirty) discardOpen = true; else dialogOpen = false; })}</div>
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
</div>
