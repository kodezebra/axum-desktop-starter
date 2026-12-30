import { describe, expect, it } from 'vitest';
import {
  allergyTier,
  blankStruct,
  doseCapMessage,
  dosesPerDay,
  parseDurationDays,
  parseLeadingUnits,
  proposedQuantity,
} from './rxCalc';

describe('dosesPerDay', () => {
  it('prefers the interval, then the code', () => {
    expect(dosesPerDay(12, 'TDS')).toBe(2);
    expect(dosesPerDay(6, null)).toBe(4);
    expect(dosesPerDay(null, 'BD')).toBe(2);
    expect(dosesPerDay(null, 'od')).toBe(1);
    expect(dosesPerDay(null, 'whenever')).toBeNull();
    expect(dosesPerDay(null, null)).toBeNull();
  });
});

describe('parseLeadingUnits', () => {
  it('reads unit counts typed by the doctor', () => {
    expect(parseLeadingUnits('1')).toBe(1);
    expect(parseLeadingUnits('1 tablet')).toBe(1);
    expect(parseLeadingUnits('2 caps')).toBe(2);
    expect(parseLeadingUnits('5 ml')).toBe(5);
    expect(parseLeadingUnits('1 x 500mg')).toBe(1);
  });

  it('never treats a milligram amount as a unit count', () => {
    expect(parseLeadingUnits('500mg')).toBeNull();
    expect(parseLeadingUnits('250 mg')).toBeNull();
    expect(parseLeadingUnits('half tablet')).toBeNull();
    expect(parseLeadingUnits('')).toBeNull();
  });
});

describe('parseDurationDays', () => {
  it('parses plain durations', () => {
    expect(parseDurationDays('5 days')).toBe(5);
    expect(parseDurationDays('1 day')).toBe(1);
    expect(parseDurationDays('2 weeks')).toBe(14);
    expect(parseDurationDays('3 months')).toBe(90);
  });

  it('rejects non-plain durations', () => {
    expect(parseDurationDays('Ongoing')).toBeNull();
    expect(parseDurationDays('until review')).toBeNull();
    expect(parseDurationDays('BD 5 days then OD')).toBeNull();
  });
});

describe('proposedQuantity', () => {
  it('multiplies units × doses/day × days, rounded up', () => {
    expect(proposedQuantity(1, 2, 5)).toBe(10);
    expect(proposedQuantity(2, 2, 3)).toBe(12);
    expect(proposedQuantity(0.5, 4, 3)).toBe(6);
    expect(proposedQuantity(1, 2, null)).toBeNull();
    expect(proposedQuantity(null, 2, 5)).toBeNull();
  });
});

describe('allergyTier', () => {
  const amox = { name: 'Amoxicillin 250mg', generic_name: 'amoxicillin', code: 'AMX250' };

  it('is exact when the allergy is the generic ingredient', () => {
    expect(allergyTier(amox, 'Penicillin, Septrin')).toBeNull();
    expect(allergyTier(amox, 'Amoxicillin')).toBe('exact');
  });

  it('is fuzzy for looser substring hits', () => {
    expect(allergyTier(amox, 'Cillin rash')).toBe('fuzzy');
  });

  it('is null without allergies or a hit', () => {
    expect(allergyTier(amox, null)).toBeNull();
    expect(allergyTier(amox, 'Paracetamol')).toBeNull();
  });
});

describe('doseCapMessage', () => {
  it('flags single-dose and daily overages in mg only', () => {
    const base = { ...blankStruct(), dose_amount: 2000, dose_unit: 'mg', max_single_dose_mg: 1000 };
    expect(doseCapMessage(base)).toContain('maximum single dose');
    expect(doseCapMessage({ ...base, dose_amount: 500 })).toBeNull();
    expect(
      doseCapMessage({ ...blankStruct(), dose_amount: 600, dose_unit: 'mg', interval_hours: 6, max_daily_dose_mg: 2000 }),
    ).toContain('mg/day');
    expect(doseCapMessage({ ...base, dose_unit: 'tablet' })).toBeNull();
  });
});
