<script lang="ts">
  import { listPatients, type Patient } from '../api';
  import Field from './ui/Field.svelte';
  import CommandPicker, { type CommandOption } from './CommandPicker.svelte';
  import { TriangleAlert, X } from 'lucide-svelte';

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

  let results = $state<Patient[]>([]);
  let selected = $state<Patient | null>(initial);

  // Debounced + sequence-guarded: typing must not fire a request per
  // keystroke, and a slow earlier response must not overwrite a newer one.
  let searchTimer: ReturnType<typeof setTimeout> | undefined;
  let searchSeq = 0;
  let loading = $state(false);
  function search(q: string) {
    clearTimeout(searchTimer);
    const seq = ++searchSeq;
    loading = true;
    searchTimer = setTimeout(async () => {
      try {
        const r = await listPatients(q);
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

  function choose(p: Patient) {
    searchSeq++;
    selected = p;
    results = [];
    onselect(p);
  }

  function clear() {
    searchSeq++;
    selected = null;
    results = [];
    onclear?.();
    requestAnimationFrame(() => {
      if (inputId) document.getElementById(inputId)?.focus();
    });
  }

  const options = $derived<CommandOption[]>(
    results.map((p) => ({
      id: p.id,
      label: `${p.first_name} ${p.middle_name ?? ''} ${p.last_name}`,
      detail: `${p.patient_number} · ${p.sex}${p.date_of_birth ? ` · ${p.date_of_birth}` : ''}`,
      keywords: [p.patient_number, p.phone ?? ''],
      patient: p,
      allergies: p.allergies,
    })),
  );
</script>

{#snippet allergyExtra({ option }: { option: CommandOption })}
  {#if option.allergies}
    <span class="ml-auto flex shrink-0 items-center gap-1 rounded-full border border-danger px-1.5 py-0.5 text-[11px] font-semibold text-danger">
      <TriangleAlert size={11} aria-hidden="true" /> Allergy
    </span>
  {/if}
{/snippet}

<Field {label} class="relative">
  {#if selected}
    <div class="input flex items-center gap-2">
      <span class="min-w-0 truncate">
        <span class="font-semibold">{selected.first_name} {selected.last_name}</span>
        <span class="muted"> · {selected.patient_number} · {selected.sex}{#if selected.date_of_birth} · {selected.date_of_birth}{/if}</span>
      </span>
      {#if selected.allergies}
        <span class="flex shrink-0 items-center gap-1 rounded-full border border-danger px-1.5 py-0.5 text-[11px] font-semibold text-danger">
          <TriangleAlert size={11} aria-hidden="true" /> Allergy
        </span>
      {/if}
      <button type="button" class="btn ml-auto shrink-0 px-1.5" aria-label="Clear patient" onclick={clear}><X size={14} /></button>
    </div>
  {:else}
    <CommandPicker
      {options}
      {inputId}
      asyncSearch
      {loading}
      placeholder="Search name or patient number…"
      ariaLabel={label}
      emptyText="No patients match your search."
      onQueryChange={(q) => void search(q)}
      onFocusInput={() => void search('')}
      onSelectOption={(option) => choose(option.patient as Patient)}
      itemExtra={allergyExtra}
    />
  {/if}
</Field>
