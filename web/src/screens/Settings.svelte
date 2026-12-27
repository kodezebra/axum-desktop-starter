<script lang="ts">
  import { Card } from '../lib/components/ui/card/index.js';
  import { Table, TableHeader, TableBody, TableRow, TableHead, TableCell } from '../lib/components/ui/table/index.js';
  import { Label } from '../lib/components/ui/label/index.js';
  import {
    createPatient,
    downloadBackup,
    getBillingMode,
    getConsultationFee,
    getDiagnostics,
    createNotePhrase,
    deleteNotePhrase,
    getFacility,
    getVitalsDefaults,
    listNotePhrases,
    getLogs,
    listPatients,
    restoreDatabase,
    setBillingMode,
    setConsultationFee,
    setVitalsDefaults,
    setFacility,
    type BillingMode,
    type FacilityProfile,
    type VitalsDefaults,
    ugx,
  } from '../lib/api';
  import { applyTheme, showToast, store } from '../lib/store.svelte';
  import { Button, buttonVariants } from '../lib/components/ui/button/index.js';
  import { cn } from '../lib/utils.js';
  import Field from '../lib/components/ui/Field.svelte';
  import { Download, Moon, Sun, LoaderCircle } from '@lucide/svelte';
  import * as ToggleGroup from '../lib/components/ui/toggle-group/index.js';
  import * as AlertDialog from '../lib/components/ui/alert-dialog/index.js';
  import { escapeHtml, facilityAddressLine, invalidateFacilityCache, letterhead, loadFacility } from '../lib/printReport';
  import PrintPreview from '../lib/components/PrintPreview.svelte';
  import { SYSTEM_PHRASES } from '../lib/phrases';
  import { DEFAULT_VITALS } from '../lib/vitalsDefaults';
  import { createQuery, useQueryClient } from '@tanstack/svelte-query';
  import { Input } from '../lib/components/ui/input/index.js';
  import { Textarea } from '../lib/components/ui/textarea/index.js';
  import { Checkbox } from '../lib/components/ui/checkbox/index.js';

  const qc = useQueryClient();
  // Diagnostics (incl. integrity_check) hold the DB lock while
  // scanning, so they stay manual: queries stay disabled until the
  // Refresh button refetches them. Never auto-load on realtime ticks.
  const diagQuery = createQuery(() => ({
    queryKey: ['diagnostics'],
    queryFn: () => getDiagnostics(),
    enabled: false,
  }));
  const diag = $derived(diagQuery.data ?? null);
  const logsQuery = createQuery(() => ({
    queryKey: ['logs'],
    queryFn: () => getLogs(120),
    enabled: false,
  }));
  const logs = $derived(logsQuery.data ?? '');
  let busy = $state(false);
  let restoreFile = $state<File | null>(null);
  let restoreOpen = $state(false);
  let importRows = $state<Record<string, unknown>[] | null>(null);
  let importOpen = $state(false);
  let feeInput = $state('');
  let savingFee = $state(false);

  // Admin settings are query-owned; the form fields are local drafts
  // seeded once from the query (same pattern as vitals defaults).
  const feeQuery = createQuery(() => ({
    queryKey: ['consultation-fee'],
    queryFn: () => getConsultationFee(),
    enabled: store.user?.role === 'ADMIN',
    staleTime: 120_000,
  }));
  let feeSynced = false;
  $effect(() => {
    if (!feeSynced && feeQuery.data) {
      feeSynced = true;
      feeInput = String(feeQuery.data.consultation_fee_ugx);
    }
  });

  const modeQuery = createQuery(() => ({
    queryKey: ['billing-mode'],
    queryFn: () => getBillingMode(),
    enabled: store.user?.role === 'ADMIN',
    staleTime: 120_000,
  }));
  let billingMode = $state<BillingMode>('per_service');
  let savingMode = $state(false);
  let modeSynced = false;
  $effect(() => {
    if (!modeSynced && modeQuery.data) {
      modeSynced = true;
      billingMode = modeQuery.data.billing_mode;
    }
  });

  let facility = $state<FacilityProfile>({
    name: 'DrOryx', phone: '', address: '', city: '', email: '', website: '', tax_id: '', receipt_footer: '', invoice_paper: 'a4', lab_paper: 'a4', show_icd_refs: true, logo_data_url: null,
  });
  let savingFacility = $state(false);
  const facilityQuery = createQuery(() => ({
    queryKey: ['facility'],
    queryFn: () => getFacility(),
    enabled: store.user?.role === 'ADMIN',
    staleTime: 120_000,
  }));
  let facilitySynced = false;
  $effect(() => {
    if (!facilitySynced && facilityQuery.data) {
      facilitySynced = true;
      facility = facilityQuery.data;
    }
  });

  async function fileToDataUrl(file: File): Promise<string> {
    if (file.type === 'image/svg+xml') {
      if (file.size > 200_000) throw new Error('svg too large');
      const text = await file.text();
      return `data:image/svg+xml;charset=utf-8,${encodeURIComponent(text)}`;
    }
    const bitmap = await createImageBitmap(file);
    const scale = Math.min(1, 512 / Math.max(bitmap.width, bitmap.height));
    const canvas = document.createElement('canvas');
    canvas.width = Math.max(1, Math.round(bitmap.width * scale));
    canvas.height = Math.max(1, Math.round(bitmap.height * scale));
    const ctx = canvas.getContext('2d');
    if (!ctx) throw new Error('no canvas');
    ctx.drawImage(bitmap, 0, 0, canvas.width, canvas.height);
    bitmap.close();
    return canvas.toDataURL('image/png');
  }

  async function onLogoFile(e: Event) {
    const input = e.currentTarget as HTMLInputElement;
    const file = input.files?.[0];
    input.value = '';
    if (!file) return;
    if (file.size > 2_000_000) return showToast('Logo must be under 2 MB', 'err');
    try {
      facility.logo_data_url = await fileToDataUrl(file);
    } catch {
      showToast('Could not read that logo file', 'err');
    }
  }

  async function submitFacility(ev: SubmitEvent) {
    ev.preventDefault();
    if (savingFacility) return;
    savingFacility = true;
    try {
      facility = await setFacility(facility);
      invalidateFacilityCache();
      void qc.invalidateQueries({ queryKey: ['facility'] });
      showToast('Facility details saved — printed documents updated');
    } catch (err) {
      showToast(err instanceof Error ? err.message : 'Could not save facility details', 'err');
    } finally {
      savingFacility = false;
    }
  }

  const phrasesQuery = createQuery(() => ({
    queryKey: ['note-phrases', store.user?.user_id ?? ''],
    queryFn: () => listNotePhrases(),
    enabled: !!store.user?.user_id,
    staleTime: 120_000,
  }));
  const phrases = $derived(phrasesQuery.data ?? []);
  let phraseForm = $state({ abbreviation: '', expansion: '' });
  let savingPhrase = $state(false);

  let printOpen = $state(false);
  let printTitle = $state('');
  let printBody = $state('');
  let printFacility = $state<FacilityProfile | null>(null);

  async function printPhraseReference() {
    const fac = await loadFacility().catch(() => null);
    printFacility = fac;
    const merged = new Map<string, { expansion: string; source: string }>();
    for (const [abbr, expansion] of Object.entries(SYSTEM_PHRASES)) {
      merged.set(abbr, { expansion, source: 'System' });
    }
    for (const ph of phrases) merged.set(ph.abbreviation.toLowerCase(), { expansion: ph.expansion, source: 'Yours' });
    const rows = [...merged.entries()]
      .sort(([a], [b]) => a.localeCompare(b))
      .map(
        ([abbr, info]) =>
          `<TableRow><TableCell class="mono">.${escapeHtml(abbr)}</td><TableCell>${escapeHtml(info.expansion)}</td><TableCell>${escapeHtml(info.source)}</td></tr>`,
      )
      .join('');
    printTitle = 'Note phrase reference';
    printBody =
      letterhead('Note phrases', fac) +
      `<div class="doc-title">Note phrase reference</div>` +
      `<p class="doc-sub">Type the trigger followed by Space or Enter in a SOAP note field.</p>` +
      `<table class="report"><TableHeader><TableRow><TableHead>Trigger</th><TableHead>Expands to</th><TableHead>Source</th></tr></thead><TableBody>${rows}</tbody></table>` +
      `<div class="footer"><span>Keep this by the workstation — your phrases are also listed in Settings.</span></div>`;
    printOpen = true;
  }

  // String-backed for the text inputs (Firefox number fields reject junk
  // invisibly); converted to numbers only at submit.
  const vitalsAsText = (d: VitalsDefaults): Record<keyof VitalsDefaults, string> =>
    Object.fromEntries(Object.entries(d).map(([k, v]) => [k, String(v)])) as Record<keyof VitalsDefaults, string>;
  const vitalsAsNumbers = (d: Record<keyof VitalsDefaults, string>): VitalsDefaults =>
    Object.fromEntries(Object.entries(d).map(([k, v]) => [k, Number(v)])) as unknown as VitalsDefaults;
  let vitalsForm = $state<Record<keyof VitalsDefaults, string>>(vitalsAsText(DEFAULT_VITALS));
  const VITAL_RANGES: { label: string; low: keyof VitalsDefaults; high: keyof VitalsDefaults }[] = [
    { label: 'Temp °C', low: 'temp_low', high: 'temp_high' },
    { label: 'Systolic mmHg', low: 'systolic_low', high: 'systolic_high' },
    { label: 'Diastolic mmHg', low: 'diastolic_low', high: 'diastolic_high' },
    { label: 'Pulse /min', low: 'pulse_low', high: 'pulse_high' },
    { label: 'Resp rate /min', low: 'resp_low', high: 'resp_high' },
    { label: 'SpO₂ %', low: 'spo2_low', high: 'spo2_high' },
    { label: 'Glucose mg/dL', low: 'glucose_low', high: 'glucose_high' },
  ];
  let savingVitalsDefaults = $state(false);
  const vitalsDefaultsQuery = createQuery(() => ({
    queryKey: ['vitals-defaults'],
    queryFn: () => getVitalsDefaults(),
    enabled: store.user?.role === 'ADMIN',
    staleTime: 120_000,
  }));
  let vitalsSynced = false;
  $effect(() => {
    if (!vitalsSynced && vitalsDefaultsQuery.data) {
      vitalsSynced = true;
      vitalsForm = vitalsAsText(vitalsDefaultsQuery.data);
    }
  });

  async function submitVitalsDefaults(ev: SubmitEvent) {
    ev.preventDefault();
    if (savingVitalsDefaults) return;
    savingVitalsDefaults = true;
    try {
      vitalsForm = vitalsAsText(await setVitalsDefaults(vitalsAsNumbers(vitalsForm)));
      void qc.invalidateQueries({ queryKey: ['vitals-defaults'] });
      showToast('Vitals reference ranges saved');
      const { invalidateVitalsCache } = await import('../lib/vitalsDefaults');
      invalidateVitalsCache();
    } catch (err) {
      showToast(err instanceof Error ? err.message : 'Could not save ranges', 'err');
    } finally {
      savingVitalsDefaults = false;
    }
  }

  async function submitPhrase(ev: SubmitEvent) {
    ev.preventDefault();
    if (savingPhrase) return;
    savingPhrase = true;
    try {
      const saved = await createNotePhrase(phraseForm.abbreviation, phraseForm.expansion);
      void qc.invalidateQueries({ queryKey: ['note-phrases'] });
      phraseForm = { abbreviation: '', expansion: '' };
      showToast(`Phrase .${saved.abbreviation} saved`);
    } catch (err) {
      showToast(err instanceof Error ? err.message : 'Could not save phrase', 'err');
    } finally {
      savingPhrase = false;
    }
  }

  async function removePhrase(id: string) {
    try {
      await deleteNotePhrase(id);
      void qc.invalidateQueries({ queryKey: ['note-phrases'] });
    } catch (err) {
      showToast(err instanceof Error ? err.message : 'Could not delete phrase', 'err');
    }
  }

  async function submitFee(ev: SubmitEvent) {
    ev.preventDefault();
    if (savingFee) return;
    savingFee = true;
    try {
      const r = await setConsultationFee(Number(feeInput));
      feeInput = String(r.consultation_fee_ugx);
      void qc.invalidateQueries({ queryKey: ['consultation-fee'] });
      showToast(`Consultation fee set to ${ugx(r.consultation_fee_ugx)} — applies to invoices generated from now on`);
    } catch (e) {
      showToast(e instanceof Error ? e.message : 'Could not save fee', 'err');
    } finally {
      savingFee = false;
    }
  }

  async function submitMode(ev: SubmitEvent) {
    ev.preventDefault();
    if (savingMode) return;
    savingMode = true;
    try {
      const r = await setBillingMode(billingMode);
      billingMode = r.billing_mode;
      void qc.invalidateQueries({ queryKey: ['billing-mode'] });
      showToast(
        r.billing_mode === 'per_service'
          ? 'Billing mode: cashier collects step by step (consultation fee prepaid at check-in)'
          : 'Billing mode: patient pays once at checkout',
      );
    } catch (e) {
      showToast(e instanceof Error ? e.message : 'Could not save billing mode', 'err');
    } finally {
      savingMode = false;
    }
  }

  async function loadDiag() {
    await Promise.all([diagQuery.refetch(), logsQuery.refetch()]);
  }


  function stepZoom(delta: number) {
    store.zoom = Math.min(150, Math.max(75, store.zoom + delta));
    applyTheme();
  }

  async function exportPatients() {
    try {
      const patients = await listPatients('');
      const payload = {
        exportedAt: new Date().toISOString(),
        app: 'droryx',
        patients: patients.map((p) => ({
          first_name: p.first_name,
          middle_name: p.middle_name,
          last_name: p.last_name,
          sex: p.sex,
          date_of_birth: p.date_of_birth,
          phone: p.phone,
          address: p.address,
          next_of_kin: p.next_of_kin,
          next_of_kin_phone: p.next_of_kin_phone,
          allergies: p.allergies,
          blood_group: p.blood_group,
          chronic_conditions: p.chronic_conditions,
          billing_account_id: null,
        })),
      };
      const url = URL.createObjectURL(new Blob([JSON.stringify(payload, null, 2)], { type: 'application/json' }));
      const a = document.createElement('a');
      a.href = url;
      a.download = 'patients-export.json';
      a.click();
      URL.revokeObjectURL(url);
      showToast(`Exported ${patients.length} patients`);
    } catch (e) {
      showToast(e instanceof Error ? e.message : 'Export failed', 'err');
    }
  }

  async function importPatients(ev: Event) {
    const input = ev.target as HTMLInputElement;
    const file = input.files?.[0];
    input.value = '';
    if (!file) return;
    try {
      const parsed = JSON.parse(await file.text()) as { patients?: Record<string, unknown>[] } | Record<string, unknown>[];
      const rows = Array.isArray(parsed) ? parsed : (parsed.patients ?? []);
      if (!rows.length) return showToast('No patient rows found in that file', 'err');
      importRows = rows;
      importOpen = true;
    } catch (e) {
      showToast(e instanceof Error ? e.message : 'Could not read that file', 'err');
    }
  }

  async function runImport() {
    const rows = importRows;
    if (!rows || busy) return;
    busy = true;
    try {
      let ok = 0;
      let failed = 0;
      for (const row of rows) {
        try {
          await createPatient({
            first_name: row.first_name,
            middle_name: row.middle_name ?? null,
            last_name: row.last_name,
            sex: row.sex ?? 'U',
            date_of_birth: row.date_of_birth ?? null,
            phone: row.phone ?? null,
            address: row.address ?? null,
            next_of_kin: row.next_of_kin ?? null,
            next_of_kin_phone: row.next_of_kin_phone ?? null,
            allergies: row.allergies ?? null,
            blood_group: row.blood_group ?? null,
            chronic_conditions: row.chronic_conditions ?? null,
            billing_account_id: null,
          });
          ok += 1;
        } catch {
          failed += 1;
        }
      }
      showToast(`Import complete: ${ok} created (fresh patient numbers)${failed ? `, ${failed} failed` : ''}`, failed && !ok ? 'err' : 'ok');
    } catch (e) {
      showToast(e instanceof Error ? e.message : 'Import failed', 'err');
    } finally {
      busy = false;
      importRows = null;
    }
  }

  async function doBackup() {
    busy = true;
    try {
      await downloadBackup();
      showToast('Backup downloaded');
    } catch (e) {
      showToast(e instanceof Error ? e.message : 'Backup failed', 'err');
    } finally {
      busy = false;
    }
  }

  function doRestore(ev: Event) {
    const input = ev.target as HTMLInputElement;
    const file = input.files?.[0];
    input.value = '';
    if (!file) return;
    restoreFile = file;
    restoreOpen = true;
  }

  async function doRestoreConfirmed() {
    if (!restoreFile || busy) return;
    busy = true;
    try {
      await restoreDatabase(restoreFile);
      showToast('Restore staged — server restarting…');
    } catch (e) {
      showToast(e instanceof Error ? e.message : 'Restore failed', 'err');
    } finally {
      busy = false;
      restoreFile = null;
    }
  }
