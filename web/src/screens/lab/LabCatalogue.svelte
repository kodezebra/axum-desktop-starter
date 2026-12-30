<script lang="ts">
  import { Card } from '../../lib/components/ui/card/index.js';
  import { Table, TableHeader, TableBody, TableRow, TableHead, TableCell } from '../../lib/components/ui/table/index.js';
  import { createMutation } from '@tanstack/svelte-query';
  import { archiveLabTest, restoreLabTest, setLabTestPrice, ugx, type LabTest } from '../../lib/api';
  import * as AlertDialog from '../../lib/components/ui/alert-dialog/index.js';
  import { Button } from '../../lib/components/ui/button/index.js';
  import * as ToggleGroup from '../../lib/components/ui/toggle-group/index.js';
  import { showToast } from '../../lib/store.svelte';
  import { Plus } from '@lucide/svelte';
  import { Input } from '../../lib/components/ui/input/index.js';

  let {
    tests,
    catalogueFilter = $bindable('active'),
    onReload,
    onAdd,
    onEdit,
  }: {
    tests: LabTest[];
    catalogueFilter?: string;
    onReload: () => Promise<void>;
    onAdd: () => void;
    onEdit: (t: LabTest) => void;
  } = $props();

  let priceQuery = $state('');
  let showComponentOnly = $state(false);
  let priceDrafts = $state<Record<string, string>>({});

  const testPriceMutation = createMutation(() => ({
    mutationFn: (v: { id: string; price: number }) => setLabTestPrice(v.id, v.price),
  }));

  const priceMatches = $derived.by(() => {
    const q = priceQuery.trim().toLowerCase();
    return tests.filter((t) => {
      if (!showComponentOnly && t.is_component_only) return false;
      if (catalogueFilter === 'unpriced' && t.price_ugx > 0) return false;
      if (!q) return true;
      return [t.display_name, t.local_code, t.category].join(' ').toLowerCase().includes(q);
    });
  });

  const priceChanged = (t: LabTest) => {
    const d = priceDrafts[t.id];
    return d !== undefined && Number(d) !== t.price_ugx;
  };
  const priceInvalid = (t: LabTest) => {
    const d = priceDrafts[t.id];
    if (d === undefined) return false;
    const n = Number(d);
    return !Number.isFinite(n) || n < 0 || !Number.isInteger(n);
  };
  const changedPriceCount = $derived(tests.filter(priceChanged).length);
  const anyPriceInvalid = $derived(tests.some(priceInvalid));

  async function saveTestPrice(t: LabTest): Promise<boolean> {
    const price = Number(priceDrafts[t.id] ?? t.price_ugx);
    if (!Number.isFinite(price) || price < 0) {
      showToast('Price must be 0 or more', 'err');
      return false;
    }
    try {
      await testPriceMutation.mutateAsync({ id: t.id, price });
      const next = { ...priceDrafts };
      delete next[t.id];
      priceDrafts = next;
      showToast(`${t.display_name} price set to ${ugx(price)}`);
      await onReload();
      return true;
    } catch (e) {
      showToast(e instanceof Error ? e.message : 'Could not save price', 'err');
      return false;
    }
  }

  async function savePriceAndAdvance(t: LabTest) {
    if (!priceChanged(t) || priceInvalid(t)) return;
    const ok = await saveTestPrice(t);
    if (!ok) return;
    const idx = priceMatches.findIndex((x) => x.id === t.id);
    const next = priceMatches[idx + 1];
    if (next) {
      requestAnimationFrame(() => {
        const el = document.getElementById(`la-price-${next.id}`);
        el?.scrollIntoView({ block: 'center' });
        el?.focus();
        (el as HTMLInputElement | null)?.select();
      });
    }
  }

  async function saveAllPrices() {
    const changed = tests.filter((t) => priceChanged(t) && !priceInvalid(t));
    if (!changed.length) return;
    let ok = 0;
    let failed = 0;
    for (const t of changed) {
      if (await saveTestPrice(t)) ok += 1;
      else failed += 1;
    }
    showToast(
      failed ? `Saved ${ok}, ${failed} failed — remaining values kept` : `Saved ${ok} price${ok === 1 ? '' : 's'}`,
      failed && !ok ? 'err' : 'ok',
    );
  }

  let removeTestFor = $state<LabTest | null>(null);
  let removeTestOpen = $state(false);
  let removingTest = $state(false);

  export function promptArchive(t: LabTest) {
    removeTestFor = t;
    removeTestOpen = true;
  }

  async function submitRemoveTest() {
    const t = removeTestFor;
    if (!t || removingTest) return;
    removingTest = true;
    try {
      await archiveLabTest(t.id);
      showToast(`${t.display_name} archived`);
      removeTestFor = null;
      await onReload();
    } catch (e) {
      showToast(e instanceof Error ? e.message : 'Archive failed', 'err');
    } finally {
      removingTest = false;
    }
  }

  async function submitRestoreTest(t: LabTest) {
    try {
      await restoreLabTest(t.id);
      showToast(`${t.display_name} restored to catalogue`);
      await onReload();
    } catch (e) {
      showToast(e instanceof Error ? e.message : 'Restore failed', 'err');
    }
  }
