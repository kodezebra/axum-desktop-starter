<script lang="ts">
  import { createLabTest, getLabTest, ugx, updateLabTest, uuid, type LabTest, type LabTestDetail } from '../../lib/api';
  import { Badge } from '../../lib/components/ui/badge/index.js';
  import { Button } from '../../lib/components/ui/button/index.js';
  import * as Dialog from '../../lib/components/ui/dialog/index.js';
  import * as AlertDialog from '../../lib/components/ui/alert-dialog/index.js';
  import { focusFirstField } from '../../lib/utils.js';
  let discardOpen = $state(false);
  import Field from '../../lib/components/ui/Field.svelte';
  import * as Select from '../../lib/components/ui/select/index.js';
  import { showToast } from '../../lib/store.svelte';
  import { FlaskConical, Layers, Plus, X, LoaderCircle } from '@lucide/svelte';
  import {
    GROUP_TEMPLATES,
    QUICK_PRESETS,
    STANDARD_SPECIMENS,
    TUBE_TYPES,
    UNIT_CHIPS,
    parseLineList,
    resolveTube,
    toggleQuickIn,
    tubeSelection,
    typeLabel,
    type BuilderPart,
  } from './labHelpers';
  import { Input } from '../../lib/components/ui/input/index.js';
  import { Textarea } from '../../lib/components/ui/textarea/index.js';

  let {
    open = $bindable(false),
    editFor = $bindable<LabTest | null>(null),
    tests,
    onSaved,
    onArchive,
  }: {
    open?: boolean;
    editFor?: LabTest | null;
    tests: LabTest[];
    onSaved: (saved: LabTestDetail) => Promise<void> | void;
    onArchive?: (t: LabTest) => void;
  } = $props();

  let saving = $state(false);
  let detailsOpen = $state(false);
  let form = $state({
    display_name: '',
    category: '',
    specimen_type: '',
    tube_type: '',
    unit: '',
    ref_low: '',
    ref_high: '',
    price_ugx: '',
    value_type: 'NUMERIC',
  });
  let otherTube = $state('');
  let quickText = $state('');
  let codedText = $state('');
  let codedNormal = $state<string[]>([]);
  let comment = $state('');
  let parts = $state<BuilderPart[]>([]);
  let partNameInput = $state('');
  let preserved = $state<{
    synonyms: string | null;
    loinc_code: string | null;
    ref_text: string | null;
    critical_low: number | null;
    critical_high: number | null;
  } | null>(null);
  let snapshot = $state('');
  let loadedForId = '';

  const isEdit = $derived(!!editFor);
  const specimenOptions = $derived([...new Set([...STANDARD_SPECIMENS, ...tests.map((t) => t.specimen_type).filter(Boolean)])]);
  const categoryOptions = $derived([...new Set(tests.map((t) => t.category).filter(Boolean))].sort());
  const unitOptions = $derived([...new Set(tests.map((t) => t.unit).filter((u): u is string => Boolean(u)))].sort());

  function currentSnapshot() {
    return JSON.stringify({ form, otherTube, quickText, codedText, codedNormal, comment, parts });
  }
  const dirty = $derived(open && currentSnapshot() !== snapshot);

  function resetForm() {
    form = { display_name: '', category: '', specimen_type: '', tube_type: '', unit: '', ref_low: '', ref_high: '', price_ugx: '', value_type: 'NUMERIC' };
    otherTube = '';
    quickText = '';
    codedText = '';
    codedNormal = [];
    comment = '';
    parts = [];
    partNameInput = '';
    detailsOpen = false;
    preserved = null;
    snapshot = currentSnapshot();
  }

  $effect(() => {
    if (!open) {
      loadedForId = '';
      return;
    }
    if (!editFor) {
      if (loadedForId !== 'NEW') {
        loadedForId = 'NEW';
        resetForm();
      }
      return;
    }
    if (loadedForId === editFor.id) return;
    loadedForId = editFor.id;
    const target = editFor;
    void (async () => {
      try {
        const d = await getLabTest(target.id);
        const tube = tubeSelection(d.tube_type);
        form = {
          display_name: d.display_name,
          category: d.category ?? '',
          specimen_type: d.specimen_type ?? '',
          tube_type: tube.tube_type,
          unit: d.unit ?? '',
          ref_low: d.ref_low != null ? String(d.ref_low) : '',
          ref_high: d.ref_high != null ? String(d.ref_high) : '',
          price_ugx: d.price_ugx > 0 ? String(d.price_ugx) : '',
          value_type: d.value_type,
        };
        otherTube = tube.other;
        quickText = d.quick_comments.join('\n');
        codedText = d.allowed_values.join('\n');
        codedNormal = [...d.normal_values];
        comment = d.plain_explanation ?? '';
        parts = d.components.map((c) => ({
          key: c.id,
          name: c.display_name,
          existingId: c.id,
          valueType: c.value_type,
          unit: c.unit ?? '',
          quick: c.quick_comments ?? [],
          refLow: c.ref_low != null ? String(c.ref_low) : '',
          refHigh: c.ref_high != null ? String(c.ref_high) : '',
          codedText: c.allowed_values.join('\n'),
        }));
        partNameInput = '';
        detailsOpen = Boolean(d.category || d.specimen_type || d.tube_type);
        preserved = {
          synonyms: d.synonyms,
          loinc_code: d.loinc_code,
          ref_text: d.ref_text,
          critical_low: d.critical_low,
          critical_high: d.critical_high,
        };
        snapshot = currentSnapshot();
      } catch (e) {
        showToast(e instanceof Error ? e.message : 'Could not load test', 'err');
        open = false;
      }
    })();
  });

  function applyTemplate(tpl: (typeof GROUP_TEMPLATES)[number]) {
    parts = tpl.parts.map((p) => ({
      key: uuid(),
      name: p.name,
      valueType: p.type,
      unit: p.unit ?? '',
      quick: p.quick ?? [],
      refLow: '',
      refHigh: '',
      codedText: '',
    }));
    form.value_type = 'PANEL';
    if (!form.display_name.trim()) form.display_name = tpl.name;
  }

  const partSuggestions = $derived(
    partNameInput.trim()
      ? tests
          .filter(
            (t) =>
              !t.is_panel &&
              !parts.some((p) => p.existingId === t.id || p.name.toLowerCase() === t.display_name.toLowerCase()) &&
              t.display_name.toLowerCase().includes(partNameInput.trim().toLowerCase()),
          )
          .slice(0, 6)
      : [],
  );

  function addPartFromTest(t: LabTest) {
    if (parts.some((p) => p.existingId === t.id)) return;
    parts = [
      ...parts,
      {
        key: uuid(),
        name: t.display_name,
        existingId: t.id,
        valueType: t.value_type,
        unit: t.unit ?? '',
        quick: t.quick_comments ?? [],
        refLow: '',
        refHigh: '',
        codedText: '',
      },
    ];
    partNameInput = '';
  }

  function addTypedPart() {
    const name = partNameInput.trim();
    if (!name) return;
    const ex = tests.find((t) => !t.is_panel && t.display_name.toLowerCase() === name.toLowerCase());
    if (ex) return addPartFromTest(ex);
    if (parts.some((p) => p.name.toLowerCase() === name.toLowerCase())) {
      partNameInput = '';
      return;
    }
    parts = [...parts, { key: uuid(), name, valueType: 'TEXT', unit: '', quick: [], refLow: '', refHigh: '', codedText: '' }];
    partNameInput = '';
  }

  async function resolveParts(): Promise<string[]> {
    const ids: string[] = [];
    for (const part of parts) {
      if (part.existingId) {
        if (!ids.includes(part.existingId)) ids.push(part.existingId);
        continue;
      }
      const existing = tests.find((t) => !t.is_panel && t.display_name.toLowerCase() === part.name.toLowerCase());
      if (existing) {
        if (!ids.includes(existing.id)) ids.push(existing.id);
        continue;
      }
      const isNum = part.valueType === 'NUMERIC';
      const created = await createLabTest({
        display_name: part.name,
        category: form.category || null,
        specimen_type: form.specimen_type || null,
        unit: isNum && part.unit ? part.unit : null,
        ref_low: isNum && part.refLow ? Number(part.refLow) : null,
        ref_high: isNum && part.refHigh ? Number(part.refHigh) : null,
        price_ugx: 0,
        value_type: part.valueType,
        synonyms: null,
        tube_type: resolveTube(form.tube_type, otherTube),
        loinc_code: null,
        critical_low: null,
        critical_high: null,
        ref_text: null,
        allowed_values: part.valueType === 'CODED' ? parseLineList(part.codedText) : [],
        normal_values: [],
        plain_explanation: null,
        quick_comments: part.quick,
        component_ids: [],
      });
      if (!ids.includes(created.id)) ids.push(created.id);
    }
    return ids;
  }

  async function submit(ev: SubmitEvent) {
    ev.preventDefault();
    if (saving) return;
    const price = Number(form.price_ugx);
    if (!Number.isFinite(price) || price <= 0 || !Number.isInteger(price)) {
      return showToast('Enter a price greater than UGX 0', 'err');
    }
    const isNumeric = form.value_type === 'NUMERIC';
    const isPanel = form.value_type === 'PANEL';
    const isCoded = form.value_type === 'CODED';
    const quick = form.value_type === 'TEXT' || isCoded ? parseLineList(quickText) : [];
    if (quick.length > 12) return showToast('At most 12 quick phrases', 'err');
    const codedOptions = isCoded ? parseLineList(codedText) : [];
    if (isCoded && !codedOptions.length) return showToast('Add at least one choice for “Pick one”', 'err');
    if (isPanel && !parts.length) return showToast('Add at least one part inside the group', 'err');

    saving = true;
    try {
      const resolvedPanelIds = isPanel ? await resolveParts() : [];
      const payload = {
        display_name: form.display_name,
        category: form.category || null,
        specimen_type: form.specimen_type || null,
        unit: isNumeric ? form.unit || null : null,
        ref_low: isNumeric && form.ref_low ? Number(form.ref_low) : null,
        ref_high: isNumeric && form.ref_high ? Number(form.ref_high) : null,
        price_ugx: price,
        value_type: form.value_type,
        synonyms: preserved?.synonyms ?? null,
        tube_type: resolveTube(form.tube_type, otherTube),
        loinc_code: preserved?.loinc_code ?? null,
        critical_low: preserved?.critical_low ?? null,
        critical_high: preserved?.critical_high ?? null,
        ref_text: preserved?.ref_text ?? null,
        allowed_values: codedOptions,
        normal_values: codedNormal.filter((v) => codedOptions.includes(v)),
        plain_explanation: comment.trim() || null,
        quick_comments: quick,
        component_ids: isPanel ? [...new Set(resolvedPanelIds)] : [],
      };
      const saved = editFor ? await updateLabTest(editFor.id, payload) : await createLabTest(payload);
      showToast(editFor ? `${form.display_name} updated` : 'Test added to catalogue');
      open = false;
      editFor = null;
      await onSaved(saved);
    } catch (e) {
      showToast(e instanceof Error ? e.message : 'Save failed', 'err');
    } finally {
      saving = false;
    }
  }
