<script lang="ts">
  import { dashboard, ugx } from '../lib/api';
  import { createQuery } from '@tanstack/svelte-query';
  import { go } from '../lib/store.svelte';
  import { Activity, Clock, FlaskConical, Package, Receipt, TriangleAlert } from 'lucide-svelte';

  const summaryQuery = createQuery(() => ({
    queryKey: ['dashboard'],
    queryFn: () => dashboard(),
  }));
  const summary = $derived(summaryQuery.data ?? null);
  const error = $derived(
    summaryQuery.isError
      ? summaryQuery.error instanceof Error
        ? summaryQuery.error.message
        : 'Could not load dashboard'
      : '',
  );

  const cards = $derived(
    summary
      ? [
          { label: 'Waiting today', value: summary.waiting_today, icon: Clock, screen: 'queue' as const },
          { label: 'In consultation', value: summary.in_progress_today, icon: Activity, screen: 'consultation' as const },
          { label: 'Encounters today', value: summary.encounters_today, icon: Activity, screen: 'queue' as const },
          { label: 'Pending prescriptions', value: summary.pending_prescriptions, icon: Package, screen: 'pharmacy' as const },
          { label: 'Pending lab orders', value: summary.pending_lab_orders, icon: FlaskConical, screen: 'laboratory' as const },
          { label: 'Unpaid invoices', value: summary.unpaid_invoices, icon: Receipt, screen: 'billing' as const },
        ]
      : [],
  );
</script>

{#if error}
  <div class="card mb-4 text-danger">{error} — check connection, then refresh.</div>
{/if}

{#if summary}
  <div class="grid grid-cols-2 gap-3 @2xl:grid-cols-3">
    {#each cards as c (c.label)}
      <button class="card text-left hover:opacity-90" onclick={() => go(c.screen)}>
        <div class="flex items-center justify-between">
          <span class="label">{c.label}</span>
          <c.icon size={18} class="muted" />
        </div>
        <div class="text-3xl font-semibold">{c.value}</div>
      </button>
    {/each}
  </div>

  <div class="card mt-4">
    <h3 class="mb-2 flex items-center gap-2 font-semibold">
      <TriangleAlert size={16} /> Exceptions
    </h3>
    <ul class="space-y-1 text-sm">
      <li>Outstanding balance owed: <strong>{ugx(summary.outstanding_ugx)}</strong></li>
      <li>Stock batches expiring within 30 days: <strong>{summary.expiring_batches_30d}</strong></li>
      <li>Medicines low on stock: <strong>{summary.low_stock_medicines}</strong></li>
    </ul>
  </div>
{:else if !error}
  <p class="muted">Loading…</p>
{/if}
