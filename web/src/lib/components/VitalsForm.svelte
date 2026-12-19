<script lang="ts">
  import { Activity, TriangleAlert } from 'lucide-svelte';
  import Button from './ui/Button.svelte';
  import Field from './ui/Field.svelte';
  import { showToast } from '../store.svelte';

  /**
   * Shared vitals entry: consultation (clinician adds/updates) and
   * queue triage (reception/nurse records before the encounter
   * exists). `onsubmit` receives numeric values (plus
   * `chief_complaint` when shown) and throws on failure — the form
   * then keeps its values; on success it resets, keeping weight/height.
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
  }: {
    onsubmit: (values: Record<string, unknown>) => Promise<void>;
    saving?: boolean;
    draftKey?: string;
    idPrefix?: string;
    showComplaint?: boolean;
    submitLabel?: string;
    copyForward?: { weight: number | null; height: number | null } | null;
  } = $props();

  const blank = () => ({
    temperature: '', blood_pressure_systolic: '', blood_pressure_diastolic: '',
    pulse: '', respiratory_rate: '', spo2: '', weight: '', height: '', blood_glucose: '', pain_score: '',
  });
  let fields = $state(blank());
  let complaint = $state('');
  let draftSavedAt = $state('');

  // Restore a local draft for this encounter / queue entry, if any.
  // Parents remount per encounter/queue entry via {#key}; the guard
  // also makes a key change without remount safe.
  let restoredFor = $state('');
  $effect(() => {
    const key = draftKey;
    if (!key || restoredFor === key) return;
    restoredFor = key;
    try {
      const raw = localStorage.getItem(key);
      if (raw) {
        const saved = JSON.parse(raw) as Record<string, string>;
        fields = { ...blank(), ...saved };
        complaint = saved.chief_complaint ?? '';
      } else {
        fields = blank();
        complaint = '';
      }
    } catch {
      // ignore corrupt draft
    }
  });

  const num = (v: unknown): number | null => {
    if (v == null || v === '') return null;
    const n = Number(v);
    return Number.isNaN(n) ? null : n;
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

  $effect(() => {
    if (!draftKey || restoredFor !== draftKey) return;
    if (coreDirty) {
      localStorage.setItem(draftKey, JSON.stringify({ ...fields, chief_complaint: complaint }));
      draftSavedAt = new Date().toLocaleTimeString();
    } else {
      localStorage.removeItem(draftKey);
      draftSavedAt = '';
    }
  });

  const warnings = $derived.by(() => {
    const w: string[] = [];
    const temp = num(fields.temperature);
    if (temp != null && temp >= 38) w.push('Fever');
    const spo2 = num(fields.spo2);
    if (spo2 != null && spo2 < 90) w.push('Low SpO₂');
    const pulse = num(fields.pulse);
    if (pulse != null && (pulse > 120 || pulse < 50)) w.push('Pulse out of range');
    const resp = num(fields.respiratory_rate);
    if (resp != null && resp > 24) w.push('High respiratory rate');
    const sys = num(fields.blood_pressure_systolic);
    if (sys != null && sys >= 160) w.push('High systolic BP');
    const pain = num(fields.pain_score);
    if (pain != null && pain >= 7) w.push('Severe pain');
    return w;
  });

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
      fields = { ...blank(), weight: fields.weight, height: fields.height };
      complaint = '';
      if (draftKey) localStorage.removeItem(draftKey);
      draftSavedAt = '';
      requestAnimationFrame(() => document.getElementById(`${idPrefix}-temp-c`)?.focus());
    } catch {
      // Parent already toasted the failure; keep values for retry.
    }
  }
</script>

{#if draftKey && coreDirty}
  <p class="muted mb-2 text-xs">Draft saved locally{draftSavedAt ? ` · ${draftSavedAt}` : ''} — restored if you leave and return.</p>
{/if}
{#if showComplaint}
  <Field label="Chief complaint (optional)" forId="{idPrefix}-complaint">
    <input id="{idPrefix}-complaint" class="input" bind:value={complaint} placeholder="e.g. fever two days, abdominal pain…" />
  </Field>
{/if}
<form class="grid grid-cols-3 gap-2 {showComplaint ? 'mt-2' : ''}" onsubmit={submit}>
  <Field label="Temp °C" forId="{idPrefix}-temp-c"><input id="{idPrefix}-temp-c" class="input font-mono tabular-nums" type="number" step="0.1" bind:value={fields.temperature} /></Field>
  <Field label="Systolic" forId="{idPrefix}-systolic"><input id="{idPrefix}-systolic" class="input font-mono tabular-nums" type="number" bind:value={fields.blood_pressure_systolic} /></Field>
  <Field label="Diastolic" forId="{idPrefix}-diastolic"><input id="{idPrefix}-diastolic" class="input font-mono tabular-nums" type="number" bind:value={fields.blood_pressure_diastolic} /></Field>
  <Field label="Pulse" forId="{idPrefix}-pulse"><input id="{idPrefix}-pulse" class="input font-mono tabular-nums" type="number" bind:value={fields.pulse} /></Field>
  <Field label="Resp rate" forId="{idPrefix}-resp-rate"><input id="{idPrefix}-resp-rate" class="input font-mono tabular-nums" type="number" bind:value={fields.respiratory_rate} /></Field>
  <Field label="SpO₂ %" forId="{idPrefix}-spo"><input id="{idPrefix}-spo" class="input font-mono tabular-nums" type="number" bind:value={fields.spo2} /></Field>
  <Field label="Weight kg" forId="{idPrefix}-weight-kg"><input id="{idPrefix}-weight-kg" class="input font-mono tabular-nums" type="number" step="0.1" bind:value={fields.weight} /></Field>
  <Field label="Height cm" forId="{idPrefix}-height-cm"><input id="{idPrefix}-height-cm" class="input font-mono tabular-nums" type="number" step="0.1" bind:value={fields.height} /></Field>
  <Field label="Glucose" forId="{idPrefix}-glucose"><input id="{idPrefix}-glucose" class="input font-mono tabular-nums" type="number" step="0.1" bind:value={fields.blood_glucose} /></Field>
  <Field label="Pain 0–10" forId="{idPrefix}-pain-0-10"><input id="{idPrefix}-pain-0-10" class="input font-mono tabular-nums" type="number" bind:value={fields.pain_score} /></Field>
  <div class="flex items-end"><Button variant="primary" type="submit" loading={saving}><Activity size={14} aria-hidden="true" /> {saving ? 'Recording…' : submitLabel}</Button></div>
</form>
{#if warnings.length}
  <p class="mt-2 flex items-center gap-1 text-xs font-semibold text-danger"><TriangleAlert size={13} aria-hidden="true" /> Check: {warnings.join(' · ')}</p>
{/if}
