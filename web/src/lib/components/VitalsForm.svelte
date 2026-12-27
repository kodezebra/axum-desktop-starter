<script lang="ts">
  import { Table, TableHeader, TableBody, TableRow, TableHead, TableCell } from './ui/table/index.js';
  import { Activity, TriangleAlert, LoaderCircle } from '@lucide/svelte';
  import { Button } from './ui/button/index.js';
  import Field from './ui/Field.svelte';
  import { showToast } from '../store.svelte';
  import { DEFAULT_VITALS, loadVitalsDefaults } from '../vitalsDefaults';
  import type { VitalsDefaults } from '../api';
  import { Input } from './ui/input/index.js';

  /**
   * Shared vitals entry: consultation (clinician adds/updates) and
   * queue triage (reception/nurse records before the encounter
   * exists). `onsubmit` receives numeric values (plus
   * `chief_complaint` when shown) and throws on failure — the form
   * then keeps its values; by default it resets on success, keeping
   * weight/height. `keepValuesAfterSubmit` leaves the saved readings
   * visible (used for triage against a queue entry).
   * Remount (`{#key}`) per encounter/queue entry; drafts restore on mount.
   */
  let {
    onsubmit,
    saving = false,
    draftKey = '',
    idPrefix = 'co',
    showComplaint = false,
    submitLabel = 'Record vitals',
    copyForward = null,
    initial = null,
    keepValuesAfterSubmit = false,
  }: {
    onsubmit: (values: Record<string, unknown>) => Promise<void>;
    saving?: boolean;
    draftKey?: string;
    idPrefix?: string;
    showComplaint?: boolean;
    submitLabel?: string;
    copyForward?: { weight: number | null; height: number | null } | null;
    /** Saved readings to populate the form with (e.g. this visit's triage vitals). */
    initial?: object | null;
    /** Keep the submitted values visible instead of blanking the form. */
    keepValuesAfterSubmit?: boolean;
  } = $props();

  const blank = () => ({
    temperature: '', blood_pressure_systolic: '', blood_pressure_diastolic: '',
    pulse: '', respiratory_rate: '', spo2: '', weight: '', height: '', blood_glucose: '', pain_score: '',
  });
  let fields = $state(blank());
  let vitalsDefaults = $state<VitalsDefaults>(DEFAULT_VITALS);
  $effect(() => {
    void loadVitalsDefaults().then((d) => (vitalsDefaults = d));
  });
  let complaint = $state('');
  // Common presenting complaints for the triage typeahead (free text
  // still allowed; mirrors the SOAP subjective chips in Consultation).
  const COMPLAINTS = [
    'Fever', 'Headache', 'Cough', 'Abdominal pain', 'Vomiting', 'Diarrhoea', 'Body weakness',
    'Chest pain', 'Shortness of breath', 'Back pain', 'Joint pain', 'Rash', 'Bleeding',
    'Dizziness', 'Loss of appetite', 'Pain', 'Swelling', 'Discharge', 'Toothache', 'Ear pain',
    'Sore throat', 'Difficulty passing urine', 'Missed period', 'Pregnancy test', 'Wound',
  ];
  let draftSavedAt = $state('');

  // Restore a local draft for this encounter / queue entry, if any.
  // Parents remount per encounter/queue entry via {#key}; the guard
  // also makes a key change without remount safe.
  let restoredFor = $state('');
  const fromInitial = (seed: object | null) => {
    const out = blank();
    if (!seed) return out;
    const rec = seed as Record<string, unknown>;
    for (const key of Object.keys(out) as (keyof typeof out)[]) {
      const v = rec[key];
      if (v != null && String(v).trim() !== '') out[key] = String(v);
    }
    return out;
  };
  $effect(() => {
    const key = draftKey;
    const seed = initial;
    if (!key || restoredFor === key) return;
    restoredFor = key;
    let saved: Record<string, string> | null = null;
    try {
      const raw = localStorage.getItem(key);
      if (raw) saved = JSON.parse(raw) as Record<string, string>;
    } catch {
      // ignore corrupt draft
    }
    if (saved) {
      fields = { ...blank(), ...saved };
      complaint = saved.chief_complaint ?? '';
    } else {
      fields = fromInitial(seed);
      complaint = String((seed as Record<string, unknown> | null)?.chief_complaint ?? '');
    }
  });

  // Text inputs (not type=number): Firefox displays junk in number fields
  // but reports value='' + badInput, blocking submit with a native bubble
  // even when digits are visible. Parse here instead: trim, comma decimal,
  // and ignore any trailing unit text ("120 cm" -> 120).
  const num = (v: unknown): number | null => {
    if (v == null) return null;
    const s = String(v).trim().replace(',', '.');
    const m = s.match(/^[+-]?(\d+(\.\d*)?|\.\d+)/);
    if (!m) return null;
    const n = Number(m[0]);
    return Number.isFinite(n) ? n : null;
  };

  // Weight/height are copy-forward stable fields, so "dirty" means a fresh reading exists.
  const coreDirty = $derived(Boolean(
    fields.temperature || fields.blood_pressure_systolic || fields.blood_pressure_diastolic ||
    fields.pulse || fields.respiratory_rate || fields.spo2 || fields.blood_glucose || fields.pain_score ||
    complaint.trim(),
  ));

  $effect(() => {
    // Copy forward stable measurements when the form is still blank.
    if (copyForward?.weight != null && fields.weight === '') fields.weight = String(copyForward.weight);
    if (copyForward?.height != null && fields.height === '') fields.height = String(copyForward.height);
  });

  // Set when saved values are shown from the host DB, so the draft effect
  // does not immediately re-save them as an unsaved local draft.
  let skipDraft = false;
  $effect(() => {
    if (!draftKey || restoredFor !== draftKey || skipDraft) return;
    if (coreDirty) {
      localStorage.setItem(draftKey, JSON.stringify({ ...fields, chief_complaint: complaint }));
      draftSavedAt = new Date().toLocaleTimeString();
    } else {
      localStorage.removeItem(draftKey);
      draftSavedAt = '';
    }
  });


  // Unified entry-table rows (same pattern as lab result entry):
  // one row per vital, reference hint, live out-of-range dot.
  type VitalKey = keyof ReturnType<typeof blank>;
  const ROWS: { key: VitalKey; label: string; suffix: string }[] = [
    { key: 'temperature', label: 'Temp', suffix: 'temp-c' },
    { key: 'blood_pressure_systolic', label: 'Systolic', suffix: 'systolic' },
    { key: 'blood_pressure_diastolic', label: 'Diastolic', suffix: 'diastolic' },
    { key: 'pulse', label: 'Pulse', suffix: 'pulse' },
    { key: 'respiratory_rate', label: 'Resp rate', suffix: 'resp-rate' },
    { key: 'spo2', label: 'SpO₂', suffix: 'spo' },
    { key: 'weight', label: 'Weight', suffix: 'weight-kg' },
    { key: 'height', label: 'Height', suffix: 'height-cm' },
    { key: 'blood_glucose', label: 'Glucose', suffix: 'glucose' },
    { key: 'pain_score', label: 'Pain', suffix: 'pain-0-10' },
  ];
  const enteredCount = $derived(ROWS.filter((r) => String(fields[r.key]).trim() !== '').length);

  function refFor(key: VitalKey): string {
    const d = vitalsDefaults;
    switch (key) {
      case 'temperature': return `${d.temp_low}–${d.temp_high} °C`;
      case 'blood_pressure_systolic': return `${d.systolic_low}–${d.systolic_high} mmHg`;
      case 'blood_pressure_diastolic': return `${d.diastolic_low}–${d.diastolic_high} mmHg`;
      case 'pulse': return `${d.pulse_low}–${d.pulse_high} /min`;
      case 'respiratory_rate': return `${d.resp_low}–${d.resp_high} /min`;
      case 'spo2': return `${d.spo2_low}–${d.spo2_high} %`;
      case 'weight': return '— kg';
      case 'height': return '— cm';
      case 'blood_glucose': return `${d.glucose_low}–${d.glucose_high} mg/dL`;
      case 'pain_score': return `0–10`;
    }
  }

  function rowFlag(key: VitalKey): { label: string; bad: boolean } | null {
    const n = num(fields[key]);
    if (n == null) return null;
    const d = vitalsDefaults;
    const out = (label: string, bad = false) => ({ label, bad });
    switch (key) {
      case 'temperature':
        return n > d.temp_high ? out('Fever') : n < d.temp_low ? out('Low temperature') : null;
      case 'spo2':
        return n < d.spo2_low - 4 ? out('Low SpO₂', true) : n < d.spo2_low ? out('Low SpO₂') : n > d.spo2_high ? out('High SpO₂') : null;
      case 'pulse':
        return n < d.pulse_low || n > d.pulse_high ? out('Pulse out of range') : null;
      case 'respiratory_rate':
        return n > d.resp_high ? out('High respiratory rate') : n < d.resp_low ? out('Low respiratory rate') : null;
      case 'blood_pressure_systolic':
        return n < d.systolic_low || n > d.systolic_high ? out('Systolic out of range') : null;
      case 'blood_pressure_diastolic':
        return n < d.diastolic_low || n > d.diastolic_high ? out('Diastolic out of range') : null;
      case 'blood_glucose':
        return n < d.glucose_low || n > d.glucose_high ? out('Glucose out of range') : null;
      case 'pain_score':
        return n >= d.pain_high ? out('Severe pain') : null;
      default:
        return null;
    }
  }

  function onVitalKeydown(e: KeyboardEvent, idx: number) {
    if (e.key !== 'Enter') return;
    e.preventDefault();
    const next = ROWS[idx + 1];
    if (next) {
      document.getElementById(`${idPrefix}-${next.suffix}`)?.focus();
    } else {
      (e.currentTarget as HTMLInputElement).form?.requestSubmit();
    }
  }

  const warnings = $derived([
    ...ROWS.map((r) => rowFlag(r.key)?.label).filter((l): l is string => Boolean(l)),
    ...ROWS.filter((r) => String(fields[r.key]).trim() !== '' && num(fields[r.key]) == null).map(
      (r) => `${r.label} not a number`,
    ),
  ]);

  async function submit(ev: SubmitEvent) {
    ev.preventDefault();
    if (saving) return;
    if (!coreDirty && !fields.weight && !fields.height) {
      showToast(showComplaint ? 'Enter at least one vital sign or complaint' : 'Enter at least one vital sign', 'err');
      document.getElementById(`${idPrefix}-temp-c`)?.focus();
      return;
    }
    const payload: Record<string, unknown> = {
      temperature: num(fields.temperature),
      blood_pressure_systolic: num(fields.blood_pressure_systolic),
      blood_pressure_diastolic: num(fields.blood_pressure_diastolic),
      pulse: num(fields.pulse),
      respiratory_rate: num(fields.respiratory_rate),
      spo2: num(fields.spo2),
      weight: num(fields.weight),
      height: num(fields.height),
      blood_glucose: num(fields.blood_glucose),
      pain_score: num(fields.pain_score),
    };
    if (showComplaint) payload.chief_complaint = complaint.trim() || null;
    try {
      await onsubmit(payload);
      if (draftKey) localStorage.removeItem(draftKey);
      draftSavedAt = '';
      if (keepValuesAfterSubmit) {
        skipDraft = true;
      } else {
        fields = { ...blank(), weight: fields.weight, height: fields.height };
        complaint = '';
        requestAnimationFrame(() => document.getElementById(`${idPrefix}-temp-c`)?.focus());
      }
    } catch {
      // Parent already toasted the failure; keep values for retry.
    }
  }
