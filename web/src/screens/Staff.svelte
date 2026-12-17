<script lang="ts">
  import {
    createStaff,
    listStaff,
    updateStaff,
    ugx,
    type StaffMember,
  } from '../lib/api';
  import { showToast, store } from '../lib/store.svelte';

  let staff = $state<StaffMember[]>([]);
  let query = $state('');
  let editing = $state<StaffMember | null>(null);
  let form = $state({ full_name: '', phone: '', job_title: '', status: 'ACTIVE', start_date: '', monthly_gross_ugx: '0' });

  async function load() {
    try {
      staff = await listStaff(query);
    } catch (e) {
      showToast(e instanceof Error ? e.message : 'Load failed', 'err');
    }
  }
  $effect(() => {
    void store.refreshTick;
    void load();
  });

  function startNew() {
    editing = null;
    form = { full_name: '', phone: '', job_title: '', status: 'ACTIVE', start_date: '', monthly_gross_ugx: '0' };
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
    try {
      if (editing) {
        await updateStaff(editing.id, input);
        showToast('Staff member updated');
        editing = null;
      } else {
        await createStaff(input);
        showToast('Staff member added');
        startNew();
      }
      await load();
    } catch (e) {
      showToast(e instanceof Error ? e.message : 'Save failed', 'err');
    }
  }
</script>

<div class="grid gap-4 xl:grid-cols-[1fr_360px]">
  <section class="card">
    <div class="mb-3 flex gap-2">
      <input class="input" placeholder="Search staff…" bind:value={query} oninput={load} />
      <button class="btn" onclick={startNew}>New</button>
    </div>
    <table class="tbl">
      <thead><tr><th>Name</th><th>Job title</th><th>Status</th><th>Monthly gross</th><th></th></tr></thead>
      <tbody>
        {#each staff as s (s.id)}
          <tr>
            <td>{s.full_name}{#if s.phone}<br /><span class="muted">{s.phone}</span>{/if}</td>
            <td>{s.job_title}</td>
            <td><span class="badge" class:badge-ok={s.status === 'ACTIVE'}>{s.status}</span></td>
            <td>{ugx(s.monthly_gross_ugx)}</td>
            <td><button class="btn" onclick={() => startEdit(s)}>Edit</button></td>
          </tr>
        {/each}
        {#if !staff.length}<tr><td colspan="5" class="muted">No staff found.</td></tr>{/if}
      </tbody>
    </table>
  </section>

  <form class="card h-fit" onsubmit={submit}>
    <h3 class="mb-3 font-semibold">{editing ? 'Edit staff member' : 'Add staff member'}</h3>
    <div class="space-y-2">
      <label class="field"><span class="label">Full name *</span><input class="input" required bind:value={form.full_name} /></label>
      <label class="field"><span class="label">Job title *</span><input class="input" required bind:value={form.job_title} placeholder="Nurse, Cook, Driver…" /></label>
      <label class="field"><span class="label">Phone</span><input class="input" bind:value={form.phone} /></label>
      <div class="grid grid-cols-2 gap-2">
        <label class="field"><span class="label">Status</span>
          <select class="input" bind:value={form.status}><option>ACTIVE</option><option>ON_LEAVE</option><option>INACTIVE</option></select>
        </label>
        <label class="field"><span class="label">Start date</span><input class="input" type="date" bind:value={form.start_date} /></label>
      </div>
      <label class="field"><span class="label">Monthly gross UGX</span><input class="input" type="number" min="0" bind:value={form.monthly_gross_ugx} /></label>
    </div>
    <button class="btn btn-primary mt-3" type="submit">{editing ? 'Save changes' : 'Add staff'}</button>
  </form>
</div>
