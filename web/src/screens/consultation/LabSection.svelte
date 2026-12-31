<script lang="ts">
  import { Card } from '../../lib/components/ui/card/index.js';
  import { Button } from '../../lib/components/ui/button/index.js';
  import { Label } from '../../lib/components/ui/label/index.js';
  import { Input } from '../../lib/components/ui/input/index.js';
  import Field from '../../lib/components/ui/Field.svelte';
  import { Badge } from '../../lib/components/ui/badge/index.js';
  import * as ToggleGroup from '../../lib/components/ui/toggle-group/index.js';
  import LabTestPicker from '../../lib/components/LabTestPicker.svelte';
  import { FlaskConical, LoaderCircle, X } from '@lucide/svelte';
  import { createQuery, createMutation, useQueryClient } from '@tanstack/svelte-query';
  import {
    createLabOrder,
    getBillingMode,
    listLabTests,
    uuid,
    type EncounterDetail,
    type LabOrderView,
    type LabResult,
  } from '../../lib/api';
  import type { OrderSet } from '../../lib/clinicalOrderSets';
  import { resolveOrderSetLab } from '../../lib/orderSetMatch';
  import { badgeVariant } from '../../lib/statusBadge.js';
  import { go, roleCan, showToast, store } from '../../lib/store.svelte';

  // Lab ordering from the consultation (clinician workspace).
  // Ordering itself is gated server-side by the laboratory area,
  // which CLINICIAN/ADMIN hold; other consultation roles (NURSE)
  // see the orders already placed but no form.
  let {
    detail,
    activeSets = [],
  }: {
    detail: EncounterDetail;
    activeSets?: OrderSet[];
  } = $props();

  const qc = useQueryClient();
  const labTestsQuery = createQuery(() => ({
    queryKey: ['lab-tests-all'],
    queryFn: () => listLabTests(''),
    staleTime: 120_000,
  }));
  const labTests = $derived(labTestsQuery.data ?? []);
  const modeQuery = createQuery(() => ({
    queryKey: ['billing-mode'],
    queryFn: () => getBillingMode(),
    staleTime: 120_000,
  }));
  let pickedLabTests = $state<string[]>([]);
  let labPriority = $state('ROUTINE');
  let labReason = $state('');
  const labOrderMutation = createMutation(() => ({
    mutationFn: (v: { input: Parameters<typeof createLabOrder>[0]; key: string }) =>
      createLabOrder(v.input, v.key),
  }));
  const savingLabOrder = $derived(labOrderMutation.isPending);
  let labOrderKey = $state(uuid());
  const canOrderLab = $derived(roleCan(store.user?.role, 'laboratory'));
  const resolveLab = (loinc: string) => resolveOrderSetLab(loinc, labTests);
  let dismissedSets = $state<string[]>([]);

  let labForEncounter = '';
  $effect(() => {
    const id = detail.encounter.id;
    if (id && labForEncounter !== id) {
      labForEncounter = id;
      pickedLabTests = [];
      labReason = '';
      labPriority = 'ROUTINE';
      labOrderKey = uuid();
      dismissedSets = [];
    }
  });

  async function submitLabOrder(ev: SubmitEvent) {
    ev.preventDefault();
    if (savingLabOrder) return;
    if (!pickedLabTests.length) return showToast('Search and add at least one lab test', 'err');
    try {
      const order = await labOrderMutation.mutateAsync({
        input: {
          patient_id: detail.patient.id,
          encounter_id: detail.encounter.id,
          test_ids: pickedLabTests,
          priority: labPriority,
          reason: labReason.trim() || null,
        },
        key: labOrderKey,
      });
      showToast(modeQuery.data?.billing_mode === 'checkout' ? 'Lab order created' : 'Lab order created — sent to billing & lab');
      pickedLabTests = [];
      labReason = '';
      labPriority = 'ROUTINE';
      labOrderKey = uuid();
      await qc.invalidateQueries({ queryKey: ['encounter-detail', detail.encounter.id] });
    } catch (e) {
      showToast(e instanceof Error ? e.message : 'Lab order failed', 'err');
    }
  }

  // Latest verified result per component for an order (results are
  // already in the encounter-detail payload — show them here instead
  // of sending the clinician hunting through Laboratory).
  function verifiedResults(lo: LabOrderView): LabResult[] {
    const byComponent = new Map<string, LabResult>();
    for (const r of lo.results) {
      if (r.status === 'VERIFIED') byComponent.set(r.component_test_id, r);
    }
    return [...byComponent.values()];
  }
  function formatResult(r: LabResult): string {
    if (r.value_numeric != null) return `${r.value_numeric}${r.unit_snapshot ? ` ${r.unit_snapshot}` : ''}`;
    const parts = [r.value_code, r.value_text].filter(Boolean);
    return parts.length ? parts.join(' — ') : '—';
  }
  function openLabOrder(id: string) {
    store.selectedLabOrderId = id;
    go('laboratory');
  }
