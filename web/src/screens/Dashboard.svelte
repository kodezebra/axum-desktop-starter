<script lang="ts">
  import { Card } from '../lib/components/ui/card/index.js';
  import { Label } from '../lib/components/ui/label/index.js';
  import { dashboard, ugx } from '../lib/api';
  import { createQuery } from '@tanstack/svelte-query';
  import { go, roleCan, store } from '../lib/store.svelte';
  import { Activity, Clock, FlaskConical, Package, Receipt, TriangleAlert } from '@lucide/svelte';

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

  const can = (area: string) => roleCan(store.user?.role, area);
  const cards = $derived(
    summary
      ? [
          { label: 'Waiting today', value: summary.waiting_today, icon: Clock, screen: 'queue' as const, area: 'queue' },
          { label: 'In consultation', value: summary.in_progress_today, icon: Activity, screen: 'consultation' as const, area: 'consultation' },
          { label: 'Encounters today', value: summary.encounters_today, icon: Activity, screen: 'queue' as const, area: 'queue' },
          { label: 'Pending prescriptions', value: summary.pending_prescriptions, icon: Package, screen: 'pharmacy' as const, area: 'pharmacy' },
          { label: 'Pending lab orders', value: summary.pending_lab_orders, icon: FlaskConical, screen: 'laboratory' as const, area: 'laboratory' },
          { label: 'Unpaid invoices', value: summary.unpaid_invoices, icon: Receipt, screen: 'billing' as const, area: 'billing' },
        ].filter((c) => can(c.area))
      : [],
  );
  const exceptions = $derived(
    summary
      ? [
          { label: 'Outstanding balance owed', value: ugx(summary.outstanding_ugx), area: 'billing' },
          { label: 'Stock batches expiring within 30 days', value: summary.expiring_batches_30d, area: 'pharmacy' },
          { label: 'Medicines low on stock', value: summary.low_stock_medicines, area: 'pharmacy' },
        ].filter((e) => can(e.area))
      : [],
  );
</script>

{#if error}
  <Card class="gap-0 p-4 mb-4 text-destructive">{error} — check connection, then refresh.</Card>
{/if}

{#if summary}
  <div class="grid grid-cols-2 gap-3 @2xl:grid-cols-3">
    {#each cards as c (c.label)}
      <button class="card text-left hover:opacity-90" onclick={() => go(c.screen)}>
        <div class="flex items-center justify-between">
          <Label>{c.label}</Label>
          <c.icon size={18} class="text-muted-foreground" />
        </div>
        <div class="text-3xl font-semibold">{c.value}</div>
      </button>
    {/each}
  </div>

  {#if exceptions.length}
    <Card class="gap-0 p-4 mt-4">
      <h3 class="mb-2 flex items-center gap-2 font-semibold">
        <TriangleAlert size={16} /> Exceptions
      </h3>
      <ul class="space-y-1 text-sm">
        {#each exceptions as e (e.label)}
          <li>{e.label}: <strong>{e.value}</strong></li>
        {/each}
      </ul>
    </Card>
  {/if}
{:else if !error}
  <p class="text-muted-foreground">Loading…</p>
{/if}
