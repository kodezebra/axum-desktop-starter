<script lang="ts">
  import {
    createPatient,
    downloadBackup,
    getDiagnostics,
    getLogs,
    listPatients,
    restoreDatabase,
    type Diagnostics,
  } from '../lib/api';
  import { applyTheme, showToast, store } from '../lib/store.svelte';
  import { Contrast, Moon, Sun } from 'lucide-svelte';

  let diag = $state<Diagnostics | null>(null);
  let logs = $state('');
  let busy = $state(false);

  async function loadDiag() {
    try {
      diag = await getDiagnostics();
    } catch {
      diag = null;
    }
    try {
      logs = await getLogs(120);
    } catch {
      logs = '';
    }
  }
  $effect(() => {
    void store.refreshTick;
    void loadDiag();
  });

  function setTheme(t: 'light' | 'dark' | 'contrast') {
    store.theme = t;
    applyTheme();
  }
  function stepZoom(delta: number) {
    store.zoom = Math.min(150, Math.max(75, store.zoom + delta));
    applyTheme();
  }

  async function exportPatients() {
    try {
      const patients = await listPatients('');
      const payload = {
        exportedAt: new Date().toISOString(),
        app: 'droryx',
        patients: patients.map((p) => ({
          first_name: p.first_name,
          middle_name: p.middle_name,
          last_name: p.last_name,
          sex: p.sex,
          date_of_birth: p.date_of_birth,
          phone: p.phone,
          address: p.address,
          next_of_kin: p.next_of_kin,
          next_of_kin_phone: p.next_of_kin_phone,
          allergies: p.allergies,
          blood_group: p.blood_group,
          chronic_conditions: p.chronic_conditions,
          billing_account_id: null,
        })),
      };
      const url = URL.createObjectURL(new Blob([JSON.stringify(payload, null, 2)], { type: 'application/json' }));
      const a = document.createElement('a');
      a.href = url;
      a.download = 'patients-export.json';
      a.click();
      URL.revokeObjectURL(url);
      showToast(`Exported ${patients.length} patients`);
    } catch (e) {
      showToast(e instanceof Error ? e.message : 'Export failed', 'err');
    }
  }

  async function importPatients(ev: Event) {
    const file = (ev.target as HTMLInputElement).files?.[0];
    if (!file) return;
    busy = true;
    try {
      const parsed = JSON.parse(await file.text()) as { patients?: Record<string, unknown>[] } | Record<string, unknown>[];
      const rows = Array.isArray(parsed) ? parsed : (parsed.patients ?? []);
      let ok = 0;
      let failed = 0;
      for (const row of rows) {
        try {
          await createPatient({
            first_name: row.first_name,
            middle_name: row.middle_name ?? null,
            last_name: row.last_name,
            sex: row.sex ?? 'U',
            date_of_birth: row.date_of_birth ?? null,
            phone: row.phone ?? null,
            address: row.address ?? null,
            next_of_kin: row.next_of_kin ?? null,
            next_of_kin_phone: row.next_of_kin_phone ?? null,
            allergies: row.allergies ?? null,
            blood_group: row.blood_group ?? null,
            chronic_conditions: row.chronic_conditions ?? null,
            billing_account_id: null,
          });
          ok += 1;
        } catch {
          failed += 1;
        }
      }
      showToast(`Import complete: ${ok} created (fresh patient numbers)${failed ? `, ${failed} failed` : ''}`, failed && !ok ? 'err' : 'ok');
    } catch (e) {
      showToast(e instanceof Error ? e.message : 'Import failed', 'err');
    } finally {
      busy = false;
    }
  }

  async function doBackup() {
    busy = true;
    try {
      await downloadBackup();
      showToast('Backup downloaded');
    } catch (e) {
      showToast(e instanceof Error ? e.message : 'Backup failed', 'err');
    } finally {
      busy = false;
    }
  }

  async function doRestore(ev: Event) {
    const file = (ev.target as HTMLInputElement).files?.[0];
    if (!file) return;
    if (!confirm('Restore this database? The server restarts and the current database is backed up first.')) return;
    busy = true;
    try {
      await restoreDatabase(file);
      showToast('Restore staged — server restarting…');
    } catch (e) {
      showToast(e instanceof Error ? e.message : 'Restore failed', 'err');
    } finally {
      busy = false;
    }
  }
</script>

<div class="grid gap-4 xl:grid-cols-2">
  <div class="space-y-4">
    <section class="card">
      <h3 class="mb-3 font-semibold">Appearance</h3>
      <div class="flex gap-2">
        <button class="btn" class:btn-primary={store.theme === 'light'} onclick={() => setTheme('light')}><Sun size={15} /> Light</button>
        <button class="btn" class:btn-primary={store.theme === 'dark'} onclick={() => setTheme('dark')}><Moon size={15} /> Dark</button>
        <button class="btn" class:btn-primary={store.theme === 'contrast'} onclick={() => setTheme('contrast')}><Contrast size={15} /> Contrast</button>
      </div>
      <div class="mt-3 flex items-center gap-2">
        <span class="label">Display zoom</span>
        <button class="btn" onclick={() => stepZoom(-10)}>−</button>
        <span>{store.zoom}%</span>
        <button class="btn" onclick={() => stepZoom(10)}>+</button>
        <button class="btn" onclick={() => { store.zoom = 100; applyTheme(); }}>Reset</button>
      </div>
    </section>

    <section class="card">
      <h3 class="mb-2 font-semibold">Your data</h3>
      <p class="muted mb-3 text-sm">
        Export writes all patients as JSON. Import creates them as <strong>new</strong> patients with
        fresh numbers. Backups/restores are whole-database snapshots (administrator only).
      </p>
      <div class="flex flex-wrap gap-2">
        <button class="btn" disabled={busy} onclick={exportPatients}>Export patients JSON</button>
        <label class="btn" class:btn-primary={false}>
          Import patients…
          <input type="file" accept=".json,application/json" class="hidden" onchange={importPatients} />
        </label>
        <button class="btn" disabled={busy} onclick={doBackup}>Download backup</button>
        <label class="btn btn-danger">
          Restore database…
          <input type="file" accept=".db,application/octet-stream" class="hidden" onchange={doRestore} />
        </label>
      </div>
      {#if diag}
        <dl class="mt-3 grid grid-cols-[130px_1fr] gap-y-1 text-sm">
          <dt class="muted">Data folder</dt><dd class="break-all">{diag.dataDir}</dd>
          <dt class="muted">Integrity</dt><dd>{diag.integrity}</dd>
        </dl>
      {/if}
    </section>
  </div>

  <section class="card">
    <div class="mb-2 flex items-center gap-2">
      <h3 class="font-semibold">Recent log</h3>
      <button class="btn ml-auto" onclick={loadDiag}>Refresh</button>
    </div>
    <pre class="max-h-[480px] overflow-auto rounded-lg border p-3 text-xs" style="border-color:var(--border);background:var(--surface2)">{logs || 'No log lines available (administrator sign-in required).'}</pre>
  </section>
</div>
