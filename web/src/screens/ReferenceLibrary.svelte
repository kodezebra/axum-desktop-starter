<script lang="ts">
  import { Card } from '../lib/components/ui/card/index.js';
  import { Table, TableHeader, TableBody, TableRow, TableHead, TableCell } from '../lib/components/ui/table/index.js';
  import {
    getReferenceDatasets,
    importReferenceDataset,
    listFacilityReferences,
    referenceHistory,
    restoreFacilityReference,
    searchReferences,
    setFacilityReference,
    type ReferenceAudit,
    type ReferenceHit,
  } from '../lib/api';
  import { showToast, store } from '../lib/store.svelte';
  import { createQuery, keepPreviousData, useQueryClient } from '@tanstack/svelte-query';
  import { Button, buttonVariants } from '../lib/components/ui/button/index.js';
import { LoaderCircle, X } from '@lucide/svelte';
  import { Badge } from '../lib/components/ui/badge/index.js';
  import Field from '../lib/components/ui/Field.svelte';
  import * as Dialog from '../lib/components/ui/dialog/index.js';
  import * as AlertDialog from '../lib/components/ui/alert-dialog/index.js';
  import { cn, focusFirstField } from '../lib/utils.js';
  import { Input } from '../lib/components/ui/input/index.js';
  import { Textarea } from '../lib/components/ui/textarea/index.js';
  import { Checkbox } from '../lib/components/ui/checkbox/index.js';
  let discardOpen = $state(false);

  type Tab = { key: string; label: string; kind: string };
  const TABS: Tab[] = [
    { key: 'diagnosis', label: 'Diagnoses', kind: 'diagnosis' },
    { key: 'lab', label: 'Laboratory', kind: 'lab_test' },
    { key: 'medicine', label: 'Medicines', kind: 'medicine' },
    { key: 'unit', label: 'Units & terminology', kind: 'unit' },
    { key: 'other', label: 'Other', kind: '' },
  ];

  let tab = $state(TABS[0]);
  let query = $state('');
  let mode = $state<'active' | 'standard' | 'custom'>('active');

  const qc = useQueryClient();
  const searchQuery = createQuery(() => ({
    queryKey: ['references', 'search', tab.key, query],
    queryFn: () => searchReferences(query, tab.kind, 60),
    staleTime: 5_000,
    placeholderData: keepPreviousData,
  }));
  const facilityQuery = createQuery(() => ({
    queryKey: ['references', 'facility'],
    queryFn: () => listFacilityReferences(),
    staleTime: 5_000,
  }));
  const datasetsQuery = createQuery(() => ({
    queryKey: ['references', 'datasets'],
    queryFn: getReferenceDatasets,
    staleTime: 15_000,
  }));

  const hits = $derived(searchQuery.data ?? []);
  const visibleHits = $derived(
    hits.filter((h) =>
      mode === 'standard'
        ? h.origin === 'standard'
        : mode === 'custom'
          ? h.origin === 'custom'
          : h.enabled && !h.deprecated,
    ),
  );
  const facility = $derived(
    new Map((facilityQuery.data ?? []).map((e) => [`${e.kind}:${e.standardRefId}`, e])),
  );
  const isAdmin = $derived(store.user?.role === 'ADMIN');
  const canWrite = $derived.by(() => {
    const role = store.user?.role;
    if (!role) return false;
    if (role === 'ADMIN') return true;
    if (role === 'LABORATORY') return ['lab_test', 'unit'].includes(tab.kind);
    if (role === 'PHARMACY') return ['medicine', 'unit'].includes(tab.kind);
    if (role === 'CLINICIAN') return ['diagnosis', 'dose_template'].includes(tab.kind);
    return false;
  });

  let selected = $state<ReferenceHit | null>(null);
  let dialogOpen = $state(false);
  let saving = $state(false);
  let importBusy = $state(false);
  let history = $state<ReferenceAudit[]>([]);
  const blankForm = () => ({ enabled: true, displayNameOverride: '', descriptionOverride: '' });
  let form = $state(blankForm());
  let initialForm = $state(blankForm());
  const isDirty = $derived(JSON.stringify(form) !== JSON.stringify(initialForm));

  const when = (iso: string | null) => (iso ? new Date(iso).toLocaleString() : '—');

  function openEntry(hit: ReferenceHit) {
    selected = hit;
    const entry = facility.get(`${hit.kind}:${hit.id}`);
    form = {
      enabled: entry?.enabled ?? hit.enabled,
      displayNameOverride: entry?.displayNameOverride ?? '',
      descriptionOverride: entry?.descriptionOverride ?? '',
    };
    initialForm = { ...form };
    history = [];
    dialogOpen = true;
    void referenceHistory(hit.kind, hit.id)
      .then((rows) => {
        if (selected?.id === hit.id) history = rows;
      })
      .catch(() => {});
  }

  async function save() {
    if (!selected) return;
    saving = true;
    try {
      await setFacilityReference(selected.kind, selected.id, {
        enabled: form.enabled,
        displayNameOverride: form.displayNameOverride || null,
        descriptionOverride: form.descriptionOverride || null,
      });
      showToast('Reference settings saved');
      dialogOpen = false;
      await qc.invalidateQueries({ queryKey: ['references'] });
    } catch (e) {
      showToast(e instanceof Error ? e.message : 'Save failed', 'err');
    } finally {
      saving = false;
    }
  }

  async function restore() {
    if (!selected) return;
    try {
      await restoreFacilityReference(selected.kind, selected.id);
      showToast('Standard values restored');
      dialogOpen = false;
      await qc.invalidateQueries({ queryKey: ['references'] });
    } catch (e) {
      showToast(e instanceof Error ? e.message : 'Restore failed', 'err');
    }
  }

  async function toggle(hit: ReferenceHit) {
    const entry = facility.get(`${hit.kind}:${hit.id}`);
    try {
      await setFacilityReference(hit.kind, hit.id, {
        enabled: !hit.enabled,
        displayNameOverride: entry?.displayNameOverride ?? null,
        descriptionOverride: entry?.descriptionOverride ?? null,
        settings: entry?.settings ?? {},
      });
      await qc.invalidateQueries({ queryKey: ['references'] });
    } catch (e) {
      showToast(e instanceof Error ? e.message : 'Update failed', 'err');
    }
  }

  async function onImport(ev: Event) {
    const input = ev.target as HTMLInputElement;
    const file = input.files?.[0];
    if (!file) return;
    importBusy = true;
    try {
      const payload = JSON.parse(await file.text());
      const outcome = await importReferenceDataset(payload);
      showToast(
        `Imported ${outcome.dataset} ${outcome.version}: ${outcome.recordCount} records`,
      );
      await qc.invalidateQueries({ queryKey: ['references'] });
    } catch (e) {
      showToast(e instanceof Error ? e.message : 'Import failed', 'err');
    } finally {
      importBusy = false;
      input.value = '';
    }
  }
