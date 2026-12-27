<script lang="ts">
  import { QueryClient, setQueryClientContext } from '@tanstack/svelte-query';
  import { createPickerSearch } from './pickerSearch.svelte';
  import { Input } from './components/ui/input/index.js';

  // Test-only harness: fresh client (no retries) per render so
  // behaviour is deterministic and fast.
  setQueryClientContext(new QueryClient({ defaultOptions: { queries: { retry: false } } }));

  let {
    fetchFn,
    minLength = 0,
  }: {
    fetchFn: (q: string) => Promise<string[]>;
    minLength?: number;
  } = $props();

  const search = createPickerSearch<string>('test-picker-search', fetchFn, 10, { minLength: minLength ?? 0 });
</script>

<Input data-testid="q" aria-label="search" oninput={(e) => search.search((e.currentTarget as HTMLInputElement).value)} />
<button data-testid="retry" onclick={() => search.retry()}>retry</button>
<ul data-testid="results">
  {#each search.results as r (r)}<li>{r}</li>{/each}
</ul>
<p data-testid="error">{search.error ?? ''}</p>
<p data-testid="loading">{search.loading ? 'loading' : ''}</p>
