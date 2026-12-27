<script lang="ts">
  import { Card } from '../../lib/components/ui/card/index.js';
  import { Table, TableHeader, TableBody, TableRow, TableHead, TableCell } from '../../lib/components/ui/table/index.js';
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

<Card class="gap-0 p-4">
  <h4 class="mb-2 font-semibold">Patient results &amp; trend</h4>
  {#if store.patient}
    {#if patientResultsQuery.isLoading}
      <p class="text-muted-foreground mb-2 text-sm">Loading results for {store.patient.first_name} {store.patient.last_name}…</p>
    {:else if patientResults.length}
      <div class="table-wrap">
        <Table>
          <TableHeader><TableRow><TableHead>Test</TableHead><TableHead>Value</TableHead><TableHead>Flag / status</TableHead><TableHead>Date</TableHead></TableRow></TableHeader>
          <TableBody>
            {#each patientResults as r (r.id)}
              <TableRow>
                <TableCell>{r.display_name_snapshot}</TableCell>
                <TableCell class="font-mono">{formatResult(r)}</TableCell>
                <TableCell>
                  {#if r.flag_label}<Badge variant={badgeVariant(r.flag)}>{r.flag_label}</Badge>{/if}
                  <span class="text-muted-foreground text-xs">{r.status}</span>
                </TableCell>
                <TableCell>{fmtDate(r.created_at)}</TableCell>
              </TableRow>
            {/each}
          </TableBody>
        </Table>
      </div>
    {:else}
      <p class="text-muted-foreground mb-2 text-sm">No lab results yet for {store.patient.first_name} {store.patient.last_name}.</p>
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
      <p class="text-muted-foreground mt-2 text-sm">Loading trend…</p>
    {:else if trend.length}
      <div class="table-wrap mt-2">
        <Table>
          <TableHeader><TableRow><TableHead>Date</TableHead><TableHead>Value</TableHead><TableHead>Flag</TableHead></TableRow></TableHeader>
          <TableBody>
            {#each trend as r (r.id)}
              <TableRow><TableCell>{fmtDate(r.created_at)}</TableCell><TableCell class="font-mono">{formatResult(r)}</TableCell><TableCell>{r.flag_label || '—'}</TableCell></TableRow>
            {/each}
          </TableBody>
        </Table>
      </div>
    {/if}
  {:else}
    <PatientPicker onselect={(pt) => selectPatient(pt)} onclear={() => selectPatient(null)} />
  {/if}
</Card>
