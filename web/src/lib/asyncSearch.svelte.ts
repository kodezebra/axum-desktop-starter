/**
 * Debounced, sequence-guarded async search shared by the server-backed
 * pickers (patients, medicines, lab tests). Previously this logic was
 * copy-pasted at every call site with silent failures: a failed search
 * cleared the results, making "server unreachable" look like "no matches".
 * Here failures keep the previous results and surface `error` so the
 * picker can offer a Retry.
 */
export interface AsyncSearch<T> {
  readonly results: T[];
  readonly loading: boolean;
  readonly error: string | null;
  search: (q: string) => void;
  retry: () => void;
  /** Drop any pending/in-flight response (e.g. after a selection or clear). */
  invalidate: () => void;
}

export const SEARCH_ERROR = 'Results failed to load — check the connection and try again.';

export function createAsyncSearch<T>(fetch: (q: string) => Promise<T[]>, debounceMs = 150): AsyncSearch<T> {
  let results = $state<T[]>([]);
  let loading = $state(false);
  let error = $state<string | null>(null);
  let lastQuery = '';
  let timer: ReturnType<typeof setTimeout> | undefined;
  let seq = 0;

  function run(q: string) {
    clearTimeout(timer);
    const my = ++seq;
    loading = true;
    timer = setTimeout(async () => {
      try {
        const r = await fetch(q);
        if (my !== seq) return;
        results = r;
        loading = false;
        error = null;
      } catch {
        if (my !== seq) return;
        loading = false;
        error = SEARCH_ERROR;
        // Keep previous results: a transient failure must not blank the list.
      }
    }, debounceMs);
  }

  return {
    get results() {
      return results;
    },
    get loading() {
      return loading;
    },
    get error() {
      return error;
    },
    search(q: string) {
      lastQuery = q;
      run(q);
    },
    retry() {
      run(lastQuery);
    },
    invalidate() {
      seq++;
      clearTimeout(timer);
      loading = false;
    },
  };
}
