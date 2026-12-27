<script lang="ts">
  import { Card } from '../lib/components/ui/card/index.js';
  import { Table, TableHeader, TableBody, TableRow, TableHead, TableCell } from '../lib/components/ui/table/index.js';
  import { cn } from '../lib/utils.js';
  import {
    finalizePayroll,
    getPayrollRun,
    listPayrollRuns,
    payrollPreview,
    ugx,
    uuid,
    type PayrollPreview,
    type PayrollRun,
    type PayrollRunDetail,
  } from '../lib/api';
  import { showToast } from '../lib/store.svelte';
  import { Button } from '../lib/components/ui/button/index.js';
  import Field from '../lib/components/ui/Field.svelte';
  import * as AlertDialog from '../lib/components/ui/alert-dialog/index.js';
  import * as Select from '../lib/components/ui/select/index.js';
  import { createQuery, useQueryClient } from '@tanstack/svelte-query';

  const MONTH_OPTS = ['January', 'February', 'March', 'April', 'May', 'June', 'July', 'August', 'September', 'October', 'November', 'December'].map(
    (label, i) => ({ value: String(i + 1).padStart(2, '0'), label }),
  );
  const YEAR_OPTS = Array.from({ length: 7 }, (_, i) => {
    const y = String(new Date().getFullYear() - 3 + i);
    return { value: y, label: y };
  });
  let periodMonth = $state(String(new Date().getMonth() + 1).padStart(2, '0'));
  let periodYear = $state(String(new Date().getFullYear()));
  const period = $derived(`${periodYear}-${periodMonth}`);
  let preview = $state<PayrollPreview | null>(null);
  const qc = useQueryClient();
  let detailId = $state('');
  const detailQuery = createQuery(() => ({
    queryKey: ['payroll-run-detail', detailId],
    queryFn: () => getPayrollRun(detailId),
    enabled: !!detailId,
  }));
  const detail = $derived(detailQuery.data ?? null);

  const runsQuery = createQuery(() => ({
    queryKey: ['payroll-runs'],
    queryFn: () => listPayrollRuns(),
  }));
  const runs = $derived(runsQuery.data ?? []);
  async function loadRuns() {
    await qc.invalidateQueries({ queryKey: ['payroll-runs'] });
  }

  let previewPeriod = $state('');

  async function doPreview() {
    try {
      preview = await payrollPreview(period);
      previewPeriod = period;
    } catch (e) {
      showToast(e instanceof Error ? e.message : 'Preview failed', 'err');
    }
  }

  let finalizeOpen = $state(false);

  async function doFinalize() {
    if (!preview || previewPeriod !== period) {
      return showToast(`Preview ${period} before finalizing`, 'err');
    }
    try {
      const finalized = await finalizePayroll(period, uuid());
      qc.setQueryData<PayrollRunDetail>(['payroll-run-detail', finalized.run.id], finalized);
      detailId = finalized.run.id;
      showToast(`Payroll ${period} finalized`);
      await loadRuns();
    } catch (e) {
      showToast(e instanceof Error ? e.message : 'Finalize failed', 'err');
    }
  }

  function openRun(id: string) {
    detailId = id;
  }
</script>

