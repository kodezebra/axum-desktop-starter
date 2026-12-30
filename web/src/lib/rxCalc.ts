// Pure helpers for the prescription composer: quantity arithmetic,
// duration parsing, allergy tiering and dose-cap checks. Kept out of
// the screen so the maths the doctor relies on is unit-tested.

/** Structured dosing carried beside the free-text fields (all optional;
 * the server re-validates caps and audits overrides). */
export interface RxStruct {
  dose_amount: number | null;
  dose_unit: string | null;
  frequency_code: string | null;
  interval_hours: number | null;
  duration_days: number | null;
  route_code: string | null;
  prn: boolean;
  max_single_dose_mg: number | null;
  max_daily_dose_mg: number | null;
  units_per_dose: number | null;
  suggested_quantity: number | null;
}

export const blankStruct = (): RxStruct => ({
  dose_amount: null,
  dose_unit: null,
  frequency_code: null,
  interval_hours: null,
  duration_days: null,
  route_code: null,
  prn: false,
  max_single_dose_mg: null,
  max_daily_dose_mg: null,
  units_per_dose: null,
  suggested_quantity: null,
});

const DOSES_PER_DAY: Record<string, number> = {
  OD: 1,
  ON: 1,
  BD: 2,
  TDS: 3,
  QDS: 4,
  WEEKLY: 1 / 7,
};

/** Doses per day from a dosing interval, falling back to a frequency code. */
export function dosesPerDay(intervalHours: number | null, frequencyCode: string | null): number | null {
  if (intervalHours && intervalHours > 0) return 24 / intervalHours;
  if (frequencyCode) {
    const v = DOSES_PER_DAY[frequencyCode.trim().toUpperCase()];
    if (v != null) return v;
  }
  return null;
}

/**
 * Units per dose typed by the doctor ("1", "1 tablet", "2 caps", "5 ml").
 * A leading mg amount ("500mg") is NOT a unit count and returns null —
 * the quantity formula must never treat milligrams as tablets.
 */
export function parseLeadingUnits(doseText: string): number | null {
  const m = doseText.trim().match(/^(\d+(?:\.\d+)?)\s*(tablets?|capsules?|caps?|tabs?|ml|puffs?|units?)?\s*(x|×|$|[,.;])/i);
  if (!m) return null;
  const n = Number(m[1]);
  return Number.isFinite(n) && n > 0 ? n : null;
}

/** "5 days" → 5, "2 weeks" → 14, "3 months" → 90; null when not a plain duration. */
export function parseDurationDays(text: string): number | null {
  const m = text.trim().toLowerCase().match(/^(\d+)\s*(day|days|week|weeks|month|months)\b/);
  if (!m) return null;
  const n = Number(m[1]);
  if (!Number.isInteger(n) || n <= 0) return null;
  return m[2].startsWith('week') ? n * 7 : m[2].startsWith('month') ? n * 30 : n;
}

/** units/dose × doses/day × days, rounded up to whole units. */
export function proposedQuantity(
  unitsPerDose: number | null,
  dosesPerDay: number | null,
  durationDays: number | null,
): number | null {
  if (unitsPerDose == null || dosesPerDay == null || durationDays == null) return null;
  if (unitsPerDose <= 0 || dosesPerDay <= 0 || durationDays <= 0) return null;
  return Math.max(1, Math.ceil(unitsPerDose * dosesPerDay * durationDays));
}

export type AllergyTier = 'exact' | 'fuzzy' | null;

/**
 * Tier an allergy match: 'exact' when an allergy token is a whole word
 * of the medicine's generic name (the ingredient itself), 'fuzzy' for a
 * looser substring hit against name/code/generic. Exact needs a reason
 * to proceed; fuzzy is a passive highlight.
 */
export function allergyTier(
  med: { name: string; generic_name?: string | null; code?: string | null },
  allergies: string | null | undefined,
): AllergyTier {
  if (!allergies) return null;
  const generic = (med.generic_name ?? '').toLowerCase();
  const genericWords = new Set(generic.split(/[^a-z0-9]+/).filter(Boolean));
  const hay = `${med.name} ${med.code ?? ''} ${generic}`.toLowerCase();
  const tokens = allergies.toLowerCase().split(/[^a-z0-9]+/).filter((t) => t.length > 3);
  if (tokens.some((t) => genericWords.has(t))) return 'exact';
  if (tokens.some((t) => hay.includes(t))) return 'fuzzy';
  return null;
}

/** Message when a structured dose exceeds a sourced cap, else null. */
export function doseCapMessage(s: {
  dose_amount: number | null;
  dose_unit: string | null;
  interval_hours: number | null;
  frequency_code?: string | null;
  max_single_dose_mg: number | null;
  max_daily_dose_mg: number | null;
}): string | null {
  if (s.dose_amount == null || (s.dose_unit ?? '').trim().toLowerCase() !== 'mg') return null;
  const mg = s.dose_amount;
  if (s.max_single_dose_mg != null && s.max_single_dose_mg > 0 && mg > s.max_single_dose_mg + 0.001) {
    return `Dose ${mg}mg exceeds the guide maximum single dose ${s.max_single_dose_mg}mg`;
  }
  const perDay = dosesPerDay(s.interval_hours, s.frequency_code ?? null);
  if (s.max_daily_dose_mg != null && s.max_daily_dose_mg > 0 && perDay != null) {
    const total = mg * Math.ceil(perDay);
    if (total > s.max_daily_dose_mg + 0.001) {
      return `Dose ${total}mg/day exceeds the guide maximum ${s.max_daily_dose_mg}mg/day`;
    }
  }
  return null;
}
