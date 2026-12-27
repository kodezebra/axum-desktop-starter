import type { LabResult } from '../../lib/api';

export const TUBE_TYPES = [
  'EDTA - Purple Top',
  'Plain - Red Top',
  'Fluoride - Gray Top',
  'Citrate - Blue Top',
  'Other',
];

export const STANDARD_SPECIMENS = ['Blood', 'Serum', 'Plasma', 'Urine', 'Stool', 'Sputum', 'CSF'];

export const UNIT_CHIPS = ['g/dL', 'mg/dL', 'mmol/L', 'µmol/L', 'IU/L', 'mEq/L', 'g/L', '%', '×10⁹/L', 'fL', 'pg'];
export const QUICK_PRESETS = ['Positive', 'Negative', 'Present', 'Absent', 'Done', 'Normal', 'Trace', '+', '++', '+++'];

export const GROUP_TEMPLATES: { name: string; parts: { name: string; type: string; unit?: string; quick?: string[] }[] }[] = [
  {
    name: 'Urinalysis',
    parts: [
      { name: 'Leukocyte esterase', type: 'TEXT', quick: ['Negative', 'Trace', '+', '++', '+++'] },
      { name: 'Nitrite', type: 'TEXT', quick: ['Negative', 'Trace', '+', '++', '+++'] },
      { name: 'Protein', type: 'TEXT', quick: ['Negative', 'Trace', '+', '++', '+++'] },
      { name: 'Glucose', type: 'TEXT', quick: ['Negative', 'Trace', '+', '++', '+++'] },
      { name: 'Ketones', type: 'TEXT', quick: ['Negative', 'Trace', '+', '++', '+++'] },
      { name: 'Bilirubin', type: 'TEXT', quick: ['Negative', 'Trace', '+', '++', '+++'] },
      { name: 'Urobilinogen', type: 'TEXT', quick: ['Negative', 'Normal', '+', '++'] },
      { name: 'Blood', type: 'TEXT', quick: ['Negative', 'Trace', '+', '++', '+++'] },
      { name: 'pH', type: 'NUMERIC' },
      { name: 'Specific gravity', type: 'NUMERIC' },
    ],
  },
  {
    name: 'Full blood count',
    parts: [
      { name: 'Hemoglobin', type: 'NUMERIC', unit: 'g/dL' },
      { name: 'White cell count', type: 'NUMERIC', unit: '×10⁹/L' },
      { name: 'Platelets', type: 'NUMERIC', unit: '×10⁹/L' },
      { name: 'Red cell count', type: 'NUMERIC', unit: '×10⁹/L' },
      { name: 'Packed cell volume', type: 'NUMERIC', unit: '%' },
      { name: 'MCV', type: 'NUMERIC', unit: 'fL' },
      { name: 'MCH', type: 'NUMERIC', unit: 'pg' },
      { name: 'MCHC', type: 'NUMERIC', unit: 'g/dL' },
    ],
  },
  {
    name: 'Kidney tests',
    parts: [
      { name: 'Urea', type: 'NUMERIC', unit: 'mmol/L' },
      { name: 'Creatinine', type: 'NUMERIC', unit: 'µmol/L' },
      { name: 'Sodium', type: 'NUMERIC', unit: 'mmol/L' },
      { name: 'Potassium', type: 'NUMERIC', unit: 'mmol/L' },
      { name: 'Chloride', type: 'NUMERIC', unit: 'mmol/L' },
      { name: 'Bicarbonate', type: 'NUMERIC', unit: 'mmol/L' },
    ],
  },
  {
    name: 'Liver tests',
    parts: [
      { name: 'Total bilirubin', type: 'NUMERIC', unit: 'µmol/L' },
      { name: 'ALT', type: 'NUMERIC', unit: 'IU/L' },
      { name: 'AST', type: 'NUMERIC', unit: 'IU/L' },
      { name: 'ALP', type: 'NUMERIC', unit: 'IU/L' },
      { name: 'Albumin', type: 'NUMERIC', unit: 'g/L' },
      { name: 'Total protein', type: 'NUMERIC', unit: 'g/L' },
    ],
  },
  {
    name: 'Lipid profile',
    parts: [
      { name: 'Total cholesterol', type: 'NUMERIC', unit: 'mmol/L' },
      { name: 'Triglyceride', type: 'NUMERIC', unit: 'mmol/L' },
      { name: 'HDL cholesterol', type: 'NUMERIC', unit: 'mmol/L' },
      { name: 'LDL cholesterol', type: 'NUMERIC', unit: 'mmol/L' },
    ],
  },
];

export type BuilderPart = {
  key: string;
  name: string;
  existingId?: string;
  valueType: string;
  unit: string;
  quick: string[];
  refLow: string;
  refHigh: string;
  codedText: string;
};

export function parseLineList(text: string): string[] {
  const out: string[] = [];
  for (const part of text.split('\n')) {
    const v = part.trim();
    if (v && !out.some((o) => o.toLowerCase() === v.toLowerCase())) out.push(v);
  }
  return out;
}

export function toggleQuickIn(text: string, q: string) {
  const cur = parseLineList(text);
  return (cur.includes(q) ? cur.filter((x) => x !== q) : [...cur, q]).join('\n');
}

export function typeLabel(v: string) {
  return v === 'NUMERIC' ? 'Number' : v === 'CODED' ? 'Pick' : 'Words';
}

export function tubeSelection(stored: string | null | undefined) {
  if (!stored) return { tube_type: '', other: '' };
  return TUBE_TYPES.includes(stored) ? { tube_type: stored, other: '' } : { tube_type: 'Other', other: stored };
}

export function resolveTube(selection: string, other: string): string | null {
  if (!selection) return null;
  return selection === 'Other' ? other.trim() || 'Other' : selection;
}

export function formatResult(r: Pick<LabResult, 'value_numeric' | 'value_text' | 'value_code' | 'unit_snapshot'>) {
  if (r.value_numeric != null) return `${r.value_numeric}${r.unit_snapshot ? ` ${r.unit_snapshot}` : ''}`;
  const parts = [r.value_code, r.value_text].filter(Boolean);
  return parts.length ? parts.join(' — ') : '—';
}

export function enteredRaw(
  t: { value_type: string },
  r?: Pick<LabResult, 'value_numeric' | 'value_text' | 'value_code'>,
) {
  if (!r) return '';
  return t.value_type === 'NUMERIC'
    ? String(r.value_numeric ?? '')
    : t.value_type === 'TEXT'
      ? (r.value_text ?? '')
      : (r.value_code ?? '');
}