<div class="grid gap-4 @4xl:grid-cols-2">
  <Card class="gap-0 p-4 h-fit">
    <h3 class="mb-3 font-semibold">Preview & finalize</h3>
    <div class="flex items-end gap-2">
      <Field label="Month"><Select.Root type="single" bind:value={periodMonth}><Select.Trigger aria-label="Payroll month" class="w-full"><Select.Value /></Select.Trigger><Select.Portal><Select.Content><Select.Group>{#each MONTH_OPTS as opt (opt.value)}<Select.Item value={opt.value} label={opt.label}>{opt.label}</Select.Item>{/each}</Select.Group></Select.Content></Select.Portal></Select.Root></Field>
      <Field label="Year"><Select.Root type="single" bind:value={periodYear}><Select.Trigger aria-label="Payroll year" class="w-full"><Select.Value /></Select.Trigger><Select.Portal><Select.Content><Select.Group>{#each YEAR_OPTS as opt (opt.value)}<Select.Item value={opt.value} label={opt.label}>{opt.label}</Select.Item>{/each}</Select.Group></Select.Content></Select.Portal></Select.Root></Field>
      <Button variant="secondary" onclick={doPreview}>Preview</Button>
      <Button variant="default" disabled={!preview || previewPeriod !== period} title={!preview || previewPeriod !== period ? `Preview ${period} first` : ''} onclick={() => (finalizeOpen = true)}>Finalize</Button>
    </div>

    {#if preview}
      <div class="table-wrap">
      <Table class="mt-3">
        <TableHeader><TableRow><TableHead>Staff</TableHead><TableHead>Gross</TableHead><TableHead>PAYE</TableHead><TableHead>NSSF emp</TableHead><TableHead>Net</TableHead></TableRow></TableHeader>
        <TableBody>
          {#each preview.items as it (it.staff_id)}
            <TableRow class={cn(!it.payable && 'muted')}>
              <TableCell>{it.staff_name}<br /><span class="text-xs">{it.job_title} · {it.status}{it.payable ? '' : ' · not payable'}</span></TableCell>
              <TableCell>{ugx(it.gross_ugx)}</TableCell><TableCell>{ugx(it.paye_ugx)}</TableCell><TableCell>{ugx(it.nssf_employee_ugx)}</TableCell>
              <TableCell><strong>{ugx(it.net_ugx)}</strong></TableCell>
            </TableRow>
          {/each}
        </TableBody>
        <tfoot>
          <TableRow>
            <TableCell><strong>Totals</strong></TableCell><TableCell>{ugx(preview.total_gross_ugx)}</TableCell><TableCell>{ugx(preview.total_paye_ugx)}</TableCell>
            <TableCell>{ugx(preview.total_nssf_employee_ugx)}</TableCell><TableCell><strong>{ugx(preview.total_net_ugx)}</strong></TableCell>
          </TableRow>
        </tfoot>
      </Table>
      </div>
      <p class="text-muted-foreground mt-2 text-sm">Employer NSSF: {ugx(preview.total_nssf_employer_ugx)}</p>
    {:else}
      <p class="text-muted-foreground mt-3 text-sm">Choose a period and preview before finalizing.</p>
    {/if}
  </Card>

  <Card class="gap-0 p-4 h-fit">
    <h3 class="mb-3 font-semibold">Finalized runs</h3>
    <div class="table-wrap">
    <Table>
      <TableHeader><TableRow><TableHead>Period</TableHead><TableHead>Gross</TableHead><TableHead>Net</TableHead><TableHead></TableHead></TableRow></TableHeader>
      <TableBody>
        {#each runs as r (r.id)}
          <TableRow><TableCell class="font-semibold">{r.period}</TableCell><TableCell>{ugx(r.total_gross_ugx)}</TableCell><TableCell>{ugx(r.total_net_ugx)}</TableCell>
          <TableCell><Button variant="secondary" onclick={() => openRun(r.id)}>View</Button></TableCell></TableRow>
        {/each}
        {#if !runs.length}<TableRow><TableCell colspan={4} class="text-muted-foreground">No runs yet.</TableCell></TableRow>{/if}
      </TableBody>
    </Table>
    </div>

    {#if detail}
      <p class="mb-1 block text-[11px] font-semibold uppercase tracking-[0.04em] text-muted-foreground mt-4">Run {detail.run.period}</p>
      <div class="table-wrap">
      <Table>
        <TableHeader><TableRow><TableHead>Staff</TableHead><TableHead>Gross</TableHead><TableHead>PAYE</TableHead><TableHead>NSSF</TableHead><TableHead>Net</TableHead></TableRow></TableHeader>
        <TableBody>
          {#each detail.items as it (it.id)}
            <TableRow><TableCell>{it.staff_name}</TableCell><TableCell>{ugx(it.gross_ugx)}</TableCell><TableCell>{ugx(it.paye_ugx)}</TableCell><TableCell>{ugx(it.nssf_employee_ugx)}</TableCell><TableCell>{ugx(it.net_ugx)}</TableCell></TableRow>
          {/each}
        </TableBody>
      </Table>
      </div>
    {/if}
  </Card>

  <AlertDialog.Root bind:open={finalizeOpen}>
    <AlertDialog.Portal>
      <AlertDialog.Overlay class="bg-black/50" />
      <AlertDialog.Content class="w-[min(92vw,440px)] bg-card text-card-foreground p-5 gap-0 data-[size=default]:max-w-[440px] data-[size=default]:sm:max-w-[440px]">
        <AlertDialog.Header class="text-left place-items-start">
          <AlertDialog.Title class="text-lg font-semibold">Finalize payroll?</AlertDialog.Title>
          <AlertDialog.Description>Finalize payroll for {period}? This cannot be undone.</AlertDialog.Description>
        </AlertDialog.Header>
        <AlertDialog.Footer class="mx-0 mb-0 mt-5 border-t-0 bg-transparent p-0 rounded-none flex-row justify-end">
          <AlertDialog.Cancel>Cancel</AlertDialog.Cancel>
          <AlertDialog.Action
            variant="destructive"
            onclick={() => {
              doFinalize();
              finalizeOpen = false;
            }}>Finalize payroll</AlertDialog.Action
          >
        </AlertDialog.Footer>
      </AlertDialog.Content>
    </AlertDialog.Portal>
  </AlertDialog.Root>
</div>