</script>

{#snippet testFooter(requestClose: () => void)}
  <div class="flex flex-wrap items-center gap-2">
    {#if isEdit && editFor && onArchive}
      <Button variant="destructive" class="min-h-11" onclick={() => { const t = editFor!; open = false; onArchive!(t); }}>Archive test</Button>
    {/if}
    <span class="ml-auto flex gap-2">
      <Button variant="secondary" type="button" class="min-h-11" onclick={requestClose}>Cancel</Button>
      <Button variant="default" class="min-h-11" type="submit" form="lab-test-form" disabled={saving} aria-busy={saving || undefined}>{#if saving}<LoaderCircle class="animate-spin" />{/if}
        {#if !isEdit}<Plus size={14} aria-hidden="true" />{/if}
        {saving ? 'Saving…' : isEdit ? 'Save changes' : 'Add test'}
      </Button>
    </span>
  </div>
{/snippet}

<Dialog.Root bind:open>
  <Dialog.Portal>
    <Dialog.Overlay class="bg-black/50" />
    <Dialog.Content
      showCloseButton={false}
      onOpenAutoFocus={focusFirstField}
      onInteractOutside={(e) => {
        if (dirty) {
          e.preventDefault();
          discardOpen = true;
        }
      }}
      onEscapeKeydown={(e) => {
        if (dirty) {
          e.preventDefault();
          discardOpen = true;
        }
      }}
      class="bg-card text-card-foreground gap-0 p-0 max-w-none sm:max-w-none top-auto inset-x-0 bottom-0 flex max-h-[88vh] translate-x-0 translate-y-0 flex-col rounded-t-xl border-t border-border shadow-xl sm:top-0 sm:left-auto sm:h-full sm:max-h-none sm:w-[min(92vw,600px)] sm:rounded-none sm:border-t-0 sm:border-l"
    >
      <div class="flex shrink-0 items-start gap-3 px-5 pt-5 pb-4">
        <div class="min-w-0 flex-1">
          <Dialog.Title class="text-lg font-semibold">{editFor ? `Edit ${editFor.display_name}` : 'Add test'}</Dialog.Title>
          <Dialog.Description class="sr-only">{editFor ? `Edit ${editFor.display_name}` : 'Add test'}</Dialog.Description>
        </div>
        <Button
          variant="ghost"
          size="icon-sm"
          class="shrink-0"
          aria-label="Close"
          onclick={() => {
            if (dirty) discardOpen = true;
            else open = false;
          }}><X size={16} /></Button
        >
      </div>
      <div class="min-h-0 flex-1 overflow-y-auto px-5 pb-5 @container">
  <form id="lab-test-form" class="grid grid-cols-1 gap-2 @sm:grid-cols-2" onsubmit={submit}>
    <Field label="Name" forId="la-display-name" required class="@sm:col-span-2">
      <Input id="la-display-name" required placeholder="e.g. Urinalysis, Hemoglobin, Malaria slide" bind:value={form.display_name} />
    </Field>
    <Field label="Price (UGX)" forId="la-price-ugx" required hint="Must be greater than 0 to appear in ordering">
      <Input id="la-price-ugx" class="font-mono" type="text" inputmode="numeric" required placeholder="e.g. 10000" bind:value={form.price_ugx} />
    </Field>
    <Field label="Note for lab (optional)" forId="la-test-comment" hint="Shown under the test name when entering results." class="@sm:col-span-2">
      <Input id="la-test-comment" placeholder="e.g. Analyse within 2 hours, keep refrigerated" bind:value={comment} />
    </Field>

    <div class="@sm:col-span-2">
      <p class="mb-1 block text-[11px] font-semibold uppercase tracking-[0.04em] text-muted-foreground">Is this…</p>
      <div class="grid grid-cols-2 gap-2" role="group" aria-label="Single test or group">
        <button
          type="button"
          aria-pressed={form.value_type !== 'PANEL'}
          class="min-h-[64px] rounded-lg border p-3 text-left {form.value_type !== 'PANEL' ? 'border-primary bg-accent' : 'border-border'}"
          onclick={() => { if (form.value_type === 'PANEL') form.value_type = 'NUMERIC'; }}
        >
          <span class="flex items-center gap-2 font-semibold"><FlaskConical size={16} aria-hidden="true" /> One result</span>
          <span class="text-muted-foreground mt-1 block text-xs">Lab types ONE answer (Hb, Malaria slide)</span>
        </button>
        <button
          type="button"
          aria-pressed={form.value_type === 'PANEL'}
          class="min-h-[64px] rounded-lg border p-3 text-left {form.value_type === 'PANEL' ? 'border-primary bg-accent' : 'border-border'}"
          onclick={() => (form.value_type = 'PANEL')}
        >
          <span class="flex items-center gap-2 font-semibold"><Layers size={16} aria-hidden="true" /> Group of results</span>
          <span class="text-muted-foreground mt-1 block text-xs">Many answers, one price (Urinalysis)</span>
        </button>
      </div>
    </div>

    {#if form.value_type === 'PANEL'}
      {#if !isEdit}
        <div class="@sm:col-span-2">
          <p class="mb-1 block text-[11px] font-semibold uppercase tracking-[0.04em] text-muted-foreground">Start fast (optional)</p>
          <div class="flex flex-wrap gap-2">
            {#each GROUP_TEMPLATES as tpl (tpl.name)}
              <Button variant="secondary" class="min-h-11" onclick={() => applyTemplate(tpl)}>{tpl.name}</Button>
            {/each}
          </div>
        </div>
      {/if}
      <div class="@sm:col-span-2">
        <p class="mb-1 block text-[11px] font-semibold uppercase tracking-[0.04em] text-muted-foreground">What's inside?</p>
        {#if !parts.length}<p class="text-muted-foreground mb-2 text-sm">No parts yet — tap a template above or add below.</p>{/if}
        <div class="mb-2 space-y-2">
          {#each parts as part (part.key)}
            <div class="space-y-2 rounded-lg border border-border p-2">
              <div class="flex items-center gap-2">
                <span class="min-w-0 flex-1 font-semibold">{part.name}</span>
                {#if part.existingId}
                  <Badge variant="outline">{typeLabel(part.valueType)}</Badge>
                {:else}
                  <span class="flex shrink-0 gap-1" role="group" aria-label={`Result type for ${part.name}`}>
                    <button type="button" aria-pressed={part.valueType === 'NUMERIC'} class="min-h-10 min-w-10 rounded border px-2 font-mono text-sm {part.valueType === 'NUMERIC' ? 'border-primary bg-primary text-primary-foreground' : 'border-border'}" onclick={() => (parts = parts.map((p) => (p.key === part.key ? { ...p, valueType: 'NUMERIC' } : p)))}>123</button>
                    <button type="button" aria-pressed={part.valueType === 'TEXT'} class="min-h-10 min-w-10 rounded border px-2 text-sm {part.valueType === 'TEXT' ? 'border-primary bg-primary text-primary-foreground' : 'border-border'}" onclick={() => (parts = parts.map((p) => (p.key === part.key ? { ...p, valueType: 'TEXT' } : p)))}>Abc</button>
                    <button type="button" aria-pressed={part.valueType === 'CODED'} class="min-h-10 min-w-12 rounded border px-2 text-sm {part.valueType === 'CODED' ? 'border-primary bg-primary text-primary-foreground' : 'border-border'}" onclick={() => (parts = parts.map((p) => (p.key === part.key ? { ...p, valueType: 'CODED' } : p)))}>Pick</button>
                  </span>
                {/if}
                <Button variant="ghost" class="min-h-10 shrink-0" aria-label={`Remove ${part.name}`} onclick={() => (parts = parts.filter((p) => p.key !== part.key))}><X size={16} aria-hidden="true" /></Button>
              </div>
              {#if !part.existingId && part.valueType === 'NUMERIC'}
                <div class="flex flex-wrap items-center gap-1">
                  {#each UNIT_CHIPS as u (u)}
                    <button type="button" aria-pressed={part.unit === u} class="min-h-9 rounded-full border border-border px-3 text-xs {part.unit === u ? 'border-primary bg-primary text-primary-foreground' : ''}" onclick={() => (parts = parts.map((p) => (p.key === part.key ? { ...p, unit: u } : p)))}>{u}</button>
                  {/each}
                  <Input class="w-24" value={part.unit} aria-label={`Unit for ${part.name}`} placeholder="Unit" oninput={(e) => (parts = parts.map((p) => (p.key === part.key ? { ...p, unit: e.currentTarget.value } : p)))} />
                </div>
                <div class="flex gap-2">
                  <Input class="flex-1 font-mono" type="text" inputmode="decimal" value={part.refLow} aria-label={`Normal from for ${part.name}`} placeholder="Normal from (optional)" oninput={(e) => (parts = parts.map((p) => (p.key === part.key ? { ...p, refLow: e.currentTarget.value } : p)))} />
                  <Input class="flex-1 font-mono" type="text" inputmode="decimal" value={part.refHigh} aria-label={`Normal to for ${part.name}`} placeholder="to (optional)" oninput={(e) => (parts = parts.map((p) => (p.key === part.key ? { ...p, refHigh: e.currentTarget.value } : p)))} />
                </div>
              {:else if !part.existingId && part.valueType === 'TEXT'}
                <div class="flex flex-wrap gap-1">
                  {#each QUICK_PRESETS as q (q)}
                    <button type="button" aria-pressed={part.quick.includes(q)} class="min-h-9 rounded-full border border-border px-3 text-xs {part.quick.includes(q) ? 'border-primary bg-primary text-primary-foreground' : ''}" onclick={() => (parts = parts.map((p) => (p.key === part.key ? { ...p, quick: p.quick.includes(q) ? p.quick.filter((x) => x !== q) : [...p.quick, q] } : p)))}>{q}</button>
                  {/each}
                </div>
              {:else if !part.existingId && part.valueType === 'CODED'}
                <Textarea rows={2} value={part.codedText} aria-label={`Choices for ${part.name}`} placeholder={"Choices, one per line\nPositive\nNegative"} oninput={(e) => (parts = parts.map((p) => (p.key === part.key ? { ...p, codedText: e.currentTarget.value } : p)))} />
              {/if}
            </div>
          {/each}
        </div>
        {#if partSuggestions.length}
          <div class="mb-2 flex flex-wrap gap-2">
            {#each partSuggestions as t (t.id)}
              <Button variant="secondary" class="min-h-10" onclick={() => addPartFromTest(t)}>{t.display_name} · {typeLabel(t.value_type)}</Button>
            {/each}
          </div>
        {/if}
        <div class="flex gap-2">
          <Input class="min-w-0 flex-1" bind:value={partNameInput} aria-label="Search existing tests or type a new part" placeholder="Search existing or type a new part…" onkeydown={(e) => { if (e.key === 'Enter') { e.preventDefault(); addTypedPart(); } }} />
          <Button variant="secondary" class="min-h-11 shrink-0" disabled={partNameInput.trim() === ''} onclick={addTypedPart}>Add part</Button>
        </div>
      </div>
      <div class="@sm:col-span-2">
        <p class="mb-1 block text-[11px] font-semibold uppercase tracking-[0.04em] text-muted-foreground">Preview — how lab will enter it</p>
        <div class="space-y-1 rounded-lg border border-border bg-secondary p-3">
          <p class="text-sm font-semibold">{form.display_name.trim() || 'Group'} · {ugx(Number(form.price_ugx) || 0)} <span class="text-muted-foreground font-normal">(charged once)</span></p>
          {#each parts as part (part.key)}
            <div class="flex items-center gap-2 text-sm">
              <span class="min-w-0 flex-1 truncate">{part.name}</span>
              {#if part.valueType === 'NUMERIC'}
                <span class="inline-block min-w-28 rounded border border-border bg-card px-2 py-1 text-right font-mono text-xs">12.5{part.unit ? ` ${part.unit}` : ''}</span>
              {:else if part.valueType === 'CODED'}
                <span class="inline-block min-w-28 rounded border border-border bg-card px-2 py-1 text-xs">{parseLineList(part.codedText)[0] ?? 'Pick…'}</span>
              {:else}
                <span class="inline-block min-w-28 rounded border border-border bg-card px-2 py-1 text-xs">Type…</span>
              {/if}
            </div>
          {/each}
          {#if !parts.length}<p class="text-muted-foreground text-xs">No parts yet.</p>{/if}
        </div>
      </div>
    {:else}
      <div class="@sm:col-span-2">
        <p class="mb-1 block text-[11px] font-semibold uppercase tracking-[0.04em] text-muted-foreground">How will lab type the answer?</p>
        <div class="grid grid-cols-3 gap-2" role="group" aria-label="Result type">
          <button type="button" aria-pressed={form.value_type === 'NUMERIC'} class="min-h-[76px] rounded-lg border p-3 text-center {form.value_type === 'NUMERIC' ? 'border-primary bg-accent' : 'border-border'}" onclick={() => (form.value_type = 'NUMERIC')}>
            <span class="inline-block rounded border border-border-strong bg-secondary px-2 py-1 font-mono text-sm">13.5</span>
            <span class="mt-1 block font-semibold">A number</span>
          </button>
          <button type="button" aria-pressed={form.value_type === 'TEXT'} class="min-h-[76px] rounded-lg border p-3 text-center {form.value_type === 'TEXT' ? 'border-primary bg-accent' : 'border-border'}" onclick={() => (form.value_type = 'TEXT')}>
            <span class="inline-block rounded border border-border-strong bg-secondary px-2 py-1 text-sm">Positive</span>
            <span class="mt-1 block font-semibold">Words</span>
          </button>
          <button type="button" aria-pressed={form.value_type === 'CODED'} class="min-h-[76px] rounded-lg border p-3 text-center {form.value_type === 'CODED' ? 'border-primary bg-accent' : 'border-border'}" onclick={() => (form.value_type = 'CODED')}>
            <span class="inline-block rounded border border-border-strong bg-secondary px-2 py-1 text-sm">Positive ▾</span>
            <span class="mt-1 block font-semibold">Pick one</span>
          </button>
        </div>
      </div>

      {#if form.value_type === 'NUMERIC'}
        <div class="@sm:col-span-2">
          <p class="mb-1 block text-[11px] font-semibold uppercase tracking-[0.04em] text-muted-foreground">Unit</p>
          <div class="flex flex-wrap gap-1">
            {#each UNIT_CHIPS as u (u)}
              <button type="button" aria-pressed={form.unit === u} class="min-h-9 rounded-full border border-border px-3 text-xs {form.unit === u ? 'border-primary bg-primary text-primary-foreground' : ''}" onclick={() => (form.unit = u)}>{u}</button>
            {/each}
            <button type="button" aria-pressed={form.unit === ''} class="min-h-9 rounded-full border border-border px-3 text-xs {form.unit === '' ? 'border-primary bg-primary text-primary-foreground' : ''}" onclick={() => (form.unit = '')}>none</button>
          </div>
        </div>
        <Field label="Unit (or type your own)" forId="la-unit" class="@sm:col-span-2"><Input id="la-unit" list="la-unit-list" bind:value={form.unit} /></Field>
        <datalist id="la-unit-list">{#each unitOptions as u (u)}<option value={u}></option>{/each}</datalist>
        <Field label="Normal from (optional)" forId="la-ref-low"><Input id="la-ref-low" class="font-mono" type="text" inputmode="decimal" placeholder="Leave blank if unsure" bind:value={form.ref_low} /></Field>
        <Field label="Normal to (optional)" forId="la-ref-high"><Input id="la-ref-high" class="font-mono" type="text" inputmode="decimal" placeholder="Leave blank if unsure" bind:value={form.ref_high} /></Field>
      {:else if form.value_type === 'TEXT'}
        <div class="@sm:col-span-2">
          <p class="mb-1 block text-[11px] font-semibold uppercase tracking-[0.04em] text-muted-foreground">Quick words lab can tap (optional)</p>
          <div class="flex flex-wrap gap-1">
            {#each QUICK_PRESETS as q (q)}
              <button type="button" aria-pressed={parseLineList(quickText).includes(q)} class="min-h-9 rounded-full border border-border px-3 text-xs {parseLineList(quickText).includes(q) ? 'border-primary bg-primary text-primary-foreground' : ''}" onclick={() => (quickText = toggleQuickIn(quickText, q))}>{q}</button>
            {/each}
          </div>
        </div>
        <Field label="Or type your own, one per line" forId="la-quick-phrases" class="@sm:col-span-2">
          <Textarea id="la-quick-phrases" rows={2} bind:value={quickText} placeholder={"Positive\nmps seen\nDone"} />
        </Field>
      {:else}
        <div class="@sm:col-span-2">
          <p class="mb-1 block text-[11px] font-semibold uppercase tracking-[0.04em] text-muted-foreground">Choices lab can pick</p>
          <div class="mb-2 flex flex-wrap gap-2">
            <Button variant="secondary" class="min-h-10" onclick={() => (codedText = [...new Set([...parseLineList(codedText), 'Positive', 'Negative'])].join('\n'))}>Positive / Negative</Button>
            <Button variant="secondary" class="min-h-10" onclick={() => (codedText = [...new Set([...parseLineList(codedText), 'Present', 'Absent'])].join('\n'))}>Present / Absent</Button>
            <Button variant="secondary" class="min-h-10" onclick={() => (codedText = [...new Set([...parseLineList(codedText), 'Reactive', 'Non-reactive'])].join('\n'))}>Reactive / Non-reactive</Button>
          </div>
          <Textarea id="la-coded-values" rows={3} aria-label="Choices, one per line" bind:value={codedText} placeholder={"One choice per line\nPositive\nNegative"} />
          {#if parseLineList(codedText).length}
            <p class="mb-1 block text-[11px] font-semibold uppercase tracking-[0.04em] text-muted-foreground mt-2">Normal answers (optional — tap)</p>
            <div class="flex flex-wrap gap-1">
              {#each parseLineList(codedText) as opt (opt)}
                <button type="button" aria-pressed={codedNormal.includes(opt)} class="min-h-9 rounded-full border border-border px-3 text-xs {codedNormal.includes(opt) ? 'border-primary bg-primary text-primary-foreground' : ''}" onclick={() => (codedNormal = codedNormal.includes(opt) ? codedNormal.filter((x) => x !== opt) : [...codedNormal, opt])}>{opt}</button>
              {/each}
            </div>
          {/if}
          <Field label="Quick detail phrases (optional)" forId="la-coded-quick" class="mt-2">
            <Textarea id="la-coded-quick" rows={2} bind:value={quickText} placeholder={"2-3 mps\nPf trophozoites"} />
          </Field>
        </div>
      {/if}
      <div class="@sm:col-span-2">
        <p class="mb-1 block text-[11px] font-semibold uppercase tracking-[0.04em] text-muted-foreground">Preview — how lab will enter it</p>
        <div class="flex items-center gap-2 rounded-lg border border-border bg-secondary p-3 text-sm">
          <span class="min-w-0 flex-1 truncate font-semibold">{form.display_name.trim() || 'New test'}</span>
          {#if form.value_type === 'NUMERIC'}
            <span class="inline-block min-w-28 rounded border border-border bg-card px-2 py-1 text-right font-mono text-xs">12.5{form.unit ? ` ${form.unit}` : ''}</span>
          {:else if form.value_type === 'CODED'}
            <span class="inline-block min-w-28 rounded border border-border bg-card px-2 py-1 text-xs">{parseLineList(codedText)[0] ?? 'Pick…'}</span>
          {:else}
            <span class="inline-block min-w-28 rounded border border-border bg-card px-2 py-1 text-xs">Type…</span>
          {/if}
          <span class="text-muted-foreground text-xs">{ugx(Number(form.price_ugx) || 0)}</span>
        </div>
      </div>
    {/if}

    <div class="@sm:col-span-2">
      <button type="button" class="min-h-11 text-sm font-semibold text-accent-foreground" aria-expanded={detailsOpen} onclick={() => (detailsOpen = !detailsOpen)}>
        {detailsOpen ? 'Hide details' : 'More details'} (optional): specimen &amp; tube
      </button>
      <datalist id="la-category-list">{#each categoryOptions as c (c)}<option value={c}></option>{/each}</datalist>
      <datalist id="la-custom-specimen-list">{#each specimenOptions as s (s)}<option value={s}></option>{/each}</datalist>
      {#if detailsOpen}
        <div class="mt-2 grid grid-cols-1 gap-2 @sm:grid-cols-2">
          <Field label="Category" forId="la-category"><Input id="la-category" list="la-category-list" bind:value={form.category} /></Field>
          <Field label="Specimen" forId="la-specimen"><Input id="la-specimen" list="la-custom-specimen-list" bind:value={form.specimen_type} placeholder="Serum, Whole blood…" /></Field>
          <Field label="Tube" class="@sm:col-span-2">
            <Select.Root
              type="single"
              value={form.tube_type === '' ? '__empty__' : form.tube_type}
              onValueChange={(v) => {
                form.tube_type = v === '__empty__' ? '' : v;
              }}
            >
              <Select.Trigger aria-label="Tube type for test" class="w-full">
                <Select.Value placeholder="— select —" />
              </Select.Trigger>
              <Select.Portal>
                <Select.Content>
                  <Select.Group>
                    {@const selectOptions = [{ value: '', label: '— select —' }, ...TUBE_TYPES.map((v) => ({ value: v, label: v }))]}}
                    {#each selectOptions as opt (opt.value)}
                      <Select.Item value={opt.value === '' ? '__empty__' : opt.value} label={opt.label}>{opt.label}</Select.Item>
                    {/each}
                  </Select.Group>
                </Select.Content>
              </Select.Portal>
            </Select.Root>
            {#if form.tube_type === 'Other'}
              <Input class="mt-1" aria-label="Other tube type" bind:value={otherTube} placeholder="e.g. Heparin - Green Top" />
            {/if}
          </Field>
        </div>
      {/if}
    </div>
  </form>
      </div>
      <div class="shrink-0 border-t border-border bg-card px-5 py-3">{@render testFooter(() => { if (dirty) discardOpen = true; else open = false; })}</div>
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
            open = false;
          }}>Discard changes</AlertDialog.Action
        >
      </AlertDialog.Footer>
    </AlertDialog.Content>
  </AlertDialog.Portal>
</AlertDialog.Root>
