<script lang="ts">
  import type { LabTest } from '../api';
  import CommandPicker, { type CommandOption } from './CommandPicker.svelte';

  /**
   * Lab catalogue picker: thin wrapper over CommandPicker (multi mode).
   * Picking a test turns it into a removable chip with a running total.
   */
  let {
    tests,
    picked = $bindable<string[]>([]),
    inputId,
    placeholder = 'Search catalogue e.g. haemoglobin, malaria, FBC…',
  }: {
    tests: LabTest[];
    picked?: string[];
    inputId: string;
    placeholder?: string;
  } = $props();

  const options = $derived<CommandOption[]>(
    tests.map((t) => ({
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
  ariaLabel="Search lab tests"
  emptyText="No tests match your search."
/>
