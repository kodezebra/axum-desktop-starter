<script lang="ts">
  import type { Vitals } from '../api';

  let { vitals = [] }: { vitals?: Vitals[] } = $props();

  const latest = $derived(vitals.at(-1) ?? null);
  const chips = $derived.by(() => {
    const v = latest;
    if (!v) return [];
    const out: [string, string][] = [];
    if (v.temperature != null) out.push(['Temp', `${v.temperature}°C`]);
    if (v.blood_pressure_systolic != null) out.push(['BP', `${v.blood_pressure_systolic}/${v.blood_pressure_diastolic ?? '—'}`]);
    if (v.pulse != null) out.push(['Pulse', `${v.pulse}`]);
    if (v.respiratory_rate != null) out.push(['Resp', `${v.respiratory_rate}`]);
    if (v.spo2 != null) out.push(['SpO₂', `${v.spo2}%`]);
    if (v.weight != null) out.push(['Weight', `${v.weight} kg`]);
    if (v.height != null) out.push(['Height', `${v.height} cm`]);
    if (v.blood_glucose != null) out.push(['Glucose', `${v.blood_glucose}`]);
    if (v.pain_score != null) out.push(['Pain', `${v.pain_score}/10`]);
    return out;
  });
</script>

{#if chips.length}
  <div class="flex flex-wrap items-center gap-1.5" aria-label="Latest vitals">
    <span class="text-[11px] font-semibold uppercase tracking-[0.04em] text-muted-foreground">Vitals</span>
    {#each chips as [label, value] (label)}
      <span class="inline-flex items-baseline gap-1 rounded-md border border-border bg-muted/40 px-1.5 py-0.5 text-xs">
        <span class="text-muted-foreground">{label}</span><strong>{value}</strong>
      </span>
    {/each}
  </div>
{:else}
  <p class="text-muted-foreground text-xs">No vitals recorded</p>
{/if}
