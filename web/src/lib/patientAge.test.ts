import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest';
import { patientAge } from './patientAge';

describe('patientAge', () => {
  beforeEach(() => {
    vi.useFakeTimers();
    vi.setSystemTime(new Date(2026, 5, 15));
  });

  afterEach(() => {
    vi.useRealTimers();
  });

  it('returns empty for a missing or unusable date', () => {
    expect(patientAge(null)).toBe('');
    expect(patientAge(undefined)).toBe('');
    expect(patientAge('')).toBe('');
    expect(patientAge('not-a-date')).toBe('');
    expect(patientAge('2027-01-01')).toBe('');
  });

  it('shows whole years, counting a birthday not yet reached this year', () => {
    expect(patientAge('1992-06-15')).toBe('34 yr');
    expect(patientAge('1992-06-16')).toBe('33 yr');
    expect(patientAge('1992-06-14')).toBe('34 yr');
  });

  it('shows months under two years', () => {
    expect(patientAge('2026-06-15')).toBe('0 mo');
    expect(patientAge('2025-07-15')).toBe('11 mo');
    expect(patientAge('2024-07-15')).toBe('23 mo');
    expect(patientAge('2024-06-15')).toBe('2 yr');
  });

  it('prefixes an estimated date with ~', () => {
    expect(patientAge('1992-06-15', true)).toBe('~34 yr');
    expect(patientAge('2025-07-15', true)).toBe('~11 mo');
    expect(patientAge('1992-06-15', false)).toBe('34 yr');
  });
});
