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
  import { roleLabel, showToast, store } from '../lib/store.svelte';
  import Button from '../lib/components/ui/Button.svelte';
  import Field from '../lib/components/ui/Field.svelte';
  import Switch from '../lib/components/ui/Switch.svelte';
  import Select from '../lib/components/ui/Select.svelte';

  const ROLES = ['ADMIN', 'RECEPTION', 'CLINICIAN', 'NURSE', 'PHARMACY', 'BILLING', 'LABORATORY', 'NONE'];
  const HINTS: Record<string, string> = {
    ADMIN: 'Full access. Password login.',
    RECEPTION: 'Front desk: patients, queue, billing. PIN login.',
    CLINICIAN: 'Patients, consultation, laboratory. PIN login.',
    NURSE: 'Queue and vitals. PIN login.',
    PHARMACY: 'Medicines, stock, dispensing. PIN login.',
    BILLING: 'Billing and company accounts. Password login.',
    LABORATORY: 'Laboratory orders and results. PIN login.',
    NONE: 'Payroll/staff only, no workspace access.',
  };

  let users = $state<AppUser[]>([]);
  let staff = $state<StaffMember[]>([]);
  let form = $state({ username: '', credential: '', role: 'NURSE', staff_id: '' });
  let resetFor = $state<AppUser | null>(null);
  let resetValue = $state('');

  async function load() {
    try {
      [users, staff] = await Promise.all([listAppUsers(), listStaff('')]);
    } catch (e) {
      showToast(e instanceof Error ? e.message : 'Load failed', 'err');
    }
  }
  $effect(() => {
    void store.refreshTick;
    void load();
  });

  const credentialKind = $derived(form.role === 'ADMIN' || form.role === 'BILLING' ? 'Password' : 'PIN');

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
      form = { username: '', credential: '', role: 'NURSE', staff_id: '' };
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

<div class="grid gap-4 xl:grid-cols-[1fr_360px]">
  <section class="card">
    <h3 class="mb-3 font-semibold">App users</h3>
    <table class="tbl">
      <thead><tr><th>Username</th><th>Role</th><th>Credential</th><th>Active</th><th>Must change</th><th></th></tr></thead>
      <tbody>
        {#each users as u (u.id)}
          <tr>
            <td class="font-semibold">{u.username}</td>
            <td>{roleLabel(u.role)}</td>
            <td>{u.credential_kind}</td>
            <td><Switch checked={u.active} label={`Activate ${u.username}`} onchange={(v) => toggle(u, v)} /></td>
            <td>{u.must_change ? 'Yes' : '—'}</td>
            <td class="whitespace-nowrap">
              <Button onclick={() => { resetFor = u; resetValue = ''; }}>Reset credential</Button>
            </td>
          </tr>
        {/each}
        {#if !users.length}<tr><td colspan="6" class="muted">No users.</td></tr>{/if}
      </tbody>
    </table>

    {#if resetFor}
      <form class="mt-4 border-t pt-3 border-border" onsubmit={doReset}>
        <p class="label">Reset credential for {resetFor.username} ({resetFor.credential_kind})</p>
        <div class="flex gap-2">
          <input class="input" required bind:value={resetValue} placeholder={resetFor.credential_kind === 'PIN' ? 'New PIN (4–8 digits)' : 'New password (8+ chars)'} />
          <Button variant="primary" type="submit">Reset</Button>
          <Button type="button" onclick={() => (resetFor = null)}>Cancel</Button>
        </div>
      </form>
    {/if}
  </section>

  <form class="card h-fit" onsubmit={submit}>
    <h3 class="mb-3 font-semibold">Create user</h3>
    <div class="space-y-2">
      <Field label="Username" forId="us-username" required><input id="us-username" class="input" required bind:value={form.username} /></Field>
      <Field label="Role">
        <Select ariaLabel="Role" options={ROLES.map((r) => ({ value: r, label: roleLabel(r) }))} bind:value={form.role} />
        <span class="muted text-xs">{HINTS[form.role]}</span>
      </Field>
      <Field label="Linked staff member (optional)">
        <Select ariaLabel="Linked staff member (optional)"
          options={[{ value: '', label: '— none —' }, ...staff.map((s) => ({ value: s.id, label: `${s.full_name} (${s.job_title})` }))]}
          bind:value={form.staff_id}
        />
      </Field>
      <Field label={credentialKind} forId="us-field" required>
        <input id="us-field" class="input" required bind:value={form.credential} placeholder={credentialKind === 'PIN' ? '4–8 digits' : 'At least 8 characters'} />
      </Field>
    </div>
    <Button variant="primary" type="submit" class="mt-3">Create user</Button>
  </form>
</div>
