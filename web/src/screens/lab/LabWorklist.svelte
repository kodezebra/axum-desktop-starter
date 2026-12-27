<script lang="ts">
  import { Card } from '../../lib/components/ui/card/index.js';
  import { ugx, type LabOrderSummary } from '../../lib/api';
  import { badgeVariant } from '../../lib/statusBadge.js';
import { Badge } from '../../lib/components/ui/badge/index.js';
  import { Button } from '../../lib/components/ui/button/index.js';
  import { Input } from '../../lib/components/ui/input/index.js';
  let searchRef = $state<HTMLInputElement | null>(null);
  import { FlaskConical, Plus, X } from '@lucide/svelte';

  let {
    orders,
    loading,
    onopen,
    onneworder,
  }: {
    orders: LabOrderSummary[];
    loading: boolean;
    onopen: (id: string) => void;
    onneworder: () => void;
  } = $props();

  let statusFilter = $state('OPEN');
  let orderSearch = $state('');

  const STATUS_FILTERS = [
    { value: 'OPEN', label: 'To do' },
    { value: 'ORDERED', label: 'Waiting sample' },
    { value: 'IN_PROGRESS', label: 'In progress' },
    { value: 'COMPLETED', label: 'Completed' },
    { value: 'CANCELLED', label: 'Cancelled' },
    { value: '', label: 'All' },
  ];

  const statusCounts = $derived({
    OPEN: orders.filter((o) => o.order.status === 'ORDERED' || o.order.status === 'IN_PROGRESS').length,
    '': orders.length,
    ORDERED: orders.filter((o) => o.order.status === 'ORDERED').length,
    IN_PROGRESS: orders.filter((o) => o.order.status === 'IN_PROGRESS').length,
    COMPLETED: orders.filter((o) => o.order.status === 'COMPLETED').length,
    CANCELLED: orders.filter((o) => o.order.status === 'CANCELLED').length,
  });

  const filteredOrders = $derived.by(() => {
    const q = orderSearch.trim().toLowerCase();
    return orders.filter(
      (o) =>
        (statusFilter === 'OPEN'
          ? o.order.status === 'ORDERED' || o.order.status === 'IN_PROGRESS'
          : !statusFilter || o.order.status === statusFilter) &&
        (!q || `${o.patient_name} ${o.patient_number} ${o.order.order_number}`.toLowerCase().includes(q)),
    );
  });
</script>

<Card class="gap-0 p-4">
  <div class="mb-3 flex flex-wrap items-center gap-2">
    <h3 class="font-semibold">Orders</h3>
    <span class="text-muted-foreground text-sm">{filteredOrders.length} shown</span>
    <div class="relative ml-auto flex w-full items-center sm:w-64">
      <Input bind:ref={searchRef} bind:value={orderSearch} class="min-h-11 pr-8 text-[15px]" placeholder="Search patient or order no…" aria-label="Search orders" />
      {#if orderSearch}
        <button type="button" class="absolute right-1 flex h-7 w-7 items-center justify-center rounded-md text-muted-foreground hover:bg-accent hover:text-foreground" aria-label="Clear order search" title="Clear order search" onclick={() => { orderSearch = ''; searchRef?.focus(); }}>
          <X size={14} aria-hidden="true" />
        </button>
      {/if}
    </div>
  </div>
  <div class="mb-3 flex flex-wrap gap-2" role="group" aria-label="Filter orders by status">
    {#each STATUS_FILTERS as f (f.value)}
      <Button class="min-h-11" variant={statusFilter === f.value ? 'default' : 'secondary'} aria-pressed={statusFilter === f.value} onclick={() => (statusFilter = f.value)}>
        {f.label} · {statusCounts[f.value as keyof typeof statusCounts]}
      </Button>
    {/each}
  </div>
  <div class="flex flex-col gap-2" aria-label="Lab orders">
    {#each filteredOrders as o (o.order.id)}
      <Button variant="secondary" type="button" class="min-h-[60px] w-full justify-start gap-3 px-4 py-2 text-left" onclick={() => onopen(o.order.id)}>
        <span class="min-w-0 flex-1 leading-tight">
          <span class="block truncate text-[15px] font-semibold" title={`${o.order.order_number} · ${o.patient_number}`}>
            {o.patient_name}
          </span>
          <span class="block truncate font-mono text-xs opacity-75">
            {o.order.order_number} · {o.patient_number}
          </span>
        </span>
        <span class="text-muted-foreground hidden shrink-0 text-xs md:inline">
          {o.result_count}/{o.item_count} results · {o.order.priority}
        </span>
        {#if o.has_billing_account}
          <Badge variant="outline" class="shrink-0">Account</Badge>
        {:else if (o.invoice_balance ?? 0) > 0}
          <Badge variant="warning" class="shrink-0">Unpaid · {ugx(o.invoice_balance!)}</Badge>
        {:else if o.invoice_status === 'PAID'}
          <Badge variant="success" class="shrink-0">Paid</Badge>
        {/if}
        <Badge variant={badgeVariant(o.order.status)} class="shrink-0">{o.order.status}</Badge>
      </Button>
    {/each}
    {#if loading}
      <p class="text-muted-foreground py-6 text-center text-sm">Loading orders…</p>
    {:else if !filteredOrders.length}
      <div class="flex flex-col items-center gap-3 py-10 text-center">
        <FlaskConical size={28} class="text-muted-foreground" aria-hidden="true" />
        <p class="text-muted-foreground text-sm">No orders match.</p>
        {#if !orders.length}
          <Button variant="default" class="min-h-11" onclick={onneworder}>
            <Plus size={14} aria-hidden="true" /> New order
          </Button>
        {/if}
      </div>
    {/if}
  </div>
</Card>