</script>

<div class="space-y-3">
  <Card class="gap-0 p-4">
    <div class="mb-3 flex flex-wrap items-center gap-1">
      {#each TABS as t (t.key)}
        <Button size="sm" variant={tab.key === t.key ? 'default' : 'ghost'} onclick={() => (tab = t)}>
          {t.label}
        </Button>
      {/each}
    </div>
    <div class="mb-3 flex flex-wrap items-center gap-2">
      <Input class="max-w-md" placeholder="Search by name, code or synonym…" bind:value={query} aria-label="Search references" />
      {#each [['active', 'Active'], ['standard', 'All standard'], ['custom', 'Custom']] as [key, label] (key)}
        <Button size="sm" variant={mode === key ? 'default' : 'ghost'} onclick={() => (mode = key as 'active' | 'standard' | 'custom')}>{label}</Button
        >
      {/each}
    </div>
    <div class="table-wrap">
      <Table>
        <TableHeader>
          <TableRow>
            <TableHead>Name</TableHead>
            <TableHead class="text-right">Status &amp; actions</TableHead>
          </TableRow>
        </TableHeader>
        <TableBody>
          {#each visibleHits as hit (hit.kind + ':' + hit.id)}
            <TableRow>
              <TableCell class="whitespace-normal break-words">
                <div class="font-medium">{hit.title}</div>
                {#if hit.subtitle || hit.code}
                  <div class="text-muted-foreground text-xs">
                    {#if hit.code}<span class="font-mono">{hit.code}</span>{#if hit.subtitle} · {/if}{/if}{hit.subtitle ?? ''}
                  </div>
                {/if}
              </TableCell>
              <TableCell>
                <div class="flex flex-wrap items-center justify-end gap-1.5">
                  {#if canWrite && hit.origin === 'standard'}
                    <button
                      type="button"
                      class="cursor-pointer rounded-full focus-visible:outline-2 focus-visible:outline-offset-2"
                      onclick={() => toggle(hit)}
                      title={hit.enabled ? 'Click to disable' : 'Click to enable'}
                      aria-label={hit.enabled ? `Disable ${hit.title}` : `Enable ${hit.title}`}
                    >
                      <Badge variant={hit.enabled ? 'success' : 'destructive'}>
                        {hit.enabled ? 'Enabled' : 'Disabled'}
                      </Badge>
                    </button>
                    <Button variant="secondary" size="sm" onclick={() => openEntry(hit)}>Configure</Button>
                  {:else}
                    <Badge variant={hit.enabled ? 'success' : 'destructive'}>
                      {hit.enabled ? 'Enabled' : 'Disabled'}
                    </Badge>
                    {#if hit.origin === 'custom'}
                      <span class="text-muted-foreground whitespace-normal text-xs">Managed in its workspace</span>
                    {/if}
                  {/if}
                </div>
              </TableCell>
            </TableRow>
          {/each}
          {#if !visibleHits.length}
            <TableRow><TableCell colspan={2} class="text-muted-foreground">
              {searchQuery.isLoading ? 'Loading…' : 'No references match this view.'}
            </TableCell></TableRow>
          {/if}
        </TableBody>
      </Table>
    </div>
  </Card>

  <Card class="gap-0 p-4">
    <div class="mb-2 flex flex-wrap items-center justify-between gap-2">
      <h3 class="font-semibold">Reference datasets</h3>
      {#if isAdmin}
        <label class={cn(buttonVariants({ variant: 'secondary' }), 'inline-flex cursor-pointer items-center gap-2')}>
          <input
            type="file"
            accept=".json,application/json"
            class="hidden"
            onchange={onImport}
            disabled={importBusy}
          />
          {importBusy ? 'Importing…' : 'Import dataset…'}
        </label>
      {/if}
    </div>
    <div class="table-wrap">
      <Table>
        <TableHeader>
          <TableRow>
            <TableHead>Dataset</TableHead>
            <TableHead class="hidden sm:table-cell">Version</TableHead>
            <TableHead>Records</TableHead>
            <TableHead class="hidden md:table-cell">Imported</TableHead>
          </TableRow>
        </TableHeader>
        <TableBody>
          {#each datasetsQuery.data?.datasets ?? [] as d (d.dataset)}
            <TableRow>
              <TableCell class="whitespace-normal break-words">
                <div>{d.dataset}</div>
                <div class="text-muted-foreground text-xs">{d.source}</div>
                <div class="text-muted-foreground mt-0.5 flex flex-wrap gap-x-2 text-xs md:hidden">
                  <span class="sm:hidden">v{d.version}</span>
                  <span>{when(d.importedAt)}</span>
                </div>
              </TableCell>
              <TableCell class="hidden sm:table-cell">{d.version}</TableCell>
              <TableCell>{d.recordCount}</TableCell>
              <TableCell class="text-muted-foreground hidden whitespace-normal md:table-cell">{when(d.importedAt)}</TableCell>
            </TableRow>
          {/each}
          {#if !(datasetsQuery.data?.datasets ?? []).length}
            <TableRow><TableCell colspan={4} class="text-muted-foreground">No datasets imported.</TableCell></TableRow>
          {/if}
        </TableBody>
      </Table>
    </div>
    {#if (datasetsQuery.data?.imports ?? []).length}
      <h4 class="mb-1 mt-3 text-sm font-semibold">Recent imports</h4>
      <ul class="space-y-1 text-xs">
        {#each (datasetsQuery.data?.imports ?? []).slice(0, 8) as row (row.id)}
          <li class="flex flex-wrap items-center gap-2 border-b border-border pb-1">
            <Badge variant={row.status === 'COMPLETED' ? 'success' : 'destructive'}>{row.status}</Badge>
            <span>{row.dataset} {row.version}</span>
            <span class="text-muted-foreground">{when(row.finishedAt ?? row.startedAt)}</span>
            {#if row.error}<span class="text-bad">{row.error}</span>{/if}
          </li>
        {/each}
      </ul>
    {/if}
  </Card>

  {#snippet referenceFooter(requestClose: () => void)}
    <div class="flex flex-wrap justify-end gap-2">
      {#if selected && facility.has(`${selected.kind}:${selected.id}`)}
        <Button type="button" variant="ghost" onclick={restore}>Restore standard</Button>
      {/if}
      <Button variant="secondary" type="button" onclick={() => requestClose()}>Cancel</Button>
      <Button type="button" variant="default" onclick={save} disabled={saving} aria-busy={saving || undefined}>{#if saving}<LoaderCircle class="animate-spin" />{/if}Save</Button>
    </div>
  {/snippet}

  <Dialog.Root bind:open={dialogOpen}>
    <Dialog.Portal>
      <Dialog.Overlay class="bg-black/50" />
      <Dialog.Content
        showCloseButton={false}
        onOpenAutoFocus={focusFirstField}
        onInteractOutside={(e) => {
          if (isDirty) {
            e.preventDefault();
            discardOpen = true;
          }
        }}
        onEscapeKeydown={(e) => {
          if (isDirty) {
            e.preventDefault();
            discardOpen = true;
          }
        }}
        class="bg-card text-card-foreground gap-0 p-0 max-w-none sm:max-w-none top-auto inset-x-0 bottom-0 flex max-h-[88vh] translate-x-0 translate-y-0 flex-col rounded-t-xl border-t border-border shadow-xl sm:top-0 sm:left-auto sm:h-full sm:max-h-none sm:w-[min(92vw,600px)] sm:rounded-none sm:border-t-0 sm:border-l"
      >
        <div class="flex shrink-0 items-start gap-3 px-5 pt-5 pb-4">
          <div class="min-w-0 flex-1">
            <Dialog.Title class="text-lg font-semibold">{selected ? `Configure ${selected.title}` : 'Configure reference'}</Dialog.Title>
            <Dialog.Description class="sr-only">{selected ? `Configure ${selected.title}` : 'Configure reference'}</Dialog.Description>
          </div>
          <Button
            variant="ghost"
            size="icon-sm"
            class="shrink-0"
            aria-label="Close"
            onclick={() => {
              if (isDirty) discardOpen = true;
              else dialogOpen = false;
            }}><X size={16} /></Button
          >
        </div>
        <div class="min-h-0 flex-1 overflow-y-auto px-5 pb-5 @container">
    <div class="space-y-2">
      <p class="text-muted-foreground text-sm">
        These settings apply to this facility only. The standard library is never modified.
      </p>
      <Field label="Display name" forId="rl-name" hint="Leave empty to use the standard name">
        <Input id="rl-name" bind:value={form.displayNameOverride} />
      </Field>
      <Field label="Description" forId="rl-description">
        <Textarea id="rl-description" rows={2} bind:value={form.descriptionOverride} />
      </Field>
      <label class="flex items-center gap-2">
        <Checkbox bind:checked={form.enabled} />
        Enabled for this facility
      </label>
      {#if history.length}
        <h4 class="mt-3 font-semibold">Change history</h4>
        <ul class="space-y-1 text-xs">
          {#each history as row (row.id)}
            <li class="flex flex-wrap justify-between gap-2 border-b border-border pb-1">
              <span>{row.action}</span>
              <span class="text-muted-foreground">{row.actor_device_id.slice(0, 8)} · {when(row.created_at)}</span>
            </li>
          {/each}
        </ul>
      {/if}
    </div>
        </div>
        <div class="shrink-0 border-t border-border bg-card px-5 py-3">{@render referenceFooter(() => { if (isDirty) discardOpen = true; else dialogOpen = false; })}</div>
      </Dialog.Content>
    </Dialog.Portal>
  </Dialog.Root>

  <AlertDialog.Root bind:open={discardOpen}>
    <AlertDialog.Portal>
      <AlertDialog.Overlay class="bg-black/50" />
      <AlertDialog.Content class="w-[min(92vw,440px)] bg-card text-card-foreground p-5 gap-0 data-[size=default]:max-w-[440px] data-[size=default]:sm:max-w-[440px]">
        <AlertDialog.Header class="text-left place-items-start">
          <AlertDialog.Title class="text-lg font-semibold">Discard changes?</AlertDialog.Title>
          <AlertDialog.Description>You have unsaved changes. Discard them and close?</AlertDialog.Description>
        </AlertDialog.Header>
        <AlertDialog.Footer class="mx-0 mb-0 mt-5 border-t-0 bg-transparent p-0 rounded-none flex-row justify-end">
          <AlertDialog.Cancel>Keep editing</AlertDialog.Cancel>
          <AlertDialog.Action
            variant="destructive"
            onclick={() => {
              discardOpen = false;
              dialogOpen = false;
            }}>Discard changes</AlertDialog.Action
          >
        </AlertDialog.Footer>
      </AlertDialog.Content>
    </AlertDialog.Portal>
  </AlertDialog.Root>
</div>
