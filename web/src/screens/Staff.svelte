<script lang="ts">
  import {
    createStaff,
    listStaff,
    updateStaff,
    ugx,
    type StaffMember,
  } from '../lib/api';
  import { showToast } from '../lib/store.svelte';
  import { Plus, Settings as SettingsIcon, LoaderCircle } from '@lucide/svelte';
  import DatePicker from '../lib/components/ui/DatePicker.svelte';
  import * as Select from '../lib/components/ui/select/index.js';
  import { Button } from '../lib/components/ui/button/index.js';
  import Field from '../lib/components/ui/Field.svelte';
  import { badgeVariant } from '../lib/statusBadge.js';
import { Badge } from '../lib/components/ui/badge/index.js';
  import Dialog from '../lib/components/ui/Dialog.svelte';
  import { createQuery, keepPreviousData, useQueryClient } from '@tanstack/svelte-query';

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
  <section class="card">
    <div class="mb-3 flex gap-2">
      <input class="input" placeholder="Search staff…" bind:value={query} />
      <Button variant="secondary" onclick={startNew}><Plus size={14} aria-hidden="true" /> New</Button>
    </div>
    <div class="table-wrap">
    <table class="tbl">
      <thead><tr><th>Name</th><th>Job title</th><th>Status</th><th>Monthly gross</th><th></th></tr></thead>
      <tbody>
        {#each staff as s (s.id)}
          <tr>
            <td>{s.full_name}{#if s.phone}<br /><span class="muted">{s.phone}</span>{/if}</td>
            <td>{s.job_title}</td>
            <td><Badge variant={badgeVariant(s.status)}>{s.status}</Badge></td>
            <td>{ugx(s.monthly_gross_ugx)}</td>
            <td><Button variant="secondary" size="sm" onclick={() => startEdit(s)}><SettingsIcon size={13} aria-hidden="true" /> Edit</Button></td>
          </tr>
        {/each}
        {#if !staff.length}<tr><td colspan="5" class="muted">No staff found.</td></tr>{/if}
      </tbody>
    </table>
    </div>
  </section>

  {#snippet staffFooter(requestClose: () => void)}
    <div class="flex justify-end gap-2">
      <Button variant="secondary" type="button" onclick={() => requestClose()}>Cancel</Button>
      <Button type="submit" form="staff-form" variant="default" disabled={saving} aria-busy={saving || undefined}>{#if saving}<LoaderCircle class="animate-spin" />{/if}{saving ? 'Saving…' : editing ? 'Save changes' : 'Add staff'}</Button>
    </div>
  {/snippet}

  <Dialog bind:open={dialogOpen} placement="right" dirty={isDirty} title={editing ? 'Edit staff member' : 'Add staff member'} footer={staffFooter}>
    <form id="staff-form" onsubmit={submit}>
      <div class="space-y-2">
        <Field label="Full name" forId="sf-full-name" required><input id="sf-full-name" class="input" required bind:value={form.full_name} /></Field>
        <Field label="Job title" forId="sf-job-title" required><input id="sf-job-title" class="input" list="sf-job-title-list" required bind:value={form.job_title} placeholder="Nurse, Cook, Driver…" /></Field>
        <datalist id="sf-job-title-list">
          {#each ['Doctor', 'Clinical Officer', 'Nurse', 'Midwife', 'Pharmacist', 'Lab Technologist', 'Receptionist', 'Accounts', 'Cleaner', 'Cook', 'Driver'] as t (t)}<option value={t}></option>{/each}
        </datalist>
        <Field label="Phone" forId="sf-phone"><input id="sf-phone" class="input" bind:value={form.phone} /></Field>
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
        <Field label="Monthly gross UGX" forId="sf-monthly-gross"><input id="sf-monthly-gross" class="input" type="text" inputmode="numeric" bind:value={form.monthly_gross_ugx} /></Field>
      </div>
    </form>
  </Dialog>
</div>
