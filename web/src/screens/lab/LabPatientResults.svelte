<script lang="ts">
  import { createQuery } from '@tanstack/svelte-query';
  import { fmtDate, patientLabResults, patientLabTrend, type LabTest } from '../../lib/api';
  import CommandPicker, { type CommandOption } from '../../lib/components/CommandPicker.svelte';
  import PatientPicker from '../../lib/components/PatientPicker.svelte';
  import { badgeVariant } from '../../lib/statusBadge.js';
import { Badge } from '../../lib/components/ui/badge/index.js';
  import Field from '../../lib/components/ui/Field.svelte';
  import { selectPatient, store } from '../../lib/store.svelte';
  import { formatResult } from './labHelpers';

  let { tests }: { tests: LabTest[] } = $props();

  const patientResultsQuery = createQuery(() => ({
    queryKey: ['patient-lab-results', store.patient?.id ?? ''],
    queryFn: () => patientLabResults(store.patient!.id, false),
    enabled: !!store.patient?.id,
  }));
  const patientResults = $derived(patientResultsQuery.data ?? []);

  let trendTestId = $state('');
  const trendOptions = $derived<CommandOption[]>(
    tests
      .filter((t) => !t.is_panel)
      .map((t) => ({
        id: t.id,
        label: t.display_name,
        detail: `${t.local_code} · ${t.specimen_type}`,
        keywords: [t.display_name, t.local_code],
        group: t.category || undefined,
      })),
  );

  const trendQuery = createQuery(() => ({
    queryKey: ['patient-lab-trend', store.patient?.id ?? '', trendTestId],
    queryFn: () => patientLabTrend(store.patient!.id, trendTestId),
    enabled: !!store.patient?.id && !!trendTestId,
  }));
  const trend = $derived(trendQuery.data ?? []);
</script>

<section class="card">
  <h4 class="mb-2 font-semibold">Patient results &amp; trend</h4>
  {#if store.patient}
    {#if patientResultsQuery.isLoading}
      <p class="muted mb-2 text-sm">Loading results for {store.patient.first_name} {store.patient.last_name}…</p>
    {:else if patientResults.length}
      <div class="table-wrap">
        <table class="tbl">
          <thead><tr><th>Test</th><th>Value</th><th>Flag / status</th><th>Date</th></tr></thead>
          <tbody>
            {#each patientResults as r (r.id)}
              <tr>
                <td>{r.display_name_snapshot}</td>
                <td class="font-mono">{formatResult(r)}</td>
                <td>
                  {#if r.flag_label}<Badge variant={badgeVariant(r.flag)}>{r.flag_label}</Badge>{/if}
                  <span class="muted text-xs">{r.status}</span>
                </td>
                <td>{fmtDate(r.created_at)}</td>
              </tr>
            {/each}
          </tbody>
        </table>
      </div>
    {:else}
      <p class="muted mb-2 text-sm">No lab results yet for {store.patient.first_name} {store.patient.last_name}.</p>
    {/if}
    <div class="mt-3 flex items-end gap-2">
      <Field label="Trend by test" class="flex-1">
        <CommandPicker
          options={trendOptions}
          bind:value={trendTestId}
          allowEmpty
          inputId="la-trend-test"
          placeholder="Search test…"
          ariaLabel="Trend by test"
          emptyText="No tests match your search."
        />
      </Field>
    </div>
    {#if trendQuery.isLoading && trendTestId}
      <p class="muted mt-2 text-sm">Loading trend…</p>
    {:else if trend.length}
      <div class="table-wrap mt-2">
        <table class="tbl">
          <thead><tr><th>Date</th><th>Value</th><th>Flag</th></tr></thead>
          <tbody>
            {#each trend as r (r.id)}
              <tr><td>{fmtDate(r.created_at)}</td><td class="font-mono">{formatResult(r)}</td><td>{r.flag_label || '—'}</td></tr>
            {/each}
          </tbody>
        </table>
      </div>
    {/if}
  {:else}
    <PatientPicker onselect={(pt) => selectPatient(pt)} onclear={() => selectPatient(null)} />
  {/if}
</section>