</script>

      <div class="space-y-4">
      {#if activeSets.some((s) => !dismissedSets.includes(s.id))}
        <Card class="gap-0 p-4" aria-label="Suggested orders">
          <h4 class="mb-1 font-semibold">Suggested for your diagnoses</h4>
          <p class="text-muted-foreground mb-2 text-xs">Tap to add to the form below — check and edit before ordering. Guide only; the prescriber's decision prevails.</p>
          {#each activeSets.filter((s) => !dismissedSets.includes(s.id)) as set (set.id)}
            <div class="mb-2 flex flex-wrap items-center gap-1.5">
              <span class="text-sm font-medium">{set.label}:</span>
              {#each set.labs as loinc (loinc)}
                {@const lab = resolveLab(loinc)}
                {#if lab}
                  <button
                    type="button"
                    class="rounded-full border border-border min-h-7 px-3 text-xs hover:bg-secondary {pickedLabTests.includes(lab.id) ? 'bg-accent font-semibold' : ''}"
                    aria-label={`Add ${lab.display_name} to lab order`}
                    onclick={() => {
                      if (!pickedLabTests.includes(lab.id)) pickedLabTests = [...pickedLabTests, lab.id];
                    }}
                  >
                    + {lab.display_name}{#if !(lab.price_ugx > 0)} <span class="text-muted-foreground">(no price)</span>{/if}
                  </button>
                {/if}
              {/each}
              <Button variant="secondary" type="button" class="min-h-8 min-w-8 ml-auto px-2" aria-label={`Hide ${set.label} suggestions`} onclick={() => (dismissedSets = [...dismissedSets, set.id])}>
                <X size={13} aria-hidden="true" />
              </Button>
            </div>
          {/each}
        </Card>
      {/if}
      {#if dismissedSets.filter((id) => activeSets.some((s) => s.id === id)).length}
        <p class="text-muted-foreground text-xs">
          Hidden: {#each dismissedSets.filter((id) => activeSets.some((s) => s.id === id)) as id (id)}
            <button type="button" class="mr-2 underline" onclick={() => (dismissedSets = dismissedSets.filter((x) => x !== id))}>Show {activeSets.find((s) => s.id === id)?.label}</button>
          {/each}
        </p>
      {/if}
      <Card class="gap-0 p-4">
        <h4 class="mb-2 font-semibold">Lab orders</h4>
        {#if detail.lab_orders.length}
          <ul class="mb-3 space-y-1.5 text-sm">
            {#each detail.lab_orders as lo (lo.order.id)}
              {@const results = verifiedResults(lo)}
              <li>
                <span class="font-mono text-xs text-muted-foreground">{lo.order.order_number}</span> <Badge variant={badgeVariant(lo.order.status)}>{lo.order.status}</Badge>
                <span class="block font-medium">{lo.items.map((x) => x.display_name_snapshot).join(' · ')}</span>
                <span class="text-muted-foreground block text-xs">{lo.order.priority}{#if lo.order.reason} · {lo.order.reason}{/if}</span>
                {#if results.length}
                  <ul class="mt-1 space-y-0.5 text-xs">
                    {#each results as r (r.id)}
                      <li><span class="font-medium">{r.display_name_snapshot}:</span> {formatResult(r)}{#if r.flag_label} <Badge variant={badgeVariant(r.flag)}>{r.flag_label}</Badge>{/if}</li>
                    {/each}
                  </ul>
                {/if}
                {#if canOrderLab}
                  <Button size="sm" variant="ghost" class="mt-1" onclick={() => openLabOrder(lo.order.id)}>Open in Laboratory</Button>
                {/if}
              </li>
            {/each}
          </ul>
        {/if}
        {#if canOrderLab && detail.encounter.status === 'IN_PROGRESS'}
          <form onsubmit={submitLabOrder} class="space-y-2">
            {#key detail.encounter.id}
              <LabTestPicker bind:picked={pickedLabTests} inputId="co-lab-search" pricedOnly />
            {/key}
            <div>
              <Label>Priority</Label>
              <ToggleGroup.Root
                type="single"
                size="sm"
                value={labPriority}
                onValueChange={(v) => {
                  if (v) labPriority = v;
                }}
                aria-label="Lab priority"
                class="flex flex-wrap gap-2"
              >
                {#each [
                  { value: 'ROUTINE', label: 'Routine' },
                  { value: 'STAT', label: 'Stat' },
                  { value: 'URGENT', label: 'Urgent' },
                ] as opt (opt.value)}
                  <ToggleGroup.Item value={opt.value}>{opt.label}</ToggleGroup.Item>
                {/each}
              </ToggleGroup.Root>
            </div>
            <Field label="Reason (optional)" forId="co-lab-reason"><Input id="co-lab-reason" class="min-h-8" bind:value={labReason} placeholder="e.g. fever workup" /></Field>
            <Button variant="default" type="submit" disabled={savingLabOrder} aria-busy={savingLabOrder || undefined}>{#if savingLabOrder}<LoaderCircle class="animate-spin" />{/if}<FlaskConical size={14} aria-hidden="true" /> {savingLabOrder ? 'Ordering…' : 'Order lab tests'}</Button>
          </form>
        {:else if detail.encounter.status !== 'IN_PROGRESS'}
          <p class="text-muted-foreground text-sm">Encounter closed — lab orders can only be added while it is open.</p>
        {:else}
          <p class="text-muted-foreground text-sm">A clinician adds lab orders for this encounter.</p>
        {/if}
      </Card>
      </div>
