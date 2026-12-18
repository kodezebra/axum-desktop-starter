<script lang="ts">
  import {
    createPatient,
    downloadBackup,
    getConsultationFee,
    getDiagnostics,
    getLogs,
    listPatients,
    restoreDatabase,
    setConsultationFee,
    ugx,
    type Diagnostics,
  } from '../lib/api';
  import { applyTheme, showToast, store, type Palette } from '../lib/store.svelte';
  import Button from '../lib/components/ui/Button.svelte';
  import Field from '../lib/components/ui/Field.svelte';
  import { Contrast, Download, Moon, Sun } from 'lucide-svelte';
  import SegmentedControl from '../lib/components/ui/SegmentedControl.svelte';
  import AlertDialog from '../lib/components/ui/AlertDialog.svelte';

  let diag = $state<Diagnostics | null>(null);
  let logs = $state('');
  let busy = $state(false);
  let restoreFile = $state<File | null>(null);
  let restoreOpen = $state(false);
  let importRows = $state<Record<string, unknown>[] | null>(null);
  let importOpen = $state(false);
  let feeInput = $state('');
  let savingFee = $state(false);
  let feeLoaded = false;

  $effect(() => {
    if (store.user?.role === 'ADMIN' && !feeLoaded) {
      feeLoaded = true;
      void getConsultationFee()
        .then((r) => (feeInput = String(r.consultation_fee_ugx)))
        .catch(() => (feeInput = ''));
    }
  });

  async function submitFee(ev: SubmitEvent) {
    ev.preventDefault();
    if (savingFee) return;
    savingFee = true;
    try {
      const r = await setConsultationFee(Number(feeInput));
      feeInput = String(r.consultation_fee_ugx);
      showToast(`Consultation fee set to ${ugx(r.consultation_fee_ugx)} — applies to invoices generated from now on`);
    } catch (e) {
      showToast(e instanceof Error ? e.message : 'Could not save fee', 'err');
    } finally {
      savingFee = false;
    }
  }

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
  // Diagnostics (incl. integrity_check) run only on Refresh: the check
  // holds the DB lock while scanning, so auto-loading it on every realtime
  // tick made the whole app hang whenever Settings was open.


  const PALETTES: { id: Palette; label: string; swatch: string }[] = [
    { id: 'ember', label: 'Ember', swatch: '#c75109' },
    { id: 'forest', label: 'Forest', swatch: '#1b5e43' },
    { id: 'plum', label: 'Plum', swatch: '#5b2a86' },
    { id: 'rose', label: 'Rose', swatch: '#be3455' },
  ];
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
    const input = ev.target as HTMLInputElement;
    const file = input.files?.[0];
    input.value = '';
    if (!file) return;
    try {
      const parsed = JSON.parse(await file.text()) as { patients?: Record<string, unknown>[] } | Record<string, unknown>[];
      const rows = Array.isArray(parsed) ? parsed : (parsed.patients ?? []);
      if (!rows.length) return showToast('No patient rows found in that file', 'err');
      importRows = rows;
      importOpen = true;
    } catch (e) {
      showToast(e instanceof Error ? e.message : 'Could not read that file', 'err');
    }
  }

  async function runImport() {
    const rows = importRows;
    if (!rows || busy) return;
    busy = true;
    try {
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
      importRows = null;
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

  function doRestore(ev: Event) {
    const input = ev.target as HTMLInputElement;
    const file = input.files?.[0];
    input.value = '';
    if (!file) return;
    restoreFile = file;
    restoreOpen = true;
  }

  async function doRestoreConfirmed() {
    if (!restoreFile || busy) return;
    busy = true;
    try {
      await restoreDatabase(restoreFile);
      showToast('Restore staged — server restarting…');
    } catch (e) {
      showToast(e instanceof Error ? e.message : 'Restore failed', 'err');
    } finally {
      busy = false;
      restoreFile = null;
    }
  }
</script>

<div class="grid gap-4 xl:grid-cols-2">
  <div class="space-y-4">
    <section class="card">
      <h3 class="mb-3 font-semibold">Appearance</h3>
      <span class="label">Theme</span>
      <SegmentedControl
        ariaLabel="Theme"
        bind:value={store.theme}
        onchange={() => applyTheme()}
        options={[
          { value: 'light', label: 'Light', icon: Sun },
          { value: 'dark', label: 'Dark', icon: Moon },
          { value: 'contrast', label: 'Contrast', icon: Contrast },
        ]}
      />
      <div class="mt-4">
        <span class="label">Colour palette</span>
        <SegmentedControl
          ariaLabel="Colour palette"
          bind:value={store.palette}
          onchange={() => applyTheme()}
          options={PALETTES.map((p) => ({ value: p.id, label: p.label, swatch: p.swatch }))}
        />
        <p class="muted mt-1 text-xs">Palette applies to Light and Dark. Contrast stays as-is.</p>
      </div>
      <div class="mt-4">
        <span class="label">Table density</span>
        <SegmentedControl
          ariaLabel="Table density"
          bind:value={store.density}
          onchange={() => applyTheme()}
          options={[
            { value: 'compact', label: 'Compact' },
            { value: 'comfortable', label: 'Comfortable' },
            { value: 'large', label: 'Large' },
          ]}
        />
        <p class="muted mt-1 text-xs">Row spacing for all tables. Large is easiest to read at a distance.</p>
      </div>
      <div class="mt-3 flex items-center gap-2">
        <span class="label">Display zoom</span>
        <Button onclick={() => stepZoom(-10)}>−</Button>
        <span>{store.zoom}%</span>
        <Button onclick={() => stepZoom(10)}>+</Button>
        <Button onclick={() => { store.zoom = 100; applyTheme(); }}>Reset</Button>
      </div>
    </section>

    {#if store.user?.role === 'ADMIN'}
      <section class="card">
        <h3 class="mb-2 font-semibold">Pricing</h3>
        <p class="muted mb-3 text-sm">
          Consultation fee charged on invoices generated from now on. Existing invoices keep
          their amounts. Lab and medicine prices are edited in the Laboratory and Pharmacy screens.
        </p>
        <form class="flex items-end gap-2" onsubmit={submitFee}>
          <Field label="Consultation fee (UGX)" forId="se-consultation-fee" class="flex-1">
            <input id="se-consultation-fee" class="input" type="number" min="0" step="1" required bind:value={feeInput} placeholder="0" />
          </Field>
          <Button variant="primary" type="submit" loading={savingFee}>Save fee</Button>
        </form>
      </section>
    {/if}

    <section class="card">
      <h3 class="mb-2 font-semibold">Your data</h3>
      <p class="muted mb-3 text-sm">
        Export writes all patients as JSON. Import creates them as <strong>new</strong> patients with
        fresh numbers. Backups/restores are whole-database snapshots (administrator only).
      </p>
      <div class="flex flex-wrap gap-2">
        <Button disabled={busy} onclick={exportPatients}><Download size={14} aria-hidden="true" /> Export patients JSON</Button>
        <label class="btn" class:btn-primary={false}>
          Import patients…
          <input type="file" accept=".json,application/json" class="hidden" onchange={importPatients} />
        </label>
        <Button disabled={busy} onclick={doBackup}>Download backup</Button>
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
      <Button onclick={loadDiag} class="ml-auto">Refresh</Button>
    </div>
    <pre class="max-h-[480px] overflow-auto rounded-lg border p-3 text-xs border-border bg-surface-2">{logs || 'Select Refresh to load diagnostics and logs (administrator sign-in required).'}</pre>
  </section>
</div>

<AlertDialog
  bind:open={restoreOpen}
  title="Restore this database?"
  description={`Restore ${restoreFile?.name ?? 'the selected file'}? The current database is backed up first, then the server restarts with the restored data.`}
  confirmLabel="Restore database"
  cancelLabel="Cancel"
  danger
  onConfirm={() => void doRestoreConfirmed()}
/>

<AlertDialog
  bind:open={importOpen}
  title="Import patients?"
  description={`${importRows?.length ?? 0} patients will be created as new records with fresh patient numbers. If they already exist, they will be duplicated. Continue?`}
  confirmLabel="Import patients"
  cancelLabel="Cancel"
  onConfirm={() => void runImport()}
/>
