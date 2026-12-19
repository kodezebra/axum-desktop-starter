<script lang="ts">
  import { getDiagnostics, getHealth, quitServer, restartServer, type Diagnostics } from '../lib/api';
  import Button from '../lib/components/ui/Button.svelte';
  import { showToast, store } from '../lib/store.svelte';
  import { Power, RotateCcw } from 'lucide-svelte';
  import AlertDialog from '../lib/components/ui/AlertDialog.svelte';
  import { onMount } from 'svelte';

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
  // Diagnostics (integrity_check) hold the DB lock — like Settings, load them
  // on open / manual Refresh only, never on every realtime tick. Health is cheap.
  onMount(() => {
    void load();
  });
  $effect(() => {
    void store.refreshTick;
    getHealth()
      .then((h) => (health = h))
      .catch(() => (health = null));
  });

  let pending = $state<'restart' | 'quit' | null>(null);
  let confirmOpen = $state(false);

  async function confirmPending() {
    try {
      if (pending === 'restart') {
        await restartServer();
        showToast('Server restarting…');
      } else if (pending === 'quit') {
        await quitServer();
        showToast('Server shutting down');
      }
    } catch (e) {
      showToast(e instanceof Error ? e.message : pending === 'restart' ? 'Restart failed' : 'Shutdown failed', 'err');
    }
    pending = null;
  }
</script>

<div class="grid gap-4 @4xl:grid-cols-2">
  <section class="card">
    <h3 class="mb-2 font-semibold">This computer's server</h3>
    {#if health}
      <ul class="space-y-1 text-sm">
        <li>{health.appName} v{health.version}</li>
        <li>Mode: <strong>{diag?.mode ?? health.mode ?? '—'}</strong></li>
        <li>Address: <strong>{window.location.origin}</strong></li>
        <li>LAN sharing: <strong>{diag ? (diag.lan ? `on (${diag.lanHostname}:${diag.port})` : 'off — loopback only') : 'unknown'}</strong></li>
        {#if diag?.lanUrl}
          <li>Open on other computers: <strong>{diag.lanUrl}</strong></li>
        {/if}
      </ul>
    {:else}
      <p class="text-danger">Server not reachable.</p>
    {/if}
    <p class="muted mt-3 text-sm">
      On other computers on the same private network, type the address above
      into a browser and sign in with their own user account. Nothing needs
      to be installed there.
      Discovery is not authorization — every user still signs in, and the
      server enforces each role's workspaces.
    </p>
    <div class="mt-3 flex gap-2">
      <Button onclick={() => { pending = 'restart'; confirmOpen = true; }}><RotateCcw size={14} aria-hidden="true" /> Restart server</Button>
      <Button variant="danger" onclick={() => { pending = 'quit'; confirmOpen = true; }}><Power size={14} aria-hidden="true" /> Shut down server</Button>
    </div>
    <p class="muted mt-1 text-xs">Restart/shutdown only work from this computer (loopback) as an administrator.</p>
  </section>

  <section class="card">
    <div class="mb-2 flex items-center gap-2">
      <h3 class="font-semibold">Diagnostics</h3>
      <Button onclick={load} class="ml-auto">Refresh</Button>
    </div>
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

  <AlertDialog
    bind:open={confirmOpen}
    title={pending === 'quit' ? 'Shut down the server?' : 'Restart the server?'}
    description={pending === 'quit' ? 'The server process will stop. Reopen the app to start it again.' : 'Clients will reconnect in a few seconds.'}
    confirmLabel={pending === 'quit' ? 'Shut down' : 'Restart'}
    danger={pending === 'quit'}
    onConfirm={confirmPending}
  />
</div>
