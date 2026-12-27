<script lang="ts">
  import {
    createAppUser,
    listAppUsers,
    listStaff,
    resetCredential,
    setUserActive,
    type AppUser,
    type StaffMember,
  } from '../lib/api';
  import { roleLabel, showToast } from '../lib/store.svelte';
  import { Button } from '../lib/components/ui/button/index.js';
  import Field from '../lib/components/ui/Field.svelte';
  import { Switch } from '../lib/components/ui/switch/index.js';
  import * as Select from '../lib/components/ui/select/index.js';
  import CommandPicker, { type CommandOption } from '../lib/components/CommandPicker.svelte';
  import Dialog from '../lib/components/ui/Dialog.svelte';
  import { Plus } from '@lucide/svelte';
  import { createQuery, useQueryClient } from '@tanstack/svelte-query';

  const ROLES = ['ADMIN', 'RECEPTION', 'CLINICIAN', 'NURSE', 'PHARMACY', 'BILLING', 'LABORATORY', 'NONE'];
  const HINTS: Record<string, string> = {
    ADMIN: 'Full access. Password login.',
    RECEPTION: 'Front desk: patients, queue incl. triage vitals, billing. PIN login.',
    CLINICIAN: 'Patients, queue, consultation, laboratory. PIN login.',
    NURSE: 'Queue incl. triage vitals, and consultation vitals. PIN login.',
    PHARMACY: 'Medicines, stock, dispensing. PIN login.',
    BILLING: 'Billing and company accounts. Password login.',
    LABORATORY: 'Laboratory orders and results. PIN login.',
    NONE: 'Payroll/staff only, no workspace access.',
  };

  const qc = useQueryClient();
  const usersQuery = createQuery(() => ({
    queryKey: ['app-users'],
    queryFn: () => listAppUsers(),
  }));
  const users = $derived(usersQuery.data ?? []);
  const staffQuery = createQuery(() => ({
    queryKey: ['staff', ''],
    queryFn: () => listStaff(''),
    staleTime: 10_000,
  }));
  const staff = $derived(staffQuery.data ?? []);
  const staffOptions = $derived<CommandOption[]>(
    staff.map((s) => ({ id: s.id, label: s.full_name, detail: s.job_title, keywords: [s.full_name, s.job_title] })),
  );
  const blankForm = () => ({ username: '', credential: '', role: 'NURSE', staff_id: '' });
  let form = $state(blankForm());
  let dialogOpen = $state(false);
  let initialForm = $state(blankForm());
  const isDirty = $derived(JSON.stringify(form) !== JSON.stringify(initialForm));
  let resetFor = $state<AppUser | null>(null);
  let resetValue = $state('');
  let createGeneratedPin = $state('');
  let resetGeneratedPin = $state('');

  async function load() {
    await Promise.all([
      qc.invalidateQueries({ queryKey: ['app-users'] }),
      qc.invalidateQueries({ queryKey: ['staff'] }),
    ]);
  }

  const credentialKind = $derived(form.role === 'ADMIN' || form.role === 'BILLING' ? 'Password' : 'PIN');

  // Unbiased 6-digit PIN (000000-999999) via rejection sampling.
  // Never Math.random — this is a login credential, even if temporary.
  function generatePin(): string {
    const limit = Math.floor(0x100000000 / 1_000_000) * 1_000_000;
    const buf = new Uint32Array(1);
    do {
      crypto.getRandomValues(buf);
    } while (buf[0] >= limit);
    return String(buf[0] % 1_000_000).padStart(6, '0');
  }

  function generateForCreate() {
    try {
      const pin = generatePin();
      form.credential = pin;
      createGeneratedPin = pin;
    } catch {
      showToast('Secure PIN generation is unavailable in this browser', 'err');
    }
  }

  function generateForReset() {
    try {
      const pin = generatePin();
      resetValue = pin;
      resetGeneratedPin = pin;
    } catch {
      showToast('Secure PIN generation is unavailable in this browser', 'err');
    }
  }

  async function copyPin(pin: string) {
    try {
      await navigator.clipboard.writeText(pin);
      showToast('PIN copied');
    } catch {
      showToast('Copy failed — read the PIN shown', 'err');
    }
  }

  function onRoleChange(role: string) {
    // A generated PIN is invalid for password roles — drop it and its notice.
    if (role === 'ADMIN' || role === 'BILLING') {
      if (createGeneratedPin && form.credential === createGeneratedPin) form.credential = '';
      createGeneratedPin = '';
    }
  }

  function openCreate() {
    form = blankForm();
    initialForm = blankForm();
    createGeneratedPin = '';
    dialogOpen = true;
  }

  async function submit(ev: SubmitEvent) {
    ev.preventDefault();
    try {
      await createAppUser({
        username: form.username,
        credential: form.credential,
        role: form.role,
        staff_id: form.staff_id || null,
      });
      showToast('User created — they must change the credential at first login');
      form = blankForm();
      initialForm = blankForm();
      createGeneratedPin = '';
      dialogOpen = false;
      await load();
    } catch (e) {
      showToast(e instanceof Error ? e.message : 'Save failed', 'err');
    }
  }

  async function doReset(ev: SubmitEvent) {
    ev.preventDefault();
    if (!resetFor) return;
    try {
      await resetCredential(resetFor.id, resetValue);
      showToast('Credential reset — user must change it at next login');
      resetFor = null;
      resetValue = '';
      resetGeneratedPin = '';
      await load();
    } catch (e) {
      showToast(e instanceof Error ? e.message : 'Reset failed', 'err');
    }
  }

  async function toggle(u: AppUser, active: boolean) {
    try {
      await setUserActive(u.id, active);
      await load();
    } catch (e) {
      showToast(e instanceof Error ? e.message : 'Update failed', 'err');
      await load();
    }
  }
