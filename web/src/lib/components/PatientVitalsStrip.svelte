<script lang="ts">
  import { TriangleAlert } from '@lucide/svelte';
  import { fmtDate, type Vitals, type VitalsDefaults } from '../api';
  import { DEFAULT_VITALS, loadVitalsDefaults, vitalChips, vitalFlagLabels } from '../vitalsDefaults';
  import { store } from '../store.svelte';

  let { vitals = [], loading = false, onRecordVitals = undefined }: { vitals?: Vitals[]; loading?: boolean; onRecordVitals?: () => void } = $props();

  let defaults = $state<VitalsDefaults>(DEFAULT_VITALS);
  $effect(() => {
    void loadVitalsDefaults().then((d) => (defaults = d));
  });

  const latest = $derived(vitals.at(-1) ?? null);
  const chips = $derived(latest ? vitalChips(latest, defaults) : []);
  const flags = $derived(latest ? vitalFlagLabels(latest, defaults) : []);
  const hasDanger = $derived(flags.some((f) => f.severity === 'danger'));
</script>

{#if loading}
  <div class="rounded-lg border border-border bg-muted/20 px-3 py-2 text-sm text-muted-foreground" aria-label="Vitals loading">Loading vitals…</div>
{:else if latest}
  <div class={`rounded-lg border px-3 py-2 ${flags.length ? (hasDanger ? 'border-destructive/40 bg-destructive/5' : 'border-warning/40 bg-warning/5') : 'border-border bg-muted/20'}`} aria-label="Latest vitals">
    <div class="flex flex-wrap items-center gap-x-2 gap-y-1">
      <span class="text-[11px] font-semibold uppercase tracking-[0.04em] text-muted-foreground">Latest vitals</span>
      <span class="text-[11px] text-muted-foreground">{fmtDate(latest.recorded_at)}</span>
      {#if flags.length}
        <span class={`inline-flex items-center gap-1 rounded-full px-2 py-0.5 text-[11px] font-semibold ${hasDanger ? 'bg-destructive/10 text-destructive' : 'bg-warning/15 text-foreground'}`}>
          <TriangleAlert size={12} aria-hidden="true" />
          {flags.map((f) => f.label).join(' · ')}
        </span>
      {/if}
    </div>
    {#if chips.length}
      <div class="mt-1.5 flex flex-wrap items-center gap-1.5">
        {#each chips as chip (chip.key)}
          <span class={`inline-flex items-baseline gap-1 rounded-md border px-2 py-0.5 text-sm ${chip.flag ? (chip.flag.severity === 'danger' ? 'border-destructive/40 bg-destructive/10 text-destructive' : 'border-warning/40 bg-warning/10') : 'border-border bg-background'}`}>
            <span class="text-xs text-muted-foreground">{chip.label}</span>
            <strong class="font-semibold tabular-nums">{chip.value}</strong>
          </span>
        {/each}
      </div>
    {:else}
      <p class="mt-1 text-sm text-muted-foreground">Vitals recorded, but no values entered.</p>
    {/if}
  </div>
{:else}
  <div class="flex items-center gap-2 rounded-lg border border-warning/40 bg-warning/5 px-3 py-2 text-sm" role="status" aria-label="No vitals recorded">
    <TriangleAlert size={15} class="shrink-0 text-warning" aria-hidden="true" />
    <span>
      <strong>No vitals recorded.</strong>
      <span class="text-muted-foreground">Record triage vitals before proceeding when possible.</span>
      <button type="button" class="ml-1 font-semibold underline decoration-dotted underline-offset-2 hover:text-foreground" onclick={() => { if (onRecordVitals) onRecordVitals(); else store.screen = 'queue'; }}>Triage</button>
    </span>
  </div>
{/if}
