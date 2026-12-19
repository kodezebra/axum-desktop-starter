import { getVitalsDefaults, setVitalsDefaults, type VitalsDefaults } from './api';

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