</script>

<div>
  <section class="card">
    <div class="mb-3 flex items-center gap-2">
      <h3 class="font-semibold">App users</h3>
      <Button variant="secondary" class="ml-auto" onclick={openCreate}><Plus size={14} aria-hidden="true" /> New user</Button>
    </div>
    <div class="table-wrap">
    <table class="tbl">
      <thead><tr><th>Username</th><th>Role</th><th>Credential</th><th>Active</th><th>Must change</th><th></th></tr></thead>
      <tbody>
        {#each users as u (u.id)}
          <tr>
            <td class="font-semibold">{u.username}</td>
            <td>{roleLabel(u.role)}</td>
            <td>{u.credential_kind}</td>
            <td><Switch checked={u.active} aria-label={`Activate ${u.username}`} onCheckedChange={(v) => toggle(u, v)} /></td>
            <td>{u.must_change ? 'Yes' : '—'}</td>
            <td class="whitespace-nowrap">
              <Button variant="secondary" onclick={() => { resetFor = u; resetValue = ''; resetGeneratedPin = ''; }}>Reset credential</Button>
            </td>
          </tr>
        {/each}
        {#if !users.length}<tr><td colspan="6" class="muted">No users.</td></tr>{/if}
      </tbody>
    </table>
    </div>

    {#if resetFor}
      <form class="mt-4 border-t pt-3 border-border" onsubmit={doReset}>
        <p class="label">Reset credential for {resetFor.username} ({resetFor.credential_kind})</p>
        <div class="flex flex-wrap gap-2">
          <input class="input min-w-48 flex-1" type="password" autocomplete="new-password" inputmode={resetFor.credential_kind === 'PIN' ? 'numeric' : undefined} aria-label={`New credential for ${resetFor.username}`} required bind:value={resetValue} oninput={() => { if (resetGeneratedPin && resetValue !== resetGeneratedPin) resetGeneratedPin = ''; }} placeholder={resetFor.credential_kind === 'PIN' ? 'New PIN (4–8 digits)' : 'New password (8+ chars)'} />
          {#if resetFor.credential_kind === 'PIN'}
            <Button variant="secondary" type="button" onclick={generateForReset}>Generate PIN</Button>
          {/if}
          <Button variant="default" type="submit">Reset</Button>
          <Button variant="secondary" type="button" onclick={() => { resetFor = null; resetGeneratedPin = ''; }}>Cancel</Button>
        </div>
        {#if resetGeneratedPin}
          <p class="muted mt-2 text-xs" role="status">
            Temporary PIN <span class="font-mono font-semibold">{resetGeneratedPin}</span> — give it to the user; they must change it at next login.
            <Button variant="secondary" size="sm" type="button" onclick={() => void copyPin(resetGeneratedPin)}>Copy</Button>
          </p>
        {/if}
      </form>
    {/if}
  </section>

  {#snippet userFooter(requestClose: () => void)}
    <div class="flex justify-end gap-2">
      <Button variant="secondary" type="button" onclick={() => requestClose()}>Cancel</Button>
      <Button type="submit" form="user-form" variant="default">Create user</Button>
    </div>
  {/snippet}

  <Dialog bind:open={dialogOpen} placement="right" dirty={isDirty} title="Create user" footer={userFooter}>
    <form id="user-form" onsubmit={submit}>
      <div class="space-y-2">
        <Field label="Username" forId="us-username" required><input id="us-username" class="input" required bind:value={form.username} /></Field>
        <Field label="Role">
          <Select.Root
            type="single"
            value={form.role}
            onValueChange={(v) => {
              if (v) {
                form.role = v;
                onRoleChange(v);
              }
            }}
          >
            <Select.Trigger aria-label="Role" class="w-full">
              <Select.Value placeholder="— select —" />
            </Select.Trigger>
            <Select.Portal>
              <Select.Content>
                <Select.Group>
                  {#each ROLES.map((r) => ({ value: r, label: roleLabel(r) })) as opt (opt.value)}
                    <Select.Item value={opt.value} label={opt.label}>{opt.label}</Select.Item>
                  {/each}
                </Select.Group>
              </Select.Content>
            </Select.Portal>
          </Select.Root>
          <span class="muted text-xs">{HINTS[form.role]}</span>
        </Field>
        <Field label="Linked staff member (optional)">
          <CommandPicker
            options={staffOptions}
            bind:value={form.staff_id}
            allowEmpty
            inputId="us-staff"
            placeholder="Search staff…"
            ariaLabel="Linked staff member (optional)"
            emptyText="No staff match your search."
          />
        </Field>
        <Field label={credentialKind} forId="us-field" required>
          <div class="flex flex-wrap gap-2">
            <input id="us-field" class="input min-w-48 flex-1" type="password" autocomplete="new-password" inputmode={credentialKind === 'PIN' ? 'numeric' : undefined} required bind:value={form.credential} oninput={() => { if (createGeneratedPin && form.credential !== createGeneratedPin) createGeneratedPin = ''; }} placeholder={credentialKind === 'PIN' ? '4–8 digits, or generate' : 'At least 8 characters'} />
            {#if credentialKind === 'PIN'}
              <Button variant="secondary" type="button" onclick={generateForCreate}>Generate PIN</Button>
            {/if}
          </div>
          {#if createGeneratedPin}
            <p class="muted mt-2 text-xs" role="status">
              Temporary PIN <span class="font-mono font-semibold">{createGeneratedPin}</span> — give it to the user; they must change it at first login.
              <Button variant="secondary" size="sm" type="button" onclick={() => void copyPin(createGeneratedPin)}>Copy</Button>
            </p>
          {/if}
        </Field>
      </div>
    </form>
  </Dialog>
</div>
