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

/** SSE entity → query-key prefixes to invalidate (central mapping;
 * server entities come from `entity_for_path` in
 * crates/app/src/api/mod.rs — note stock batches publish as
 * "stock", not "stock_batch"). */
const ENTITY_KEYS: Record<string, string[]> = {
  encounter: ['encounter-detail', 'queue', 'triage-vitals', 'dashboard', 'patients', 'patient-encounters', 'lab-order-detail'],
  prescription: ['encounter-detail', 'pending-prescriptions', 'prescription-detail', 'medicines-all', 'medicines-admin', 'dashboard'],
  medicine: ['medicines-all', 'medicines-admin', 'medicines-search', 'pending-prescriptions', 'dashboard'],
  stock: ['medicines-all', 'medicines-admin', 'medicines-search', 'medicines-search-admin', 'dashboard'],
  stock_batch: ['medicines-all', 'medicines-admin', 'medicines-search', 'medicines-search-admin', 'dashboard'],
  lab_order: ['encounter-detail', 'lab-orders', 'lab-order-detail', 'invoices', 'invoice-detail', 'uncharged-charges', 'queue', 'encounter-bill', 'dashboard'],
  lab_result: ['encounter-detail', 'lab-orders', 'lab-order-detail', 'patient-lab-results', 'patient-lab-trend', 'invoices', 'invoice-detail', 'uncharged-charges', 'queue', 'encounter-bill', 'dashboard'],
  lab_test: ['lab-tests-all', 'lab-tests-search', 'lab-orders'],
  patient: ['patients', 'patients-search', 'patient-encounters', 'patient-detail', 'queue', 'encounter-detail', 'dashboard'],
  diagnosis: ['encounter-detail', 'diagnosis-catalogue-search'],
  invoice: ['invoices', 'invoice-detail', 'accounts', 'account-detail', 'account-invoices', 'uncharged-charges', 'lab-orders', 'lab-order-detail', 'queue', 'encounter-bill', 'dashboard'],
  payment: ['invoices', 'invoice-detail', 'accounts', 'account-detail', 'account-invoices', 'uncharged-charges', 'lab-orders', 'lab-order-detail', 'queue', 'encounter-bill', 'dashboard'],
  account: ['accounts', 'account-detail', 'account-invoices', 'invoices', 'invoice-detail', 'dashboard'],
  appointment: ['appointments', 'queue'],
  queue: ['queue', 'appointments', 'triage-vitals', 'dashboard'],
  staff: ['staff', 'app-users', 'payroll-runs'],
  payroll: ['payroll-runs', 'payroll-run-detail', 'dashboard'],
  user: ['app-users'],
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