</script>

<div class="grid gap-4 @4xl:grid-cols-2">
  <div class="space-y-4">
    <Card class="gap-0 p-4">
      <h3 class="mb-3 font-semibold">Appearance</h3>
      <Label>Theme</Label>
      <ToggleGroup.Root
        type="single"
        value={store.theme}
        onValueChange={(v) => {
          if (v) {
            store.theme = v as 'light' | 'dark';
            applyTheme();
          }
        }}
        aria-label="Theme"
        class="flex flex-wrap gap-2"
      >
        {#each [
          { value: 'light', label: 'Light', icon: Sun },
          { value: 'dark', label: 'Dark', icon: Moon },
        ] as opt (opt.value)}
          {@const Icon = opt.icon}
          <ToggleGroup.Item value={opt.value}><Icon size={15} aria-hidden="true" />{opt.label}</ToggleGroup.Item>
        {/each}
      </ToggleGroup.Root>
      <div class="mt-4">
        <Label>Table density</Label>
        <ToggleGroup.Root
          type="single"
          value={store.density}
          onValueChange={(v) => {
            if (v) {
              store.density = v as 'compact' | 'comfortable' | 'large';
              applyTheme();
            }
          }}
          aria-label="Table density"
          class="flex flex-wrap gap-2"
        >
          {#each [
            { value: 'compact', label: 'Compact' },
            { value: 'comfortable', label: 'Comfortable' },
            { value: 'large', label: 'Large' },
          ] as opt (opt.value)}
            <ToggleGroup.Item value={opt.value}>{opt.label}</ToggleGroup.Item>
          {/each}
        </ToggleGroup.Root>
        <p class="text-muted-foreground mt-1 text-xs">Row spacing for all tables. Large is easiest to read at a distance.</p>
      </div>
      <div class="mt-3 flex items-center gap-2">
        <Label>Display zoom</Label>
        <Button variant="secondary" onclick={() => stepZoom(-10)}>−</Button>
        <span>{store.zoom}%</span>
        <Button variant="secondary" onclick={() => stepZoom(10)}>+</Button>
        <Button variant="secondary" onclick={() => { store.zoom = 100; applyTheme(); }}>Reset</Button>
      </div>
    </Card>

    {#if store.user?.role === 'ADMIN'}
      <Card class="gap-0 p-4">
        <h3 class="mb-2 font-semibold">Pricing</h3>
        <p class="text-muted-foreground mb-3 text-sm">
          Consultation fee on new visit bills from now on; existing invoices keep their amounts.
          In step-by-step mode it is collected at check-in when set above zero. Lab and medicine
          prices are edited in the Laboratory and Pharmacy screens.
        </p>
        <form class="flex items-end gap-2" onsubmit={submitFee}>
          <Field label="Consultation fee (UGX)" forId="se-consultation-fee" class="flex-1">
            <Input id="se-consultation-fee" type="text" inputmode="numeric" required bind:value={feeInput} placeholder="0" />
          </Field>
          <Button variant="default" type="submit" disabled={savingFee} aria-busy={savingFee || undefined}>{#if savingFee}<LoaderCircle class="animate-spin" />{/if}Save fee</Button>
        </form>
        <form class="mt-4" onsubmit={submitMode}>
          <Label>How patients pay</Label>
          <ToggleGroup.Root
            type="single"
            size="sm"
            value={billingMode}
            onValueChange={(v) => {
              if (v) billingMode = v as 'per_service' | 'checkout';
            }}
            aria-label="Billing mode"
            class="flex flex-wrap gap-2"
          >
            {#each [
              { value: 'per_service', label: 'At cashier, step by step' },
              { value: 'checkout', label: 'Once at checkout' },
            ] as opt (opt.value)}
              <ToggleGroup.Item value={opt.value}>{opt.label}</ToggleGroup.Item>
            {/each}
          </ToggleGroup.Root>
          <p class="text-muted-foreground mt-1 text-xs">
            Step by step: cashier collects consultation fee at check-in, lab fee when the test is
            ordered, medicine fee when prepared — doctors, lab and pharmacy never handle money.
            Checkout: one payment at the end of the visit. The bill itself is automatic in both modes.
          </p>
          <Button variant="default" type="submit" class="mt-2" disabled={savingMode} aria-busy={savingMode || undefined}>{#if savingMode}<LoaderCircle class="animate-spin" />{/if}Save billing mode</Button>
        </form>
      </Card>
    {/if}

    {#if store.user?.role === 'ADMIN'}
      <Card class="gap-0 p-4">
        <h3 class="mb-2 font-semibold">Facility &amp; documents</h3>
        <p class="text-muted-foreground mb-3 text-sm">
          Name, contacts and logo printed on invoices, receipts and lab results.
          Leave a field empty to hide it on documents.
        </p>
        <form onsubmit={submitFacility}>
          <div class="grid grid-cols-1 @sm:grid-cols-2 gap-2">
            <Field label="Facility name" forId="se-facility-name" class="@sm:col-span-2"><Input id="se-facility-name" maxlength={120} bind:value={facility.name} /></Field>
            <Field label="Phone" forId="se-facility-phone"><Input id="se-facility-phone" maxlength={40} bind:value={facility.phone} /></Field>
            <Field label="Email" forId="se-facility-email"><Input id="se-facility-email" type="email" maxlength={254} bind:value={facility.email} /></Field>
            <Field label="Website" forId="se-facility-website"><Input id="se-facility-website" maxlength={200} bind:value={facility.website} placeholder="example.com" /></Field>
            <Field label="Tax ID" forId="se-facility-tax-id"><Input id="se-facility-tax-id" maxlength={60} bind:value={facility.tax_id} /></Field>
            <Field label="Address" forId="se-facility-address" class="@sm:col-span-2"><Textarea id="se-facility-address" rows={2} maxlength={500} bind:value={facility.address} /></Field>
            <Field label="City" forId="se-facility-city" hint="Shown alone on thermal receipts"><Input id="se-facility-city" maxlength={80} bind:value={facility.city} placeholder="Mukono" /></Field>
            <Field label="Receipt footer" forId="se-facility-footer" class="@sm:col-span-2"><Input id="se-facility-footer" maxlength={500} bind:value={facility.receipt_footer} placeholder="Thank you." /></Field>
            <Field label="Invoice paper" forId="se-facility-invoice-paper">
              <select id="se-facility-invoice-paper" class="input" bind:value={facility.invoice_paper}>
                <option value="a4">A4</option><option value="a5">A5</option><option value="thermal80">Thermal 80mm</option><option value="thermal58">Thermal 58mm</option>
              </select>
            </Field>
            <Field label="Lab result paper" forId="se-facility-lab-paper">
              <select id="se-facility-lab-paper" class="input" bind:value={facility.lab_paper}>
                <option value="a4">A4</option><option value="a5">A5</option><option value="thermal80">Thermal 80mm</option><option value="thermal58">Thermal 58mm</option>
              </select>
            </Field>
          </div>
          <div class="mt-3 flex flex-wrap items-center gap-2">
            <Label class="mb-0">Logo</Label>
            <label class={cn(buttonVariants({ variant: 'secondary' }))}>
              Upload logo…
              <input type="file" accept="image/png,image/jpeg,image/webp,image/svg+xml" class="hidden" onchange={onLogoFile} />
            </label>
            {#if facility.logo_data_url}
              <img src={facility.logo_data_url} alt="Facility logo preview" class="h-10 w-auto rounded border border-border bg-card px-1" />
              <Button type="button" size="sm" variant="ghost" onclick={() => (facility.logo_data_url = null)}>Remove</Button>
            {/if}
            <span class="text-muted-foreground text-xs">PNG/JPG/WebP/SVG, under 2 MB; large images are shrunk automatically.</span>
          </div>
          <div class="mt-3 rounded-lg border border-border bg-card p-3" aria-hidden="true">
            <div class="flex items-center gap-3 border-b-[3px] border-primary pb-2">
              {#if facility.logo_data_url}
                <img src={facility.logo_data_url} alt="" class="h-10 w-auto object-contain" />
              {/if}
              <div class="min-w-0">
                <p class="truncate font-extrabold">{facility.name || 'Dr Oryx'}</p>
                <p class="text-muted-foreground truncate text-[11px]">
                  {[facilityAddressLine(facility.address, facility.city), [facility.phone, facility.email, facility.website].filter(Boolean).join(' · ')].filter(Boolean).join(' · ') || 'Clinic · Laboratory · Pharmacy'}
                </p>
              </div>
              <span class="text-muted-foreground ml-auto shrink-0 text-xs">Invoice INV-…</span>
            </div>
            <p class="text-muted-foreground mt-1 text-[11px]">Letterhead preview</p>
          </div>
          <label class="mt-3 flex min-h-11 items-center gap-2 text-sm">
            <Checkbox class="h-5 w-5 shrink-0" bind:checked={facility.show_icd_refs} />
            <span>Show ICD-10 references <span class="text-muted-foreground text-xs">(in consultation diagnoses and printed documents; codes are still stored and used for suggestions)</span></span>
          </label>
          <Button variant="default" type="submit" class="mt-3" disabled={savingFacility} aria-busy={savingFacility || undefined}>{#if savingFacility}<LoaderCircle class="animate-spin" />{/if}Save facility details</Button>
        </form>
      </Card>
    {/if}

    {#if store.user?.role === 'ADMIN'}
      <Card class="gap-0 p-4">
        <h3 class="mb-2 font-semibold">Vitals reference ranges</h3>
        <p class="text-muted-foreground mb-3 text-sm">
          Normal ranges shown beside vitals entry; values outside flag amber (SpO₂ far below flags red).
          Changes apply to new entries everywhere.
        </p>
        <form onsubmit={submitVitalsDefaults}>
          <div class="grid grid-cols-2 gap-2 lg:grid-cols-3">
            {#each VITAL_RANGES as range (range.label)}
              {@const label = range.label}
              {@const lowKey = range.low}
              {@const highKey = range.high}
              <Field label={label}>
                <span class="flex items-center gap-1">
                  <Input class="font-mono" type="text" inputmode="decimal" aria-label={`${label} low`} bind:value={vitalsForm[lowKey]} />
                  <span class="text-muted-foreground" aria-hidden="true">–</span>
                  <Input class="font-mono" type="text" inputmode="decimal" aria-label={`${label} high`} bind:value={vitalsForm[highKey]} />
                </span>
              </Field>
            {/each}
            <Field label="Pain flag at or above">
              <Input class="font-mono" type="text" inputmode="decimal" aria-label="Pain flag threshold" bind:value={vitalsForm.pain_high} />
            </Field>
          </div>
          <Button variant="default" type="submit" class="mt-3" disabled={savingVitalsDefaults} aria-busy={savingVitalsDefaults || undefined}>{#if savingVitalsDefaults}<LoaderCircle class="animate-spin" />{/if}Save ranges</Button>
        </form>
      </Card>
    {/if}

    <Card class="gap-0 p-4">
      <div class="mb-2 flex items-center gap-2">
        <h3 class="font-semibold">Note phrases</h3>
        <Button size="sm" variant="ghost" class="ml-auto" onclick={() => void printPhraseReference()}>Print reference</Button>
      </div>
      <p class="text-muted-foreground mb-3 text-sm">
        Type <span class="font-mono">.abbreviation</span> followed by Space or Enter in a SOAP note to expand it.
        Your phrases follow your login; system phrases are available to everyone.
      </p>
      {#if phrases.length}
        <ul class="mb-3 space-y-1 text-sm">
          {#each phrases as ph (ph.id)}
            <li class="flex items-center gap-2">
              <span class="font-mono font-semibold">.{ph.abbreviation}</span>
              <span class="min-w-0 flex-1 truncate">{ph.expansion}</span>
              <Button size="sm" variant="ghost" onclick={() => removePhrase(ph.id)}>Delete</Button>
            </li>
          {/each}
        </ul>
      {:else}
        <p class="text-muted-foreground mb-3 text-sm">No personal phrases yet.</p>
      {/if}
      <form class="grid gap-2 sm:grid-cols-[180px_1fr_auto] sm:items-end" onsubmit={submitPhrase}>
        <Field label="Abbreviation" forId="se-phrase-abbr"><Input id="se-phrase-abbr" class="font-mono" required maxlength={24} bind:value={phraseForm.abbreviation} placeholder="malaria-plan" /></Field>
        <Field label="Expansion" forId="se-phrase-expansion"><Input id="se-phrase-expansion" required maxlength={1000} bind:value={phraseForm.expansion} placeholder="Text inserted into the note…" /></Field>
        <Button variant="default" type="submit" disabled={savingPhrase} aria-busy={savingPhrase || undefined}>{#if savingPhrase}<LoaderCircle class="animate-spin" />{/if}Save phrase</Button>
      </form>
      <p class="text-muted-foreground mt-3 text-xs">
        System phrases:
        {#each Object.keys(SYSTEM_PHRASES) as abbr (abbr)}
          <span class="font-mono">.{abbr}</span>{' '}
        {/each}
      </p>
    </Card>

    <Card class="gap-0 p-4">
      <h3 class="mb-2 font-semibold">Your data</h3>
      <p class="text-muted-foreground mb-3 text-sm">
        Export writes all patients as JSON. Import creates them as <strong>new</strong> patients with
        fresh numbers. Backups/restores are whole-database snapshots (administrator only).
      </p>
      <div class="flex flex-wrap gap-2">
        <Button variant="secondary" disabled={busy} onclick={exportPatients}><Download size={14} aria-hidden="true" /> Export patients JSON</Button>
        <label class={cn(buttonVariants({ variant: 'secondary' }))}>
          Import patients…
          <input type="file" accept=".json,application/json" class="hidden" onchange={importPatients} />
        </label>
        <Button variant="secondary" disabled={busy} onclick={doBackup}>Download backup</Button>
        <label class={cn(buttonVariants({ variant: 'destructive' }))}>
          Restore database…
          <input type="file" accept=".db,application/octet-stream" class="hidden" onchange={doRestore} />
        </label>
      </div>
      {#if diag}
        <dl class="mt-3 grid grid-cols-[130px_1fr] gap-y-1 text-sm">
          <dt class="text-muted-foreground">Data folder</dt><dd class="break-all">{diag.dataDir}</dd>
          <dt class="text-muted-foreground">Integrity</dt><dd>{diag.integrity}</dd>
        </dl>
      {/if}
    </Card>
  </div>

  <Card class="gap-0 p-4">
    <div class="mb-2 flex items-center gap-2">
      <h3 class="font-semibold">Recent log</h3>
      <Button variant="secondary" onclick={loadDiag} class="ml-auto">Refresh</Button>
    </div>
    <pre class="max-h-[480px] overflow-auto rounded-lg border p-3 text-xs border-border bg-secondary">{logs || 'Select Refresh to load diagnostics and logs (administrator sign-in required).'}</pre>
  </Card>
</div>

<PrintPreview bind:open={printOpen} title={printTitle} bodyHtml={printBody} docKind="lab" facility={printFacility} />

<AlertDialog.Root bind:open={restoreOpen}>
  <AlertDialog.Portal>
    <AlertDialog.Overlay class="bg-black/50" />
    <AlertDialog.Content class="w-[min(92vw,440px)] bg-card text-card-foreground p-5 gap-0 data-[size=default]:max-w-[440px] data-[size=default]:sm:max-w-[440px]">
      <AlertDialog.Header class="text-left place-items-start">
        <AlertDialog.Title class="text-lg font-semibold">Restore this database?</AlertDialog.Title>
        <AlertDialog.Description>Restore {restoreFile?.name ?? 'the selected file'}? The current database is backed up first, then the server restarts with the restored data.</AlertDialog.Description>
      </AlertDialog.Header>
      <AlertDialog.Footer class="mx-0 mb-0 mt-5 border-t-0 bg-transparent p-0 rounded-none flex-row justify-end">
        <AlertDialog.Cancel>Cancel</AlertDialog.Cancel>
        <AlertDialog.Action
          variant="destructive"
          onclick={() => {
            void doRestoreConfirmed();
            restoreOpen = false;
          }}>Restore database</AlertDialog.Action
        >
      </AlertDialog.Footer>
    </AlertDialog.Content>
  </AlertDialog.Portal>
</AlertDialog.Root>

<AlertDialog.Root bind:open={importOpen}>
  <AlertDialog.Portal>
    <AlertDialog.Overlay class="bg-black/50" />
    <AlertDialog.Content class="w-[min(92vw,440px)] bg-card text-card-foreground p-5 gap-0 data-[size=default]:max-w-[440px] data-[size=default]:sm:max-w-[440px]">
      <AlertDialog.Header class="text-left place-items-start">
        <AlertDialog.Title class="text-lg font-semibold">Import patients?</AlertDialog.Title>
        <AlertDialog.Description>{importRows?.length ?? 0} patients will be created as new records with fresh patient numbers. If they already exist, they will be duplicated. Continue?</AlertDialog.Description>
      </AlertDialog.Header>
      <AlertDialog.Footer class="mx-0 mb-0 mt-5 border-t-0 bg-transparent p-0 rounded-none flex-row justify-end">
        <AlertDialog.Cancel>Cancel</AlertDialog.Cancel>
        <AlertDialog.Action
          onclick={() => {
            void runImport();
            importOpen = false;
          }}>Import patients</AlertDialog.Action
        >
      </AlertDialog.Footer>
    </AlertDialog.Content>
  </AlertDialog.Portal>
</AlertDialog.Root>
