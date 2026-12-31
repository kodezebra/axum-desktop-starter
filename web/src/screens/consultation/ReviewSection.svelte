<script lang="ts">
  import { Card } from '../../lib/components/ui/card/index.js';
  import { Button } from '../../lib/components/ui/button/index.js';
  import { ugx, type EncounterDetail, type InvoiceDetail } from '../../lib/api';

  let {
    detail,
    latestVitalsText = '',
    signedNote = false,
    pendingLabOrders = 0,
    stagedCount = 0,
    visitBill = null,
    canBilling = false,
    medName,
    onOpenSection,
    onViewBill,
  }: {
    detail: EncounterDetail;
    latestVitalsText?: string;
    signedNote?: boolean;
    pendingLabOrders?: number;
    stagedCount?: number;
    visitBill?: InvoiceDetail | null;
    canBilling?: boolean;
    medName: (id: string) => string;
    onOpenSection: (section: 'note' | 'lab' | 'rx' | 'review') => void;
    onViewBill: () => void;
  } = $props();
</script>

      <Card class="gap-0 p-4">
        <h4 class="mb-3 font-semibold">Review & close</h4>
        <div class="space-y-2.5 text-sm">
          <div class="flex flex-wrap items-center gap-2">
            <strong class="w-28 shrink-0">Vitals</strong>
            <span class="min-w-0 flex-1">{latestVitalsText || 'Not recorded'}</span>
          </div>
          <div class="flex flex-wrap items-center gap-2">
            <strong class="w-28 shrink-0">Note</strong>
            <span class="min-w-0 flex-1">{signedNote ? 'Signed note on file' : detail.notes.length ? 'Draft note — not signed' : 'No note yet'}</span>
            <Button class="min-h-8" variant="ghost" onclick={() => onOpenSection('note')}>Open</Button>
          </div>
          <div class="flex flex-wrap items-center gap-2">
            <strong class="w-28 shrink-0">Diagnoses</strong>
            <span class="min-w-0 flex-1">
              {#if detail.diagnoses.length}
                {#each detail.diagnoses as d, i (d.id)}{#if i > 0}, {/if}{d.description} <span class="text-muted-foreground">({d.diagnosis_type})</span>{/each}
              {:else}None recorded{/if}
            </span>
            <Button class="min-h-8" variant="ghost" onclick={() => onOpenSection('note')}>Open</Button>
          </div>
          <div class="flex flex-wrap items-center gap-2">
            <strong class="w-28 shrink-0">Lab orders</strong>
            <span class="min-w-0 flex-1">
              {#if detail.lab_orders.length}
                {#each detail.lab_orders as lo, i (lo.order.id)}{#if i > 0}, {/if}<span class="font-mono text-xs text-muted-foreground">{lo.order.order_number}</span> {lo.items.map((x) => x.display_name_snapshot).join(', ')} <span class="text-muted-foreground">({lo.order.status})</span>{/each}
              {:else}None ordered{/if}
            </span>
            <Button class="min-h-8" variant="ghost" onclick={() => onOpenSection('lab')}>Open</Button>
          </div>
          <div class="flex flex-wrap items-center gap-2">
            <strong class="w-28 shrink-0">Prescriptions</strong>
            <span class="min-w-0 flex-1">
              {#if detail.prescriptions.length}
                {#each detail.prescriptions as p, i (p.prescription.id)}{#if i > 0}, {/if}<span class="font-mono text-xs text-muted-foreground">{p.prescription.prescription_number}</span> {p.items.map((it) => `${medName(it.medicine_id)} ${it.dose}`).join(', ')} <span class="text-muted-foreground">({p.prescription.status})</span>{/each}
              {:else}None prescribed{/if}
            </span>
            <Button class="min-h-8" variant="ghost" onclick={() => onOpenSection('rx')}>Open</Button>
          </div>
          <div class="flex flex-wrap items-center gap-2">
            <strong class="w-28 shrink-0">Visit bill</strong>
            <span class="min-w-0 flex-1">
              {#if visitBill}
                Total {ugx(visitBill.invoice.total)} · Paid {ugx(visitBill.paid_total)} · Balance <strong>{ugx(visitBill.balance)}</strong> <span class="text-muted-foreground">(cashier collects)</span>
              {:else}No charges yet{/if}
            </span>
            {#if canBilling}
              <Button class="min-h-8" variant="ghost" onclick={onViewBill}>Open billing</Button>
            {/if}
          </div>
        </div>

        <div class="mt-4 border-t pt-3 border-border">
          <p class="font-semibold">Close readiness</p>
          <ul class="mt-1 space-y-1 text-sm">
            <li>{signedNote ? '✓ Signed note on file' : '✗ Sign a note before closing'}</li>
            <li class:text-warning={!detail.diagnoses.length}>{detail.diagnoses.length ? '✓ Diagnoses recorded' : '! No diagnoses recorded'}</li>
            {#if stagedCount}
              <li class="text-warning">! {stagedCount} staged medicine{stagedCount === 1 ? '' : 's'} not sent to pharmacy yet</li>
            {/if}
            {#if pendingLabOrders > 0}
              <li class="text-muted-foreground">{pendingLabOrders} lab order{pendingLabOrders === 1 ? '' : 's'} still pending results</li>
            {/if}
            <li>{detail.encounter.status === 'IN_PROGRESS' ? `Encounter ${detail.encounter.encounter_number} is open` : `Encounter ${detail.encounter.encounter_number} is ${detail.encounter.status}`}</li>
          </ul>

        </div>
      </Card>
