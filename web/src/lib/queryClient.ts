import { QueryClient } from '@tanstack/svelte-query';

/**
 * Single QueryClient for the app. Screens keep imperative api.ts
 * functions as queryFn/mutationFn — this only owns caching,
 * dedupe, retries, and invalidation.
 *
 * Defaults tuned for a LAN server: GETs retry briefly (transient
 * network blips), mutations never retry (some creates are not
 * idempotent), focus-refetch stays on but per-query staleTime
 * protects shared reference lists from refetch churn.
 */
export const queryClient = new QueryClient({
  defaultOptions: {
    queries: {
      retry: 2,
      retryDelay: (attempt) => Math.min(1000 * 2 ** attempt, 4000),
      staleTime: 0,
      gcTime: 5 * 60_000,
      refetchOnWindowFocus: true,
    },
    mutations: {
      retry: false,
    },
  },
});

/** SSE entity → query-key prefixes to invalidate (central mapping,
 * replacing per-screen refreshTick relevance decisions for migrated
 * screens; unmigrated screens still listen to changeSeq). */
const ENTITY_KEYS: Record<string, string[]> = {
  encounter: ['encounter-detail', 'queue', 'dashboard', 'patients'],
  prescription: ['encounter-detail', 'pending-prescriptions', 'medicines-all', 'medicines-admin', 'dashboard'],
  medicine: ['medicines-all', 'medicines-admin', 'pending-prescriptions', 'dashboard'],
  stock_batch: ['medicines-all', 'medicines-admin', 'dashboard'],
  lab_order: ['encounter-detail', 'lab-orders', 'dashboard'],
  lab_result: ['encounter-detail', 'lab-orders', 'dashboard'],
  lab_test: ['lab-tests-all', 'lab-orders'],
  patient: ['patients', 'queue', 'encounter-detail', 'dashboard'],
  diagnosis: ['encounter-detail'],
  invoice: ['dashboard'],
  payment: ['dashboard'],
};

export function invalidateForEntities(entities: Iterable<string>) {
  const keys = new Set<string>();
  for (const e of entities) {
    if (e === '*') {
      void queryClient.invalidateQueries();
      return;
    }
    for (const k of ENTITY_KEYS[e] ?? []) keys.add(k);
  }
  for (const k of keys) {
    void queryClient.invalidateQueries({ queryKey: [k] });
  }
}
