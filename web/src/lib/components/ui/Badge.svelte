<script module lang="ts">
  export type BadgeVariant = 'ok' | 'warn' | 'bad' | 'neutral';

  const OK = new Set(['PAID', 'DISPENSED', 'VERIFIED', 'SIGNED', 'ACTIVE', 'COMPLETED', 'TRIAGED']);
  const WARN = new Set(['UNPAID', 'PARTIALLY_PAID', 'PENDING', 'PARTIALLY_DISPENSED', 'IN_PROGRESS', 'ORDERED', 'PRELIMINARY', 'H', 'L', 'A', 'HIGH', 'CALLED']);
  const BAD = new Set(['OVERDUE', 'HH', 'LL', 'URGENT', 'EMERGENCY', 'CRITICAL_HIGH', 'CRITICAL_LOW']);

  /** Central status-string → badge variant map (case-insensitive). */
  export function badgeVariant(status: string): BadgeVariant {
    const s = status.trim().toUpperCase();
    if (OK.has(s)) return 'ok';
    if (BAD.has(s)) return 'bad';
    if (WARN.has(s)) return 'warn';
    return 'neutral';
  }
</script>

<script lang="ts">
  import type { Snippet } from 'svelte';

  let {
    variant = 'neutral',
    class: extra = '',
    children,
  }: { variant?: BadgeVariant; class?: string; children: Snippet } = $props();

  const variantClass = $derived(
    variant === 'ok' ? 'badge-ok' : variant === 'warn' ? 'badge-warn' : variant === 'bad' ? 'badge-bad' : 'text-muted-foreground',
  );
</script>

<span class="badge whitespace-nowrap {variantClass} {extra}">{@render children()}</span>