</script>

<Card class="gap-0 p-4">
  <div class="flex flex-wrap items-start gap-2">
    <div class="min-w-0 flex-1">
      <h4 class="mb-1 font-semibold">Lab &amp; imaging prices</h4>
      <p class="text-muted-foreground mb-2 text-xs">
        Tests priced UGX 0 are hidden from ordering. Set prices below to enable them; changes apply to future orders.
      </p>
    </div>
    <Button variant="default" class="min-h-8" onclick={onAdd}><Plus size={14} aria-hidden="true" /> Add test</Button>
  </div>
  <div class="mb-2 flex flex-wrap items-center gap-2">
    <Input class="min-h-8 min-w-52 flex-1" type="text" placeholder="Search tests…" aria-label="Search tests to price" bind:value={priceQuery} />
    <ToggleGroup.Root
      type="single"
      value={catalogueFilter}
      onValueChange={(v) => {
        if (v) catalogueFilter = v;
      }}
      aria-label="Catalogue segment"
      class="flex flex-wrap gap-2"
    >
      {#each [
        { value: 'active', label: 'Active' },
        { value: 'unpriced', label: 'Needs price' },
        { value: 'archived', label: 'Archived' },
      ] as opt (opt.value)}
        <ToggleGroup.Item value={opt.value}>{opt.label}</ToggleGroup.Item>
      {/each}
    </ToggleGroup.Root>
    <label class="text-muted-foreground flex cursor-pointer items-center gap-1.5 text-xs">
      <input type="checkbox" bind:checked={showComponentOnly} />
      Show panel sub-tests
    </label>
  </div>
  <div class="table-wrap">
    <Table>
      <TableHeader>
        <TableRow>
          <TableHead scope="col">Test</TableHead>
          <TableHead scope="col">Current</TableHead>
          <TableHead scope="col">New price (UGX)</TableHead>
          <TableHead scope="col">Status</TableHead>
          <TableHead scope="col"><span class="sr-only">Actions</span></TableHead>
        </TableRow>
      </TableHeader>
      <TableBody>
        {#each priceMatches as t (t.id)}
          {@const draft = priceDrafts[t.id]}
          {@const changed = priceChanged(t)}
          {@const invalid = priceInvalid(t)}
          <TableRow class={changed ? 'bg-accent' : ''}>
            <TableCell>
              <span class="font-semibold">{t.display_name}</span>{#if !t.is_active}<span class="text-muted-foreground ml-1 text-xs font-semibold">Archived</span>{/if}<br />
              <span class="text-muted-foreground text-xs">{t.local_code} · {t.category}{t.is_panel ? ' · panel' : ''}</span>
            </TableCell>
            <TableCell class="font-mono">{ugx(t.price_ugx)}</TableCell>
            <TableCell>
              <Input id={`la-price-${t.id}`} class={`min-h-8 w-36 text-right font-mono ${invalid ? 'ring-2 ring-destructive' : ''}`} type="text" inputmode="numeric" aria-label={`Price for ${t.display_name}`} aria-invalid={invalid || undefined} disabled={!t.is_active} value={draft ?? String(t.price_ugx)} oninput={(e) => (priceDrafts = { ...priceDrafts, [t.id]: (e.currentTarget as HTMLInputElement).value })} onfocus={(e) => e.currentTarget.select()} onblur={() => { if (changed && !invalid) void saveTestPrice(t); }} onkeydown={(e) => {
                  if (e.key === 'Enter') {
                    e.preventDefault();
                    void savePriceAndAdvance(t);
                  }
                }} />
            </TableCell>
            <TableCell>
              {#if invalid}
                <span class="text-xs font-semibold text-destructive">Invalid</span>
              {:else if changed}
                <span class="text-xs font-semibold text-warning">Unsaved</span>
              {:else if t.price_ugx === 0}
                <span class="text-xs font-semibold text-warning">Hidden (UGX 0)</span>
              {:else}
                <span class="text-muted-foreground">—</span>
              {/if}
            </TableCell>
            <TableCell class="whitespace-nowrap">
              {#if t.is_active}
                <Button class="min-h-8" variant="ghost" onclick={() => onEdit(t)}>Edit</Button>
                <Button class="min-h-8" variant="ghost" onclick={() => promptArchive(t)}>Archive</Button>
              {:else}
                <Button variant="secondary" class="min-h-8" onclick={() => void submitRestoreTest(t)}>Restore</Button>
              {/if}
            </TableCell>
          </TableRow>
        {/each}
        {#if !priceMatches.length}<TableRow><TableCell colspan={5} class="text-muted-foreground">No tests match.</TableCell></TableRow>{/if}
      </TableBody>
    </Table>
  </div>
  <div class="sticky bottom-0 mt-2 flex flex-wrap items-center gap-2 border-t border-border bg-card py-2">
    <span class="text-sm">
      <strong>{changedPriceCount} unsaved change{changedPriceCount === 1 ? '' : 's'}</strong>
      {#if anyPriceInvalid}<span class="font-semibold text-destructive"> · some values invalid</span>{/if}
    </span>
    <span class="text-muted-foreground ml-auto hidden text-xs sm:inline">Enter in a price saves it and moves to the next test.</span>
    <Button variant="default" class="min-h-8" disabled={!changedPriceCount || anyPriceInvalid} onclick={() => void saveAllPrices()}>
      Save all prices
    </Button>
  </div>
</Card>

<AlertDialog.Root bind:open={removeTestOpen}>
  <AlertDialog.Portal>
    <AlertDialog.Overlay class="bg-black/50" />
    <AlertDialog.Content class="w-[min(92vw,440px)] bg-card text-card-foreground p-5 gap-0 data-[size=default]:max-w-[440px] data-[size=default]:sm:max-w-[440px]">
      <AlertDialog.Header class="text-left place-items-start">
        <AlertDialog.Title class="text-lg font-semibold">Archive this test?</AlertDialog.Title>
        {#if removeTestFor}<AlertDialog.Description>Archive {removeTestFor.display_name} ({removeTestFor.local_code})? It will no longer be offered for new orders. Past orders and results stay intact.</AlertDialog.Description>{/if}
      </AlertDialog.Header>
      <AlertDialog.Footer class="mx-0 mb-0 mt-5 border-t-0 bg-transparent p-0 rounded-none flex-row justify-end">
        <AlertDialog.Cancel>Cancel</AlertDialog.Cancel>
        <AlertDialog.Action
          variant="destructive"
          disabled={removingTest}
          onclick={() => {
            void submitRemoveTest();
            removeTestOpen = false;
          }}>{removingTest ? 'Archiving…' : 'Archive test'}</AlertDialog.Action
        >
      </AlertDialog.Footer>
    </AlertDialog.Content>
  </AlertDialog.Portal>
</AlertDialog.Root>
