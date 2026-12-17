<script lang="ts">
  import { getDiagnostics, getHealth, quitServer, restartServer, type Diagnostics } from '../lib/api';
  import { showToast, store } from '../lib/store.svelte';

  let diag = $state<Diagnostics | null>(null);
  let health = $state<{ appName: string; version: string; mode?: string } | null>(null);
  let error = $state('');

  async function load() {
    try {
      health = await getHealth();
    } catch {
      health = null;
    }
    try {
      diag = await getDiagnostics();
      error = '';
    } catch (e) {
      diag = null;
      error = e instanceof Error ? e.message : 'Diagnostics unavailable';
    }
  }
  $effect(() => {
    void store.refreshTick;
    void load();
  });

  async function restart() {
    if (!confirm('Restart the server? Clients will reconnect in a few seconds.')) return;
    try {
      await restartServer();
      showToast('Server restarting…');
    } catch (e) {
      showToast(e instanceof Error ? e.message : 'Restart failed', 'err');
    }
  }
  async function quit() {
    if (!confirm('Shut down the server process? Reopen the app to start it again.')) return;
    try {
      await quitServer();
      showToast('Server shutting down');
    } catch (e) {
      showToast(e instanceof Error ? e.message : 'Shutdown failed', 'err');
    }
  }
</script>

<div class="grid gap-4 xl:grid-cols-2">
  <section class="card">
    <h3 class="mb-2 font-semibold">This computer's server</h3>
    {#if health}
      <ul class="space-y-1 text-sm">
        <li>{health.appName} v{health.version}</li>
        <li>Mode: <strong>{diag?.mode ?? health.mode ?? '—'}</strong></li>
        <li>Address: <strong>{window.location.origin}</strong></li>
        <li>LAN sharing: <strong>{diag ? (diag.lan ? `on (${diag.lanHostname}:${diag.port})` : 'off — loopback only') : 'unknown'}</strong></li>
      </ul>
    {:else}
      <p style="color:var(--danger)">Server not reachable.</p>
    {/if}
    <p class="muted mt-3 text-sm">
      Other computers on the same private network open this address in the app
      (desktop shell) or a browser and sign in with their own user account.
      Discovery is not authorization — every user still signs in, and the
      server enforces each role's workspaces.
    </p>
    <div class="mt-3 flex gap-2">
      <button class="btn" onclick={restart}>Restart server</button>
      <button class="btn btn-danger" onclick={quit}>Shut down server</button>
    </div>
    <p class="muted mt-1 text-xs">Restart/shutdown only work from this computer (loopback) as an administrator.</p>
  </section>

  <section class="card">
    <h3 class="mb-2 font-semibold">Diagnostics</h3>
    {#if diag}
      <dl class="grid grid-cols-[130px_1fr] gap-y-1 text-sm">
        <dt class="muted">Data folder</dt><dd class="break-all">{diag.dataDir}</dd>
        <dt class="muted">Database</dt><dd class="break-all">{diag.dbPath} ({diag.dbSizeBytes.toLocaleString()} bytes)</dd>
        <dt class="muted">Patients</dt><dd>{diag.patientCount}</dd>
        <dt class="muted">Integrity</dt><dd>{diag.integrity}</dd>
        <dt class="muted">Uptime</dt><dd>{Math.floor(diag.uptimeSecs / 60)} min</dd>
      </dl>
    {:else}
      <p class="muted text-sm">{error || 'Diagnostics need an administrator sign-in.'}</p>
    {/if}
  </section>
</div>
