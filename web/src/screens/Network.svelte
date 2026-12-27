<script lang="ts">
  import { Card } from '../lib/components/ui/card/index.js';
  import { getDiagnostics, getHealth, quitServer, restartServer } from '../lib/api';
  import { Button } from '../lib/components/ui/button/index.js';
  import { showToast } from '../lib/store.svelte';
  import { Power, RotateCcw } from '@lucide/svelte';
  import * as AlertDialog from '../lib/components/ui/alert-dialog/index.js';
  import { onMount } from 'svelte';
  import { createQuery } from '@tanstack/svelte-query';

  const healthQuery = createQuery(() => ({
    queryKey: ['health'],
    queryFn: () => getHealth(),
    retry: false,
  }));
  const health = $derived(healthQuery.data ?? null);
  // Diagnostics (incl. integrity_check) hold the DB lock: disabled
  // query, refetched on open / manual Refresh only.
  const diagQuery = createQuery(() => ({
    queryKey: ['diagnostics'],
    queryFn: () => getDiagnostics(),
    enabled: false,
    retry: false,
  }));
  const diag = $derived(diagQuery.data ?? null);
  const error = $derived(
    diagQuery.isError
      ? diagQuery.error instanceof Error
        ? diagQuery.error.message
        : 'Diagnostics unavailable'
      : '',
  );

  async function load() {
    void healthQuery.refetch();
    void diagQuery.refetch();
  }
  // Diagnostics (integrity_check) hold the DB lock — load on open /
  // manual Refresh only, never on realtime ticks. Health is a query.
  onMount(() => {
    void load();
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
  <Card class="gap-0 p-4">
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
      <p class="text-destructive">Server not reachable.</p>
    {/if}
    <p class="text-muted-foreground mt-3 text-sm">
      On other computers on the same private network, type the address above
      into a browser and sign in with their own user account. Nothing needs
      to be installed there.
      Discovery is not authorization — every user still signs in, and the
      server enforces each role's workspaces.
    </p>
    <div class="mt-3 flex gap-2">
      <Button variant="secondary" onclick={() => { pending = 'restart'; confirmOpen = true; }}><RotateCcw size={14} aria-hidden="true" /> Restart server</Button>
      <Button variant="destructive" onclick={() => { pending = 'quit'; confirmOpen = true; }}><Power size={14} aria-hidden="true" /> Shut down server</Button>
    </div>
    <p class="text-muted-foreground mt-1 text-xs">Restart/shutdown only work from this computer (loopback) as an administrator.</p>
  </Card>

  <Card class="gap-0 p-4">
    <div class="mb-2 flex items-center gap-2">
      <h3 class="font-semibold">Diagnostics</h3>
      <Button variant="secondary" onclick={load} class="ml-auto">Refresh</Button>
    </div>
    {#if diag}
      <dl class="grid grid-cols-[130px_1fr] gap-y-1 text-sm">
        <dt class="text-muted-foreground">Data folder</dt><dd class="break-all">{diag.dataDir}</dd>
        <dt class="text-muted-foreground">Database</dt><dd class="break-all">{diag.dbPath} ({diag.dbSizeBytes.toLocaleString()} bytes)</dd>
        <dt class="text-muted-foreground">Patients</dt><dd>{diag.patientCount}</dd>
        <dt class="text-muted-foreground">Integrity</dt><dd>{diag.integrity}</dd>
        <dt class="text-muted-foreground">Uptime</dt><dd>{Math.floor(diag.uptimeSecs / 60)} min</dd>
      </dl>
    {:else}
      <p class="text-muted-foreground text-sm">{error || 'Diagnostics need an administrator sign-in.'}</p>
    {/if}
  </Card>

  <AlertDialog.Root bind:open={confirmOpen}>
    <AlertDialog.Portal>
      <AlertDialog.Overlay class="bg-black/50" />
      <AlertDialog.Content class="w-[min(92vw,440px)] bg-card text-card-foreground p-5 gap-0 data-[size=default]:max-w-[440px] data-[size=default]:sm:max-w-[440px]">
        <AlertDialog.Header class="text-left place-items-start">
          <AlertDialog.Title class="text-lg font-semibold">{pending === 'quit' ? 'Shut down the server?' : 'Restart the server?'}</AlertDialog.Title>
          <AlertDialog.Description>{pending === 'quit' ? 'The server process will stop. Reopen the app to start it again.' : 'Clients will reconnect in a few seconds.'}</AlertDialog.Description>
        </AlertDialog.Header>
        <AlertDialog.Footer class="mx-0 mb-0 mt-5 border-t-0 bg-transparent p-0 rounded-none flex-row justify-end">
          <AlertDialog.Cancel>Cancel</AlertDialog.Cancel>
          <AlertDialog.Action
            variant={pending === 'quit' ? 'destructive' : 'default'}
            onclick={() => {
              confirmPending();
              confirmOpen = false;
            }}>{pending === 'quit' ? 'Shut down' : 'Restart'}</AlertDialog.Action
          >
        </AlertDialog.Footer>
      </AlertDialog.Content>
    </AlertDialog.Portal>
  </AlertDialog.Root>
</div>
