<script lang="ts">
  import { listLabTests, type LabTest } from '../api';
  import CommandPicker, { type CommandOption } from './CommandPicker.svelte';
  import { createPickerSearch } from '../pickerSearch.svelte';

  /**
   * Lab catalogue picker: thin wrapper over CommandPicker (multi mode).
   * Picking a test turns it into a removable chip with a running total.
   * Server-side search (pickerSearch, 50/page, debounced): rendering the
   * whole catalogue as picker items froze typing on large catalogues.
   */
  let {
    picked = $bindable<string[]>([]),
    inputId,
    placeholder = 'Search catalogue e.g. haemoglobin, malaria, FBC…',
    pricedOnly = false,
    excludePanels = false,
  }: {
    picked?: string[];
    inputId: string;
    placeholder?: string;
    /** Offer only tests with a price set (clinician-facing ordering). */
    pricedOnly?: boolean;
    /** Hide panels (e.g. when picking panel components — no nested panels). */
    excludePanels?: boolean;
  } = $props();

  const labSearch = createPickerSearch<LabTest>('lab-tests-search', (q) => listLabTests(q, '', 50, pricedOnly));
  const results = $derived(labSearch.results);
  const loading = $derived(labSearch.loading);
  const error = $derived(labSearch.error);
  const search = (q: string) => labSearch.search(q);

  const options = $derived<CommandOption[]>(
    results.filter((t) => !excludePanels || !t.is_panel).map((t) => ({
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
      group: t.is_panel ? 'Panels' : t.category || undefined,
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
  {error}
  onRetry={() => labSearch.retry()}
  ariaLabel="Search lab tests"
  emptyText={pricedOnly
    ? 'No priced tests match. Set a price in Laboratory → Catalogue & prices first.'
    : 'No tests match your search.'}
  onQueryChange={(q) => search(q)}
  onFocusInput={() => search('')}
/>
