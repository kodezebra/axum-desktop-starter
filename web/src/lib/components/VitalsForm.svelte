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

  // Unified entry-table rows (same pattern as lab result entry):
  // one row per vital, reference hint, live out-of-range dot.
  type VitalKey = keyof ReturnType<typeof blank>;
  const ROWS: { key: VitalKey; label: string; suffix: string; ref: string; step?: string }[] = [
    { key: 'temperature', label: 'Temp', suffix: 'temp-c', ref: '36.5–37.5 °C', step: '0.1' },
    { key: 'blood_pressure_systolic', label: 'Systolic', suffix: 'systolic', ref: '90–120 mmHg' },
    { key: 'blood_pressure_diastolic', label: 'Diastolic', suffix: 'diastolic', ref: '60–80 mmHg' },
    { key: 'pulse', label: 'Pulse', suffix: 'pulse', ref: '60–100 /min' },
    { key: 'respiratory_rate', label: 'Resp rate', suffix: 'resp-rate', ref: '12–20 /min' },
    { key: 'spo2', label: 'SpO₂', suffix: 'spo', ref: '94–100 %' },
    { key: 'weight', label: 'Weight', suffix: 'weight-kg', ref: '— kg', step: '0.1' },
    { key: 'height', label: 'Height', suffix: 'height-cm', ref: '— cm', step: '0.1' },
    { key: 'blood_glucose', label: 'Glucose', suffix: 'glucose', ref: '70–140 mg/dL', step: '0.1' },
    { key: 'pain_score', label: 'Pain', suffix: 'pain-0-10', ref: '0–10' },
  ];
  const enteredCount = $derived(ROWS.filter((r) => String(fields[r.key]).trim() !== '').length);

  function rowFlag(key: VitalKey): { label: string; bad: boolean } | null {
    const n = num(fields[key]);
    if (n == null) return null;
    switch (key) {
      case 'temperature': return n >= 38 ? { label: 'Fever', bad: false } : null;
      case 'spo2': return n < 90 ? { label: 'Low SpO₂', bad: true } : null;
      case 'pulse': return n > 120 || n < 50 ? { label: 'Pulse out of range', bad: false } : null;
      case 'respiratory_rate': return n > 24 ? { label: 'High respiratory rate', bad: false } : null;
      case 'blood_pressure_systolic': return n >= 160 ? { label: 'High systolic BP', bad: false } : null;
      case 'pain_score': return n >= 7 ? { label: 'Severe pain', bad: false } : null;
      default: return null;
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
<form class="{showComplaint ? 'mt-2' : ''}" onsubmit={submit}>
  <div class="overflow-x-auto">
    <table class="tbl">
      <thead>
        <tr>
          <th scope="col">Vital</th>
          <th scope="col">Reference</th>
          <th scope="col">Value</th>
          <th scope="col" class="w-10"><span class="sr-only">Flag</span></th>
        </tr>
      </thead>
      <tbody>
        {#each ROWS as row, i (row.key)}
          {@const flag = rowFlag(row.key)}
          <tr>
            <td><span class="font-medium">{row.label}</span></td>
            <td class="muted font-mono text-xs">{row.ref}</td>
            <td>
              <input
                id={`${idPrefix}-${row.suffix}`}
                class="input font-mono tabular-nums w-32"
                type="number"
                step={row.step}
                aria-label={row.label}
                bind:value={fields[row.key]}
                onkeydown={(e) => onVitalKeydown(e, i)}
              />
            </td>
            <td class="w-10 text-center">
              {#if flag}
                <span class={`status-dot ${flag.bad ? 'status-dot-bad' : 'status-dot-warn'}`} title={flag.label} aria-hidden="true"></span>
                <span class="sr-only">{flag.label}</span>
              {/if}
            </td>
          </tr>
        {/each}
      </tbody>
    </table>
  </div>
  <div class="sticky bottom-0 mt-2 flex flex-wrap items-center gap-2 border-t border-border bg-surface py-2">
    <span class="text-sm"><strong>{enteredCount} of {ROWS.length} entered</strong></span>
    <span class="muted ml-auto hidden text-xs sm:inline">Enter moves to the next vital.</span>
    <Button variant="primary" type="submit" loading={saving}><Activity size={14} aria-hidden="true" /> {saving ? 'Recording…' : submitLabel}</Button>
  </div>
</form>
{#if warnings.length}
  <p class="mt-2 flex items-center gap-1 text-xs font-semibold text-danger"><TriangleAlert size={13} aria-hidden="true" /> Check: {warnings.join(' · ')}</p>
{/if}
