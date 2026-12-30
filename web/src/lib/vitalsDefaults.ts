import { getVitalsDefaults, setVitalsDefaults, type Vitals, type VitalsDefaults } from './api';

/** Built-in defaults, mirrored server-side until a clinic saves its own. */
export const DEFAULT_VITALS: VitalsDefaults = {
  temp_low: 36.5,
  temp_high: 37.5,
  systolic_low: 90,
  systolic_high: 120,
  diastolic_low: 60,
  diastolic_high: 80,
  pulse_low: 60,
  pulse_high: 100,
  resp_low: 12,
  resp_high: 20,
  spo2_low: 94,
  spo2_high: 100,
  glucose_low: 70,
  glucose_high: 140,
  pain_high: 7,
};

export type VitalFlag = { label: string; severity: 'warn' | 'danger' };

export type VitalChip = {
  key: string;
  label: string;
  value: string;
  flag?: VitalFlag;
};

function flagTemp(n: number, d: VitalsDefaults): VitalFlag | undefined {
  if (n > d.temp_high) return { label: 'Fever', severity: 'warn' };
  if (n < d.temp_low) return { label: 'Low temperature', severity: 'warn' };
  return undefined;
}
function flagSpo2(n: number, d: VitalsDefaults): VitalFlag | undefined {
  if (n < d.spo2_low - 4) return { label: 'Low SpO₂', severity: 'danger' };
  if (n < d.spo2_low) return { label: 'Low SpO₂', severity: 'warn' };
  if (n > d.spo2_high) return { label: 'High SpO₂', severity: 'warn' };
  return undefined;
}
function flagPulse(n: number, d: VitalsDefaults): VitalFlag | undefined {
  if (n < d.pulse_low || n > d.pulse_high) return { label: 'Pulse out of range', severity: 'warn' };
  return undefined;
}
function flagResp(n: number, d: VitalsDefaults): VitalFlag | undefined {
  if (n > d.resp_high) return { label: 'High respiratory rate', severity: 'warn' };
  if (n < d.resp_low) return { label: 'Low respiratory rate', severity: 'warn' };
  return undefined;
}
function flagSys(n: number, d: VitalsDefaults): VitalFlag | undefined {
  if (n < d.systolic_low || n > d.systolic_high) return { label: 'Systolic out of range', severity: 'warn' };
  return undefined;
}
function flagDia(n: number, d: VitalsDefaults): VitalFlag | undefined {
  if (n < d.diastolic_low || n > d.diastolic_high) return { label: 'Diastolic out of range', severity: 'warn' };
  return undefined;
}
function flagGlucose(n: number, d: VitalsDefaults): VitalFlag | undefined {
  if (n < d.glucose_low || n > d.glucose_high) return { label: 'Glucose out of range', severity: 'warn' };
  return undefined;
}
function flagPain(n: number, d: VitalsDefaults): VitalFlag | undefined {
  if (n >= d.pain_high) return { label: 'Severe pain', severity: 'warn' };
  return undefined;
}

/** Display chips for a vitals record, with out-of-range flags. */
export function vitalChips(v: Vitals, d: VitalsDefaults = DEFAULT_VITALS): VitalChip[] {
  const out: VitalChip[] = [];
  if (v.temperature != null) out.push({ key: 'temp', label: 'Temp', value: `${v.temperature}°C`, flag: flagTemp(v.temperature, d) });
  if (v.blood_pressure_systolic != null) {
    const bp = `${v.blood_pressure_systolic}/${v.blood_pressure_diastolic ?? '—'}`;
    const flag = flagSys(v.blood_pressure_systolic, d) ?? (v.blood_pressure_diastolic != null ? flagDia(v.blood_pressure_diastolic, d) : undefined);
    out.push({ key: 'bp', label: 'BP', value: bp, flag });
  }
  if (v.pulse != null) out.push({ key: 'pulse', label: 'Pulse', value: `${v.pulse}/min`, flag: flagPulse(v.pulse, d) });
  if (v.respiratory_rate != null) out.push({ key: 'resp', label: 'RR', value: `${v.respiratory_rate}/min`, flag: flagResp(v.respiratory_rate, d) });
  if (v.spo2 != null) out.push({ key: 'spo2', label: 'SpO₂', value: `${v.spo2}%`, flag: flagSpo2(v.spo2, d) });
  if (v.weight != null) out.push({ key: 'weight', label: 'Weight', value: `${v.weight} kg` });
  if (v.height != null) out.push({ key: 'height', label: 'Height', value: `${v.height} cm` });
  if (v.blood_glucose != null) out.push({ key: 'glucose', label: 'Glucose', value: `${v.blood_glucose} mg/dL`, flag: flagGlucose(v.blood_glucose, d) });
  if (v.pain_score != null) out.push({ key: 'pain', label: 'Pain', value: `${v.pain_score}/10`, flag: flagPain(v.pain_score, d) });
  return out;
}

/** Human labels for flags present on a vitals record (for compact summaries). */
export function vitalFlagLabels(v: Vitals, d: VitalsDefaults = DEFAULT_VITALS): VitalFlag[] {
  return vitalChips(v, d).flatMap((c) => (c.flag ? [c.flag] : []));
}

let cache: VitalsDefaults | null = null;

export async function loadVitalsDefaults(): Promise<VitalsDefaults> {
  if (cache) return cache;
  try {
    cache = await getVitalsDefaults();
    return cache;
  } catch {
    return DEFAULT_VITALS;
  }
}

export function invalidateVitalsCache() {
  cache = null;
}

export async function saveVitalsDefaults(next: VitalsDefaults): Promise<VitalsDefaults> {
  const saved = await setVitalsDefaults(next);
  cache = saved;
  return saved;
}
