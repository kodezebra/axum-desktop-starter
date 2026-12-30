<script lang="ts">
  import { Button } from './ui/button/index.js';
  import { listPatients, type Patient } from '../api';
  import Field from './ui/Field.svelte';
  import CommandPicker, { type CommandOption } from './CommandPicker.svelte';
  import { createPickerSearch } from '../pickerSearch.svelte';
  import { TriangleAlert, X } from '@lucide/svelte';
  import { patientAge } from '../patientAge';

  let {
    onselect,
    onclear,
    label = 'Patient',
    initial = null,
    inputId = undefined,
  }: {
    onselect: (p: Patient) => void;
    onclear?: () => void;
    label?: string;
    /** Patient picked elsewhere (e.g. Patients screen); shown selected on mount. */
    initial?: Patient | null;
    inputId?: string;
  } = $props();

  let selected = $state<Patient | null>(initial ?? null);

  // Debounced + sequence-guarded shared search (keeps previous results on
  // failure and surfaces an error with Retry instead of a false empty list).
  const patientSearch = createPickerSearch<Patient>('patients-search', (q) => listPatients(q));
  const results = $derived(patientSearch.results);
  const loading = $derived(patientSearch.loading);
  const error = $derived(patientSearch.error);
  const search = (q: string) => patientSearch.search(q);

  function choose(p: Patient) {
    patientSearch.invalidate();
    selected = p;
    onselect(p);
  }

  function clear() {
    patientSearch.invalidate();
    selected = null;
    onclear?.();
    requestAnimationFrame(() => {
      if (inputId) document.getElementById(inputId)?.focus();
    });
  }

  const options = $derived<CommandOption[]>(
    results.map((p) => {
      const age = patientAge(p.date_of_birth, p.dob_estimated);
      return {
        id: p.id,
        label: `${p.first_name} ${p.middle_name ?? ''} ${p.last_name}`,
        detail: `${p.patient_number} · ${p.sex}${age ? ` · ${age}` : ''}`,
        keywords: [p.patient_number, p.phone ?? ''],
        patient: p,
        allergies: p.allergies,
      };
    }),
  );
  const selectedAge = $derived(patientAge(selected?.date_of_birth, selected?.dob_estimated));
</script>

{#snippet allergyExtra({ option }: { option: CommandOption })}
  {#if option.allergies}
    <span class="ml-auto flex shrink-0 items-center gap-1 rounded-full border border-destructive px-1.5 py-0.5 text-[11px] font-semibold text-destructive">
      <TriangleAlert size={11} aria-hidden="true" /> Allergy
    </span>
  {/if}
{/snippet}

<Field {label} class="relative">
  {#if selected}
    <div class="input flex items-center gap-2">
      <span class="min-w-0 truncate">
        <span class="font-semibold">{selected.first_name} {selected.last_name}</span>
        <span class="text-muted-foreground"> · {selected.patient_number} · {selected.sex}{#if selectedAge} · {selectedAge}{/if}</span>
      </span>
      {#if selected.allergies}
        <span class="flex shrink-0 items-center gap-1 rounded-full border border-destructive px-1.5 py-0.5 text-[11px] font-semibold text-destructive">
          <TriangleAlert size={11} aria-hidden="true" /> Allergy
        </span>
      {/if}
      <Button variant="secondary" type="button" class="ml-auto shrink-0 px-1.5" aria-label="Clear patient" onclick={clear}><X size={14} /></Button>
    </div>
  {:else}
    <CommandPicker
      {options}
      {inputId}
      asyncSearch
      {loading}
      {error}
      onRetry={() => patientSearch.retry()}
      placeholder="Search name or patient number…"
      ariaLabel={label}
      emptyText="No patients match your search."
      onQueryChange={(q) => search(q)}
      onFocusInput={() => void search('')}
      onSelectOption={(option) => choose(option.patient as Patient)}
      itemExtra={allergyExtra}
    />
  {/if}
</Field>
