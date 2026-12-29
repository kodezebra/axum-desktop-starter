import { describe, expect, it } from 'vitest';
import { ORDER_SETS } from './clinicalOrderSets';
import { matchOrderSets, resolveOrderSetLab, resolveOrderSetMed } from './orderSetMatch';

describe('curated clinical order sets', () => {
  it('matches diagnoses by code and title', () => {
    const malaria = matchOrderSets([{ description: 'Uncomplicated malaria', icd10_code: 'B50.9' }]);
    expect(malaria.map((s) => s.id)).toContain('malaria-uncomplicated');
    expect(malaria.map((s) => s.id)).not.toContain('depression');

    const cystitis = matchOrderSets([{ description: 'Acute cystitis', icd10_code: 'N30.0' }]);
    expect(cystitis.map((s) => s.id)).toContain('uti');
    expect(cystitis.flatMap((s) => s.meds.map((m) => m.ingredient))).toContain('nitrofurantoin');
  });

  it('finds local labs by LOINC code or local name', () => {
    const labs = [
      { loinc_code: null, display_name: 'Malaria Parasite (Thick Smear)', synonyms: 'malaria' },
      { loinc_code: '4548-4', display_name: 'HbA1c', synonyms: null },
    ];
    expect(resolveOrderSetLab('637-9', labs)?.display_name).toBe('Malaria Parasite (Thick Smear)');
    expect(resolveOrderSetLab('4548-4', labs)?.display_name).toBe('HbA1c');
  });

  it('resolves suggested medicines even when unpriced', () => {
    const ors = ORDER_SETS.find((s) => s.id === 'diarrhoea')!.meds.find((m) => m.ingredient === 'prequalified ORS')!;
    const medicines = [
      { name: 'ORS 20.5g', generic_name: 'oral rehydration salts', code: 'ORS20', selling_price: 0 },
    ];
    expect(resolveOrderSetMed(ors, medicines)?.name).toBe('ORS 20.5g');
  });
});
