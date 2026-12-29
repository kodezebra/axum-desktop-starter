//! Pure matching helpers for the curated clinical order sets.
//!
//! Kept outside the generated data module and the screen so they can be
//! unit-tested: diagnosis → order set, LOINC → local lab test, and
//! ingredient → local stocked medicine (including unpriced medicines).

import {
  ORDER_SETS,
  LOINC_LABELS,
  LAB_ALIASES,
  type OrderSet,
  type OrderSetMed,
} from './clinicalOrderSets';

const compact = (s: string) => s.toLowerCase().replace(/[^a-z0-9]/g, '');

export function matchOrderSets(
  diagnoses: { description: string; icd10_code: string | null }[],
): OrderSet[] {
  const dx = diagnoses.map((d) => ({
    text: d.description.toLowerCase(),
    code: (d.icd10_code ?? '').toUpperCase(),
  }));
  if (dx.length === 0) return [];
  return ORDER_SETS.filter((set) =>
    dx.some(
      (d) =>
        set.titleKeywords.some((k) => d.text.includes(k)) ||
        set.icd10Prefixes.some((p) => d.code.startsWith(p)) ||
        set.icd11Prefixes.some((p) => d.code.startsWith(p)),
    ),
  );
}

export function resolveOrderSetLab<
  T extends { loinc_code: string | null; display_name: string; synonyms: string | null },
>(loinc: string, labTests: T[]): T | undefined {
  const aliases = [LOINC_LABELS[loinc] ?? '', ...(LAB_ALIASES[loinc] ?? [])]
    .map(compact)
    .filter((a) => a.length >= 3);
  return labTests.find(
    (t) =>
      t.loinc_code === loinc ||
      aliases.some((a) => compact(`${t.display_name} ${t.synonyms ?? ''}`).includes(a)),
  );
}

export function resolveOrderSetMed<
  T extends { name: string; generic_name: string | null; code: string },
>(spec: OrderSetMed, medicines: T[]): T | undefined {
  const aliases = spec.aliases.map(compact).filter((a) => a.length >= 3);
  return medicines.find((m) =>
    aliases.some((a) => compact(`${m.name} ${m.generic_name ?? ''} ${m.code}`).includes(a)),
  );
}
