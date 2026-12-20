<script lang="ts">
  import { listLabTests, type LabTest } from '../api';
  import CommandPicker, { type CommandOption } from './CommandPicker.svelte';

  /**
   * Lab catalogue picker: thin wrapper over CommandPicker (multi mode).
   * Picking a test turns it into a removable chip with a running total.
   * Server-side search (asyncSearch, 50/page, debounced): rendering the
   * whole catalogue as picker items froze typing on large catalogues.
   */
  let {
    picked = $bindable<string[]>([]),
    inputId,
    placeholder = 'Search catalogue e.g. haemoglobin, malaria, FBC…',
  }: {
    picked?: string[];
    inputId: string;
    placeholder?: string;
  } = $props();

  let results = $state<LabTest[]>([]);
  let searchTimer: ReturnType<typeof setTimeout> | undefined;
  let searchSeq = 0;
  let loading = $state(false);
  function search(q: string) {
    clearTimeout(searchTimer);
    const seq = ++searchSeq;
    loading = true;
    searchTimer = setTimeout(async () => {
      try {
        const r = await listLabTests(q, '', 50);
        if (seq === searchSeq) {
          results = r;
          loading = false;
        }
      } catch {
        if (seq === searchSeq) {
          results = [];
          loading = false;
        }
      }
    }, 150);
  }

  const options = $derived<CommandOption[]>(
    results.map((t) => ({
      id: t.id,
      label: t.display_name,
      detail: `${t.local_code} · ${t.specimen_type}${t.is_panel ? ' · panel' : ''}`,
      keywords: [
        t.display_name,
        t.local_code,
        t.specimen_type,
        t.category,
        ...(t.synonyms ? t.synonyms.split(',').map((s) => s.trim()) : []),
      ],
      price: t.price_ugx,
    })),
  );
</script>

<CommandPicker
  mode="multi"
  bind:picked
  {options}
  {inputId}
  {placeholder}
  asyncSearch
  {loading}
  ariaLabel="Search lab tests"
  emptyText="No tests match your search."
  onQueryChange={(q) => search(q)}
  onFocusInput={() => search('')}
/>