</script>

{#if draftKey && coreDirty}
  <p class="text-muted-foreground mb-2 text-xs">Draft saved locally{draftSavedAt ? ` · ${draftSavedAt}` : ''} — restored if you leave and return.</p>
{/if}
{#if showComplaint}
  <Field label="Chief complaint (optional)" forId="{idPrefix}-complaint">
    <Input id="{idPrefix}-complaint" class="min-h-11 text-[15px]" list="{idPrefix}-complaint-list" bind:value={complaint} oninput={() => (skipDraft = false)} placeholder="e.g. fever two days, abdominal pain…" />
    <datalist id="{idPrefix}-complaint-list">
      {#each COMPLAINTS as c (c)}<option value={c}></option>{/each}
    </datalist>
  </Field>
{/if}
<form class="{showComplaint ? 'mt-2' : ''}" onsubmit={submit}>
  <div class="overflow-x-auto">
    <Table>
      <TableHeader>
        <TableRow>
          <TableHead scope="col">Vital</TableHead>
          <TableHead scope="col">Reference</TableHead>
          <TableHead scope="col">Value</TableHead>
          <TableHead scope="col" class="w-10"><span class="sr-only">Flag</span></TableHead>
        </TableRow>
      </TableHeader>
      <TableBody>
        {#each ROWS as row, i (row.key)}
          {@const flag = rowFlag(row.key)}
          <TableRow>
            <TableCell><span class="font-medium">{row.label}</span></TableCell>
            <TableCell class="text-muted-foreground font-mono text-xs">{refFor(row.key)}</TableCell>
            <TableCell>
              <Input id={`${idPrefix}-${row.suffix}`} class="min-h-11 text-[15px] font-mono tabular-nums w-36" type="text" inputmode="decimal" aria-label={row.label} bind:value={fields[row.key]} oninput={() => (skipDraft = false)} onkeydown={(e) => onVitalKeydown(e, i)} />
            </TableCell>
            <TableCell class="w-10 text-center">
              {#if flag}
                <span class={`h-2.5 w-2.5 shrink-0 rounded-full ${flag.bad ? 'bg-destructive shadow-[0_0_0_3px_color-mix(in_srgb,var(--destructive)_25%,transparent)]' : 'bg-warning'}`} title={flag.label} aria-hidden="true"></span>
                <span class="sr-only">{flag.label}</span>
              {/if}
            </TableCell>
          </TableRow>
        {/each}
      </TableBody>
    </Table>
  </div>
  <div class="mt-2 flex flex-wrap items-center gap-2 border-t border-border pt-2">
    <span class="text-sm"><strong>{enteredCount} of {ROWS.length} entered</strong></span>
    <span class="text-muted-foreground ml-auto hidden text-xs sm:inline">Enter moves to the next vital.</span>
    <Button variant="default" type="submit" disabled={saving} aria-busy={saving || undefined}>{#if saving}<LoaderCircle class="animate-spin" />{/if}<Activity size={14} aria-hidden="true" /> {saving ? 'Recording…' : submitLabel}</Button>
  </div>
</form>
{#if warnings.length}
  <p class="mt-2 flex items-center gap-1 text-xs font-semibold text-destructive"><TriangleAlert size={13} aria-hidden="true" /> Check: {warnings.join(' · ')}</p>
{/if}
