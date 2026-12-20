import { createQuery, keepPreviousData } from '@tanstack/svelte-query';

export const SEARCH_ERROR = 'Results failed to load — check the connection and try again.';

export interface PickerSearch<T> {
  readonly results: T[];
  readonly loading: boolean;
  readonly error: string | null;
  search: (q: string) => void;
  retry: () => void;
  /** Drop any pending debounced query (e.g. after a selection). */
  invalidate: () => void;
}

/**
 * Debounced, query-backed picker search (replaces the hand-rolled
 * asyncSearch): results are cached by search text, superseded
 * queries are abandoned by the client, and failures keep previous
 * results visible via keepPreviousData.
 */
export function createPickerSearch<T>(
  key: string,
  fetch: (q: string) => Promise<T[]>,
  debounceMs = 150,
  opts: { minLength?: number } = {},
): PickerSearch<T> {
  let debounced = $state('');
  let timer: ReturnType<typeof setTimeout> | undefined;
  const minLength = opts.minLength ?? 0;
  // Below the minimum the search is inert (no fetch, no results) —
  // the diagnosis catalogue typeaheads use this (2+ chars).
  const tooShort = $derived(debounced.trim().length < minLength);

  const query = createQuery(() => ({
    queryKey: [key, debounced],
    queryFn: () => fetch(debounced),
    enabled: !tooShort,
    placeholderData: keepPreviousData,
    staleTime: 30_000,
  }));

  return {
    get results() {
      return tooShort ? [] : (query.data ?? []);
    },
    get loading() {
      return !tooShort && query.isFetching;
    },
    get error() {
      return query.isError ? SEARCH_ERROR : null;
    },
    search(q: string) {
      clearTimeout(timer);
      timer = setTimeout(() => {
        debounced = q;
      }, debounceMs);
    },
    retry() {
      void query.refetch();
    },
    invalidate() {
      clearTimeout(timer);
      debounced = '';
    },
  };
}
