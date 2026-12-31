import { beforeEach, describe, expect, it, vi } from 'vitest';
import { invalidateForEntities, queryClient } from './queryClient';

function invalidatedPrefixes(...entities: string[]): (string | undefined)[] {
  const spy = vi
    .spyOn(queryClient, 'invalidateQueries')
    .mockImplementation(() => Promise.resolve());
  invalidateForEntities(entities);
  return spy.mock.calls.map((c) => (c[0] as { queryKey?: unknown[] } | undefined)?.queryKey?.[0] as string | undefined);
}

beforeEach(() => {
  vi.restoreAllMocks();
});

describe('invalidateForEntities', () => {
  it('maps the server stock entity to medicine queries', () => {
    // Regression: the server publishes stock batches as entity "stock"
    // (entity_for_path), never "stock_batch".
    const keys = invalidatedPrefixes('stock');
    expect(keys).toContain('medicines-all');
    expect(keys).toContain('medicines-admin');
    expect(keys).toContain('medicines-search-admin');
  });

  it('maps invoice changes to detail + lists + accounts', () => {
    const keys = invalidatedPrefixes('invoice');
    expect(keys).toContain('invoice-detail');
    expect(keys).toContain('invoices');
    expect(keys).toContain('accounts');
    expect(keys).toContain('uncharged-charges');
  });

  it('maps encounter changes to detail and patient encounters', () => {
    const keys = invalidatedPrefixes('encounter');
    expect(keys).toContain('encounter-detail');
    expect(keys).toContain('patient-encounters');
  });

  it('maps queue and encounter changes to triage vitals', () => {
    // Vitals recorded on one surface (Queue triage after Start, or
    // Consultation) must refresh the other surface's saved readings.
    expect(invalidatedPrefixes('queue')).toContain('triage-vitals');
    expect(invalidatedPrefixes('encounter')).toContain('triage-vitals');
  });

  it('invalidates everything for the wildcard entity', () => {
    expect(invalidatedPrefixes('*')).toEqual([undefined]);
  });

  it('does nothing for unknown entities', () => {
    expect(invalidatedPrefixes('no-such-entity')).toEqual([]);
  });
});
